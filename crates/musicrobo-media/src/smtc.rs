use crate::extrapolate_position_ms;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

/// Normalized snapshot of the active Windows SMTC media session.
#[derive(Debug, Clone)]
pub struct SmtcSessionSnapshot {
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub is_playing: bool,
    pub playback_rate: f64,
    pub raw_position_ms: i64,
    pub extrapolated_position_ms: i64,
    pub duration_ms: i64,
    pub last_updated_win_ticks: i64,
    pub timeline_staleness_ms: i64,
}

/// Converts Windows `DateTime.UniversalTime` (100-ns ticks since 1601-01-01)
/// to Unix epoch milliseconds.
fn win_ticks_to_unix_ms(universal_time: i64) -> Option<i64> {
    const WINDOWS_TO_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
    if universal_time <= WINDOWS_TO_UNIX_EPOCH_TICKS {
        return None;
    }
    Some((universal_time - WINDOWS_TO_UNIX_EPOCH_TICKS) / 10_000)
}

fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Lists all active SMTC sessions and returns their snapshots.
pub fn query_smtc_sessions() -> Result<Vec<SmtcSessionSnapshot>, String> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| format!("SMTC RequestAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("SMTC manager await failed: {e}"))?;

    let current_app_id = manager
        .GetCurrentSession()
        .ok()
        .and_then(|s| s.SourceAppUserModelId().ok())
        .map(|s| s.to_string_lossy());

    let sessions = manager
        .GetSessions()
        .map_err(|e| format!("SMTC GetSessions failed: {e}"))?;

    let mut out = Vec::new();
    for session in sessions {
        if let Ok(snap) = read_session(&session) {
            // Put the current session first.
            if current_app_id.as_deref() == Some(snap.app_id.as_str()) {
                out.insert(0, snap);
            } else {
                out.push(snap);
            }
        }
    }
    Ok(out)
}

/// Returns the active (or first playing) SMTC session snapshot if available.
pub fn query_current_smtc_session() -> Result<Option<SmtcSessionSnapshot>, String> {
    let sessions = query_smtc_sessions()?;
    Ok(sessions
        .iter()
        .find(|s| s.is_playing)
        .cloned()
        .or_else(|| sessions.into_iter().next()))
}

fn read_session(
    session: &GlobalSystemMediaTransportControlsSession,
) -> Result<SmtcSessionSnapshot, String> {
    let app_id = session
        .SourceAppUserModelId()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let props = session
        .TryGetMediaPropertiesAsync()
        .map_err(|e| format!("TryGetMediaPropertiesAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("MediaProperties await failed: {e}"))?;

    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
    let album = props
        .AlbumTitle()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();

    let playback = session
        .GetPlaybackInfo()
        .map_err(|e| format!("GetPlaybackInfo failed: {e}"))?;
    let status = playback
        .PlaybackStatus()
        .unwrap_or(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped);
    let is_playing = status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let playback_rate = playback
        .PlaybackRate()
        .ok()
        .and_then(|r| r.Value().ok())
        .unwrap_or(1.0);

    let timeline = session
        .GetTimelineProperties()
        .map_err(|e| format!("GetTimelineProperties failed: {e}"))?;
    let raw_position_ms = timeline
        .Position()
        .map(|ts| ts.duration / 10_000)
        .unwrap_or(0);
    let duration_ms = timeline
        .EndTime()
        .map(|ts| ts.duration / 10_000)
        .unwrap_or(0);
    let last_updated_win_ticks = timeline
        .LastUpdatedTime()
        .map(|dt| dt.universal_time)
        .unwrap_or(0);

    let now_ms = now_unix_ms();
    let staleness_ms = win_ticks_to_unix_ms(last_updated_win_ticks)
        .map(|updated_ms| (now_ms - updated_ms).max(0))
        .unwrap_or(0);

    let extrapolated_position_ms = extrapolate_position_ms(
        raw_position_ms,
        staleness_ms,
        playback_rate,
        duration_ms,
        is_playing,
    );

    Ok(SmtcSessionSnapshot {
        app_id,
        title,
        artist,
        album,
        is_playing,
        playback_rate,
        raw_position_ms,
        extrapolated_position_ms,
        duration_ms,
        last_updated_win_ticks,
        timeline_staleness_ms: staleness_ms,
    })
}
