use crate::types::{LyricsTrack, SyncedLine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordTier {
    Connector,
    Normal,
    Emphasis,
}

#[derive(Debug, Clone)]
pub struct PlannedWord {
    pub text: String,
    pub tier: WordTier,
    pub scale: f32,
    pub bold: bool,
    pub glow_weight: f32,
    pub line_index: usize,
    /// Relative center offset inside the widget box (pixels from widget top-left).
    pub rel_x: f32,
    pub rel_y: f32,
    pub est_width: f32,
    pub start_ms: i64,
    pub end_ms: i64,
}

#[derive(Debug, Clone)]
pub struct KineticPhraseLayout {
    pub line_start_ms: i64,
    pub line_end_ms: i64,
    pub words: Vec<PlannedWord>,
    pub total_height: f32,
}

/// Selects the currently active synced line for `position_ms` (keeping the line
/// visible slightly past `end_ms` for smooth fade-out if no next line has started yet).
pub fn active_line_at(track: &LyricsTrack, position_ms: i64) -> Option<(usize, &SyncedLine)> {
    if !track.is_synced || track.lines.is_empty() {
        return None;
    }
    let idx = track
        .lines
        .partition_point(|l| l.start_ms <= position_ms)
        .checked_sub(1)?;
    let line = &track.lines[idx];
    if position_ms <= line.end_ms + 450 {
        Some((idx, line))
    } else {
        None
    }
}

/// Classifies a word's typographic emphasis tier and packs words into an editorial
/// multi-line kinetic phrase block (matching varied word-scale poster typography).
pub fn plan_kinetic_phrase(
    line: &SyncedLine,
    box_width: f32,
    base_font_size: f32,
    emphasis_scale: f32,
) -> KineticPhraseLayout {
    let max_w = box_width.max(180.0) - 24.0;
    let total_words = line.words.len();

    // 1. Score each word into Connector / Normal / Emphasis.
    let mut scored: Vec<(String, WordTier, f32, bool, f32, i64, i64)> =
        Vec::with_capacity(total_words);

    for (i, w) in line.words.iter().enumerate() {
        let tier = classify_word_tier(&w.text, i, total_words, w.end_ms - w.start_ms);
        let (scale, bold, glow_weight) = match tier {
            WordTier::Connector => (0.64, false, 0.20),
            WordTier::Normal => (1.02, true, 0.45),
            WordTier::Emphasis => (emphasis_scale.clamp(1.25, 2.3), true, 1.0),
        };
        scored.push((
            w.text.clone(),
            tier,
            scale,
            bold,
            glow_weight,
            w.start_ms,
            w.end_ms,
        ));
    }

    // Ensure at least one word per multi-word line stands out as an anchor emphasis.
    if total_words >= 3 && !scored.iter().any(|w| w.1 == WordTier::Emphasis)
        && let Some(longest) = scored.iter_mut().max_by_key(|w| w.0.chars().count())
    {
        longest.1 = WordTier::Emphasis;
        longest.2 = emphasis_scale.clamp(1.25, 2.3);
        longest.3 = true;
        longest.4 = 1.0;
    }

    // 2. Wrap into balanced lines (aiming for ~3 lines max like editorial lyric cards).
    struct RowItem {
        idx: usize,
        width: f32,
        height: f32,
    }

    let mut rows: Vec<Vec<RowItem>> = vec![Vec::new()];
    let mut row_widths: Vec<f32> = vec![0.0];
    let space_base = base_font_size * 0.28;

    for (idx, item) in scored.iter().enumerate() {
        let font_px = base_font_size * item.2;
        let em_units: f32 = item
            .0
            .chars()
            .map(|c| if is_cjk_char(c) { 1.0 } else { 0.62 })
            .sum();
        let est_w = (em_units * font_px).max(font_px * 0.5);
        let est_h = font_px * 1.15;
        let gap = if rows.last().is_some_and(|r| !r.is_empty()) {
            space_base * item.2.max(0.8)
        } else {
            0.0
        };

        let cur_w = *row_widths.last().unwrap_or(&0.0);
        if !rows.last().unwrap().is_empty() && cur_w + gap + est_w > max_w {
            rows.push(Vec::new());
            row_widths.push(0.0);
        }

        let last_row = rows.last_mut().unwrap();
        let last_w = row_widths.last_mut().unwrap();
        let add_gap = if last_row.is_empty() {
            0.0
        } else {
            space_base * item.2.max(0.8)
        };
        *last_w += add_gap + est_w;
        last_row.push(RowItem {
            idx,
            width: est_w,
            height: est_h,
        });
    }

    // 3. Position rows centered horizontally and vertically stacked by each row's max height.
    let mut planned = Vec::with_capacity(total_words);
    let mut cursor_y = 0.0f32;
    let row_gap = base_font_size * 0.18;

    for (row_idx, row) in rows.iter().enumerate() {
        let row_max_h = row.iter().map(|r| r.height).fold(base_font_size, f32::max);
        let total_row_w: f32 = row_widths[row_idx];
        let mut cursor_x = (box_width - total_row_w) * 0.5;
        let baseline_center_y = cursor_y + row_max_h * 0.55;

        for (item_pos, r_item) in row.iter().enumerate() {
            let s = &scored[r_item.idx];
            if item_pos > 0 {
                cursor_x += space_base * s.2.max(0.8);
            }
            planned.push(PlannedWord {
                text: s.0.clone(),
                tier: s.1,
                scale: s.2,
                bold: s.3,
                glow_weight: s.4,
                line_index: row_idx,
                rel_x: cursor_x + r_item.width * 0.5,
                rel_y: baseline_center_y,
                est_width: r_item.width,
                start_ms: s.5,
                end_ms: s.6,
            });
            cursor_x += r_item.width;
        }

        cursor_y += row_max_h + row_gap;
    }

    KineticPhraseLayout {
        line_start_ms: line.start_ms,
        line_end_ms: line.end_ms,
        words: planned,
        total_height: cursor_y.max(base_font_size),
    }
}

/// Evaluates `(scale_multiplier, alpha, glow_boost)` for a word at `position_ms`.
pub fn evaluate_word_motion(
    word: &PlannedWord,
    line_end_ms: i64,
    position_ms: i64,
) -> (f32, f32, f32) {
    if position_ms < word.start_ms {
        return (0.85, 0.0, 0.0);
    }

    let since_start = (position_ms - word.start_ms) as f32 / 1000.0;
    // Damped spring overshoot on word reveal (~180ms settle).
    let pop = if since_start < 0.24 {
        let t = since_start / 0.24;
        let damped = 1.0 - (-8.5 * t).exp() * (t * 10.0).cos();
        0.72 + 0.28 * damped + 0.10 * (1.0 - t)
    } else {
        1.0
    };

    let fade_in = ((since_start + 0.008) / 0.075).clamp(0.0, 1.0);
    let fade_out = if position_ms > line_end_ms {
        let over = (position_ms - line_end_ms) as f32 / 340.0;
        (1.0 - over).clamp(0.0, 1.0)
    } else {
        1.0
    };

    let is_active = position_ms <= word.end_ms + 140;
    let glow_boost = if is_active { 0.55 } else { 0.0 };
    let base_alpha = match word.tier {
        WordTier::Connector => 0.80,
        WordTier::Normal => 0.94,
        WordTier::Emphasis => 1.0,
    };

    (pop, fade_in * fade_out * base_alpha, glow_boost)
}

fn is_cjk_char(c: char) -> bool {
    ('\u{2E80}'..='\u{9FFF}').contains(&c)
        || ('\u{AC00}'..='\u{D7AF}').contains(&c)
        || ('\u{F900}'..='\u{FAFF}').contains(&c)
        || ('\u{FF00}'..='\u{FFEF}').contains(&c)
}

fn classify_word_tier(raw: &str, index: usize, total: usize, dur_ms: i64) -> WordTier {
    if total == 1 && raw.chars().any(is_cjk_char) {
        return WordTier::Normal;
    }
    let trimmed = raw.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    let lower = trimmed.to_ascii_lowercase();
    let has_drama_punct = raw.ends_with('!') || raw.ends_with('?') || raw.ends_with(',');

    const STOPWORDS: &[&str] = &[
        "a", "an", "the", "if", "our", "my", "your", "you", "me", "we", "i", "it", "is", "are",
        "was", "were", "be", "am", "to", "of", "in", "on", "at", "for", "by", "with", "and", "or",
        "but", "why", "how", "what", "when", "who", "so", "that", "this", "as", "from", "into",
        // Common Turkish function words
        "ve", "bir", "bu", "şu", "o", "ile", "için", "ama", "fakat", "ya", "da", "de", "ki", "mi",
        "mı", "mu", "mü", "ben", "sen", "biz", "siz", "ne", "nasıl", "neden", "niye",
    ];

    let is_stopword = STOPWORDS.contains(&lower.as_str());
    let char_len = trimmed.chars().count();

    if has_drama_punct && (!is_stopword || index + 1 == total) {
        return WordTier::Emphasis;
    }
    if !is_stopword && (char_len >= 7 || dur_ms >= 580) {
        return WordTier::Emphasis;
    }
    if is_stopword && total > 2 {
        return WordTier::Connector;
    }
    WordTier::Normal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_elrc_or_lrc;

    #[test]
    fn plans_editorial_hierarchy_for_clarity_phrase() {
        let lines = parse_elrc_or_lrc("[00:10.00] If our love's insanity, why are you my clarity?");
        let layout = plan_kinetic_phrase(&lines[0], 520.0, 28.0, 1.85);
        assert_eq!(layout.words.len(), 9);
        assert_eq!(layout.words[0].tier, WordTier::Connector); // "If"
        assert_eq!(layout.words[3].tier, WordTier::Emphasis); // "insanity,"
        assert_eq!(layout.words[8].tier, WordTier::Emphasis); // "clarity?"
        assert!(layout.words[3].scale > layout.words[0].scale);
    }

    #[test]
    fn evaluates_reveal_and_fade_motion() {
        let lines = parse_elrc_or_lrc("[00:10.00] Hello world");
        let layout = plan_kinetic_phrase(&lines[0], 400.0, 24.0, 1.8);
        let (_, a_before, _) = evaluate_word_motion(&layout.words[0], layout.line_end_ms, 9_500);
        assert_eq!(a_before, 0.0);
        let (scale_active, a_active, glow) =
            evaluate_word_motion(&layout.words[0], layout.line_end_ms, 10_080);
        assert!(scale_active > 0.9);
        assert!(a_active > 0.5);
        assert!(glow > 0.0);
    }
}
