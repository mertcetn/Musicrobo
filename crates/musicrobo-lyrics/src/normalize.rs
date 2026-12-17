/// Cleaned metadata for querying LRCLIB from SMTC / browser media titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedTrackQuery {
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_secs: Option<u64>,
    pub alt_split: Option<(String, String)>,
    pub quoted_title: Option<String>,
    pub artist_aliases: Vec<String>,
}

/// Cleans YouTube/Spotify title noise (e.g. `(Official Music Video)`, `[Lyrics]`, `【MV】`, `4K`),
/// extracts quoted CJK titles (`「...」`/`『...』`), and collects bilingual artist aliases.
pub fn normalize_track_query(
    raw_artist: &str,
    raw_title: &str,
    raw_album: &str,
    duration_ms: i64,
) -> NormalizedTrackQuery {
    let quoted_parts = extract_cjk_quoted_parts(raw_title);
    let quoted_title = quoted_parts
        .as_ref()
        .map(|(_, qt)| clean_noise(qt))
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
    let mut artist_aliases = Vec::new();

    if let Some((by_artist, by_title)) = extract_title_by_artist(&title) {
        if artist.is_empty() || is_channel_name(&artist) || title.contains('|') {
            if !artist.is_empty() && !is_channel_name(&artist) {
                alt_split = Some((artist, title));
            }
            artist = by_artist;
            title = by_title;
        } else {
            collect_artist_aliases(&by_artist, &mut artist_aliases);
            alt_split = Some((by_artist, by_title));
        }
    } else if artist.is_empty() || is_channel_name(&artist) {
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

    collect_artist_aliases(&artist, &mut artist_aliases);
    collect_artist_aliases(raw_artist, &mut artist_aliases);
    if let Some((Some(ref quote_prefix), _)) = quoted_parts {
        collect_artist_aliases(quote_prefix, &mut artist_aliases);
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
        artist_aliases,
    }
}

fn push_unique_alias(out: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if trimmed.chars().count() < 2 || is_channel_name(trimmed) {
        return;
    }
    let lower = trimmed.to_lowercase();
    if !out.iter().any(|existing| existing.to_lowercase() == lower) {
        out.push(trimmed.to_string());
    }
}

fn collect_artist_aliases(raw: &str, out: &mut Vec<String>) {
    let cleaned = clean_noise(raw);
    if cleaned.is_empty() {
        return;
    }
    // Split multi-language/bilingual artist strings such as "澤野弘之 / SawanoHiroyuki[nZk]:mizuki".
    for seg in cleaned.split(['/', '×', ',']) {
        let part = seg.trim();
        if part.is_empty() {
            continue;
        }
        for sub in part.split(" & ") {
            let sub = sub.trim();
            if sub.is_empty() {
                continue;
            }
            let stripped = strip_artist_decorations(sub);
            push_unique_alias(out, sub);
            if !stripped.is_empty() {
                push_unique_alias(out, &stripped);
            }
            if let Some((before, after)) = sub.split_once(':') {
                let b_clean = strip_artist_decorations(before);
                push_unique_alias(out, &b_clean);
                push_unique_alias(out, &strip_artist_decorations(after));
            }
        }
    }
    // Reorder so ASCII/Latin artist aliases (highest LRCLIB coverage) are queried before CJK scripts.
    out.sort_by_key(|a| if a.is_ascii() { 0u8 } else { 1u8 });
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
        "netflix",
        "disney",
        "kadokawa",
        "toho",
        "riot games",
        "warner",
        "universal",
    ]
    .iter()
    .any(|kw| lower.contains(kw))
}

fn rfind_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    for i in (0..=hb.len() - nb.len()).rev() {
        if haystack.is_char_boundary(i)
            && haystack.is_char_boundary(i + nb.len())
            && hb[i..i + nb.len()].eq_ignore_ascii_case(nb)
        {
            return Some(i);
        }
    }
    None
}

fn strip_theme_prefix(left: &str) -> &str {
    for sep in [" — ", " – ", " - ", ": "] {
        if let Some(idx) = left.rfind(sep) {
            let prefix = &left[..idx];
            let suffix = left[idx + sep.len()..].trim();
            if suffix.is_empty() {
                continue;
            }
            let has_theme_kw = prefix
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric())
                .any(|tok| {
                    matches!(
                        tok,
                        "theme" | "opening" | "ending" | "ost" | "soundtrack" | "op" | "ed"
                    )
                });
            if has_theme_kw {
                return suffix;
            }
        }
    }
    left.trim()
}

fn extract_title_by_artist(cleaned_title: &str) -> Option<(String, String)> {
    for raw_seg in cleaned_title.split('|') {
        let seg = raw_seg.trim();
        let Some(by_idx) = rfind_ascii_ci(seg, " by ") else {
            continue;
        };
        let left_raw = seg[..by_idx].trim();
        let right = seg[by_idx + 4..].trim();
        if left_raw.is_empty() || right.is_empty() || is_channel_name(right) {
            continue;
        }
        let left = strip_theme_prefix(left_raw);
        if !left.is_empty() {
            return Some((right.to_string(), left.to_string()));
        }
    }
    None
}

fn extract_cjk_quoted_parts(raw: &str) -> Option<(Option<String>, String)> {
    let mut best: Option<(usize, usize, char)> = None;
    for (open, close) in [('『', '』'), ('「', '」')] {
        if let Some(start_idx) = raw.find(open) {
            let after_open = start_idx + open.len_utf8();
            if let Some(rel_end) = raw[after_open..].find(close) {
                let inner = raw[after_open..after_open + rel_end].trim();
                if !inner.is_empty() && best.is_none_or(|(b_start, _, _)| start_idx < b_start) {
                    best = Some((start_idx, after_open + rel_end, open));
                }
            }
        }
    }
    let (start_idx, end_idx, open) = best?;
    let prefix = raw[..start_idx].trim();
    let prefix_opt = (!prefix.is_empty()).then(|| prefix.to_string());
    let inner = raw[start_idx + open.len_utf8()..end_idx].trim().to_string();
    Some((prefix_opt, inner))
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
    fn extracts_bilingual_artist_and_quoted_title_for_avid_collab() {
        let q = normalize_track_query(
            "澤野弘之 / SawanoHiroyuki[nZk]",
            "SawanoHiroyuki[nZk]:mizuki「Avid」×TVアニメ「８６―エイティシックス―」Collaboration Movie",
            "",
            186_000,
        );
        assert_eq!(q.quoted_title.as_deref(), Some("Avid"));
        assert!(
            q.artist_aliases.iter().any(|a| a.eq_ignore_ascii_case("SawanoHiroyuki")),
            "expected SawanoHiroyuki alias in {:?}",
            q.artist_aliases
        );
        assert!(
            q.artist_aliases.iter().any(|a| a.eq_ignore_ascii_case("SawanoHiroyuki[nZk]")),
            "expected SawanoHiroyuki[nZk] alias in {:?}",
            q.artist_aliases
        );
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

    #[test]
    fn extracts_pipe_and_title_by_artist_from_ost_youtube_titles() {
        let title = "Cyberpunk: Edgerunners — Ending Theme | Let You Down by Dawid Podsiadło | Netflix";
        for raw_artist in ["Netflix", "Netflix Anime", "RandomChannel"] {
            let q = normalize_track_query(raw_artist, title, "", 221_000);
            assert_eq!(q.artist, "Dawid Podsiadło", "raw_artist={raw_artist}");
            assert_eq!(q.title, "Let You Down", "raw_artist={raw_artist}");
        }

        // Ensure Turkish capital dotted İ before " by " does not break UTF-8 slicing.
        let q_tr = normalize_track_query("Netflix", "İyi Bir Şarkı by Sanatçı", "", 180_000);
        assert_eq!(q_tr.artist, "Sanatçı");
        assert_eq!(q_tr.title, "İyi Bir Şarkı");
    }
}
