use crate::{MediaCommand, extrapolate_position_ms};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;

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

impl SmtcSessionSnapshot {
    pub fn track_key(&self) -> String {
        format!("{}|{}|{}|{}", self.app_id, self.artist, self.title, self.album)
    }
}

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

fn get_manager() -> Result<GlobalSystemMediaTransportControlsSessionManager, String> {
    GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .map_err(|e| format!("SMTC RequestAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("SMTC manager await failed: {e}"))
}

/// Lists all active SMTC sessions and returns their snapshots.
pub fn query_smtc_sessions() -> Result<Vec<SmtcSessionSnapshot>, String> {
    let manager = get_manager()?;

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

fn find_session(
    app_id: Option<&str>,
) -> Result<Option<GlobalSystemMediaTransportControlsSession>, String> {
    let manager = get_manager()?;
    if let Some(target_app) = app_id {
        let sessions = manager
            .GetSessions()
            .map_err(|e| format!("SMTC GetSessions failed: {e}"))?;
        for session in sessions {
            if let Ok(id) = session.SourceAppUserModelId()
                && id.to_string_lossy() == target_app
            {
                return Ok(Some(session));
            }
        }
    }
    Ok(manager.GetCurrentSession().ok())
}

/// Fetches the encoded album-art thumbnail bytes for the specified (or current) SMTC session.
pub fn read_session_thumbnail_bytes(app_id: Option<&str>) -> Result<Option<Vec<u8>>, String> {
    let Some(session) = find_session(app_id)? else {
        return Ok(None);
    };
    let props = session
        .TryGetMediaPropertiesAsync()
        .map_err(|e| format!("TryGetMediaPropertiesAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("MediaProperties await failed: {e}"))?;

    let Ok(thumb_ref) = props.Thumbnail() else {
        return Ok(None);
    };
    let stream = thumb_ref
        .OpenReadAsync()
        .map_err(|e| format!("Thumbnail OpenReadAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("Thumbnail stream await failed: {e}"))?;

    let size = stream
        .Size()
        .map_err(|e| format!("Thumbnail stream Size failed: {e}"))?;
    if size == 0 || size > 16 * 1024 * 1024 {
        return Ok(None);
    }

    let reader = DataReader::CreateDataReader(&stream)
        .map_err(|e| format!("CreateDataReader failed: {e}"))?;
    let loaded = reader
        .LoadAsync(size as u32)
        .map_err(|e| format!("DataReader::LoadAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("DataReader await failed: {e}"))?;

    let mut bytes = vec![0u8; loaded as usize];
    if loaded > 0 {
        reader
            .ReadBytes(&mut bytes)
            .map_err(|e| format!("DataReader::ReadBytes failed: {e}"))?;
    }
    Ok(Some(bytes))
}

fn try_dispatch_to_session(
    session: &GlobalSystemMediaTransportControlsSession,
    command: MediaCommand,
) -> Result<bool, String> {
    if command == MediaCommand::TogglePlayPause {
        if let Ok(op) = session.TryTogglePlayPauseAsync()
            && matches!(op.join(), Ok(true))
        {
            return Ok(true);
        }
        let is_playing = session
            .GetPlaybackInfo()
            .ok()
            .and_then(|p| p.PlaybackStatus().ok())
            == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
        let fallback_op = if is_playing {
            session.TryPauseAsync()
        } else {
            session.TryPlayAsync()
        }
        .map_err(|e| format!("SMTC fallback {command:?} failed: {e}"))?;
        return fallback_op
            .join()
            .map_err(|e| format!("SMTC fallback {command:?} await failed: {e}"));
    }

    let op = match command {
        MediaCommand::TogglePlayPause => unreachable!(),
        MediaCommand::Next => session.TrySkipNextAsync(),
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
        MediaCommand::SeekMs(ms) => {
            let ticks = ms.max(0).saturating_mul(10_000);
            session.TryChangePlaybackPositionAsync(ticks)
        }
    }
    .map_err(|e| format!("SMTC command {command:?} failed: {e}"))?;

    op.join()
        .map_err(|e| format!("SMTC command {command:?} await failed: {e}"))
}

/// Dispatches a playback control command (`TogglePlayPause`, `Next`, `Previous`, `SeekMs`)
/// to the target SMTC session, falling back to `GetCurrentSession()` if needed.
pub fn send_media_command(app_id: Option<&str>, command: MediaCommand) -> Result<bool, String> {
    let manager = get_manager()?;
    if let Some(session) = find_session(app_id)?
        && let Ok(true) = try_dispatch_to_session(&session, command)
    {
        return Ok(true);
    }

    if app_id.is_some()
        && let Ok(current) = manager.GetCurrentSession()
    {
        return try_dispatch_to_session(&current, command);
    }

    Ok(false)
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
