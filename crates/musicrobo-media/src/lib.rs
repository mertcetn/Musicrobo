#[cfg(target_os = "windows")]
mod smtc;

#[cfg(target_os = "windows")]
pub use smtc::*;

/// Transport commands dispatched to the active OS media session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    SeekMs(i64),
}

/// Extrapolates playback position in milliseconds from a baseline position,
/// elapsed wall-clock milliseconds since `LastUpdatedTime`, and playback rate.
pub fn extrapolate_position_ms(
    position_ms: i64,
    elapsed_since_update_ms: i64,
    playback_rate: f64,
    duration_ms: i64,
    is_playing: bool,
) -> i64 {
    let base = position_ms.max(0);
    let live = if is_playing {
        let delta = (elapsed_since_update_ms.max(0) as f64 * playback_rate.max(0.0)).round() as i64;
        base.saturating_add(delta)
    } else {
        base
    };
    if duration_ms > 0 {
        live.min(duration_ms)
    } else {
        live
    }
}

/// Formats milliseconds as `M:SS` or `H:MM:SS`.
pub fn format_duration_ms(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::{extrapolate_position_ms, format_duration_ms};

    #[test]
    fn extrapolates_when_playing_and_freezes_when_paused() {
        assert_eq!(extrapolate_position_ms(10_000, 500, 1.0, 180_000, true), 10_500);
        assert_eq!(extrapolate_position_ms(10_000, 500, 1.5, 180_000, true), 10_750);
        assert_eq!(extrapolate_position_ms(10_000, 500, 1.0, 180_000, false), 10_000);
        assert_eq!(extrapolate_position_ms(179_800, 500, 1.0, 180_000, true), 180_000);
    }

    #[test]
    fn formats_durations_cleanly() {
        assert_eq!(format_duration_ms(0), "00:00");
        assert_eq!(format_duration_ms(65_000), "01:05");
        assert_eq!(format_duration_ms(3_661_000), "1:01:01");
    }
}
