/// Cleaned metadata for querying LRCLIB from SMTC / browser media titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedTrackQuery {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<u64>,
}

/// Cleans YouTube/Spotify title noise (e.g. `(Official Music Video)`, `[Lyrics]`, `4K`)
/// and splits `"Artist - Title"` when SMTC leaves `artist` empty (common on browser tabs).
pub fn normalize_track_query(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
) -> NormalizedTrackQuery {
    let mut artist = clean_noise(raw_artist);
    let mut title = clean_noise(raw_title);
    let album = clean_noise(raw_album);

    // Browser YouTube sessions frequently put "Artist - Track Name" in Title with empty Artist.
    if artist.is_empty()
        && let Some((left, right)) = split_artist_title(&title)
    {
        artist = left;
        title = right;
    }

    // Strip redundant " - YouTube" / " - Topic" suffixes on artist/title.
    if artist.ends_with(" - Topic") {
        artist = artist.trim_end_matches(" - Topic").trim().to_string();
    }

    let duration_secs = if duration_ms > 1_000 {
        Some((duration_ms as u64 + 500) / 1000)
    } else {
        None
    };

    NormalizedTrackQuery {
        artist,
        title,
        album,
        duration_secs,
    }
}

fn split_artist_title(s: &str) -> Option<(String, String)> {
    for sep in [" — ", " – ", " - "] {
        if let Some((left, right)) = s.split_once(sep) {
            let l = left.trim();
            let r = right.trim();
            if !l.is_empty() && !r.is_empty() {
                return Some((l.to_string(), r.to_string()));
            }
        }
    }
    None
}

fn clean_noise(input: &str) -> String {
    let mut s = input.trim().to_string();
    for suffix in [" - YouTube", " | YouTube", " - YouTube Music"] {
        if let Some(stripped) = s.strip_suffix(suffix) {
            s = stripped.trim().to_string();
        }
    }

    // Remove bracketed YouTube tags like "(Official Video)", "[Lyrics]", "(4K Remaster)".
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '(' || ch == '[' {
            let close = if ch == '(' { ')' } else { ']' };
            let mut inner = String::new();
            let mut closed = false;
            for c in chars.by_ref() {
                if c == close {
                    closed = true;
                    break;
                }
                inner.push(c);
            }
            let lower = inner.to_ascii_lowercase();
            let is_noise = lower.contains("official")
                || lower.contains("lyric")
                || lower.contains("audio")
                || lower.contains("video")
                || lower.contains("visualizer")
                || lower.contains("hd")
                || lower.contains("4k")
                || lower.contains("remaster")
                || lower.contains("topic");
            if !is_noise {
                out.push(ch);
                out.push_str(&inner);
                if closed {
                    out.push(close);
                }
            }
        } else {
            out.push(ch);
        }
    }

    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::normalize_track_query;

    #[test]
    fn cleans_youtube_noise_and_splits_artist_title() {
        let q = normalize_track_query(
            "",
            "Blacklite District - Back into Darkness (Official Lyric Video)",
            "",
            212_133,
        );
        assert_eq!(q.artist, "Blacklite District");
        assert_eq!(q.title, "Back into Darkness");
        assert_eq!(q.duration_secs, Some(212));
    }

    #[test]
    fn preserves_non_noise_parentheses() {
        let q = normalize_track_query("Zedd", "Clarity (feat. Foxes)", "Clarity", 271_000);
        assert_eq!(q.artist, "Zedd");
        assert_eq!(q.title, "Clarity (feat. Foxes)");
    }
}
