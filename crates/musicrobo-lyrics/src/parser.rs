use crate::types::{SyncedLine, SyncedWord};
use roxmltree::Document;

/// Parses standard `.lrc` or Enhanced LRC (`.elrc` with `<mm:ss.xx>` inline word tags).
pub fn parse_elrc_or_lrc(raw: &str) -> Vec<SyncedLine> {
    let mut offset_ms: i64 = 0;
    let mut entries: Vec<(i64, String, Vec<SyncedWord>, bool)> = Vec::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        // Handle metadata tag `[offset:+/-ms]`.
        if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
            && let Some((tag, val)) = inner.split_once(':')
            && tag.eq_ignore_ascii_case("offset")
        {
            if let Ok(ms) = val.trim().parse::<i64>() {
                offset_ms = ms;
            }
            continue;
        }

        let (timestamps, rest) = extract_leading_lrc_timestamps(line);
        if timestamps.is_empty() {
            continue;
        }

        let clean_rest = rest.trim();
        if clean_rest.is_empty() {
            continue;
        }

        let (plain_text, inline_words, has_word_timings) = parse_inline_elrc_words(clean_rest);
        if plain_text.is_empty() {
            continue;
        }

        for ts in timestamps {
            let line_start = (ts + offset_ms).max(0);
            let shifted_words: Vec<SyncedWord> = inline_words
                .iter()
                .map(|w| SyncedWord {
                    text: w.text.clone(),
                    start_ms: (w.start_ms + offset_ms).max(line_start),
                    end_ms: (w.end_ms + offset_ms).max(line_start),
                })
                .collect();
            entries.push((line_start, plain_text.clone(), shifted_words, has_word_timings));
        }
    }

    entries.sort_by_key(|(start, _, _, _)| *start);

    let mut lines = Vec::with_capacity(entries.len());
    for i in 0..entries.len() {
        let (start_ms, ref text, ref raw_words, has_word_timings) = entries[i];
        let next_start = entries
            .get(i + 1)
            .map(|(s, _, _, _)| *s)
            .unwrap_or(start_ms + 5_000);
        let raw_end_ms = next_start.max(start_ms + 400).min(start_ms + 12_000);

        let (words, end_ms) = if has_word_timings && !raw_words.is_empty() {
            let mut fixed = raw_words.clone();
            for j in 0..fixed.len() {
                let next_w = fixed
                    .get(j + 1)
                    .map(|w| w.start_ms)
                    .unwrap_or(raw_end_ms);
                if fixed[j].end_ms <= fixed[j].start_ms {
                    fixed[j].end_ms = next_w.max(fixed[j].start_ms + 120);
                }
            }
            (fixed, raw_end_ms)
        } else {
            let (synth, natural_hold_end) =
                synthesize_proportional_words(text, start_ms, raw_end_ms);
            (synth, raw_end_ms.min(natural_hold_end))
        };

        lines.push(SyncedLine {
            start_ms,
            end_ms,
            text: text.clone(),
            words,
            has_word_timings,
        });
    }

    lines
}

/// Parses Apple Music TTML (`<p begin="..." end="..."><span begin="..." end="...">word</span></p>`).
pub fn parse_ttml(xml: &str) -> Result<Vec<SyncedLine>, String> {
    let doc = Document::parse(xml).map_err(|e| format!("Invalid TTML XML: {e}"))?;
    let mut lines = Vec::new();

    for node in doc.descendants() {
        if node.tag_name().name() != "p" {
            continue;
        }
        let Some(begin_str) = node.attribute("begin") else {
            continue;
        };
        let Some(start_ms) = parse_ttml_time_ms(begin_str) else {
            continue;
        };
        let end_ms = node
            .attribute("end")
            .and_then(parse_ttml_time_ms)
            .unwrap_or(start_ms + 4_000)
            .max(start_ms + 300);

        let mut words = Vec::new();
        let mut full_text = String::new();
        for child in node.children() {
            if child.is_element() && child.tag_name().name() == "span" {
                let Some(w_text) = child.text() else {
                    continue;
                };
                let trimmed = w_text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if !full_text.is_empty() {
                    full_text.push(' ');
                }
                full_text.push_str(trimmed);

                let w_start = child
                    .attribute("begin")
                    .and_then(parse_ttml_time_ms)
                    .unwrap_or(start_ms);
                let w_end = child
                    .attribute("end")
                    .and_then(parse_ttml_time_ms)
                    .unwrap_or((w_start + 350).min(end_ms))
                    .max(w_start + 80);
                words.push(SyncedWord {
                    text: trimmed.to_string(),
                    start_ms: w_start,
                    end_ms: w_end,
                });
            }
        }

        if full_text.is_empty() {
            let collected: String = node
                .descendants()
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join(" ");
            full_text = collected.split_whitespace().collect::<Vec<_>>().join(" ");
        }
        if full_text.is_empty() {
            continue;
        }

        let has_word_timings = !words.is_empty();
        if !has_word_timings {
            words = synthesize_proportional_words(&full_text, start_ms, end_ms).0;
        }

        lines.push(SyncedLine {
            start_ms,
            end_ms,
            text: full_text,
            words,
            has_word_timings,
        });
    }

    lines.sort_by_key(|l| l.start_ms);
    Ok(lines)
}

fn extract_leading_lrc_timestamps(mut s: &str) -> (Vec<i64>, &str) {
    let mut times = Vec::new();
    while s.starts_with('[') {
        let Some(end_idx) = s.find(']') else {
            break;
        };
        let tag = &s[1..end_idx];
        if let Some(ms) = parse_lrc_timestamp_ms(tag) {
            times.push(ms);
            s = &s[end_idx + 1..];
        } else {
            break;
        }
    }
    (times, s)
}

fn parse_inline_elrc_words(rest: &str) -> (String, Vec<SyncedWord>, bool) {
    if !rest.contains('<') {
        return (rest.to_string(), Vec::new(), false);
    }

    let mut words = Vec::new();
    let mut plain_parts = Vec::new();
    let mut cursor = rest;
    let mut current_ts: Option<i64> = None;

    while let Some(open) = cursor.find('<') {
        let before = cursor[..open].trim();
        if !before.is_empty() {
            for token in before.split_whitespace() {
                plain_parts.push(token);
                if let Some(ts) = current_ts {
                    words.push(SyncedWord {
                        text: token.to_string(),
                        start_ms: ts,
                        end_ms: ts,
                    });
                }
            }
        }
        let after_open = &cursor[open + 1..];
        let Some(close) = after_open.find('>') else {
            cursor = "";
            break;
        };
        let tag = &after_open[..close];
        if let Some(ts) = parse_lrc_timestamp_ms(tag) {
            current_ts = Some(ts);
        }
        cursor = &after_open[close + 1..];
    }

    let tail = cursor.trim();
    if !tail.is_empty() {
        for token in tail.split_whitespace() {
            plain_parts.push(token);
            if let Some(ts) = current_ts {
                words.push(SyncedWord {
                    text: token.to_string(),
                    start_ms: ts,
                    end_ms: ts,
                });
            }
        }
    }

    let plain = plain_parts.join(" ");
    let has_words = !words.is_empty();
    (plain, words, has_words)
}

pub(crate) fn synthesize_proportional_words(
    text: &str,
    start_ms: i64,
    end_ms: i64,
) -> (Vec<SyncedWord>, i64) {
    let tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.is_empty() {
        return (Vec::new(), end_ms);
    }
    let total_dur = (end_ms - start_ms).max(tokens.len() as i64 * 100);
    let total_chars: usize = tokens.iter().map(|t| t.chars().count().max(2)).sum();
    // Cap synthetic word reveals to natural singing cadence (~75 ms/char, >=240 ms/word, <=4.0s)
    // so lines before long instrumental drops don't crawl across 10-12 seconds.
    let natural_max_span = (total_chars as i64 * 75)
        .max(tokens.len() as i64 * 240)
        .min(4_000);
    let reveal_span = ((total_dur as f64 * 0.78) as i64)
        .min(natural_max_span)
        .max(tokens.len() as i64 * 90);
    let mut cursor = start_ms;

    let words = tokens
        .into_iter()
        .map(|tok| {
            let weight = tok.chars().count().max(2) as f64 / total_chars.max(1) as f64;
            let dur = ((reveal_span as f64) * weight).round().max(90.0) as i64;
            let w = SyncedWord {
                text: tok.to_string(),
                start_ms: cursor,
                end_ms: (cursor + dur).min(end_ms),
            };
            cursor = w.end_ms;
            w
        })
        .collect();

    // Hold the finished phrase cleanly for ~2.6s during long instrumental breaks instead of 12s.
    let natural_hold_end = start_ms + reveal_span + 2_600;
    (words, natural_hold_end)
}

/// Parses `mm:ss.xx` or `mm:ss.xxx` into milliseconds.
pub fn parse_lrc_timestamp_ms(tag: &str) -> Option<i64> {
    let (min_str, sec_str) = tag.trim().split_once(':')?;
    let mins: i64 = min_str.parse().ok()?;
    let (whole_sec, frac_ms) = if let Some((s, f)) = sec_str.split_once('.') {
        let secs: i64 = s.parse().ok()?;
        let frac: i64 = match f.len() {
            1 => f.parse::<i64>().ok()? * 100,
            2 => f.parse::<i64>().ok()? * 10,
            3 => f.parse::<i64>().ok()?,
            _ => f[..3].parse::<i64>().ok()?,
        };
        (secs, frac)
    } else {
        (sec_str.parse::<i64>().ok()?, 0)
    };
    Some((mins * 60 + whole_sec) * 1000 + frac_ms)
}

/// Parses TTML timestamps (`12.345s`, `01:23.456`, or `00:01:23.456`).
fn parse_ttml_time_ms(s: &str) -> Option<i64> {
    let t = s.trim();
    if let Some(secs_str) = t.strip_suffix('s') {
        let secs: f64 = secs_str.parse().ok()?;
        return Some((secs * 1000.0).round() as i64);
    }
    let parts: Vec<&str> = t.split(':').collect();
    match parts.as_slice() {
        [m, sec] => parse_lrc_timestamp_ms(&format!("{m}:{sec}")),
        [h, m, sec] => {
            let hours: i64 = h.parse().ok()?;
            let ms = parse_lrc_timestamp_ms(&format!("{m}:{sec}"))?;
            Some(hours * 3_600_000 + ms)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_and_enhanced_lrc() {
        let lrc = "\
[offset:100]
[00:10.00] If our love's <00:10.40> insanity,
[00:12.50] why are you my clarity?
";
        let lines = parse_elrc_or_lrc(lrc);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].start_ms, 10_100);
        assert!(lines[0].has_word_timings);
        assert_eq!(lines[0].words.last().unwrap().text, "insanity,");
        assert!(!lines[1].has_word_timings);
        assert_eq!(lines[1].words.len(), 5);
    }

    #[test]
    fn parses_apple_ttml_word_spans() {
        let ttml = r#"
        <tt xmlns="http://www.w3.org/ns/ttml" xmlns:itunes="http://itunes.apple.com/lyric-ttml-extensions">
          <body><div>
            <p begin="00:05.000" end="00:08.000">
              <span begin="00:05.000" end="00:05.400">If</span>
              <span begin="00:05.450" end="00:06.100">our</span>
              <span begin="00:06.150" end="00:07.800">clarity?</span>
            </p>
          </div></body>
        </tt>"#;
        let lines = parse_ttml(ttml).unwrap();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].has_word_timings);
        assert_eq!(lines[0].words.len(), 3);
        assert_eq!(lines[0].words[2].text, "clarity?");
        assert_eq!(lines[0].words[2].start_ms, 6_150);
    }

    #[test]
    fn caps_lrc_word_reveal_before_long_instrumental_drop() {
        let lrc = "\
[01:02.50] I want something just like this
[01:18.00] Doo-doo-doo
";
        let lines = parse_elrc_or_lrc(lrc);
        assert_eq!(lines.len(), 2);
        let first = &lines[0];
        let last_word = first.words.last().unwrap();
        let span = last_word.end_ms - first.start_ms;
        assert!(
            span <= 2_600,
            "expected natural singing pace <= 2.6s, got {span}ms"
        );
        assert!(
            first.end_ms <= first.start_ms + 5_500,
            "line should not linger 12s during instrumental drop (end_ms={})",
            first.end_ms
        );
    }
}
