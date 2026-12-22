use crate::lrclib::{
    LyricsLookupResult, LyricsProvider, USER_AGENT, build_query_candidate_pairs, normalize_tokens,
};
use crate::normalize::NormalizedTrackQuery;
use crate::parser::synthesize_proportional_words;
use crate::types::{LyricsSource, SyncedLine, SyncedWord};
use serde::Deserialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LRCMUX_BASE_URL: &str = "https://api.lrcmux.dev/get";
static LRCMUX_COOLDOWN_UNTIL_SECS: AtomicU64 = AtomicU64::new(0);

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_in_cooldown() -> bool {
    now_epoch_secs() < LRCMUX_COOLDOWN_UNTIL_SECS.load(Ordering::Relaxed)
}

fn set_cooldown_secs(secs: u64) {
    let wait = secs.clamp(5, 300);
    LRCMUX_COOLDOWN_UNTIL_SECS.store(now_epoch_secs().saturating_add(wait), Ordering::Relaxed);
}

#[derive(Debug, Deserialize)]
pub(crate) struct LrcMuxTrack {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub duration: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LrcMuxMeta {
    #[serde(default)]
    pub instrumental: Option<bool>,
    pub level: String,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LrcMuxWord {
    pub text: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LrcMuxLine {
    pub text: String,
    #[serde(default)]
    pub start: Option<i64>,
    #[serde(default)]
    pub end: Option<i64>,
    #[serde(default)]
    pub words: Option<Vec<LrcMuxWord>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LrcMuxResponse {
    #[serde(default)]
    pub track: Option<LrcMuxTrack>,
    pub meta: LrcMuxMeta,
    #[serde(default)]
    pub lines: Option<Vec<LrcMuxLine>>,
}

/// HTTP client for the public or self-hosted `lrcmux` lyrics aggregator (`https://api.lrcmux.dev`).
pub struct LrcMuxClient {
    agent: ureq::Agent,
}

impl Default for LrcMuxClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LrcMuxClient {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(4)))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
        }
    }

    fn get_once(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LrcMuxResponse>, String> {
        if is_in_cooldown() || title.trim().is_empty() {
            return Ok(None);
        }

        let mut req = self
            .agent
            .get(LRCMUX_BASE_URL)
            .query("title", title.trim())
            .query("level", "word")
            .query("format", "json");
        if !artist.trim().is_empty() {
            req = req.query("artist", artist.trim());
        }
        if !album.trim().is_empty() {
            req = req.query("album", album.trim());
        }
        if let Some(dur) = duration_secs {
            req = req.query("duration", dur.to_string());
        }

        let mut resp = req.call().map_err(|e| {
            let msg = format!("lrcmux request error: {e}");
            musicrobo_core::log_warn("lyrics.lrcmux", &msg);
            msg
        })?;
        let status = resp.status().as_u16();
        match status {
            200 => {
                let parsed: LrcMuxResponse = resp.body_mut().read_json().map_err(|e| {
                    let msg = format!("lrcmux JSON parse error: {e}");
                    musicrobo_core::log_warn("lyrics.lrcmux", &msg);
                    msg
                })?;
                Ok(Some(parsed))
            }
            429 => {
                let retry_after = resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(60);
                set_cooldown_secs(retry_after);
                let msg = format!("lrcmux rate limited (429, cooldown {retry_after}s)");
                musicrobo_core::log_warn("lyrics.lrcmux", &msg);
                Err(msg)
            }
            400 | 404 => Ok(None),
            _ => {
                let msg = format!("lrcmux HTTP {status}");
                musicrobo_core::log_warn("lyrics.lrcmux", &msg);
                Err(msg)
            }
        }
    }

    pub fn lookup_query(
        &self,
        q: &NormalizedTrackQuery,
    ) -> Result<Option<LyricsLookupResult>, String> {
        if is_in_cooldown() {
            return Ok(None);
        }

        let (all_pairs, all_artist_hint) = build_query_candidate_pairs(q);
        // Prefer pairs with an explicit artist unless no artist was supplied, and cap at 3 requests
        // to stay polite against the 60 req/min rate limit on lrcmux.dev.
        let mut pairs: Vec<(String, String)> = if q.artist.trim().is_empty() {
            all_pairs
        } else {
            let with_artist: Vec<(String, String)> = all_pairs
                .iter()
                .filter(|(a, _)| !a.trim().is_empty())
                .cloned()
                .collect();
            if with_artist.is_empty() {
                all_pairs
            } else {
                with_artist
            }
        };
        pairs.truncate(3);

        let mut fallback_plain: Option<LyricsLookupResult> = None;
        for (idx, (cand_a, cand_t)) in pairs.into_iter().enumerate() {
            let album_arg = if idx == 0 { q.album.as_str() } else { "" };
            let Some(resp) = self.get_once(&cand_a, &cand_t, album_arg, q.duration_secs)? else {
                continue;
            };
            if !response_matches_query(&resp, &all_artist_hint, &cand_t, q.duration_secs) {
                continue;
            }
            let Some(res) = lrcmux_response_to_lookup_result(resp) else {
                continue;
            };
            if !res.lines.is_empty() {
                return Ok(Some(res));
            }
            if fallback_plain.is_none() {
                fallback_plain = Some(res);
            }
        }

        Ok(fallback_plain)
    }
}

impl LyricsProvider for LrcMuxClient {
    fn lookup(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LyricsLookupResult>, String> {
        let q = NormalizedTrackQuery {
            artist: artist.to_string(),
            title: title.to_string(),
            album: album.to_string(),
            duration_secs,
            alt_split: None,
            quoted_title: None,
            artist_aliases: vec![artist.to_string()],
        };
        self.lookup_query(&q)
    }
}

pub(crate) fn response_matches_query(
    resp: &LrcMuxResponse,
    artist_hint: &str,
    expected_title: &str,
    duration_secs: Option<u64>,
) -> bool {
    let exp_artist_tokens = normalize_tokens(artist_hint);
    let resp_artist = resp
        .track
        .as_ref()
        .and_then(|t| t.artist.as_deref())
        .unwrap_or("");
    let resp_title = resp
        .track
        .as_ref()
        .and_then(|t| t.title.as_deref())
        .unwrap_or("");
    let resp_dur = resp
        .track
        .as_ref()
        .and_then(|t| t.duration)
        .filter(|&d| d > 0);

    if !exp_artist_tokens.is_empty() && !resp_artist.trim().is_empty() {
        let cand_tokens = normalize_tokens(resp_artist);
        let matches_artist = exp_artist_tokens.iter().any(|t| {
            cand_tokens
                .iter()
                .any(|ct| ct == t || ct.contains(t) || t.contains(ct))
        });
        let exp_title_l = expected_title.trim().to_lowercase();
        let cand_title_l = resp_title.trim().to_lowercase();
        let exact_title_match = !exp_title_l.is_empty() && exp_title_l == cand_title_l;
        let dur_close = match (duration_secs, resp_dur) {
            (Some(target), Some(cand)) => (target as i64 - cand).abs() <= 12,
            _ => false,
        };
        if !matches_artist && !(exact_title_match && dur_close) {
            return false;
        }
    } else if let (Some(target), Some(cand)) = (duration_secs, resp_dur)
        && (target as i64 - cand).abs() > 20
    {
        return false;
    }

    true
}

pub(crate) fn merge_lrcmux_words(
    line_text: &str,
    raw_words: &[LrcMuxWord],
    line_start: i64,
    line_end: i64,
) -> Vec<SyncedWord> {
    let has_spaces = line_text.contains(' ');
    let mut words: Vec<SyncedWord> = Vec::with_capacity(raw_words.len());

    if !has_spaces {
        for rw in raw_words {
            let trimmed = rw.text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let start_ms = rw.start.max(line_start);
            let end_ms = rw.end.max(start_ms);
            words.push(SyncedWord {
                text: trimmed.to_string(),
                start_ms,
                end_ms,
            });
        }
    } else {
        let mut cur_text = String::new();
        let mut cur_start = 0i64;
        let mut cur_end = 0i64;
        let mut prev_ended_ws = true;

        for rw in raw_words {
            let starts_ws = rw.text.chars().next().is_some_and(char::is_whitespace);
            let ends_ws = rw.text.chars().last().is_some_and(char::is_whitespace);
            let trimmed = rw.text.trim();
            if trimmed.is_empty() {
                prev_ended_ws = true;
                continue;
            }

            let rw_start = rw.start.max(line_start);
            let rw_end = rw.end.max(rw_start);

            if !cur_text.is_empty() && !prev_ended_ws && !starts_ws {
                // Concatenate syllable-split subtokens (e.g. "some" + "thing ") cleanly.
                cur_text.push_str(trimmed);
                cur_end = cur_end.max(rw_end);
            } else {
                if !cur_text.is_empty() {
                    words.push(SyncedWord {
                        text: cur_text,
                        start_ms: cur_start,
                        end_ms: cur_end,
                    });
                }
                cur_text = trimmed.to_string();
                cur_start = rw_start;
                cur_end = rw_end;
            }
            prev_ended_ws = ends_ws;
        }
        if !cur_text.is_empty() {
            words.push(SyncedWord {
                text: cur_text,
                start_ms: cur_start,
                end_ms: cur_end,
            });
        }
    }

    for j in 0..words.len() {
        let next_w = words.get(j + 1).map(|w| w.start_ms).unwrap_or(line_end);
        if words[j].end_ms <= words[j].start_ms {
            words[j].end_ms = next_w.max(words[j].start_ms + 80);
        }
    }

    words
}

pub(crate) fn lrcmux_response_to_lookup_result(resp: LrcMuxResponse) -> Option<LyricsLookupResult> {
    if resp.meta.instrumental.unwrap_or(false) {
        return None;
    }

    let raw_lines = resp.lines.unwrap_or_default();
    if raw_lines.is_empty() {
        return None;
    }

    let plain_lines: Vec<String> = raw_lines
        .iter()
        .map(|l| l.text.trim())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if plain_lines.is_empty() {
        return None;
    }
    let plain_text = Some(plain_lines.join("\n"));

    if resp.meta.level.eq_ignore_ascii_case("none") {
        return Some(LyricsLookupResult {
            lines: Vec::new(),
            plain_text,
            source: LyricsSource::LrcMux,
        });
    }

    let mut entries: Vec<(i64, Option<i64>, String, Vec<LrcMuxWord>)> = raw_lines
        .into_iter()
        .filter_map(|l| {
            let text = l.text.trim().to_string();
            let start = l.start?;
            if text.is_empty() {
                return None;
            }
            Some((start.max(0), l.end, text, l.words.unwrap_or_default()))
        })
        .collect();

    if entries.is_empty() {
        return Some(LyricsLookupResult {
            lines: Vec::new(),
            plain_text,
            source: LyricsSource::LrcMux,
        });
    }

    entries.sort_by_key(|(start, _, _, _)| *start);

    let level_is_word = resp.meta.level.eq_ignore_ascii_case("word");
    let mut lines = Vec::with_capacity(entries.len());

    for i in 0..entries.len() {
        let (start_ms, end_opt, ref text, ref raw_words) = entries[i];
        let next_start = entries
            .get(i + 1)
            .map(|(s, _, _, _)| *s)
            .unwrap_or(start_ms + 5_000);
        let mut raw_end_ms = end_opt
            .filter(|&e| e > start_ms)
            .unwrap_or(next_start)
            .max(start_ms + 400)
            .min(start_ms + 12_000);
        if next_start > start_ms + 250 {
            raw_end_ms = raw_end_ms.min(next_start);
        }

        let merged_words = if level_is_word && !raw_words.is_empty() {
            merge_lrcmux_words(text, raw_words, start_ms, raw_end_ms)
        } else {
            Vec::new()
        };

        let (words, end_ms, has_word_timings) = if !merged_words.is_empty() {
            (merged_words, raw_end_ms, true)
        } else {
            let (synth, natural_hold_end) =
                synthesize_proportional_words(text, start_ms, raw_end_ms);
            (synth, raw_end_ms.min(natural_hold_end), false)
        };

        lines.push(SyncedLine {
            start_ms,
            end_ms,
            text: text.clone(),
            words,
            has_word_timings,
        });
    }

    Some(LyricsLookupResult {
        lines,
        plain_text,
        source: LyricsSource::LrcMux,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_word_level_lrcmux_response_and_trims_spaces() {
        let json = r#"{
            "track": { "artist": "ZEDD", "title": "Clarity", "duration": 271 },
            "meta": { "level": "word", "instrumental": false },
            "lines": [
                {
                    "text": "High dive into",
                    "start": 9797,
                    "end": 12000,
                    "words": [
                        { "text": "High ", "start": 9797, "end": 9935 },
                        { "text": "dive ", "start": 10322, "end": 10785 },
                        { "text": "into", "start": 10872, "end": 11110 }
                    ]
                },
                { "text": "", "start": 13000, "end": 14000, "words": null },
                {
                    "text": "frozen waves",
                    "start": 14500,
                    "end": 16000,
                    "words": [
                        { "text": "frozen ", "start": 14500, "end": 15200 },
                        { "text": "waves", "start": 15300, "end": 16000 }
                    ]
                }
            ]
        }"#;

        let parsed: LrcMuxResponse = serde_json::from_str(json).unwrap();
        let res = lrcmux_response_to_lookup_result(parsed).unwrap();
        assert_eq!(res.source, LyricsSource::LrcMux);
        assert_eq!(res.lines.len(), 2);
        assert!(res.lines[0].has_word_timings);
        let texts: Vec<&str> = res.lines[0].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, vec!["High", "dive", "into"]);
        assert_eq!(res.lines[0].words[0].start_ms, 9797);
    }

    #[test]
    fn merges_latin_syllables_and_preserves_cjk_tokens() {
        let latin = merge_lrcmux_words(
            "something wild",
            &[
                LrcMuxWord { text: "some".into(), start: 100, end: 250 },
                LrcMuxWord { text: "thing ".into(), start: 250, end: 420 },
                LrcMuxWord { text: "wild".into(), start: 450, end: 700 },
            ],
            100,
            1000,
        );
        assert_eq!(latin.len(), 2);
        assert_eq!(latin[0].text, "something");
        assert_eq!(latin[0].start_ms, 100);
        assert_eq!(latin[0].end_ms, 420);
        assert_eq!(latin[1].text, "wild");

        let cjk = merge_lrcmux_words(
            "君の名は",
            &[
                LrcMuxWord { text: "君".into(), start: 100, end: 250 },
                LrcMuxWord { text: "の".into(), start: 250, end: 400 },
                LrcMuxWord { text: "名".into(), start: 400, end: 550 },
                LrcMuxWord { text: "は".into(), start: 550, end: 700 },
            ],
            100,
            1000,
        );
        let cjk_texts: Vec<&str> = cjk.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(cjk_texts, vec!["君", "の", "名", "は"]);
    }

    #[test]
    fn handles_line_none_and_instrumental_levels() {
        let line_resp = LrcMuxResponse {
            track: None,
            meta: LrcMuxMeta { instrumental: Some(false), level: "line".into() },
            lines: Some(vec![LrcMuxLine {
                text: "Hello world".into(),
                start: Some(1000),
                end: Some(3000),
                words: None,
            }]),
        };
        let line_res = lrcmux_response_to_lookup_result(line_resp).unwrap();
        assert_eq!(line_res.lines.len(), 1);
        assert!(!line_res.lines[0].has_word_timings);
        assert_eq!(line_res.lines[0].words.len(), 2);

        let none_resp = LrcMuxResponse {
            track: None,
            meta: LrcMuxMeta { instrumental: Some(false), level: "none".into() },
            lines: Some(vec![LrcMuxLine {
                text: "Unsynced line".into(),
                start: None,
                end: None,
                words: None,
            }]),
        };
        let none_res = lrcmux_response_to_lookup_result(none_resp).unwrap();
        assert!(none_res.lines.is_empty());
        assert_eq!(none_res.plain_text.as_deref(), Some("Unsynced line"));

        let inst_resp = LrcMuxResponse {
            track: None,
            meta: LrcMuxMeta { instrumental: Some(true), level: "word".into() },
            lines: None,
        };
        assert!(lrcmux_response_to_lookup_result(inst_resp).is_none());
    }

    #[test]
    fn response_matches_query_filters_unrelated_artist_or_duration() {
        let good = LrcMuxResponse {
            track: Some(LrcMuxTrack {
                title: Some("Let You Down".into()),
                artist: Some("Dawid Podsiadło".into()),
                duration: Some(221),
            }),
            meta: LrcMuxMeta { instrumental: Some(false), level: "word".into() },
            lines: None,
        };
        assert!(response_matches_query(&good, "Dawid Podsiadło", "Let You Down", Some(221)));

        let wrong_artist = LrcMuxResponse {
            track: Some(LrcMuxTrack {
                title: Some("Clarity".into()),
                artist: Some("Unrelated Cover Band".into()),
                duration: Some(150),
            }),
            meta: LrcMuxMeta { instrumental: Some(false), level: "word".into() },
            lines: None,
        };
        assert!(!response_matches_query(&wrong_artist, "Zedd", "Clarity", Some(271)));
    }
}
