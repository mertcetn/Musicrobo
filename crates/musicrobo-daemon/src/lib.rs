use musicrobo_audio::{AudioCaptureHandle, CaptureSource, SpectrumSnapshot};
use musicrobo_core::{
    AudioSourcePreference, DaemonRuntimeState, DragHandle, LyricsProviderMode, NormalizedRect,
    PixelRect, RELEASES_PAGE_URL, SnapGuides, UpdateInfo, WidgetKind, WidgetProfile,
    apply_drag_and_snap, check_for_update, default_daemon_state_path, default_profile_path,
    hit_test_widgets, install_panic_hook, load_or_create_profile, log_error, log_info, log_warn,
    save_daemon_state, save_profile,
};
use musicrobo_lyrics::lrclib::SidecarForcedAligner;
use musicrobo_lyrics::{
    LyricsProviderPreference, LyricsTrack, default_lyrics_cache_dir,
    fetch_lyrics_for_track_with_provider,
};
use musicrobo_media::{
    MediaCommand, SmtcSessionSnapshot, extrapolate_position_ms, query_current_smtc_session,
    read_session_thumbnail_bytes, send_media_command,
};
use musicrobo_platform::{
    BackdropCaptureResult, DesktopAttachment, MediaKeyFallback, TrayCommand, TrayHandle,
    attach_behind_desktop_icons_on_monitor, capture_wallpaper_backdrop_for_rect,
    close_windows_for_process_name, current_desktop_wallpaper_path, cursor_screen_pos,
    ensure_z_order_above_wallpaper, enumerate_display_monitors, find_pids_by_name,
    has_live_wallpaper_behind, focus_edit_overlay, is_desktop_clickable_at,
    is_desktop_monitor_occluded, is_left_mouse_down, local_clock_hhmm, open_url_in_browser,
    reposition_desktop_overlay_rect, send_media_key_fallback, set_edit_mode,
    system_uses_dark_theme, windows_dwm_accent_color_rgb,
};
use musicrobo_render::backdrop::{StaticWallpaperCache, blur_and_saturate_backdrop};
use musicrobo_render::palette::extract_palette;
use musicrobo_render::{
    ControlButton, ControlsBackdropMode, SceneRenderState, VisualizerSceneRenderer,
    hit_test_controls, seek_ratio_for_x,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};
#[cfg(target_os = "windows")]
use winit::platform::windows::WindowAttributesExtWindows;
use winit::window::{Window, WindowAttributes, WindowId};

#[derive(Debug, Clone)]
enum DaemonEvent {
    Tray(TrayCommand),
    MediaUpdated,
    DesktopControlHover(Option<ControlButton>),
    DesktopSeekPreview {
        preview_ms: Option<i64>,
        committed_ms: Option<i64>,
    },
    UpdateChecked(UpdateInfo),
}

#[derive(Default, Clone, PartialEq)]
struct DesktopInteractTarget {
    monitor_origin: (i32, i32),
    surface_size: (u32, u32),
    overlay_hwnd: isize,
    controls_bounds: Option<NormalizedRect>,
    active: bool,
}

#[derive(Default)]
struct SharedMediaState {
    session: Option<SmtcSessionSnapshot>,
    session_received_at: Option<Instant>,
    pending_album_art: Option<Option<Vec<u8>>>,
    lyrics_track: Option<Arc<LyricsTrack>>,
    spectrum: SpectrumSnapshot,
}

/// Monotonic clock stabilizer preventing 250 ms SMTC poll jitter on kinetic lyrics.
struct PlaybackClock {
    track_key: String,
    last_updated_ticks: i64,
    last_raw_pos_ms: i64,
    last_playing: bool,
    anchor_pos_ms: i64,
    anchor_instant: Instant,
}

impl Default for PlaybackClock {
    fn default() -> Self {
        Self {
            track_key: String::new(),
            last_updated_ticks: 0,
            last_raw_pos_ms: 0,
            last_playing: false,
            anchor_pos_ms: 0,
            anchor_instant: Instant::now(),
        }
    }
}

impl PlaybackClock {
    fn sample(&mut self, session: &SmtcSessionSnapshot, received_at: Option<Instant>) -> i64 {
        let key = session.track_key();
        let extra_ms = received_at.map(|t| t.elapsed().as_millis() as i64).unwrap_or(0);
        let incoming_pos = extrapolate_position_ms(
            session.extrapolated_position_ms,
            extra_ms,
            session.playback_rate,
            session.duration_ms,
            session.is_playing,
        );

        let same_playing_track =
            self.track_key == key && self.last_playing && session.is_playing;
        let ticks_or_pos_changed = self.last_updated_ticks != session.last_updated_win_ticks
            || self.last_raw_pos_ms != session.raw_position_ms;

        if same_playing_track && ticks_or_pos_changed {
            let current_pos = extrapolate_position_ms(
                self.anchor_pos_ms,
                self.anchor_instant.elapsed().as_millis() as i64,
                session.playback_rate,
                session.duration_ms,
                true,
            );
            // Suppress small backward SMTC poll jitter (< 900ms) so newly revealed lines never
            // snap back behind their start timestamp and flicker.
            if incoming_pos < current_pos && current_pos - incoming_pos < 900 {
                self.last_updated_ticks = session.last_updated_win_ticks;
                self.last_raw_pos_ms = session.raw_position_ms;
                return current_pos;
            }
        }

        let needs_reanchor = !same_playing_track || ticks_or_pos_changed;

        if needs_reanchor {
            self.track_key = key;
            self.last_playing = session.is_playing;
            self.last_updated_ticks = session.last_updated_win_ticks;
            self.last_raw_pos_ms = session.raw_position_ms;
            self.anchor_pos_ms = incoming_pos;
            self.anchor_instant = Instant::now();
            return incoming_pos;
        }

        extrapolate_position_ms(
            self.anchor_pos_ms,
            self.anchor_instant.elapsed().as_millis() as i64,
            session.playback_rate,
            session.duration_ms,
            session.is_playing,
        )
    }

    fn reanchor(&mut self, pos_ms: i64) {
        self.anchor_pos_ms = pos_ms.max(0);
        self.anchor_instant = Instant::now();
    }
}

const SCRUB_MIN_INTERVAL: Duration = Duration::from_millis(140);
const SCRUB_MIN_DELTA_MS: i64 = 250;

#[derive(Default)]
struct SeekScrubTracker {
    active: bool,
    last_preview_ms: i64,
    last_sent_ms: Option<i64>,
    last_sent_at: Option<Instant>,
}

impl SeekScrubTracker {
    fn is_active(&self) -> bool {
        self.active
    }

    fn last_preview_ms(&self) -> i64 {
        self.last_preview_ms
    }

    fn begin(&mut self, target_ms: i64, now: Instant) -> i64 {
        self.active = true;
        self.last_preview_ms = target_ms;
        self.last_sent_ms = Some(target_ms);
        self.last_sent_at = Some(now);
        target_ms
    }

    fn update(&mut self, target_ms: i64, now: Instant) -> (bool, Option<i64>) {
        if !self.active {
            return (false, None);
        }
        let preview_changed = target_ms != self.last_preview_ms;
        self.last_preview_ms = target_ms;

        let due = self
            .last_sent_at
            .is_none_or(|t| now.saturating_duration_since(t) >= SCRUB_MIN_INTERVAL);
        let far_enough = self
            .last_sent_ms
            .is_none_or(|sent| (target_ms - sent).abs() >= SCRUB_MIN_DELTA_MS);
        let send_opt = if due && far_enough {
            self.last_sent_ms = Some(target_ms);
            self.last_sent_at = Some(now);
            Some(target_ms)
        } else {
            None
        };
        (preview_changed, send_opt)
    }

    fn finish(&mut self, final_ms: i64) -> Option<i64> {
        if !self.active {
            return None;
        }
        let last_sent = self.last_sent_ms;
        self.cancel();
        if last_sent != Some(final_ms) {
            Some(final_ms)
        } else {
            None
        }
    }

    fn cancel(&mut self) {
        self.active = false;
        self.last_preview_ms = 0;
        self.last_sent_ms = None;
        self.last_sent_at = None;
    }
}

struct LyricsLookupJob {
    track_key: String,
    artist: String,
    title: String,
    album: String,
    duration_ms: i64,
    provider: LyricsProviderMode,
}

enum WorkerRequest {
    Command(MediaCommand),
    SetAudioSource(AudioSourcePreference),
    SetLyricsProvider(LyricsProviderMode),
}

const MAX_EDIT_UNDO_STEPS: usize = 50;

#[derive(Default)]
struct EditUndoStack {
    entries: Vec<WidgetProfile>,
}

impl EditUndoStack {
    fn push(&mut self, snapshot: WidgetProfile) {
        if self.entries.last().is_some_and(|prev| prev == &snapshot) {
            return;
        }
        if self.entries.len() >= MAX_EDIT_UNDO_STEPS {
            self.entries.remove(0);
        }
        self.entries.push(snapshot);
    }

    fn pop(&mut self) -> Option<WidgetProfile> {
        self.entries.pop()
    }

    fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

struct ActiveDrag {
    widget_index: usize,
    handle: DragHandle,
    start_cursor: (f32, f32),
    initial_rect: PixelRect,
    before_profile: WidgetProfile,
}

fn parse_duration_arg() -> u64 {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--duration"
            && let Some(val) = args.next()
            && let Ok(secs) = val.parse::<u64>()
        {
            return secs;
        }
    }
    0
}

fn has_no_auto_onboarding_arg() -> bool {
    std::env::args().any(|a| a == "--no-auto-onboarding")
}

pub fn run_daemon() {
    install_panic_hook("daemon");
    log_info("daemon", "Musicrobo daemon starting");
    let duration_secs = parse_duration_arg();
    let no_auto_onboarding = has_no_auto_onboarding_arg();

    let event_loop = EventLoop::<DaemonEvent>::with_user_event()
        .build()
        .expect("Failed to create EventLoop");
    let proxy = event_loop.create_proxy();

    let tray_proxy = proxy.clone();
    let tray = TrayHandle::start(move |cmd| {
        let _ = tray_proxy.send_event(DaemonEvent::Tray(cmd));
    })
    .expect("Failed to start Win32 system tray");

    let shared = Arc::new(Mutex::new(SharedMediaState::default()));
    let interact = Arc::new(Mutex::new(DesktopInteractTarget::default()));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerRequest>();
    let (lyrics_tx, lyrics_rx) = mpsc::channel::<LyricsLookupJob>();

    let lyrics_shared = Arc::clone(&shared);
    let lyrics_stop = Arc::clone(&stop_flag);
    let lyrics_proxy = proxy.clone();
    let lyrics_handle = thread::Builder::new()
        .name("musicrobo-lyrics".to_string())
        .spawn(move || {
            lyrics_worker(lyrics_shared, lyrics_stop, lyrics_rx, lyrics_proxy);
        })
        .expect("Failed to spawn lyrics worker");

    let worker_shared = Arc::clone(&shared);
    let worker_interact = Arc::clone(&interact);
    let worker_stop = Arc::clone(&stop_flag);
    let worker_proxy = proxy.clone();
    let worker_handle = thread::Builder::new()
        .name("musicrobo-media-audio".to_string())
        .spawn(move || {
            media_audio_worker(
                worker_shared,
                worker_interact,
                worker_stop,
                cmd_rx,
                lyrics_tx,
                worker_proxy,
            );
        })
        .expect("Failed to spawn media/audio worker");

    let profile_path = default_profile_path();
    let profile = load_or_create_profile(&profile_path).unwrap_or_else(|e| {
        log_warn(
            "daemon",
            &format!("Warning loading profile ({e}); using default Cosmic Clarity."),
        );
        WidgetProfile::default_cosmic_clarity()
    });
    let _ = cmd_tx.send(WorkerRequest::SetAudioSource(profile.audio_source.clone()));
    let _ = cmd_tx.send(WorkerRequest::SetLyricsProvider(profile.lyrics_provider));
    let profile_modified = profile_mtime(&profile_path);

    let self_pid = std::process::id();
    let daemon_state_path = default_daemon_state_path();
    let _ = save_daemon_state(
        &daemon_state_path,
        &DaemonRuntimeState {
            edit_mode: false,
            daemon_pid: self_pid,
        },
    );

    let mut app = DaemonApp {
        profile_path,
        daemon_state_path: daemon_state_path.clone(),
        profile,
        profile_modified,
        last_profile_check: Instant::now(),
        shared,
        interact,
        stop_flag: Arc::clone(&stop_flag),
        cmd_tx,
        tray,
        window: None,
        attachment: None,
        renderer: None,
        edit_mode: false,
        edit_undo: EditUndoStack::default(),
        modifiers: ModifiersState::default(),
        selected_widget: None,
        hovered_control: None,
        active_drag: None,
        edit_scrub: SeekScrubTracker::default(),
        seek_preview_ms: None,
        seek_commit_hold: None,
        snap_guides: SnapGuides::default(),
        cursor_pos: (0.0, 0.0),
        spin_angle: 0.0,
        last_frame: Instant::now(),
        last_fullscreen_check: Instant::now(),
        last_zorder_check: Instant::now(),
        next_frame_at: Instant::now(),
        is_occluded: false,
        self_pid,
        start_time: Instant::now(),
        duration_secs,
        no_auto_onboarding,
        playback_clock: PlaybackClock::default(),
        last_prewarmed_lyrics_key: String::new(),
        wallpaper_cache: StaticWallpaperCache::new(),
        last_backdrop_refresh: Instant::now() - Duration::from_secs(30),
        last_backdrop_rect: None,
        last_backdrop_hash: 0,
        backdrop_gen: 0,
        backdrop_dirty: true,
        backdrop_track_key: String::new(),
        live_wallpaper_active: false,
        last_live_probe: Instant::now() - Duration::from_secs(10),
        last_vis_bands_q: [0u8; 64],
        last_vis_rms_q: 0,
        last_audio_motion_at: Instant::now() - Duration::from_secs(5),
        system_dark_theme: system_uses_dark_theme(),
        last_theme_check: Instant::now(),
        wallpaper_accent_rgb: windows_dwm_accent_color_rgb()
            .unwrap_or([22.0 / 255.0, 66.0 / 255.0, 208.0 / 255.0]),
        update_url: None,
    };

    if duration_secs == 0 {
        let update_proxy = proxy.clone();
        let _ = thread::Builder::new()
            .name("musicrobo-update-check".to_string())
            .spawn(move || {
                thread::sleep(Duration::from_secs(3));
                if let Ok(info) = check_for_update()
                    && info.update_available
                {
                    log_info(
                        "update",
                        &format!(
                            "Update available: {} -> {} ({})",
                            info.current_version, info.latest_version, info.latest_tag
                        ),
                    );
                    let _ = update_proxy.send_event(DaemonEvent::UpdateChecked(info));
                }
            });
    }

    if let Err(e) = event_loop.run_app(&mut app) {
        log_error("daemon", &format!("Daemon event loop error: {e}"));
    }

    stop_flag.store(true, Ordering::Relaxed);
    let _ = save_daemon_state(
        &daemon_state_path,
        &DaemonRuntimeState {
            edit_mode: false,
            daemon_pid: 0,
        },
    );
    drop(app);

    let deadline = Instant::now() + Duration::from_millis(600);
    let mut worker_opt = Some(worker_handle);
    let mut lyrics_opt = Some(lyrics_handle);
    while Instant::now() < deadline {
        if worker_opt.as_ref().is_some_and(thread::JoinHandle::is_finished)
            && let Some(h) = worker_opt.take()
        {
            let _ = h.join();
        }
        if lyrics_opt.as_ref().is_some_and(thread::JoinHandle::is_finished)
            && let Some(h) = lyrics_opt.take()
        {
            let _ = h.join();
        }
        if worker_opt.is_none() && lyrics_opt.is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    if worker_opt.is_some() || lyrics_opt.is_some() {
        std::process::exit(0);
    }
}

fn lyrics_worker(
    shared: Arc<Mutex<SharedMediaState>>,
    stop_flag: Arc<AtomicBool>,
    rx: mpsc::Receiver<LyricsLookupJob>,
    proxy: EventLoopProxy<DaemonEvent>,
) {
    let cache_dir = default_lyrics_cache_dir();
    let aligner = SidecarForcedAligner;

    while !stop_flag.load(Ordering::Relaxed) {
        let Ok(mut job) = rx.recv_timeout(Duration::from_millis(250)) else {
            continue;
        };
        // Coalesce rapid track skips so we only query the latest track.
        while let Ok(newer) = rx.try_recv() {
            job = newer;
        }

        if job.title.trim().is_empty() {
            if let Ok(mut guard) = shared.lock() {
                guard.lyrics_track = None;
            }
            let _ = proxy.send_event(DaemonEvent::MediaUpdated);
            continue;
        }

        let provider_pref = match job.provider {
            LyricsProviderMode::Auto => LyricsProviderPreference::Auto,
            LyricsProviderMode::LrcMux => LyricsProviderPreference::LrcMux,
            LyricsProviderMode::LrcLib => LyricsProviderPreference::LrcLib,
        };
        let fetched = match fetch_lyrics_for_track_with_provider(
            &job.artist,
            &job.title,
            &job.album,
            job.duration_ms,
            &cache_dir,
            Some(&aligner),
            provider_pref,
        ) {
            Ok(track) => track,
            Err(e) => {
                log_warn(
                    "lyrics",
                    &format!("Lyrics fetch error for '{} - {}': {e}", job.artist, job.title),
                );
                None
            }
        };

        if let Ok(mut guard) = shared.lock() {
            let still_current = guard
                .session
                .as_ref()
                .is_some_and(|s| s.track_key() == job.track_key);
            if still_current {
                guard.lyrics_track = fetched.map(Arc::new);
            }
        }
        let _ = proxy.send_event(DaemonEvent::MediaUpdated);
    }
}

fn dispatch_media_command(active_app: Option<&str>, cmd: MediaCommand) {
    let ok = send_media_command(active_app, cmd).unwrap_or(false);
    if !ok {
        match cmd {
            MediaCommand::TogglePlayPause => send_media_key_fallback(MediaKeyFallback::PlayPause),
            MediaCommand::Next => send_media_key_fallback(MediaKeyFallback::Next),
            MediaCommand::Previous => send_media_key_fallback(MediaKeyFallback::Previous),
            MediaCommand::SeekMs(_) => {}
        }
    }
}

fn media_audio_worker(
    shared: Arc<Mutex<SharedMediaState>>,
    interact: Arc<Mutex<DesktopInteractTarget>>,
    stop_flag: Arc<AtomicBool>,
    cmd_rx: mpsc::Receiver<WorkerRequest>,
    lyrics_tx: mpsc::Sender<LyricsLookupJob>,
    proxy: EventLoopProxy<DaemonEvent>,
) {
    let mut capture: Option<(String, AudioCaptureHandle)> = None;
    let mut audio_pref = AudioSourcePreference::AutoActiveSmtc;
    let mut lyrics_provider = LyricsProviderMode::Auto;
    let mut last_track_key = String::new();
    let mut last_smtc_poll = Instant::now() - Duration::from_secs(1);
    let mut prev_left_down = false;
    let mut last_hover: Option<ControlButton> = None;
    let mut seek_scrub = SeekScrubTracker::default();

    // Start with default render loopback until an active SMTC process or preference binds.
    if let Ok(handle) = AudioCaptureHandle::start(CaptureSource::SystemDefaultRender) {
        capture = Some(("sys:default".to_string(), handle));
    }

    while !stop_flag.load(Ordering::Relaxed) {
        while let Ok(req) = cmd_rx.try_recv() {
            match req {
                WorkerRequest::Command(cmd) => {
                    let active_app = shared
                        .lock()
                        .ok()
                        .and_then(|s| s.session.as_ref().map(|sess| sess.app_id.clone()));
                    dispatch_media_command(active_app.as_deref(), cmd);
                    last_smtc_poll = Instant::now() - Duration::from_secs(1);
                }
                WorkerRequest::SetAudioSource(pref) => {
                    if pref != audio_pref {
                        audio_pref = pref;
                        last_smtc_poll = Instant::now() - Duration::from_secs(1);
                    }
                }
                WorkerRequest::SetLyricsProvider(mode) => {
                    if mode != lyrics_provider {
                        lyrics_provider = mode;
                        let current_session = if let Ok(mut guard) = shared.lock() {
                            guard.lyrics_track = None;
                            guard.session.clone()
                        } else {
                            None
                        };
                        if let Some(s) = current_session {
                            let _ = lyrics_tx.send(LyricsLookupJob {
                                track_key: s.track_key(),
                                artist: s.artist,
                                title: s.title,
                                album: s.album,
                                duration_ms: s.duration_ms,
                                provider: lyrics_provider,
                            });
                        }
                        let _ = proxy.send_event(DaemonEvent::MediaUpdated);
                    }
                }
            }
        }

        // Direct desktop interaction for PlaybackControls without requiring Edit Mode.
        let target = interact.lock().map(|g| g.clone()).unwrap_or_default();
        let left_down = is_left_mouse_down();
        let mut next_hover: Option<ControlButton> = None;
        if seek_scrub.is_active() {
            if target.active
                && target.overlay_hwnd != 0
                && target.surface_size.0 > 0
                && target.surface_size.1 > 0
                && let Some(bounds) = target.controls_bounds
                && let Some((sx, _sy)) = cursor_screen_pos()
            {
                let px = (sx - target.monitor_origin.0) as f32;
                let rect = PixelRect::from_normalized(
                    bounds,
                    target.surface_size.0 as f32,
                    target.surface_size.1 as f32,
                );
                let (active_app, dur_ms) = shared
                    .lock()
                    .ok()
                    .and_then(|g| {
                        g.session
                            .as_ref()
                            .map(|s| (Some(s.app_id.clone()), s.duration_ms))
                    })
                    .unwrap_or((None, 0));
                if left_down && dur_ms > 0 {
                    next_hover = Some(ControlButton::SeekBar);
                    let target_ms = (dur_ms as f32 * seek_ratio_for_x(rect, px)).round() as i64;
                    let (preview_changed, send_opt) = seek_scrub.update(target_ms, Instant::now());
                    if preview_changed {
                        let _ = proxy.send_event(DaemonEvent::DesktopSeekPreview {
                            preview_ms: Some(target_ms),
                            committed_ms: None,
                        });
                    }
                    if let Some(send_ms) = send_opt {
                        dispatch_media_command(
                            active_app.as_deref(),
                            MediaCommand::SeekMs(send_ms),
                        );
                    }
                } else {
                    let final_ms = if dur_ms > 0 {
                        (dur_ms as f32 * seek_ratio_for_x(rect, px)).round() as i64
                    } else {
                        seek_scrub.last_preview_ms()
                    };
                    if let Some(commit_ms) = seek_scrub.finish(final_ms)
                        && dur_ms > 0
                    {
                        dispatch_media_command(
                            active_app.as_deref(),
                            MediaCommand::SeekMs(commit_ms),
                        );
                    }
                    last_smtc_poll = Instant::now() - Duration::from_secs(1);
                    let _ = proxy.send_event(DaemonEvent::DesktopSeekPreview {
                        preview_ms: None,
                        committed_ms: (dur_ms > 0).then_some(final_ms),
                    });
                }
            } else if !left_down || !target.active {
                seek_scrub.cancel();
                let _ = proxy.send_event(DaemonEvent::DesktopSeekPreview {
                    preview_ms: None,
                    committed_ms: None,
                });
            }
        } else if target.active
            && target.overlay_hwnd != 0
            && target.surface_size.0 > 0
            && target.surface_size.1 > 0
            && let Some(bounds) = target.controls_bounds
            && let Some((sx, sy)) = cursor_screen_pos()
        {
            let px = (sx - target.monitor_origin.0) as f32;
            let py = (sy - target.monitor_origin.1) as f32;
            let rect = PixelRect::from_normalized(
                bounds,
                target.surface_size.0 as f32,
                target.surface_size.1 as f32,
            );
            if rect.contains(px, py)
                && is_desktop_clickable_at(sx, sy, target.overlay_hwnd)
                && let Some((btn, seek_ratio)) = hit_test_controls(rect, px, py)
            {
                next_hover = Some(btn);
                if left_down && !prev_left_down {
                    let (active_app, dur_ms) = shared
                        .lock()
                        .ok()
                        .and_then(|g| {
                            g.session
                                .as_ref()
                                .map(|s| (Some(s.app_id.clone()), s.duration_ms))
                        })
                        .unwrap_or((None, 0));
                    match btn {
                        ControlButton::Previous => {
                            dispatch_media_command(active_app.as_deref(), MediaCommand::Previous);
                            last_smtc_poll = Instant::now() - Duration::from_secs(1);
                        }
                        ControlButton::PlayPause => {
                            dispatch_media_command(
                                active_app.as_deref(),
                                MediaCommand::TogglePlayPause,
                            );
                            last_smtc_poll = Instant::now() - Duration::from_secs(1);
                        }
                        ControlButton::Next => {
                            dispatch_media_command(active_app.as_deref(), MediaCommand::Next);
                            last_smtc_poll = Instant::now() - Duration::from_secs(1);
                        }
                        ControlButton::SeekBar if dur_ms > 0 => {
                            let target_ms = (dur_ms as f32 * seek_ratio).round() as i64;
                            let send_ms = seek_scrub.begin(target_ms, Instant::now());
                            dispatch_media_command(
                                active_app.as_deref(),
                                MediaCommand::SeekMs(send_ms),
                            );
                            let _ = proxy.send_event(DaemonEvent::DesktopSeekPreview {
                                preview_ms: Some(target_ms),
                                committed_ms: None,
                            });
                        }
                        ControlButton::SeekBar => {}
                    }
                }
            }
        }
        if next_hover != last_hover {
            last_hover = next_hover;
            let _ = proxy.send_event(DaemonEvent::DesktopControlHover(next_hover));
        }
        prev_left_down = left_down;

        if last_smtc_poll.elapsed() >= Duration::from_millis(250) {
            last_smtc_poll = Instant::now();
            if let Ok(maybe_session) = query_current_smtc_session() {
                let new_track_key = maybe_session
                    .as_ref()
                    .map(SmtcSessionSnapshot::track_key)
                    .unwrap_or_default();

                let track_changed = new_track_key != last_track_key;
                if let Ok(mut guard) = shared.lock() {
                    guard.session = maybe_session.clone();
                    guard.session_received_at = Some(Instant::now());
                    if track_changed {
                        guard.lyrics_track = None;
                    }
                }

                let mut album_update: Option<Option<Vec<u8>>> = None;
                if track_changed {
                    last_track_key = new_track_key.clone();
                    if let Some(ref s) = maybe_session {
                        let _ = lyrics_tx.send(LyricsLookupJob {
                            track_key: new_track_key,
                            artist: s.artist.clone(),
                            title: s.title.clone(),
                            album: s.album.clone(),
                            duration_ms: s.duration_ms,
                            provider: lyrics_provider,
                        });
                        let art = read_session_thumbnail_bytes(Some(&s.app_id))
                            .ok()
                            .flatten();
                        album_update = Some(art);
                    } else {
                        album_update = Some(None);
                        let _ = lyrics_tx.send(LyricsLookupJob {
                            track_key: String::new(),
                            artist: String::new(),
                            title: String::new(),
                            album: String::new(),
                            duration_ms: 0,
                            provider: lyrics_provider,
                        });
                    }
                }

                reconcile_audio_capture(&audio_pref, maybe_session.as_ref(), &mut capture);

                if let Some(art) = album_update
                    && let Ok(mut guard) = shared.lock()
                {
                    guard.pending_album_art = Some(art);
                }
                let _ = proxy.send_event(DaemonEvent::MediaUpdated);
            } else {
                reconcile_audio_capture(&audio_pref, None, &mut capture);
            }
        }

        if let Some((_, ref handle)) = capture {
            let snap = handle.snapshot();
            if let Ok(mut guard) = shared.lock() {
                guard.spectrum = snap;
            }
        }

        thread::sleep(Duration::from_millis(16));
    }
}

struct DaemonApp {
    profile_path: PathBuf,
    daemon_state_path: PathBuf,
    profile: WidgetProfile,
    profile_modified: Option<SystemTime>,
    last_profile_check: Instant,
    shared: Arc<Mutex<SharedMediaState>>,
    interact: Arc<Mutex<DesktopInteractTarget>>,
    stop_flag: Arc<AtomicBool>,
    cmd_tx: mpsc::Sender<WorkerRequest>,
    tray: TrayHandle,
    window: Option<Arc<Window>>,
    attachment: Option<DesktopAttachment>,
    renderer: Option<VisualizerSceneRenderer>,
    edit_mode: bool,
    edit_undo: EditUndoStack,
    modifiers: ModifiersState,
    selected_widget: Option<usize>,
    hovered_control: Option<ControlButton>,
    active_drag: Option<ActiveDrag>,
    edit_scrub: SeekScrubTracker,
    seek_preview_ms: Option<i64>,
    seek_commit_hold: Option<(i64, Instant)>,
    snap_guides: SnapGuides,
    cursor_pos: (f32, f32),
    spin_angle: f32,
    last_frame: Instant,
    last_fullscreen_check: Instant,
    last_zorder_check: Instant,
    next_frame_at: Instant,
    is_occluded: bool,
    self_pid: u32,
    start_time: Instant,
    duration_secs: u64,
    no_auto_onboarding: bool,
    playback_clock: PlaybackClock,
    last_prewarmed_lyrics_key: String,
    wallpaper_cache: StaticWallpaperCache,
    last_backdrop_refresh: Instant,
    last_backdrop_rect: Option<(i32, i32, u32, u32)>,
    last_backdrop_hash: u64,
    backdrop_gen: u64,
    backdrop_dirty: bool,
    backdrop_track_key: String,
    live_wallpaper_active: bool,
    last_live_probe: Instant,
    last_vis_bands_q: [u8; 64],
    last_vis_rms_q: u8,
    last_audio_motion_at: Instant,
    system_dark_theme: bool,
    last_theme_check: Instant,
    wallpaper_accent_rgb: [f32; 3],
    update_url: Option<String>,
}

impl DaemonApp {
    fn maybe_refresh_controls_backdrop(&mut self, is_playing: bool, track_key: &str) {
        if self.is_occluded {
            return;
        }
        let Some(ctrl) = self
            .profile
            .widgets
            .iter()
            .find(|w| w.visible && w.kind == WidgetKind::PlaybackControls)
        else {
            if !self.backdrop_dirty {
                return;
            }
            self.backdrop_dirty = false;
            self.last_backdrop_refresh = Instant::now();
            if let Some(ref renderer) = self.renderer {
                let (mon_w, mon_h) = self
                    .attachment
                    .as_ref()
                    .map(|a| (a.monitor_rect.2, a.monitor_rect.3))
                    .unwrap_or_else(|| {
                        let (w, h) = renderer.surface_size();
                        (w.round().max(1.0) as u32, h.round().max(1.0) as u32)
                    });
                let path = current_desktop_wallpaper_path();
                if self
                    .wallpaper_cache
                    .sample_padded_rect(
                        path.as_deref(),
                        (mon_w, mon_h),
                        (0, 0, mon_w.min(64), mon_h.min(64)),
                        4,
                    )
                    .is_some()
                    && let Some(buf) = self.wallpaper_cache.full_wallpaper_rgba()
                {
                    self.wallpaper_accent_rgb = extract_palette(buf).0;
                    return;
                }
            }
            if let Some(dwm_col) = windows_dwm_accent_color_rgb() {
                self.wallpaper_accent_rgb = dwm_col;
            }
            return;
        };
        let Some(ref mut renderer) = self.renderer else {
            return;
        };

        let (mon_x, mon_y, mon_w, mon_h) = self
            .attachment
            .as_ref()
            .map(|a| a.monitor_rect)
            .unwrap_or_else(|| {
                let (w, h) = renderer.surface_size();
                (0, 0, w.round().max(1.0) as u32, h.round().max(1.0) as u32)
            });

        let r = PixelRect::from_normalized(ctrl.bounds, mon_w as f32, mon_h as f32);
        let card_rect = (
            r.left.round() as i32,
            r.top.round() as i32,
            r.width().round().max(1.0) as u32,
            r.height().round().max(1.0) as u32,
        );

        const DOWNSAMPLE: u32 = 4;
        const PAD_PX: i32 = 44; // divisible by DOWNSAMPLE -> 11 px cropped border
        const PAD_DS: u32 = (PAD_PX as u32) / DOWNSAMPLE;

        let padded_local = (
            card_rect.0 - PAD_PX,
            card_rect.1 - PAD_PX,
            card_rect.2 + (PAD_PX as u32) * 2,
            card_rect.3 + (PAD_PX as u32) * 2,
        );

        let overlay_hwnd = self.attachment.as_ref().map(|a| a.overlay_hwnd).unwrap_or(0);
        let padded_screen = (
            mon_x + padded_local.0,
            mon_y + padded_local.1,
            padded_local.2,
            padded_local.3,
        );

        // Cheap window-tree probe (no PrintWindow) every 4 s detects starting or stopping
        // live wallpapers (Wallpaper Engine / Lively / frame-rust) while Musicrobo is running.
        if self.last_live_probe.elapsed() >= Duration::from_secs(4) {
            self.last_live_probe = Instant::now();
            let now_live = has_live_wallpaper_behind(overlay_hwnd, padded_screen);
            if now_live != self.live_wallpaper_active {
                self.live_wallpaper_active = now_live;
                self.backdrop_dirty = true;
            }
        }

        let rect_changed = self.last_backdrop_rect != Some(card_rect);
        let force_refresh = self.backdrop_dirty || rect_changed;
        let track_changed = !track_key.is_empty() && self.backdrop_track_key != track_key;

        if !should_refresh_controls_backdrop(
            self.is_occluded,
            force_refresh,
            self.live_wallpaper_active,
            is_playing,
            track_changed,
            self.last_backdrop_refresh.elapsed(),
        ) {
            return;
        }

        self.backdrop_dirty = false;
        self.last_backdrop_rect = Some(card_rect);
        self.last_backdrop_refresh = Instant::now();
        self.backdrop_track_key = track_key.to_string();

        enum ResolvedBackdrop {
            Blurred {
                width: u32,
                height: u32,
                rgba: Vec<u8>,
                mode: ControlsBackdropMode,
            },
            Translucent,
        }

        let resolved = match capture_wallpaper_backdrop_for_rect(
            overlay_hwnd,
            padded_screen,
            DOWNSAMPLE,
        ) {
            BackdropCaptureResult::Captured(cap) => {
                self.wallpaper_accent_rgb = extract_palette(&cap.rgba).0;
                let (w, h, rgba) = blur_and_saturate_backdrop(
                    &cap.rgba,
                    cap.width,
                    cap.height,
                    PAD_DS,
                    PAD_DS,
                    5.5,
                    1.5,
                );
                let mode = if cap.is_live {
                    ControlsBackdropMode::LiveBlurred
                } else {
                    ControlsBackdropMode::StaticBlurred
                };
                ResolvedBackdrop::Blurred {
                    width: w,
                    height: h,
                    rgba,
                    mode,
                }
            }
            BackdropCaptureResult::LiveWallpaperUnreadable => {
                if let Some(dwm_col) = windows_dwm_accent_color_rgb() {
                    self.wallpaper_accent_rgb = dwm_col;
                } else {
                    let path = current_desktop_wallpaper_path();
                    if self.wallpaper_cache.full_wallpaper_rgba().is_none() {
                        let _ = self.wallpaper_cache.sample_padded_rect(
                            path.as_deref(),
                            (mon_w, mon_h),
                            padded_local,
                            DOWNSAMPLE,
                        );
                    }
                    if let Some(buf) = self.wallpaper_cache.full_wallpaper_rgba() {
                        self.wallpaper_accent_rgb = extract_palette(buf).0;
                    }
                }
                ResolvedBackdrop::Translucent
            }
            BackdropCaptureResult::NoLiveWallpaper => {
                let path = current_desktop_wallpaper_path();
                if let Some((bw, bh, raw)) = self.wallpaper_cache.sample_padded_rect(
                    path.as_deref(),
                    (mon_w, mon_h),
                    padded_local,
                    DOWNSAMPLE,
                ) {
                    if let Some(buf) = self.wallpaper_cache.full_wallpaper_rgba() {
                        self.wallpaper_accent_rgb = extract_palette(buf).0;
                    } else if let Some(dwm_col) = windows_dwm_accent_color_rgb() {
                        self.wallpaper_accent_rgb = dwm_col;
                    }
                    let (w, h, rgba) =
                        blur_and_saturate_backdrop(&raw, bw, bh, PAD_DS, PAD_DS, 5.5, 1.5);
                    ResolvedBackdrop::Blurred {
                        width: w,
                        height: h,
                        rgba,
                        mode: ControlsBackdropMode::StaticBlurred,
                    }
                } else {
                    if let Some(dwm_col) = windows_dwm_accent_color_rgb() {
                        self.wallpaper_accent_rgb = dwm_col;
                    }
                    ResolvedBackdrop::Translucent
                }
            }
        };

        let mut h = DefaultHasher::new();
        match &resolved {
            ResolvedBackdrop::Blurred {
                width,
                height,
                rgba,
                mode,
            } => {
                (*mode as u8).hash(&mut h);
                width.hash(&mut h);
                height.hash(&mut h);
                rgba.hash(&mut h);
            }
            ResolvedBackdrop::Translucent => {
                0u8.hash(&mut h);
            }
        }
        let sig = h.finish();
        if sig != self.last_backdrop_hash {
            self.last_backdrop_hash = sig;
            self.backdrop_gen = self.backdrop_gen.wrapping_add(1);
            match resolved {
                ResolvedBackdrop::Blurred {
                    width,
                    height,
                    rgba,
                    mode,
                } => {
                    renderer.set_controls_backdrop_rgba(
                        width,
                        height,
                        &rgba,
                        mode,
                        self.backdrop_gen,
                    );
                }
                ResolvedBackdrop::Translucent => {
                    renderer.set_controls_backdrop_translucent(self.backdrop_gen);
                }
            }
        }
    }

    fn undo_edit_step(&mut self) {
        let restored = if let Some(drag) = self.active_drag.take() {
            self.snap_guides = SnapGuides::default();
            Some(drag.before_profile)
        } else {
            self.edit_undo.pop()
        };
        let Some(prev_profile) = restored else {
            return;
        };
        self.profile = prev_profile;
        self.backdrop_dirty = true;
        self.persist_profile();
        self.sync_overlay_viewport(false);
        self.sync_interact_target();
        if let Some(ref window) = self.window {
            window.request_redraw();
        }
    }

    fn toggle_edit_mode(&mut self, enable: Option<bool>) {
        let next = enable.unwrap_or(!self.edit_mode);
        if next == self.edit_mode {
            return;
        }
        if !next && let Some(drag) = self.active_drag.take() {
            self.profile = drag.before_profile;
        }
        self.edit_mode = next;
        self.active_drag = None;
        self.edit_scrub.cancel();
        self.seek_preview_ms = None;
        self.snap_guides = SnapGuides::default();
        self.tray.set_edit_mode_active(next);
        if !next {
            self.edit_undo.clear();
            self.selected_widget = None;
            self.hovered_control = None;
            self.tray.set_desktop_visible(!self.is_occluded);
            self.persist_profile();
        }
        let _ = save_daemon_state(
            &self.daemon_state_path,
            &DaemonRuntimeState {
                edit_mode: next,
                daemon_pid: self.self_pid,
            },
        );
        if let Some(ref att) = self.attachment
            && set_edit_mode(att, next).is_ok()
            && let Some(ref mut renderer) = self.renderer
        {
            renderer.rebind_dcomp_target();
        }
        self.sync_overlay_viewport(false);
        self.sync_interact_target();
        if let Some(ref window) = self.window {
            window.request_redraw();
        }
    }

    fn sync_interact_target(&self) {
        let (monitor_origin, surface_size, overlay_hwnd) = self
            .attachment
            .as_ref()
            .map(|a| {
                (
                    (a.monitor_rect.0, a.monitor_rect.1),
                    (a.monitor_rect.2, a.monitor_rect.3),
                    a.overlay_hwnd,
                )
            })
            .unwrap_or(((0, 0), (0, 0), 0));
        let controls_bounds = self
            .profile
            .widgets
            .iter()
            .find(|w| w.visible && w.kind == WidgetKind::PlaybackControls)
            .map(|w| w.bounds);
        let next = DesktopInteractTarget {
            monitor_origin,
            surface_size,
            overlay_hwnd,
            controls_bounds,
            active: !self.edit_mode && !self.is_occluded,
        };
        if let Ok(mut guard) = self.interact.lock() {
            *guard = next;
        }
    }

    fn sync_overlay_viewport(&mut self, force_monitor_rebind: bool) {
        if !force_monitor_rebind {
            return;
        }
        let Some(ref mut att) = self.attachment else {
            return;
        };
        if let Ok((w, h)) = reposition_desktop_overlay_rect(
            att,
            self.profile.target_monitor.as_deref(),
            None,
            self.edit_mode,
        ) && let Some(ref mut renderer) = self.renderer
        {
            renderer.resize(w, h);
        }
        self.backdrop_dirty = true;
        self.sync_interact_target();
    }

    fn persist_profile(&mut self) {
        let _ = save_profile(&self.profile_path, &self.profile);
        self.profile_modified = profile_mtime(&self.profile_path);
    }

    fn maybe_reload_profile(&mut self) {
        if self.edit_mode
            || self.active_drag.is_some()
            || self.last_profile_check.elapsed() < Duration::from_millis(300)
        {
            return;
        }
        self.last_profile_check = Instant::now();
        let current_mtime = profile_mtime(&self.profile_path);
        if current_mtime.is_some()
            && current_mtime != self.profile_modified
            && let Ok(reloaded) = load_or_create_profile(&self.profile_path)
        {
            self.profile_modified = current_mtime;
            if reloaded != self.profile {
                let monitor_changed = reloaded.target_monitor != self.profile.target_monitor;
                if reloaded.audio_source != self.profile.audio_source {
                    let _ = self
                        .cmd_tx
                        .send(WorkerRequest::SetAudioSource(reloaded.audio_source.clone()));
                }
                if reloaded.lyrics_provider != self.profile.lyrics_provider {
                    let _ = self
                        .cmd_tx
                        .send(WorkerRequest::SetLyricsProvider(reloaded.lyrics_provider));
                }
                self.profile = reloaded;
                self.sync_overlay_viewport(monitor_changed);
                self.sync_interact_target();
                if let Some(ref window) = self.window {
                    window.request_redraw();
                }
            }
        }
    }

    fn handle_mouse_press(&mut self) {
        if let Some(ref att) = self.attachment {
            focus_edit_overlay(att);
        }
        let Some(ref renderer) = self.renderer else {
            return;
        };
        let (sw, sh) = renderer.surface_size();
        let (px, py) = self.cursor_pos;

        let Some(hit) = hit_test_widgets(&self.profile, px, py, sw, sh) else {
            self.selected_widget = None;
            return;
        };
        self.selected_widget = Some(hit.widget_index);

        // If clicking a transport button or seek bar on PlaybackControls, dispatch immediately.
        let widget = &self.profile.widgets[hit.widget_index];
        if widget.kind == WidgetKind::PlaybackControls && hit.handle == DragHandle::Move {
            let rect = PixelRect::from_normalized(widget.bounds, sw, sh);
            if let Some((btn, seek_ratio)) = hit_test_controls(rect, px, py) {
                match btn {
                    ControlButton::Previous => {
                        let _ = self.cmd_tx.send(WorkerRequest::Command(MediaCommand::Previous));
                    }
                    ControlButton::PlayPause => {
                        let _ = self
                            .cmd_tx
                            .send(WorkerRequest::Command(MediaCommand::TogglePlayPause));
                    }
                    ControlButton::Next => {
                        let _ = self.cmd_tx.send(WorkerRequest::Command(MediaCommand::Next));
                    }
                    ControlButton::SeekBar => {
                        let dur = self
                            .shared
                            .lock()
                            .ok()
                            .and_then(|s| s.session.as_ref().map(|sess| sess.duration_ms))
                            .unwrap_or(0);
                        if dur > 0 {
                            let target_ms = (dur as f32 * seek_ratio).round() as i64;
                            let send_ms = self.edit_scrub.begin(target_ms, Instant::now());
                            self.seek_preview_ms = Some(target_ms);
                            self.hovered_control = Some(ControlButton::SeekBar);
                            let _ = self
                                .cmd_tx
                                .send(WorkerRequest::Command(MediaCommand::SeekMs(send_ms)));
                            if let Some(ref window) = self.window {
                                window.request_redraw();
                            }
                        }
                    }
                }
                return;
            }
        }

        let initial_rect = PixelRect::from_normalized(widget.bounds, sw, sh);
        self.active_drag = Some(ActiveDrag {
            widget_index: hit.widget_index,
            handle: hit.handle,
            start_cursor: (px, py),
            initial_rect,
            before_profile: self.profile.clone(),
        });
    }

    fn handle_cursor_move(&mut self, px: f32, py: f32) {
        self.cursor_pos = (px, py);
        if !self.edit_mode {
            return;
        }
        let Some(ref renderer) = self.renderer else {
            return;
        };
        let (sw, sh) = renderer.surface_size();

        if self.edit_scrub.is_active() {
            if let Some(w) = self
                .profile
                .widgets
                .iter()
                .find(|w| w.visible && w.kind == WidgetKind::PlaybackControls)
            {
                let rect = PixelRect::from_normalized(w.bounds, sw, sh);
                let dur = self
                    .shared
                    .lock()
                    .ok()
                    .and_then(|s| s.session.as_ref().map(|sess| sess.duration_ms))
                    .unwrap_or(0);
                if dur > 0 {
                    let target_ms = (dur as f32 * seek_ratio_for_x(rect, px)).round() as i64;
                    self.seek_preview_ms = Some(target_ms);
                    self.hovered_control = Some(ControlButton::SeekBar);
                    let (_changed, send_opt) = self.edit_scrub.update(target_ms, Instant::now());
                    if let Some(send_ms) = send_opt {
                        let _ = self
                            .cmd_tx
                            .send(WorkerRequest::Command(MediaCommand::SeekMs(send_ms)));
                    }
                    if let Some(ref window) = self.window {
                        window.request_redraw();
                    }
                }
            }
            return;
        }

        if let Some(ref drag) = self.active_drag {
            let dx = px - drag.start_cursor.0;
            let dy = py - drag.start_cursor.1;
            let peers: Vec<PixelRect> = self
                .profile
                .widgets
                .iter()
                .enumerate()
                .filter(|&(idx, w)| idx != drag.widget_index && w.visible)
                .map(|(_, w)| PixelRect::from_normalized(w.bounds, sw, sh))
                .collect();
            self.snap_guides = apply_drag_and_snap(
                &mut self.profile.widgets[drag.widget_index],
                drag.initial_rect,
                drag.handle,
                dx,
                dy,
                sw,
                sh,
                &peers,
            );
            if let Some(ref window) = self.window {
                window.request_redraw();
            }
            return;
        }

        // Update hover highlight for PlaybackControls buttons.
        let mut new_hover = None;
        for w in &self.profile.widgets {
            if w.visible && w.kind == WidgetKind::PlaybackControls {
                let rect = PixelRect::from_normalized(w.bounds, sw, sh);
                if let Some((btn, _)) = hit_test_controls(rect, px, py) {
                    new_hover = Some(btn);
                    break;
                }
            }
        }
        if new_hover != self.hovered_control {
            self.hovered_control = new_hover;
            if let Some(ref window) = self.window {
                window.request_redraw();
            }
        }
    }
}

impl ApplicationHandler<DaemonEvent> for DaemonApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let monitor = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next());
        let size = monitor
            .as_ref()
            .map(|m| m.size())
            .unwrap_or_else(|| winit::dpi::PhysicalSize::new(1920, 1080));

        let mut attrs = WindowAttributes::default()
            .with_title("Musicrobo")
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(size)
            .with_position(winit::dpi::PhysicalPosition::new(0, 0));
        #[cfg(target_os = "windows")]
        {
            attrs = attrs.with_no_redirection_bitmap(true);
        }

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create Musicrobo overlay window"),
        );

        let monitors = enumerate_display_monitors().unwrap_or_default();
        let needs_onboarding = !self.profile.onboarding_completed;
        if self.profile.target_monitor.is_none() && monitors.len() == 1 {
            self.profile.target_monitor = Some(monitors[0].id.clone());
            self.persist_profile();
        }

        let attachment = attach_behind_desktop_icons_on_monitor(
            &window,
            false,
            self.profile.target_monitor.as_deref(),
        )
        .expect("Failed to attach overlay behind desktop icons");

        let mut renderer = VisualizerSceneRenderer::new(Arc::clone(&window))
            .expect("Failed to initialize wgpu renderer");
        renderer.resize(attachment.monitor_rect.2, attachment.monitor_rect.3);

        self.window = Some(window);
        self.attachment = Some(attachment);
        self.renderer = Some(renderer);
        self.sync_overlay_viewport(false);
        self.sync_interact_target();

        if needs_onboarding && !self.no_auto_onboarding && self.duration_secs == 0 {
            launch_studio_app(Some("--onboarding"));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: DaemonEvent) {
        match event {
            DaemonEvent::UpdateChecked(info) => {
                self.update_url = Some(info.release_url);
                self.tray.set_update_available(true);
            }
            DaemonEvent::Tray(cmd) => match cmd {
                TrayCommand::OpenStudio => launch_studio_app(None),
                TrayCommand::OpenUpdate => {
                    let url = self
                        .update_url
                        .as_deref()
                        .unwrap_or(RELEASES_PAGE_URL);
                    if let Err(e) = open_url_in_browser(url) {
                        log_error("update", &format!("Failed to open release URL '{url}': {e}"));
                    }
                }
                TrayCommand::ToggleEditMode => self.toggle_edit_mode(None),
                TrayCommand::ExitEditMode => self.toggle_edit_mode(Some(false)),
                TrayCommand::PlayPause => {
                    let _ = self
                        .cmd_tx
                        .send(WorkerRequest::Command(MediaCommand::TogglePlayPause));
                }
                TrayCommand::NextTrack => {
                    let _ = self.cmd_tx.send(WorkerRequest::Command(MediaCommand::Next));
                }
                TrayCommand::PreviousTrack => {
                    let _ = self
                        .cmd_tx
                        .send(WorkerRequest::Command(MediaCommand::Previous));
                }
                TrayCommand::WallpaperChanged => {
                    self.backdrop_dirty = true;
                    if !self.is_occluded
                        && let Some(ref window) = self.window
                    {
                        self.next_frame_at = Instant::now();
                        window.request_redraw();
                    }
                }
                TrayCommand::Exit => {
                    self.stop_flag.store(true, Ordering::Relaxed);
                    self.persist_profile();
                    let _ = save_daemon_state(
                        &self.daemon_state_path,
                        &DaemonRuntimeState {
                            edit_mode: false,
                            daemon_pid: 0,
                        },
                    );
                    self.renderer = None;
                    self.window = None;
                    let _ = close_windows_for_process_name("musicrobo.exe");
                    let _ = close_windows_for_process_name("musicrobo-studio.exe");
                    event_loop.exit();
                }
            },
            DaemonEvent::MediaUpdated => {
                let is_playing = self
                    .shared
                    .lock()
                    .ok()
                    .and_then(|g| g.session.as_ref().map(|s| s.is_playing))
                    .unwrap_or(false);
                if !is_playing
                    && !self.is_occluded
                    && let Some(ref window) = self.window
                {
                    self.next_frame_at = Instant::now();
                    window.request_redraw();
                }
            }
            DaemonEvent::DesktopControlHover(hovered) => {
                if !self.edit_mode && self.hovered_control != hovered {
                    self.hovered_control = hovered;
                    if let Some(ref window) = self.window {
                        self.next_frame_at = Instant::now();
                        window.request_redraw();
                    }
                }
            }
            DaemonEvent::DesktopSeekPreview {
                preview_ms,
                committed_ms,
            } => {
                if !self.edit_mode {
                    self.seek_preview_ms = preview_ms;
                    if let Some(ms) = committed_ms {
                        self.playback_clock.reanchor(ms);
                        self.seek_commit_hold = Some((ms, Instant::now()));
                    }
                    if let Some(ref window) = self.window {
                        self.next_frame_at = Instant::now();
                        window.request_redraw();
                    }
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.stop_flag.store(true, Ordering::Relaxed);
                self.persist_profile();
                let _ = save_daemon_state(
                    &self.daemon_state_path,
                    &DaemonRuntimeState {
                        edit_mode: false,
                        daemon_pid: 0,
                    },
                );
                self.renderer = None;
                self.window = None;
                let _ = close_windows_for_process_name("musicrobo.exe");
                let _ = close_windows_for_process_name("musicrobo-studio.exe");
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.handle_cursor_move(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.edit_mode => {
                self.handle_mouse_press();
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } if self.edit_mode => {
                if self.edit_scrub.is_active() {
                    let dur = self
                        .shared
                        .lock()
                        .ok()
                        .and_then(|s| s.session.as_ref().map(|sess| sess.duration_ms))
                        .unwrap_or(0);
                    let final_ms = if dur > 0
                        && let Some(ref renderer) = self.renderer
                        && let Some(w) = self
                            .profile
                            .widgets
                            .iter()
                            .find(|w| w.visible && w.kind == WidgetKind::PlaybackControls)
                    {
                        let (sw, sh) = renderer.surface_size();
                        let rect = PixelRect::from_normalized(w.bounds, sw, sh);
                        (dur as f32 * seek_ratio_for_x(rect, self.cursor_pos.0)).round() as i64
                    } else {
                        self.edit_scrub.last_preview_ms()
                    };
                    if let Some(commit_ms) = self.edit_scrub.finish(final_ms)
                        && dur > 0
                    {
                        let _ = self
                            .cmd_tx
                            .send(WorkerRequest::Command(MediaCommand::SeekMs(commit_ms)));
                    }
                    self.seek_preview_ms = None;
                    if dur > 0 {
                        self.playback_clock.reanchor(final_ms);
                        self.seek_commit_hold = Some((final_ms, Instant::now()));
                    }
                    if let Some(ref window) = self.window {
                        window.request_redraw();
                    }
                    return;
                }
                if let Some(drag) = self.active_drag.take() {
                    if self.profile != drag.before_profile {
                        self.edit_undo.push(drag.before_profile);
                    }
                    self.backdrop_dirty = true;
                    self.snap_guides = SnapGuides::default();
                    self.persist_profile();
                    if let Some(ref window) = self.window {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.edit_mode => {
                let scroll_y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => (p.y / 30.0) as f32,
                };
                let before = self.profile.clone();
                if let Some(vis) = self
                    .profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::Visualizer)
                {
                    let next_sens = (vis.style.sensitivity + scroll_y * 0.1).clamp(0.4, 3.0);
                    if (next_sens - vis.style.sensitivity).abs() > 1e-6 {
                        vis.style.sensitivity = next_sens;
                        self.edit_undo.push(before);
                        self.persist_profile();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if self.edit_mode && event.state == ElementState::Pressed =>
            {
                let is_undo = self.modifiers.control_key()
                    && !self.modifiers.alt_key()
                    && !self.modifiers.super_key()
                    && (event.physical_key == PhysicalKey::Code(KeyCode::KeyZ)
                        || matches!(event.logical_key, Key::Character(ref s) if s.eq_ignore_ascii_case("z") || s == "\u{1a}"));
                if event.logical_key == Key::Named(NamedKey::Escape) {
                    self.toggle_edit_mode(Some(false));
                } else if is_undo {
                    self.undo_edit_step();
                } else {
                    let delta_ms = if matches!(event.logical_key, Key::Character(ref s) if s == "[" || s == "-")
                        || event.logical_key == Key::Named(NamedKey::ArrowLeft)
                    {
                        Some(-100i64)
                    } else if matches!(event.logical_key, Key::Character(ref s) if s == "]" || s == "+" || s == "=")
                        || event.logical_key == Key::Named(NamedKey::ArrowRight)
                    {
                        Some(100i64)
                    } else {
                        None
                    };
                    if let Some(delta) = delta_ms {
                        let before = self.profile.clone();
                        if let Some(lw) = self
                            .profile
                            .widgets
                            .iter_mut()
                            .find(|w| w.kind == WidgetKind::KineticLyrics)
                        {
                            let next_off =
                                (lw.style.lyrics_offset_ms + delta).clamp(-5_000, 5_000);
                            if next_off != lw.style.lyrics_offset_ms {
                                lw.style.lyrics_offset_ms = next_off;
                                self.edit_undo.push(before);
                                self.persist_profile();
                            }
                        }
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let dt = self.last_frame.elapsed().as_secs_f32().clamp(0.0, 0.1);
                self.last_frame = Instant::now();

                let (session_opt, received_at, pending_art, lyrics_track, spectrum) = {
                    let mut guard = self.shared.lock().unwrap();
                    let art = guard.pending_album_art.take();
                    (
                        guard.session.clone(),
                        guard.session_received_at,
                        art,
                        guard.lyrics_track.clone(),
                        guard.spectrum.clone(),
                    )
                };

                let (is_playing_now, track_key_now) = session_opt
                    .as_ref()
                    .map(|s| (s.is_playing, s.track_key()))
                    .unwrap_or((false, String::new()));
                self.maybe_refresh_controls_backdrop(is_playing_now, &track_key_now);

                if let Some(ref mut renderer) = self.renderer {
                    if let Some(art_opt) = pending_art {
                        renderer.set_album_art_bytes(art_opt.as_deref());
                    }
                    if let Some(ref track) = lyrics_track
                        && track.cache_key != self.last_prewarmed_lyrics_key
                    {
                        self.last_prewarmed_lyrics_key = track.cache_key.clone();
                        renderer.prewarm_lyrics(track);
                    }

                    if !self.is_occluded {
                        if !track_key_now.is_empty()
                            && track_key_now != self.playback_clock.track_key
                        {
                            self.seek_commit_hold = None;
                        }
                        let (title, artist, source_id, is_playing, pos_ms, dur_ms) =
                            if let Some(ref s) = session_opt {
                                let live_pos = self.playback_clock.sample(s, received_at);
                                let effective_pos = if s.duration_ms > 0 {
                                    if let Some(preview) = self.seek_preview_ms {
                                        preview.clamp(0, s.duration_ms)
                                    } else if let Some((held_ms, held_at)) = self.seek_commit_hold {
                                        if held_at.elapsed() < Duration::from_millis(400)
                                            && (live_pos - held_ms).abs() > 1200
                                        {
                                            held_ms.clamp(0, s.duration_ms)
                                        } else {
                                            self.seek_commit_hold = None;
                                            live_pos
                                        }
                                    } else {
                                        live_pos
                                    }
                                } else {
                                    live_pos
                                };
                                (
                                    s.title.as_str(),
                                    s.artist.as_str(),
                                    s.app_id.as_str(),
                                    s.is_playing,
                                    effective_pos,
                                    s.duration_ms,
                                )
                            } else {
                                self.seek_commit_hold = None;
                                ("", "", "", false, 0, 0)
                            };

                        let has_spinning_art = self.profile.widgets.iter().any(|w| {
                            w.visible
                                && w.kind == WidgetKind::Visualizer
                                && w.style.show_album_art
                                && w.style.spin_album_art
                        });
                        if is_playing && has_spinning_art {
                            self.spin_angle = (self.spin_angle + dt * 0.65) % std::f32::consts::TAU;
                        }

                        let source_label = friendly_source_name(source_id);
                        let timer_text = if dur_ms > 0 {
                            format!(
                                "{} / {}",
                                format_compact_duration_ms(pos_ms),
                                format_compact_duration_ms(dur_ms)
                            )
                        } else {
                            format_compact_duration_ms(pos_ms)
                        };
                        let clock_text = local_clock_hhmm();

                        let rscale = if self.edit_mode {
                            1.0
                        } else {
                            self.profile.render_scale.clamp(0.5, 1.0)
                        };
                        let (mon_w, mon_h) = self
                            .attachment
                            .as_ref()
                            .map(|a| (a.monitor_rect.2 as f32, a.monitor_rect.3 as f32))
                            .unwrap_or_else(|| renderer.surface_size());
                        let scene = SceneRenderState {
                            profile: &self.profile,
                            bands: &spectrum.bands,
                            rms: spectrum.rms,
                            is_playing,
                            track_title: title,
                            track_artist: artist,
                            track_source: &source_label,
                            position_ms: pos_ms,
                            duration_ms: dur_ms,
                            timer_text: &timer_text,
                            clock_text: &clock_text,
                            spin_angle: self.spin_angle,
                            edit_mode: self.edit_mode,
                            selected_widget: self.selected_widget,
                            hovered_control: if self.seek_preview_ms.is_some() {
                                Some(ControlButton::SeekBar)
                            } else {
                                self.hovered_control
                            },
                            snap_guides: self.snap_guides,
                            lyrics_track: lyrics_track.as_deref(),
                            monitor_size: (mon_w, mon_h),
                            viewport_origin: (0.0, 0.0),
                            render_scale: rscale,
                            system_dark_theme: self.system_dark_theme,
                            wallpaper_accent_rgb: self.wallpaper_accent_rgb,
                        };
                        if let Err(e) = renderer.render(&scene) {
                            log_error("render", &format!("Render error: {e}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.duration_secs > 0
            && self.start_time.elapsed() >= Duration::from_secs(self.duration_secs)
        {
            event_loop.exit();
            return;
        }

        self.maybe_reload_profile();

        if self.last_theme_check.elapsed() >= Duration::from_secs(2) {
            self.last_theme_check = Instant::now();
            let dark = system_uses_dark_theme();
            if dark != self.system_dark_theme {
                self.system_dark_theme = dark;
                if let Some(ref window) = self.window {
                    window.request_redraw();
                }
            }
        }

        if !self.edit_mode {
            if self.last_zorder_check.elapsed() >= Duration::from_millis(500) {
                if let Some(ref mut att) = self.attachment
                    && ensure_z_order_above_wallpaper(att, self.edit_mode)
                    && let Some(ref window) = self.window
                {
                    window.request_redraw();
                }
                self.last_zorder_check = Instant::now();
            }
            let was_occluded = self.is_occluded;
            if self.last_fullscreen_check.elapsed() >= Duration::from_millis(250) {
                self.is_occluded = is_desktop_monitor_occluded(
                    self.self_pid,
                    self.attachment.as_ref().map(|a| a.overlay_hwnd),
                );
                self.last_fullscreen_check = Instant::now();
                if was_occluded != self.is_occluded {
                    self.tray.set_desktop_visible(!self.is_occluded);
                    self.sync_interact_target();
                }
            }
            if self.is_occluded {
                self.next_frame_at = Instant::now() + Duration::from_millis(250);
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
                return;
            }
            if was_occluded {
                self.next_frame_at = Instant::now();
            }
        } else {
            self.is_occluded = false;
        }

        let (is_playing, is_silent, bands, rms, session_opt, received_at, lyrics_track) = self
            .shared
            .lock()
            .map(|g| {
                let playing = g.session.as_ref().is_some_and(|s| s.is_playing);
                (
                    playing,
                    g.spectrum.is_silent,
                    g.spectrum.bands,
                    g.spectrum.rms,
                    g.session.clone(),
                    g.session_received_at,
                    g.lyrics_track.clone(),
                )
            })
            .unwrap_or((false, true, [0.0; 64], 0.0, None, None, None));

        let vis_opt = self
            .profile
            .widgets
            .iter()
            .find(|w| w.visible && w.kind == WidgetKind::Visualizer);
        let sensitivity = vis_opt.map(|w| w.style.sensitivity).unwrap_or(1.0);
        let has_spinning_art = vis_opt
            .is_some_and(|w| w.style.show_album_art && w.style.spin_album_art);

        let mut max_delta: u8 = 0;
        let mut next_bands_q = [0u8; 64];
        for (dst, &b) in next_bands_q.iter_mut().zip(bands.iter()) {
            let q = (((b * sensitivity).clamp(0.0, 1.25) / 1.25) * 255.0).round() as u8;
            *dst = q;
        }
        for (prev, curr) in self.last_vis_bands_q.iter().zip(next_bands_q.iter()) {
            max_delta = max_delta.max(curr.abs_diff(*prev));
        }
        let rms_q = (rms.clamp(0.0, 1.0) * 255.0).round() as u8;
        max_delta = max_delta.max(rms_q.abs_diff(self.last_vis_rms_q));
        if !is_silent && max_delta >= 2 {
            self.last_audio_motion_at = Instant::now();
        }
        if max_delta >= 1 {
            self.last_vis_bands_q = next_bands_q;
            self.last_vis_rms_q = rms_q;
        }

        let has_real_audio_motion =
            !is_silent && self.last_audio_motion_at.elapsed() < Duration::from_millis(400);
        let lyrics_opt = self
            .profile
            .widgets
            .iter()
            .find(|w| w.visible && w.kind == WidgetKind::KineticLyrics);
        let has_active_lyrics = is_playing
            && lyrics_opt.is_some()
            && lyrics_track.as_ref().is_some_and(|track| {
                session_opt.as_ref().is_some_and(|s| {
                    let offset = lyrics_opt.map(|w| w.style.lyrics_offset_ms).unwrap_or(0);
                    let pos_ms = self.playback_clock.sample(s, received_at) + offset;
                    track
                        .lines
                        .iter()
                        .any(|line| pos_ms >= line.start_ms - 100 && pos_ms <= line.end_ms + 300)
                })
            });

        let interval = compute_frame_interval(
            self.edit_mode,
            self.profile.max_fps,
            is_playing,
            is_silent,
            has_real_audio_motion,
            has_active_lyrics,
            has_spinning_art,
        );

        let now = Instant::now();
        if now >= self.next_frame_at {
            self.next_frame_at = now + interval;
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
    }
}

fn profile_mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn reconcile_audio_capture(
    pref: &AudioSourcePreference,
    maybe_session: Option<&SmtcSessionSnapshot>,
    capture: &mut Option<(String, AudioCaptureHandle)>,
) {
    match pref {
        AudioSourcePreference::SystemDefault => {
            if capture.as_ref().is_none_or(|(k, _)| k != "sys:default") {
                drop(capture.take());
                if let Ok(handle) = AudioCaptureHandle::start(CaptureSource::SystemDefaultRender) {
                    *capture = Some(("sys:default".to_string(), handle));
                }
            }
        }
        AudioSourcePreference::ProcessName(target) => {
            let desired_key = format!("proc:{}", target.to_lowercase());
            let already_bound = capture
                .as_ref()
                .is_some_and(|(k, _)| k == &desired_key);
            if !already_bound {
                if let Ok(pids) = find_pids_by_name(target)
                    && let Some((pid, _)) = pids.first()
                {
                    drop(capture.take());
                    if let Ok(handle) = AudioCaptureHandle::start(CaptureSource::ProcessTree(*pid))
                    {
                        *capture = Some((desired_key, handle));
                        return;
                    }
                }
                if capture.is_none()
                    && let Ok(handle) =
                        AudioCaptureHandle::start(CaptureSource::SystemDefaultRender)
                {
                    *capture = Some(("sys:fallback".to_string(), handle));
                }
            }
        }
        AudioSourcePreference::AutoActiveSmtc => {
            if let Some(s) = maybe_session {
                let desired_key = format!("auto:{}", s.app_id);
                let needs_rebind = capture
                    .as_ref()
                    .map(|(bound_id, _)| bound_id != &desired_key)
                    .unwrap_or(true);
                if needs_rebind && s.is_playing {
                    if let Ok(pids) = find_pids_by_name(&s.app_id)
                        && let Some((pid, _)) = pids.first()
                    {
                        drop(capture.take());
                        if let Ok(handle) =
                            AudioCaptureHandle::start(CaptureSource::ProcessTree(*pid))
                        {
                            *capture = Some((desired_key, handle));
                            return;
                        }
                    }
                    if capture.is_none()
                        && let Ok(handle) =
                            AudioCaptureHandle::start(CaptureSource::SystemDefaultRender)
                    {
                        *capture = Some((desired_key, handle));
                    }
                }
            }
        }
    }
}

fn format_compact_duration_ms(ms: i64) -> String {
    let total_secs = (ms.max(0) / 1000) as u64;
    let hours = total_secs / 3600;
    let mins = (total_secs % 3600) / 60;
    let secs = total_secs % 60;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    }
}

fn friendly_source_name(app_id: &str) -> String {
    let base = app_id
        .trim()
        .rsplit('!')
        .next()
        .unwrap_or("")
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("");
    let stem = base.strip_suffix(".exe").unwrap_or(base).trim();
    match stem.to_ascii_lowercase().as_str() {
        "" => "Media".to_string(),
        "msedge" => "Microsoft Edge".to_string(),
        "chrome" => "Chrome".to_string(),
        "firefox" => "Firefox".to_string(),
        "brave" => "Brave".to_string(),
        "opera" => "Opera".to_string(),
        "spotify" => "Spotify".to_string(),
        "applemusic" | "itunes" => "Apple Music".to_string(),
        "vlc" => "VLC".to_string(),
        _ => stem.to_string(),
    }
}

fn spawn_hidden(program: &std::ffi::OsStr, args: &[&str]) -> std::io::Result<std::process::Child> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn()
}

fn launch_studio_app(extra_arg: Option<&str>) {
    let mut studio_args = vec!["--studio"];
    if let Some(arg) = extra_arg {
        studio_args.push(arg);
    }
    if std::env::args().any(|a| a == "--portable") {
        studio_args.push("--portable");
    }

    if let Ok(exe) = std::env::current_exe() {
        let is_legacy_daemon = exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("musicrobo-daemon.exe"));
        if !is_legacy_daemon {
            if let Err(e) = spawn_hidden(exe.as_os_str(), &studio_args) {
                log_error(
                    "daemon",
                    &format!("Failed to launch Studio via '{}': {e}", exe.display()),
                );
            }
            return;
        }
        if let Some(dir) = exe.parent() {
            let unified = dir.join("musicrobo.exe");
            if unified.exists() && spawn_hidden(unified.as_os_str(), &studio_args).is_ok() {
                return;
            }
            let legacy = dir.join("musicrobo-studio.exe");
            let legacy_args: Vec<&str> = extra_arg.into_iter().collect();
            if legacy.exists() && spawn_hidden(legacy.as_os_str(), &legacy_args).is_ok() {
                return;
            }
        }
    }

    if let Err(e) = spawn_hidden(std::ffi::OsStr::new("musicrobo.exe"), &studio_args) {
        log_error(
            "daemon",
            &format!("Failed to launch musicrobo.exe --studio: {e}"),
        );
    }
}

fn should_refresh_controls_backdrop(
    is_occluded: bool,
    force_refresh: bool,
    live_wallpaper_active: bool,
    is_playing: bool,
    track_changed: bool,
    elapsed: Duration,
) -> bool {
    if is_occluded {
        return false;
    }
    if force_refresh {
        return true;
    }
    if !live_wallpaper_active || !is_playing {
        return false;
    }
    (track_changed && elapsed >= Duration::from_millis(1500)) || elapsed >= Duration::from_secs(15)
}

fn compute_frame_interval(
    edit_mode: bool,
    max_fps: u32,
    is_playing: bool,
    is_silent: bool,
    has_real_audio_motion: bool,
    has_active_lyrics: bool,
    has_spinning_art: bool,
) -> Duration {
    if edit_mode {
        Duration::from_millis(16)
    } else if has_real_audio_motion || has_active_lyrics {
        let fps = max_fps.clamp(5, 60) as u64;
        Duration::from_micros(1_000_000 / fps)
    } else if is_playing && has_spinning_art {
        let fps = max_fps.clamp(5, 15) as u64;
        Duration::from_micros(1_000_000 / fps)
    } else if is_playing || !is_silent {
        let fps = max_fps.clamp(5, 10) as u64;
        Duration::from_micros(1_000_000 / fps)
    } else {
        Duration::from_secs(1)
    }
}

#[cfg(test)]
mod tests {
    use super::{compute_frame_interval, should_refresh_controls_backdrop};
    use std::time::Duration;

    #[test]
    fn backdrop_refresh_gating_handles_static_live_paused_and_occluded() {
        // Occluded always skips even when dirty or rect changed.
        assert!(!should_refresh_controls_backdrop(
            true,
            true,
            true,
            true,
            true,
            Duration::from_secs(60)
        ));
        // Static steady skips periodic polling entirely.
        assert!(!should_refresh_controls_backdrop(
            false,
            false,
            false,
            true,
            true,
            Duration::from_secs(120)
        ));
        // Static paused still refreshes once on card move or wallpaper change.
        assert!(should_refresh_controls_backdrop(
            false,
            true,
            false,
            false,
            false,
            Duration::from_millis(50)
        ));
        // Live wallpaper paused skips periodic refresh.
        assert!(!should_refresh_controls_backdrop(
            false,
            false,
            true,
            false,
            true,
            Duration::from_secs(60)
        ));
        // Live wallpaper playing refreshes on track change (debounced) or after 15 s.
        assert!(!should_refresh_controls_backdrop(
            false,
            false,
            true,
            true,
            false,
            Duration::from_secs(10)
        ));
        assert!(should_refresh_controls_backdrop(
            false,
            false,
            true,
            true,
            true,
            Duration::from_secs(2)
        ));
        assert!(should_refresh_controls_backdrop(
            false,
            false,
            true,
            true,
            false,
            Duration::from_secs(15)
        ));
    }

    #[test]
    fn compute_frame_interval_adapts_to_motion_lyrics_and_silence() {
        assert_eq!(
            compute_frame_interval(true, 30, false, true, false, false, false),
            Duration::from_millis(16)
        );
        assert_eq!(
            compute_frame_interval(false, 30, true, false, true, false, false),
            Duration::from_micros(1_000_000 / 30)
        );
        assert_eq!(
            compute_frame_interval(false, 30, true, true, false, true, false),
            Duration::from_micros(1_000_000 / 30)
        );
        assert_eq!(
            compute_frame_interval(false, 30, true, true, false, false, true),
            Duration::from_micros(1_000_000 / 15)
        );
        assert_eq!(
            compute_frame_interval(false, 30, true, true, false, false, false),
            Duration::from_micros(1_000_000 / 10)
        );
        assert_eq!(
            compute_frame_interval(false, 30, false, true, false, false, false),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn edit_undo_stack_pushes_deduplicates_pops_and_caps() {
        use super::{EditUndoStack, MAX_EDIT_UNDO_STEPS, WidgetProfile};
        let mut stack = EditUndoStack::default();
        assert_eq!(stack.pop(), None);

        let mut p1 = WidgetProfile::default_cosmic_clarity();
        p1.widgets[0].bounds.x = 0.20;
        let mut p2 = p1.clone();
        p2.widgets[0].bounds.x = 0.40;

        // Deduplicates consecutive identical snapshots.
        stack.push(p1.clone());
        stack.push(p1.clone());
        assert_eq!(stack.len(), 1);

        stack.push(p2.clone());
        assert_eq!(stack.len(), 2);

        // Pops in LIFO order.
        assert_eq!(stack.pop(), Some(p2));
        assert_eq!(stack.pop(), Some(p1));
        assert_eq!(stack.pop(), None);

        // Caps cleanly at MAX_EDIT_UNDO_STEPS.
        for i in 0..(MAX_EDIT_UNDO_STEPS + 15) {
            let mut p = WidgetProfile::default_cosmic_clarity();
            p.widgets[0].bounds.x = i as f32 * 0.01;
            stack.push(p);
        }
        assert_eq!(stack.len(), MAX_EDIT_UNDO_STEPS);
        let newest = stack.pop().unwrap();
        assert!((newest.widgets[0].bounds.x - (MAX_EDIT_UNDO_STEPS + 14) as f32 * 0.01).abs() < 1e-5);

        stack.clear();
        assert_eq!(stack.len(), 0);
        assert_eq!(stack.pop(), None);
    }

    #[test]
    fn seek_scrub_tracker_throttles_drag_and_commits_release() {
        use super::{SCRUB_MIN_DELTA_MS, SCRUB_MIN_INTERVAL, SeekScrubTracker};
        use std::time::{Duration, Instant};

        let mut scrub = SeekScrubTracker::default();
        assert!(!scrub.is_active());

        let t0 = Instant::now();
        assert_eq!(scrub.begin(10_000, t0), 10_000);
        assert!(scrub.is_active());

        // Rapid move inside throttle window updates preview without sending a seek.
        let (preview_changed, send_opt) = scrub.update(12_000, t0 + Duration::from_millis(50));
        assert!(preview_changed);
        assert_eq!(send_opt, None);

        // Move after interval with tiny delta (< SCRUB_MIN_DELTA_MS) still skips seek.
        let t1 = t0 + SCRUB_MIN_INTERVAL + Duration::from_millis(10);
        let (preview_changed, send_opt) = scrub.update(10_000 + SCRUB_MIN_DELTA_MS - 1, t1);
        assert!(preview_changed);
        assert_eq!(send_opt, None);

        // Move after interval with large delta sends live seek.
        let (preview_changed, send_opt) = scrub.update(15_000, t1);
        assert!(preview_changed);
        assert_eq!(send_opt, Some(15_000));

        // Release at a different timestamp commits the exact drop position.
        assert_eq!(scrub.finish(15_120), Some(15_120));
        assert!(!scrub.is_active());

        // Releasing at the exact last-sent timestamp avoids a duplicate seek.
        scrub.begin(20_000, t1);
        assert_eq!(scrub.finish(20_000), None);
        assert!(!scrub.is_active());
    }
}
