use crate::types::LyricsTrack;
use std::fs;
use std::path::{Path, PathBuf};

/// Returns `exe_dir/data` when running in portable mode (`portable` / `.portable` marker file
/// next to the executable, or CLI flag `--portable`).
pub(crate) fn portable_data_dir() -> Option<PathBuf> {
    let cli_portable = std::env::args().any(|a| a == "--portable");
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if cli_portable || dir.join("portable").exists() || dir.join(".portable").exists() {
        Some(dir.join("data"))
    } else {
        None
    }
}

/// Returns the default on-disk cache directory (`<exe_dir>\data\lyrics_cache` in portable mode,
/// otherwise `%APPDATA%\Musicrobo\lyrics_cache` on Windows).
pub fn default_lyrics_cache_dir() -> PathBuf {
    if let Some(portable_dir) = portable_data_dir() {
        return portable_dir.join("lyrics_cache");
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("Musicrobo").join("lyrics_cache")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home)
            .join(".cache")
            .join("musicrobo")
            .join("lyrics_cache")
    } else {
        PathBuf::from("musicrobo-lyrics-cache")
    }
}

const LYRICS_CACHE_VERSION: u32 = 4;

fn cache_filename(cache_key: &str) -> String {
    // FNV-1a 64-bit hash + ASCII slug keeps filenames short and Windows-safe.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in cache_key.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    let slug: String = cache_key
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(36)
        .collect();
    if slug.is_empty() {
        format!("v{LYRICS_CACHE_VERSION}-{hash:016x}.json")
    } else {
        format!("v{LYRICS_CACHE_VERSION}-{slug}-{hash:016x}.json")
    }
}

pub fn load_cached_lyrics(cache_dir: &Path, cache_key: &str) -> Option<LyricsTrack> {
    let path = cache_dir.join(cache_filename(cache_key));
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_cached_lyrics(cache_dir: &Path, track: &LyricsTrack) -> Result<(), String> {
    fs::create_dir_all(cache_dir)
        .map_err(|e| format!("Failed to create lyrics cache dir '{}': {e}", cache_dir.display()))?;
    let path = cache_dir.join(cache_filename(&track.cache_key));
    let json = serde_json::to_string_pretty(track)
        .map_err(|e| format!("Failed to serialize cached lyrics: {e}"))?;
    fs::write(&path, json)
        .map_err(|e| format!("Failed to write cached lyrics '{}': {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::cache_filename;

    #[test]
    fn generates_safe_deterministic_filenames() {
        let a = cache_filename("Blacklite District|Back into Darkness|212");
        let b = cache_filename("Blacklite District|Back into Darkness|212");
        assert_eq!(a, b);
        assert!(a.starts_with("v4-"));
        assert!(a.ends_with(".json"));
        assert!(!a.contains('|'));
    }
}
