use crate::cache::{load_cached_lyrics, save_cached_lyrics};
use crate::normalize::normalize_track_query;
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

    fn search_best(
        &self,
        artist: &str,
        title: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LrcLibRecord>, String> {
        let query = if artist.is_empty() {
            title.to_string()
        } else {
            format!("{artist} {title}")
        };
        if query.trim().is_empty() {
            return Ok(None);
        }

        let mut resp = self
            .agent
            .get("https://lrclib.net/api/search")
            .query("q", &query)
            .call()
            .map_err(|e| format!("LRCLIB /api/search request error: {e}"))?;

        let results: Vec<LrcLibRecord> = resp
            .body_mut()
            .read_json()
            .map_err(|e| format!("LRCLIB /api/search JSON parse error: {e}"))?;

        let best = results
            .into_iter()
            .filter(|r| !r.instrumental.unwrap_or(false))
            .max_by_key(|r| {
                let mut score: i64 = 0;
                if r.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                    score += 1_000;
                } else if r.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                    score += 100;
                }
                if let (Some(target), Some(cand)) = (duration_secs, r.duration) {
                    let diff = (target as f64 - cand).abs();
                    if diff <= 3.0 {
                        score += 500;
                    } else if diff <= 8.0 {
                        score += 150;
                    } else {
                        score -= (diff as i64).min(400);
                    }
                }
                score
            });

        Ok(best)
    }
}

impl LyricsProvider for LrcLibClient {
    fn lookup(
        &self,
        artist: &str,
        title: &str,
        album: &str,
        duration_secs: Option<u64>,
    ) -> Result<Option<LyricsLookupResult>, String> {
        let mut record = self.get_exact(artist, title, album, duration_secs)?;
        let needs_search = record
            .as_ref()
            .is_none_or(|r| r.synced_lyrics.as_deref().unwrap_or("").trim().is_empty());

        if needs_search
            && let Some(searched) = self.search_best(artist, title, duration_secs)?
            && (record.is_none()
                || searched
                    .synced_lyrics
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()))
        {
            record = Some(searched);
        }

        let Some(rec) = record else {
            return Ok(None);
        };
        if rec.instrumental.unwrap_or(false) {
            return Ok(None);
        }

        if let Some(ref synced) = rec.synced_lyrics
            && !synced.trim().is_empty()
        {
            let lines = parse_elrc_or_lrc(synced);
            if !lines.is_empty() {
                return Ok(Some(LyricsLookupResult {
                    lines,
                    plain_text: rec.plain_lyrics,
                    source: LyricsSource::LrcLib,
                }));
            }
        }

        Ok(Some(LyricsLookupResult {
            lines: Vec::new(),
            plain_text: rec.plain_lyrics,
            source: LyricsSource::LrcLib,
        }))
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
        q.artist.to_ascii_lowercase(),
        q.title.to_ascii_lowercase(),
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
    }) = client.lookup(&q.artist, &q.title, &q.album, q.duration_secs)?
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
