use musicrobo_audio::{AudioCaptureHandle, CaptureSource};
use musicrobo_core::{SnapGuides, WidgetProfile};
use musicrobo_lyrics::{
    default_lyrics_cache_dir, fetch_lyrics_for_track, normalize_track_query,
};
use musicrobo_media::query_smtc_sessions;
use musicrobo_platform::{
    apply_click_through_topmost_test, attach_behind_desktop_icons, find_pids_by_name,
    has_no_redirection_bitmap, inspect_desktop_hierarchy, is_foreground_fullscreen,
};
use musicrobo_render::{SceneRenderState, VisualizerSceneRenderer};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Inspect,
    ProbeSmtc,
    ProbeAudio,
    ProbeLyrics,
    Overlay,
}

struct CliArgs {
    mode: Mode,
    pid: Option<u32>,
    app_query: Option<String>,
    duration_secs: u64,
    top_test: bool,
    use_layered: bool,
    system_audio: bool,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = std::env::args().skip(1);
    let mut mode = Mode::Inspect;
    let mut pid = None;
    let mut app_query = None;
    let mut duration_secs = 8u64;
    let mut top_test = false;
    let mut use_layered = false;
    let mut system_audio = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mode" => {
                let val = args.next().ok_or("--mode requires a value")?;
                mode = match val.as_str() {
                    "inspect" => Mode::Inspect,
                    "probe-smtc" => Mode::ProbeSmtc,
                    "probe-audio" => Mode::ProbeAudio,
                    "probe-lyrics" => Mode::ProbeLyrics,
                    "overlay" => Mode::Overlay,
                    other => return Err(format!("Unknown mode: {other}")),
                };
            }
            "--pid" => {
                let val = args.next().ok_or("--pid requires a number")?;
                pid = Some(val.parse::<u32>().map_err(|e| format!("Invalid --pid: {e}"))?);
            }
            "--app" => {
                app_query = Some(args.next().ok_or("--app requires a process/app name")?);
            }
            "--seconds" => {
                let val = args.next().ok_or("--seconds requires a number")?;
                duration_secs = val
                    .parse::<u64>()
                    .map_err(|e| format!("Invalid --seconds: {e}"))?;
            }
            "--top-test" => top_test = true,
            "--layered" => use_layered = true,
            "--system-audio" => system_audio = true,
            "--help" | "-h" => {
                println!(
                    "Usage: musicrobo-poc --mode <inspect|probe-smtc|probe-audio|overlay> [--pid N | --app NAME] [--system-audio] [--seconds N] [--top-test] [--layered]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("Unknown argument: {other}")),
        }
    }

    Ok(CliArgs {
        mode,
        pid,
        app_query,
        duration_secs,
        top_test,
        use_layered,
        system_audio,
    })
}

fn main() {
    let cli = match parse_args() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Argument error: {e}");
            std::process::exit(2);
        }
    };

    let code = match cli.mode {
        Mode::Inspect => run_inspect(),
        Mode::ProbeSmtc => run_probe_smtc(cli.duration_secs),
        Mode::ProbeAudio => run_probe_audio(&cli),
        Mode::ProbeLyrics => run_probe_lyrics(),
        Mode::Overlay => run_overlay(&cli),
    };

    if let Err(e) = code {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run_inspect() -> Result<(), String> {
    let hierarchy = inspect_desktop_hierarchy()?;
    println!("=== Desktop Window Hierarchy ===");
    println!(
        "Progman: 0x{:X} (ex_style=0x{:08X}, WS_EX_NOREDIRECTIONBITMAP={})",
        hierarchy.progman,
        hierarchy.progman_ex_style,
        has_no_redirection_bitmap(hierarchy.progman_ex_style)
    );
    println!("Raised Desktop (Win11 24H2+): {}", hierarchy.is_raised_desktop);
    println!(
        "SHELLDLL_DefView: {:?} (parent={:?}, ex_style={:?})",
        hierarchy.shelldll_defview.map(|h| format!("0x{h:X}")),
        hierarchy.shelldll_parent.map(|h| format!("0x{h:X}")),
        hierarchy.shelldll_ex_style.map(|s| format!("0x{s:08X}")),
    );
    println!(
        "Child WorkerW (under Progman): {:?}",
        hierarchy.child_workerw.map(|h| format!("0x{h:X}"))
    );
    println!(
        "Legacy Sibling WorkerW: {:?}",
        hierarchy.legacy_sibling_workerw.map(|h| format!("0x{h:X}"))
    );

    println!("\n=== Active Windows SMTC Sessions ===");
    match query_smtc_sessions() {
        Ok(sessions) if sessions.is_empty() => println!("(No active SMTC sessions)"),
        Ok(sessions) => {
            for s in sessions {
                let pids = find_pids_by_name(&s.app_id).unwrap_or_default();
                println!(
                    "- [{}] {} — {} | playing={} | pos={}/{} ms (staleness={} ms) | matching_pids={:?}",
                    s.app_id,
                    s.artist,
                    s.title,
                    s.is_playing,
                    s.extrapolated_position_ms,
                    s.duration_ms,
                    s.timeline_staleness_ms,
                    pids
                );
            }
        }
        Err(e) => println!("SMTC error: {e}"),
    }

    Ok(())
}

fn run_probe_lyrics() -> Result<(), String> {
    let sessions = query_smtc_sessions()?;
    let active = sessions
        .iter()
        .find(|s| s.is_playing)
        .or(sessions.first())
        .ok_or("No active SMTC session found")?;

    println!(
        "SMTC Session: app={} | artist='{}' | title='{}' | album='{}' | duration_ms={}",
        active.app_id, active.artist, active.title, active.album, active.duration_ms
    );
    let q = normalize_track_query(&active.artist, &active.title, &active.album, active.duration_ms);
    println!("Normalized Query: {q:?}");

    let cache_dir = default_lyrics_cache_dir();
    println!("Cache dir: {}", cache_dir.display());
    match fetch_lyrics_for_track(
        &active.artist,
        &active.title,
        &active.album,
        active.duration_ms,
        &cache_dir,
        None,
    ) {
        Ok(Some(track)) => {
            println!(
                "SUCCESS: source={:?}, synced={}, lines={}",
                track.source,
                track.is_synced,
                track.lines.len()
            );
            for line in track.lines.iter().take(5) {
                println!(
                    "  [{}..{}] {} (words={})",
                    line.start_ms,
                    line.end_ms,
                    line.text,
                    line.words.len()
                );
            }
        }
        Ok(None) => println!("NOT FOUND: LRCLIB returned no matching lyrics."),
        Err(e) => println!("FETCH ERROR: {e}"),
    }
    Ok(())
}

fn run_probe_smtc(duration_secs: u64) -> Result<(), String> {
    println!("=== Probing SMTC Timeline for {duration_secs}s ===");
    let start = Instant::now();
    let mut last_ticks = None;

    while start.elapsed() < Duration::from_secs(duration_secs) {
        match query_smtc_sessions() {
            Ok(sessions) if !sessions.is_empty() => {
                let s = &sessions[0];
                let changed = last_ticks != Some(s.last_updated_win_ticks);
                last_ticks = Some(s.last_updated_win_ticks);
                println!(
                    "t={:5.2}s | [{}] {} - {} | playing={} | raw={}ms | extrap={}ms | staleness={}ms | updated={}",
                    start.elapsed().as_secs_f32(),
                    s.app_id,
                    s.artist,
                    s.title,
                    s.is_playing,
                    s.raw_position_ms,
                    s.extrapolated_position_ms,
                    s.timeline_staleness_ms,
                    changed
                );
            }
            Ok(_) => println!("t={:5.2}s | No SMTC session", start.elapsed().as_secs_f32()),
            Err(e) => println!("t={:5.2}s | Error: {e}", start.elapsed().as_secs_f32()),
        }
        thread::sleep(Duration::from_millis(250));
    }

    Ok(())
}

fn resolve_capture_source(cli: &CliArgs) -> Result<CaptureSource, String> {
    if cli.system_audio {
        return Ok(CaptureSource::SystemDefaultRender);
    }
    if let Some(pid) = cli.pid {
        return Ok(CaptureSource::ProcessTree(pid));
    }
    if let Some(app) = &cli.app_query {
        let pids = find_pids_by_name(app)?;
        if let Some((pid, exe)) = pids.first() {
            println!("Resolved '--app {app}' -> {exe} (PID {pid})");
            return Ok(CaptureSource::ProcessTree(*pid));
        }
        return Err(format!("No running process matched '--app {app}'"));
    }

    // Try auto-binding to the active SMTC session's app PID.
    if let Ok(sessions) = query_smtc_sessions()
        && let Some(active) = sessions.iter().find(|s| s.is_playing).or(sessions.first())
    {
        let pids = find_pids_by_name(&active.app_id).unwrap_or_default();
        if let Some((pid, exe)) = pids.first() {
            println!(
                "Auto-resolved SMTC session '{}' -> {exe} (PID {pid})",
                active.app_id
            );
            return Ok(CaptureSource::ProcessTree(*pid));
        }
    }

    println!("No target PID or active SMTC process found; falling back to SystemDefaultRender.");
    Ok(CaptureSource::SystemDefaultRender)
}

fn run_probe_audio(cli: &CliArgs) -> Result<(), String> {
    let source = resolve_capture_source(cli)?;
    println!("Starting WASAPI capture ({source:?}) for {}s...", cli.duration_secs);
    let capture = AudioCaptureHandle::start(source)?;
    let start = Instant::now();

    while start.elapsed() < Duration::from_secs(cli.duration_secs) {
        let snap = capture.snapshot();
        let bars: String = snap
            .bands
            .iter()
            .step_by(2)
            .map(|&v| match (v * 8.0) as usize {
                0 => ' ',
                1 => '.',
                2 => ':',
                3 => '-',
                4 => '=',
                5 => '+',
                6 => '*',
                7 => '#',
                _ => '@',
            })
            .collect();
        println!(
            "t={:5.2}s | frames={:<8} | rms={:.4} | silent={:<5} | [{}]",
            start.elapsed().as_secs_f32(),
            snap.frames_captured,
            snap.rms,
            snap.is_silent,
            bars
        );
        thread::sleep(Duration::from_millis(120));
    }

    Ok(())
}

struct OverlayApp {
    cli: CliArgs,
    window: Option<Arc<Window>>,
    renderer: Option<VisualizerSceneRenderer>,
    profile: WidgetProfile,
    capture: AudioCaptureHandle,
    start_time: Instant,
    last_fullscreen_check: Instant,
    last_idle_draw: Instant,
    is_occluded: bool,
    self_pid: u32,
}

impl ApplicationHandler for OverlayApp {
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

        let attrs = WindowAttributes::default()
            .with_title("Musicrobo Phase 0 PoC")
            .with_decorations(false)
            .with_transparent(true)
            .with_inner_size(size)
            .with_position(winit::dpi::PhysicalPosition::new(0, 0));

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create overlay window"),
        );

        let renderer = VisualizerSceneRenderer::new(Arc::clone(&window))
            .expect("Failed to initialize wgpu DxgiFromVisual renderer");
        println!(
            "Initialized wgpu backend={:?}, alpha_mode={:?}",
            renderer.backend(),
            renderer.alpha_mode()
        );

        if self.cli.top_test {
            apply_click_through_topmost_test(&window)
                .expect("Failed to apply click-through flags");
            println!("Running in --top-test mode (not parented to Progman).");
        } else {
            let att = attach_behind_desktop_icons(&window, self.cli.use_layered)
                .expect("Failed to attach overlay behind desktop icons");
            println!(
                "Attached behind desktop icons! raised_desktop={}, progman=0x{:X}, defview={:?}",
                att.is_raised_desktop,
                att.progman_hwnd,
                att.shelldll_defview.map(|h| format!("0x{h:X}"))
            );
        }

        self.window = Some(window);
        self.renderer = Some(renderer);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                if self.last_fullscreen_check.elapsed() >= Duration::from_millis(250) {
                    self.is_occluded = is_foreground_fullscreen(self.self_pid, None);
                    self.last_fullscreen_check = Instant::now();
                }

                if !self.is_occluded
                    && let Some(renderer) = &mut self.renderer
                {
                    let snap = self.capture.snapshot();
                    let t = self.start_time.elapsed().as_secs_f32();
                    let scene = SceneRenderState {
                        profile: &self.profile,
                        bands: &snap.bands,
                        rms: snap.rms,
                        is_playing: !snap.is_silent,
                        track_title: "Phase 0 PoC",
                        track_artist: "Musicrobo",
                        track_source: "Musicrobo",
                        position_ms: 0,
                        duration_ms: 0,
                        timer_text: "00:00 / 00:00",
                        clock_text: "00:00",
                        spin_angle: t * 0.25,
                        edit_mode: false,
                        selected_widget: None,
                        hovered_control: None,
                        snap_guides: SnapGuides::default(),
                        lyrics_track: None,
                        monitor_size: (0.0, 0.0),
                        viewport_origin: (0.0, 0.0),
                        render_scale: 1.0,
                        system_dark_theme: true,
                        wallpaper_accent_rgb: [22.0 / 255.0, 66.0 / 255.0, 208.0 / 255.0],
                    };
                    if let Err(e) = renderer.render(&scene) {
                        eprintln!("Render error: {e}");
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.cli.duration_secs > 0
            && self.start_time.elapsed() >= Duration::from_secs(self.cli.duration_secs)
        {
            event_loop.exit();
            return;
        }

        let snap = self.capture.snapshot();
        if self.is_occluded {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
        } else if snap.is_silent {
            // Low-GPU idle pacing (~2 FPS) so the base ring remains visible during pause/silence.
            if self.last_idle_draw.elapsed() >= Duration::from_millis(500) {
                self.last_idle_draw = Instant::now();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(100),
            ));
        } else {
            event_loop.set_control_flow(ControlFlow::Poll);
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }
}

fn run_overlay(cli: &CliArgs) -> Result<(), String> {
    let source = resolve_capture_source(cli)?;
    let capture = AudioCaptureHandle::start(source)?;
    let event_loop = EventLoop::new().map_err(|e| format!("EventLoop::new failed: {e}"))?;

    let mut app = OverlayApp {
        cli: CliArgs {
            mode: cli.mode,
            pid: cli.pid,
            app_query: cli.app_query.clone(),
            duration_secs: cli.duration_secs,
            top_test: cli.top_test,
            use_layered: cli.use_layered,
            system_audio: cli.system_audio,
        },
        window: None,
        renderer: None,
        profile: WidgetProfile::default_cosmic_clarity(),
        capture,
        start_time: Instant::now(),
        last_fullscreen_check: Instant::now(),
        last_idle_draw: Instant::now() - Duration::from_secs(1),
        is_occluded: false,
        self_pid: std::process::id(),
    };

    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("Event loop failed: {e}"))
}
