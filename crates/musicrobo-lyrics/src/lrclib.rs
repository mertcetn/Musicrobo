use crate::cache::{load_cached_lyrics, save_cached_lyrics};
use crate::lrcmux::LrcMuxClient;
use crate::normalize::{NormalizedTrackQuery, normalize_track_query, strip_artist_decorations};
use crate::parser::parse_elrc_or_lrc;
use crate::types::{LyricsSource, LyricsTrack, SyncedLine};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub(crate) const USER_AGENT: &str = "Musicrobo/0.1.0 (https://github.com/mertcetn/Musicrobo)";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibRecord {
    #[allow(dead_code)]
    id: Option<u64>,
    #[allow(dead_code)]
    track_name: Option<String>,
    #[allow(dead_code)]
    artist_name: Option<String>,
    duration: Option<f64>,
    instrumental: Option<bool>,
    plain_lyrics: Option<String>,
    synced_lyrics: Option<String>,
}

/// Optional local forced-alignment hook (e.g. a user-installed CTC aligner sidecar)
/// invoked only when plain lyrics exist without timestamps.
pub trait ForcedAlignerHook: Send + Sync {
    fn align_plain_lyrics(
        &self,
        artist: &str,
        title: &str,
        plain_lyrics: &str,
        duration_ms: i64,
    ) -> Option<Vec<SyncedLine>>;
}

/// Default sidecar aligner checking `%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe`.
#[derive(Debug, Default)]
pub struct SidecarForcedAligner;

impl SidecarForcedAligner {
    pub fn binary_path() -> Option<PathBuf> {
        let base_dir = if let Some(portable_dir) = crate::cache::portable_data_dir() {
            portable_dir
        } else {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)?
                .join("Musicrobo")
        };
        let candidate = base_dir.join("aligner").join("musicrobo-aligner.exe");
        candidate.exists().then_some(candidate)
    }
}

impl ForcedAlignerHook for SidecarForcedAligner {
    fn align_plain_lyrics(
        &self,
        artist: &str,
        title: &str,
        plain_lyrics: &str,
        duration_ms: i64,
    ) -> Option<Vec<SyncedLine>> {
        let bin = Self::binary_path()?;
        let mut cmd = Command::new(bin);
        cmd.arg("--artist")
            .arg(artist)
            .arg("--title")
            .arg(title)
            .arg("--duration-ms")
            .arg(duration_ms.to_string())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let output = match cmd.spawn().and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(plain_lyrics.as_bytes());
            }
            child.wait_with_output()
        }) {
            Ok(out) => out,
            Err(e) => {
                musicrobo_core::log_warn(
                    "lyrics.aligner",
                    &format!("aligner execution failed: {e}"),
                );
                return None;
            }
        };

        if !output.status.success() {
            return None;
        }
        let lrc_text = String::from_utf8(output.stdout).ok()?;
        let lines = parse_elrc_or_lrc(&lrc_text);
        (!lines.is_empty()).then_some(lines)
    }
}

/// Result returned by a [`LyricsProvider`] lookup.
#[derive(Debug, Clone)]
pub struct LyricsLookupResult {
    pub lines: Vec<SyncedLine>,
    pub plain_text: Option<String>,
    pub source: LyricsSource,
}

pub trait LyricsProvider {
    fn lookup(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LyricsLookupResult>, String>;
}

/// HTTP client for LRCLIB (`https://lrclib.net`).
pub struct LrcLibClient {
    agent: ureq::Agent,
}

impl Default for LrcLibClient {
    fn default() -> Self {
        Self::new()
    }
}

impl LrcLibClient {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(6)))
            .user_agent(USER_AGENT)
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
        }
    }

    fn get_exact(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LrcLibRecord>, String> {
        if artist.is_empty() || title.is_empty() {
            return Ok(None);
        }
        let mut req = self
            .agent
            .get("https://lrclib.net/api/get")
            .query("artist_name", artist)
            .query("track_name", title);
        if !album.is_empty() {
            req = req.query("album_name", album);
        }
        if let Some(dur) = duration_secs {
            req = req.query("duration", dur.to_string());
        }

        match req.call() {
            Ok(mut resp) => {
                let rec: LrcLibRecord = resp.body_mut().read_json().map_err(|e| {
                    let msg = format!("LRCLIB /api/get JSON parse error: {e}");
                    musicrobo_core::log_warn("lyrics.lrclib", &msg);
                    msg
                })?;
                Ok(Some(rec))
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(e) => {
                let msg = format!("LRCLIB /api/get request error: {e}");
                musicrobo_core::log_warn("lyrics.lrclib", &msg);
                Err(msg)
            }
        }
    }

    fn search_structured(
        &self,
        artist: &str,
        title: &str,
    ) -> Result<Vec<LrcLibRecord>, String> {
        if title.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut req = self
            .agent
            .get("https://lrclib.net/api/search")
            .query("track_name", title);
        if !artist.trim().is_empty() {
            req = req.query("artist_name", artist);
        }
        let mut resp = req.call().map_err(|e| {
            let msg = format!("LRCLIB /api/search request error: {e}");
            musicrobo_core::log_warn("lyrics.lrclib", &msg);
            msg
        })?;
        resp.body_mut().read_json().map_err(|e| {
            let msg = format!("LRCLIB /api/search JSON parse error: {e}");
            musicrobo_core::log_warn("lyrics.lrclib", &msg);
            msg
        })
    }

    fn search_q(&self, query: &str) -> Result<Vec<LrcLibRecord>, String> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut resp = self
            .agent
            .get("https://lrclib.net/api/search")
            .query("q", query)
            .call()
            .map_err(|e| {
                let msg = format!("LRCLIB /api/search request error: {e}");
                musicrobo_core::log_warn("lyrics.lrclib", &msg);
                msg
            })?;
        resp.body_mut().read_json().map_err(|e| {
            let msg = format!("LRCLIB /api/search JSON parse error: {e}");
            musicrobo_core::log_warn("lyrics.lrclib", &msg);
            msg
        })
    }

    fn lookup_candidate_pair(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
        scoring_artist_hint: &str,
    ) -> Result<Option<LrcLibRecord>, String> {
        let exact = self.get_exact(artist, title, album, duration_secs)?;
        if exact
            .as_ref()
            .is_some_and(|r| !r.instrumental.unwrap_or(false) && has_synced(r))
        {
            return Ok(exact);
        }

        let mut best = exact.filter(|r| !r.instrumental.unwrap_or(false));
        let mut candidates = Vec::new();
        if !artist.trim().is_empty() {
            if let Ok(mut list) = self.search_structured(artist, title) {
                candidates.append(&mut list);
            }
            if let Ok(mut list) = self.search_q(&format!("{artist} {title}")) {
                candidates.append(&mut list);
            }
        } else {
            if let Ok(mut list) = self.search_structured("", title) {
                candidates.append(&mut list);
            }
            if let Ok(mut list) = self.search_q(title) {
                candidates.append(&mut list);
            }
        }

        let effective_artist = if scoring_artist_hint.trim().is_empty() {
            artist
        } else {
            scoring_artist_hint
        };
        if let Some(scored_best) =
            pick_best_candidate(candidates, effective_artist, title, duration_secs)
            && (best.is_none() || (!has_synced(best.as_ref().unwrap()) && has_synced(&scored_best)))
        {
            best = Some(scored_best);
        }
        Ok(best)
    }

    pub fn lookup_query(
        &self,
        q: &NormalizedTrackQuery,
    ) -> Result<Option<LyricsLookupResult>, String> {
        let (pairs, all_artist_hint) = build_query_candidate_pairs(q);

        let mut fallback_plain: Option<LrcLibRecord> = None;
        for (idx, (cand_a, cand_t)) in pairs.into_iter().enumerate() {
            let album_arg = if idx == 0 { q.album.as_str() } else { "" };
            let Some(rec) = self.lookup_candidate_pair(
                &cand_a,
                &cand_t,
                album_arg,
                q.duration_secs,
                &all_artist_hint,
            )?
            else {
                continue;
            };
            if has_synced(&rec) {
                return Ok(record_to_lookup_result(rec));
            }
            if fallback_plain.is_none() {
                fallback_plain = Some(rec);
            }
        }

        Ok(fallback_plain.and_then(record_to_lookup_result))
    }
}

pub(crate) fn build_query_candidate_pairs(
    q: &NormalizedTrackQuery,
) -> (Vec<(String, String)>, String) {
    let mut hint_parts = vec![q.artist.clone()];
    hint_parts.extend(q.artist_aliases.iter().cloned());
    if let Some((ref alt_a, _)) = q.alt_split {
        hint_parts.push(alt_a.clone());
    }
    let all_artist_hint = hint_parts.join(" ");

    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut push_pair = |a: &str, t: &str| {
        let a_t = a.trim().to_string();
        let t_t = t.trim().to_string();
        if t_t.is_empty() {
            return;
        }
        if !pairs.iter().any(|(pa, pt)| pa == &a_t && pt == &t_t) {
            pairs.push((a_t, t_t));
        }
    };

    push_pair(&q.artist, &q.title);
    if let Some(ref qt) = q.quoted_title {
        for alias in &q.artist_aliases {
            push_pair(alias, qt);
        }
        push_pair(&q.artist, qt);
    }
    for alias in &q.artist_aliases {
        push_pair(alias, &q.title);
    }
    if let Some((ref alt_a, ref alt_t)) = q.alt_split {
        push_pair(alt_a, alt_t);
        let alt_s = strip_artist_decorations(alt_a);
        if !alt_s.is_empty() {
            push_pair(&alt_s, alt_t);
        }
    }
    if let Some(ref qt) = q.quoted_title {
        push_pair("", qt);
    }
    push_pair("", &q.title);

    (pairs, all_artist_hint)
}

fn has_synced(r: &LrcLibRecord) -> bool {
    r.synced_lyrics
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
}

fn has_plain(r: &LrcLibRecord) -> bool {
    r.plain_lyrics
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
}

fn record_to_lookup_result(rec: LrcLibRecord) -> Option<LyricsLookupResult> {
    if rec.instrumental.unwrap_or(false) {
        return None;
    }
    if let Some(ref synced) = rec.synced_lyrics
        && !synced.trim().is_empty()
    {
        let lines = parse_elrc_or_lrc(synced);
        if !lines.is_empty() {
            return Some(LyricsLookupResult {
                lines,
                plain_text: rec.plain_lyrics,
                source: LyricsSource::LrcLib,
            });
        }
    }
    Some(LyricsLookupResult {
        lines: Vec::new(),
        plain_text: rec.plain_lyrics,
        source: LyricsSource::LrcLib,
    })
}

pub(crate) fn normalize_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|tok| tok.chars().count() >= 2)
        .map(str::to_string)
        .collect()
}

fn pick_best_candidate(
    results: Vec<LrcLibRecord>,
    expected_artist: &str,
    expected_title: &str,
    duration_secs: Option<u64>,
) -> Option<LrcLibRecord> {
    let exp_title_l = expected_title.trim().to_lowercase();
    let exp_artist_tokens = normalize_tokens(expected_artist);
    let has_artist_hint = !exp_artist_tokens.is_empty();

    results
        .into_iter()
        .filter(|r| !r.instrumental.unwrap_or(false) && (has_synced(r) || has_plain(r)))
        .filter(|r| {
            if has_artist_hint {
                true
            } else if let (Some(target), Some(cand)) = (duration_secs, r.duration) {
                (target as f64 - cand).abs() <= 12.0
            } else {
                true
            }
        })
        .max_by_key(|r| {
            let mut score: i64 = if has_synced(r) { 1_000 } else { 100 };

            if let (Some(target), Some(cand)) = (duration_secs, r.duration) {
                let diff = (target as f64 - cand).abs();
                if diff <= 3.0 {
                    score += 500;
                } else if diff <= 8.0 {
                    score += 200;
                } else {
                    score -= (diff as i64).min(300);
                }
            }

            let cand_title_l = r
                .track_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_lowercase();
            if !exp_title_l.is_empty() && !cand_title_l.is_empty() {
                if cand_title_l == exp_title_l {
                    score += 450;
                } else if cand_title_l.contains(&exp_title_l) || exp_title_l.contains(&cand_title_l) {
                    score += 200;
                }
            }

            if has_artist_hint {
                let cand_artist_tokens = normalize_tokens(r.artist_name.as_deref().unwrap_or(""));
                let matches_artist = exp_artist_tokens
                    .iter()
                    .any(|t| cand_artist_tokens.iter().any(|ct| ct == t || ct.contains(t)));
                if matches_artist {
                    score += 900;
                } else {
                    score -= 900;
                }
            }

            score
        })
}

impl LyricsProvider for LrcLibClient {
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

pub(crate) fn resolve_with_fallback<P1, P2>(
    primary: P1,
    fallback: P2,
) -> Result<Option<LyricsLookupResult>, String>
where
    P1: FnOnce() -> Result<Option<LyricsLookupResult>, String>,
    P2: FnOnce() -> Result<Option<LyricsLookupResult>, String>,
{
    let mut primary_plain: Option<LyricsLookupResult> = None;
    match primary() {
        Ok(Some(res)) if !res.lines.is_empty() => return Ok(Some(res)),
        Ok(Some(res)) => primary_plain = Some(res),
        Ok(None) | Err(_) => {}
    }

    match fallback() {
        Ok(Some(res)) if !res.lines.is_empty() => Ok(Some(res)),
        Ok(Some(res)) => Ok(Some(res)),
        Ok(None) => Ok(primary_plain),
        Err(e) => {
            if let Some(plain) = primary_plain {
                Ok(Some(plain))
            } else {
                Err(e)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricsProviderPreference {
    #[default]
    Auto,
    LrcMux,
    LrcLib,
}

impl LyricsProviderPreference {
    pub fn cache_tag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::LrcMux => "lrcmux",
            Self::LrcLib => "lrclib",
        }
    }
}

pub(crate) fn resolve_for_provider<P1, P2>(
    provider: LyricsProviderPreference,
    lrcmux: P1,
    lrclib: P2,
) -> Result<Option<LyricsLookupResult>, String>
where
    P1: FnOnce() -> Result<Option<LyricsLookupResult>, String>,
    P2: FnOnce() -> Result<Option<LyricsLookupResult>, String>,
{
    match provider {
        LyricsProviderPreference::Auto => resolve_with_fallback(lrcmux, lrclib),
        LyricsProviderPreference::LrcMux => lrcmux(),
        LyricsProviderPreference::LrcLib => lrclib(),
    }
}

/// Fetches lyrics from local cache first, then `lrcmux` (word-synced) with fallback to `LRCLIB`,
/// and optional forced-aligner fallback.
pub fn fetch_lyrics_for_track(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
    cache_dir: &Path,
    aligner: Option<&dyn ForcedAlignerHook>,
) -> Result<Option<LyricsTrack>, String> {
    fetch_lyrics_for_track_with_provider(
        raw_artist,
        raw_title,
        raw_album,
        duration_ms,
        cache_dir,
        aligner,
        LyricsProviderPreference::Auto,
    )
}

/// Fetches lyrics using an explicit provider preference (`Auto`, `LrcMux`, or `LrcLib`),
/// scoping the on-disk cache key by provider so switching providers immediately returns fresh data.
pub fn fetch_lyrics_for_track_with_provider(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
    cache_dir: &Path,
    aligner: Option<&dyn ForcedAlignerHook>,
    provider: LyricsProviderPreference,
) -> Result<Option<LyricsTrack>, String> {
    let q = normalize_track_query(raw_artist, raw_title, raw_album, duration_ms);
    if q.title.is_empty() {
        return Ok(None);
    }

    let cache_key = format!(
        "{}|{}|{}|{}",
        provider.cache_tag(),
        q.artist.to_lowercase(),
        q.title.to_lowercase(),
        q.duration_secs.unwrap_or(0)
    );

    if let Some(mut cached) = load_cached_lyrics(cache_dir, &cache_key) {
        cached.source = LyricsSource::LocalCache;
        return Ok(Some(cached));
    }

    let lrcmux = LrcMuxClient::new();
    let lrclib = LrcLibClient::new();
    let Some(LyricsLookupResult {
        mut lines,
        plain_text,
        mut source,
    }) = resolve_for_provider(
        provider,
        || lrcmux.lookup_query(&q),
        || lrclib.lookup_query(&q),
    )?
    else {
        return Ok(None);
    };

    if lines.is_empty()
        && let (Some(plain), Some(hook)) = (plain_text.as_deref(), aligner)
        && let Some(aligned) = hook.align_plain_lyrics(&q.artist, &q.title, plain, duration_ms)
    {
        lines = aligned;
        source = LyricsSource::ForcedAligned;
    }

    let track = LyricsTrack {
        cache_key,
        source,
        is_synced: !lines.is_empty(),
        lines,
        plain_text,
    };

    if track.is_synced {
        let _ = save_cached_lyrics(cache_dir, &track);
    }

    Ok(Some(track))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artist_match_beats_unrelated_duration_match() {
        let wrong_english = LrcLibRecord {
            id: Some(1),
            track_name: Some("Avid".to_string()),
            artist_name: Some("Unrelated English Band".to_string()),
            duration: Some(186.0),
            instrumental: Some(false),
            plain_lyrics: Some("Can you wait?".to_string()),
            synced_lyrics: Some("[00:05.00] Can you wait?".to_string()),
        };
        let real_japanese = LrcLibRecord {
            id: Some(2),
            track_name: Some("Avid".to_string()),
            artist_name: Some("SawanoHiroyuki[nZk]:mizuki".to_string()),
            duration: Some(249.0),
            instrumental: Some(false),
            plain_lyrics: Some("か弱い光が指差す先".to_string()),
            synced_lyrics: Some("[00:12.68] か弱い光が指差す先".to_string()),
        };

        let chosen = pick_best_candidate(
            vec![wrong_english, real_japanese],
            "澤野弘之 SawanoHiroyuki mizuki",
            "Avid",
            Some(186),
        )
        .expect("should pick a candidate");
        assert_eq!(chosen.artist_name.as_deref(), Some("SawanoHiroyuki[nZk]:mizuki"));
    }

    #[test]
    fn resolve_with_fallback_prefers_synced_primary_and_recovers_from_errors() {
        let synced_line = SyncedLine {
            start_ms: 1000,
            end_ms: 3000,
            text: "word".into(),
            words: Vec::new(),
            has_word_timings: true,
        };

        // 1. Synced primary short-circuits before fallback is even called.
        let mut fallback_called = false;
        let out = resolve_with_fallback(
            || {
                Ok(Some(LyricsLookupResult {
                    lines: vec![synced_line.clone()],
                    plain_text: Some("word".into()),
                    source: LyricsSource::LrcMux,
                }))
            },
            || {
                fallback_called = true;
                Ok(None)
            },
        )
        .unwrap()
        .unwrap();
        assert!(!fallback_called);
        assert_eq!(out.source, LyricsSource::LrcMux);

        // 2. Primary rate-limit/network error transparently falls back to LRCLIB.
        let out2 = resolve_with_fallback(
            || Err("429".into()),
            || {
                Ok(Some(LyricsLookupResult {
                    lines: vec![synced_line.clone()],
                    plain_text: Some("word".into()),
                    source: LyricsSource::LrcLib,
                }))
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(out2.source, LyricsSource::LrcLib);

        // 3. Plain-only primary upgrades to synced fallback, or stays plain if fallback finds none.
        let out3 = resolve_with_fallback(
            || {
                Ok(Some(LyricsLookupResult {
                    lines: Vec::new(),
                    plain_text: Some("plain".into()),
                    source: LyricsSource::LrcMux,
                }))
            },
            || Ok(None),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out3.source, LyricsSource::LrcMux);
        assert_eq!(out3.plain_text.as_deref(), Some("plain"));
    }

    #[test]
    fn resolve_for_provider_honors_auto_lrcmux_and_lrclib_modes() {
        let mk = |src| {
            Ok(Some(LyricsLookupResult {
                lines: vec![SyncedLine {
                    start_ms: 0,
                    end_ms: 1000,
                    text: "hi".into(),
                    words: Vec::new(),
                    has_word_timings: true,
                }],
                plain_text: Some("hi".into()),
                source: src,
            }))
        };

        // LrcMux mode never calls LRCLIB even when LrcMux returns None.
        let mut called_lrclib = false;
        let out_mux = resolve_for_provider(
            LyricsProviderPreference::LrcMux,
            || Ok(None),
            || {
                called_lrclib = true;
                mk(LyricsSource::LrcLib)
            },
        )
        .unwrap();
        assert!(!called_lrclib);
        assert!(out_mux.is_none());

        // LRCLIB mode never calls LrcMux.
        let mut called_mux = false;
        let out_lib = resolve_for_provider(
            LyricsProviderPreference::LrcLib,
            || {
                called_mux = true;
                mk(LyricsSource::LrcMux)
            },
            || mk(LyricsSource::LrcLib),
        )
        .unwrap()
        .unwrap();
        assert!(!called_mux);
        assert_eq!(out_lib.source, LyricsSource::LrcLib);

        // Auto mode tries LrcMux first and falls back to LRCLIB.
        let out_auto = resolve_for_provider(
            LyricsProviderPreference::Auto,
            || Ok(None),
            || mk(LyricsSource::LrcLib),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out_auto.source, LyricsSource::LrcLib);
    }
}
