use crate::cache::{load_cached_lyrics, save_cached_lyrics};
use crate::normalize::{NormalizedTrackQuery, normalize_track_query, strip_artist_decorations};
use crate::parser::parse_elrc_or_lrc;
use crate::types::{LyricsSource, LyricsTrack, SyncedLine};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const USER_AGENT: &str = "Musicrobo/0.1.0 (https://github.com/mertcetn/Musicrobo)";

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
        let base = std::env::var_os("APPDATA").map(PathBuf::from)?;
        let candidate = base
            .join("Musicrobo")
            .join("aligner")
            .join("musicrobo-aligner.exe");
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
        let output = Command::new(bin)
            .arg("--artist")
            .arg(artist)
            .arg("--title")
            .arg(title)
            .arg("--duration-ms")
            .arg(duration_ms.to_string())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(plain_lyrics.as_bytes());
                }
                child.wait_with_output()
            })
            .ok()?;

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
                let rec: LrcLibRecord = resp
                    .body_mut()
                    .read_json()
                    .map_err(|e| format!("LRCLIB /api/get JSON parse error: {e}"))?;
                Ok(Some(rec))
            }
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(e) => Err(format!("LRCLIB /api/get request error: {e}")),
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
        let mut resp = req
            .call()
            .map_err(|e| format!("LRCLIB /api/search request error: {e}"))?;
        resp.body_mut()
            .read_json()
            .map_err(|e| format!("LRCLIB /api/search JSON parse error: {e}"))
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
            .map_err(|e| format!("LRCLIB /api/search request error: {e}"))?;
        resp.body_mut()
            .read_json()
            .map_err(|e| format!("LRCLIB /api/search JSON parse error: {e}"))
    }

    fn lookup_candidate_pair(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
        allow_title_only_fallback: bool,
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
        } else if allow_title_only_fallback {
            if let Ok(mut list) = self.search_structured("", title) {
                candidates.append(&mut list);
            }
            if let Ok(mut list) = self.search_q(title) {
                candidates.append(&mut list);
            }
        }

        if let Some(scored_best) = pick_best_candidate(
            candidates,
            artist,
            title,
            duration_secs,
            !allow_title_only_fallback,
        ) && (best.is_none() || (!has_synced(best.as_ref().unwrap()) && has_synced(&scored_best)))
        {
            best = Some(scored_best);
        }
        Ok(best)
    }

    pub fn lookup_query(
        &self,
        q: &NormalizedTrackQuery,
    ) -> Result<Option<LyricsLookupResult>, String> {
        let mut pairs: Vec<(String, String, bool)> = vec![(q.artist.clone(), q.title.clone(), false)];
        let stripped = strip_artist_decorations(&q.artist);
        if !stripped.is_empty() && stripped != q.artist {
            pairs.push((stripped.clone(), q.title.clone(), false));
        }
        if let Some((ref alt_a, ref alt_t)) = q.alt_split {
            pairs.push((alt_a.clone(), alt_t.clone(), false));
            let alt_s = strip_artist_decorations(alt_a);
            if !alt_s.is_empty() && &alt_s != alt_a {
                pairs.push((alt_s, alt_t.clone(), false));
            }
        }
        if let Some(ref qt) = q.quoted_title {
            if !stripped.is_empty() {
                pairs.push((stripped.clone(), qt.clone(), false));
            }
            if !q.artist.is_empty() && q.artist != stripped {
                pairs.push((q.artist.clone(), qt.clone(), false));
            }
            pairs.push((String::new(), qt.clone(), true));
        }
        if !q.artist.is_empty() {
            pairs.push((String::new(), q.title.clone(), true));
        }

        let mut fallback_plain: Option<LrcLibRecord> = None;
        for (idx, (cand_a, cand_t, title_only)) in pairs.into_iter().enumerate() {
            let album_arg = if idx == 0 { q.album.as_str() } else { "" };
            let Some(rec) =
                self.lookup_candidate_pair(&cand_a, &cand_t, album_arg, q.duration_secs, title_only)?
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

fn normalize_tokens(s: &str) -> Vec<String> {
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
    require_artist_or_duration: bool,
) -> Option<LrcLibRecord> {
    let exp_title_l = expected_title.trim().to_lowercase();
    let exp_artist_tokens = normalize_tokens(expected_artist);

    results
        .into_iter()
        .filter(|r| !r.instrumental.unwrap_or(false) && (has_synced(r) || has_plain(r)))
        .filter(|r| {
            if require_artist_or_duration {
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
                    score -= (diff as i64).min(400);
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
                    score += 400;
                } else if cand_title_l.contains(&exp_title_l) || exp_title_l.contains(&cand_title_l) {
                    score += 200;
                }
            }

            if !exp_artist_tokens.is_empty() {
                let cand_artist_tokens = normalize_tokens(r.artist_name.as_deref().unwrap_or(""));
                if exp_artist_tokens
                    .iter()
                    .any(|t| cand_artist_tokens.iter().any(|ct| ct == t || ct.contains(t)))
                {
                    score += 300;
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
        };
        self.lookup_query(&q)
    }
}

/// Fetches lyrics from local cache first, then LRCLIB, with optional forced-aligner fallback.
pub fn fetch_lyrics_for_track(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
    cache_dir: &Path,
    aligner: Option<&dyn ForcedAlignerHook>,
) -> Result<Option<LyricsTrack>, String> {
    let q = normalize_track_query(raw_artist, raw_title, raw_album, duration_ms);
    if q.title.is_empty() {
        return Ok(None);
    }

    let cache_key = format!(
        "{}|{}|{}",
        q.artist.to_lowercase(),
        q.title.to_lowercase(),
        q.duration_secs.unwrap_or(0)
    );

    if let Some(mut cached) = load_cached_lyrics(cache_dir, &cache_key) {
        cached.source = LyricsSource::LocalCache;
        return Ok(Some(cached));
    }

    let client = LrcLibClient::new();
    let Some(LyricsLookupResult {
        mut lines,
        plain_text,
        mut source,
    }) = client.lookup_query(&q)?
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
