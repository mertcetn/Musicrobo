/// Cleaned metadata for querying LRCLIB from SMTC / browser media titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedTrackQuery {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<u64>,
    pub alt_split: Option<(String, String)>,
    pub quoted_title: Option<String>,
}

/// Cleans YouTube/Spotify title noise (e.g. `(Official Music Video)`, `[Lyrics]`, `【MV】`, `4K`)
/// and extracts fallback `"Artist - Title"` / `『Title』` queries for multi-language YouTube sessions.
pub fn normalize_track_query(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
) -> NormalizedTrackQuery {
    let quoted_title = extract_cjk_quoted_title(raw_title)
        .map(|s| clean_noise(&s))
        .filter(|s| !s.is_empty());

    let mut artist = clean_noise(raw_artist);
    let mut title = clean_noise(raw_title);
    let album = clean_noise(raw_album);

    // Strip redundant " - YouTube" / " - Topic" suffixes on artist.
    if artist.ends_with(" - Topic") {
        artist = artist.trim_end_matches(" - Topic").trim().to_string();
    }

    let split = split_artist_title(&title);
    let mut alt_split = None;

    if artist.is_empty() || is_channel_name(&artist) {
        if let Some((left, right)) = split {
            if !artist.is_empty() {
                alt_split = Some((artist, title));
            }
            artist = left;
            title = right;
        }
    } else if let Some((left, right)) = split {
        alt_split = Some((left, right));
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
        alt_split,
        quoted_title,
    }
}

/// Strips artist collaborations, `[nZk]`-style unit brackets, `:guest` tags, and channel suffixes
/// for fallback LRCLIB matching when an exact artist string differs slightly.
pub fn strip_artist_decorations(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in raw.chars() {
        match ch {
            '(' => paren_depth += 1,
            ')' => paren_depth = paren_depth.saturating_sub(1),
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if paren_depth == 0 && bracket_depth == 0 => out.push(ch),
            _ => {}
        }
    }

    let mut s = out.trim().to_string();
    if let Some((before, _after)) = s.split_once(':')
        && before.trim().chars().count() >= 2
    {
        s = before.trim().to_string();
    }
    for feat_sep in [" feat.", " ft.", " featuring ", " x ", " × "] {
        let lower = s.to_lowercase();
        if let Some(idx) = lower.find(feat_sep) {
            s = s[..idx].trim().to_string();
        }
    }
    for suffix in [
        " - Topic",
        "Official YouTube Channel",
        "Official Channel",
        "Official",
        "VEVO",
    ] {
        let lower = s.to_lowercase();
        let suf_lower = suffix.to_lowercase();
        if lower.ends_with(&suf_lower) && s.len() > suffix.len() {
            let new_len = s.len() - suffix.len();
            if s.is_char_boundary(new_len) {
                s = s[..new_len].trim().to_string();
            }
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_channel_name(artist: &str) -> bool {
    let lower = artist.to_lowercase();
    [
        "channel",
        "vevo",
        "netd",
        "records",
        "music",
        "müzik",
        "muzik",
        "tv",
        "official",
        "topic",
        "aniplex",
        "crunchyroll",
        "sony",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn extract_cjk_quoted_title(raw: &str) -> Option<String> {
    for (open, close) in [('『', '』'), ('「', '」')] {
        if let Some(start_idx) = raw.find(open) {
            let after = &raw[start_idx + open.len_utf8()..];
            if let Some(end_idx) = after.find(close) {
                let inner = after[..end_idx].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }
    None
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

    // Remove bracketed YouTube tags:
    // - `(...)` / `[...]` matching noise keywords
    // - `【...】` CJK upload metadata brackets
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '(' || ch == '[' || ch == '【' {
            let close = match ch {
                '(' => ')',
                '[' => ']',
                _ => '】',
            };
            let mut inner = String::new();
            let mut closed = false;
            for c in chars.by_ref() {
                if c == close {
                    closed = true;
                    break;
                }
                inner.push(c);
            }
            if ch == '【' {
                continue;
            }
            let lower = inner.to_lowercase();
            let is_noise = lower.contains("official")
                || lower.contains("lyric")
                || lower.contains("audio")
                || lower.contains("video")
                || lower.contains("visualizer")
                || lower.contains("hd")
                || lower.contains("4k")
                || lower.contains("remaster")
                || lower.contains("topic")
                || lower.contains("m/v")
                || lower == "mv"
                || lower.contains("full ver")
                || lower.contains("şarkı söz")
                || lower.contains("çeviri");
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

    let mut cleaned = out.split_whitespace().collect::<Vec<_>>().join(" ");

    // Strip unbracketed trailing YouTube tags (e.g. "Music Video", "Official Audio", "Full Ver.").
    const TRAILING_TAGS: &[&str] = &[
        "official music video",
        "official lyric video",
        "official video",
        "official audio",
        "music video",
        "lyric video",
        "lyrics",
        "full ver.",
        "full ver",
        "full version",
        "m/v",
        "mv",
        "4k",
        "hd",
    ];
    loop {
        let lower = cleaned.to_lowercase();
        let mut stripped_any = false;
        for tag in TRAILING_TAGS {
            if lower.ends_with(tag) && cleaned.len() > tag.len() {
                let split_at = cleaned.len() - tag.len();
                if cleaned.is_char_boundary(split_at)
                    && cleaned[..split_at]
                        .chars()
                        .last()
                        .is_some_and(|c| c.is_whitespace() || c == '-' || c == '|')
                {
                    cleaned = cleaned[..split_at]
                        .trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '|')
                        .trim()
                        .to_string();
                    stripped_any = true;
                    break;
                }
            }
        }
        if !stripped_any {
            break;
        }
    }

    cleaned
}

#[cfg(test)]
mod tests {
    use super::{normalize_track_query, strip_artist_decorations};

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

    #[test]
    fn handles_japanese_cjk_youtube_quotes_and_decorations() {
        let q = normalize_track_query(
            "SawanoHiroyuki[nZk]:mizuki",
            "SawanoHiroyuki[nZk]:mizuki 『Avid』 Music Video【86-エイティシックス-】",
            "",
            250_000,
        );
        assert_eq!(q.quoted_title.as_deref(), Some("Avid"));
        assert_eq!(strip_artist_decorations(&q.artist), "SawanoHiroyuki");
        assert!(!q.title.contains("Music Video"));
        assert!(!q.title.contains("エイティシックス"));
    }

    #[test]
    fn promotes_turkish_youtube_channel_split() {
        let q = normalize_track_query(
            "netd müzik",
            "Barış Manço - Gülpembe (Official Audio)",
            "",
            288_000,
        );
        assert_eq!(q.artist, "Barış Manço");
        assert_eq!(q.title, "Gülpembe");
        assert!(q.alt_split.is_some());
    }
}
