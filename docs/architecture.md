# Musicrobo Architecture

> This document reflects the **implemented** architecture in the repository. Planned future phases are outlined in [PROJECT_PLAN.md](PROJECT_PLAN.md) and are not marked as supported until implemented and verified.

## Implemented System (Phase 0–3 on Windows)

Musicrobo runs as a lightweight native desktop widget daemon on Windows 10 (Build 20348+) and Windows 11 (24H2+ / 26H2), rendering transparently behind desktop icons and above the user's existing wallpaper, paired with an on-demand Tauri v2 Control Center (`musicrobo-studio`).

### Workspace Crate Graph

```text
musicrobo-daemon (desktop widget daemon: tray, Edit Mode, profile hot-reload, media/audio/lyrics workers)
├── musicrobo-core      (WidgetProfile JSON, style_script CSS-like rule engine, svg_analyze GPU complexity check, user presets, Edit Mode hit-testing & snapping)
├── musicrobo-platform  (Win32 Progman/SHELLDLL_DefView layering, Edit Mode raise/lower, tray + Open Studio + Ctrl+Shift+E, process enumeration, fullscreen check)
├── musicrobo-audio     (WASAPI Process Loopback + Hann-windowed 64-band realfft DSP)
├── musicrobo-media     (Windows SMTC session reader, thumbnail bytes, transport commands, monotonic clock & timeline extrapolator)
├── musicrobo-lyrics    (lrcmux + LRCLIB fallback HTTP clients, LRC/ELRC/TTML parsers, v4 disk cache, editorial phrase planner, optional sidecar hook)
└── musicrobo-render    (Single-device wgpu DX12 renderer: radial.wgsl + shape.wgsl via kurbo/usvg/resvg, album palette, cosmic-text UI, background-baked fdsm MSDF lyrics)

musicrobo-studio (apps/studio-ui: on-demand Tauri v2 + React/TypeScript Control Center & Bezier/SVG Shape Studio)
├── musicrobo-core
├── musicrobo-media
└── musicrobo-platform

musicrobo-poc (diagnostic CLI & Phase 0 validation runner: inspect, probe-smtc, probe-audio, overlay)
```

### Key Runtime Data Flows

1. **Desktop Layering, Multi-Monitor Targeting & Edit Mode (`musicrobo-platform`):**
   - On startup, `musicrobo-daemon` enumerates displays (`EnumDisplayMonitors` + `GetMonitorInfoW`), attaches its transparent DirectComposition host window (`WS_EX_NOREDIRECTIONBITMAP`) inside `Progman` immediately below `SHELLDLL_DefView` and above the child `WorkerW` bounded to the chosen monitor's exact client coordinates (`ClientToScreen` relative to `Progman`), with `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`.
   - On first launch (when `profile.onboarding_completed` is `false`), `musicrobo-daemon` starts the live desktop overlay immediately on the primary monitor and spawns `musicrobo-studio.exe --onboarding`, opening a live-preview 5-step Setup Wizard (Welcome, Select monitor, FPS & Resolution, Preset selection, and Windows `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` startup toggle) where every step offers a Skip-to-defaults action and previews changes on the desktop immediately. Changing `target_monitor` later in Studio hot-repositions and resizes the live overlay without restarting.
   - Pressing `Ctrl+Shift+E` or choosing **Toggle Edit Mode** from the Win32 system tray temporarily removes `WS_EX_TRANSPARENT` and lifts the canvas above `SHELLDLL_DefView` so widgets can be dragged, resized, snapped to a shared 16 px grid, monitor center axes, and peer-widget edges/centers/dimensions with visible alignment guides, and saved to `%APPDATA%\Musicrobo\profile.json`. While Edit Mode is active, `musicrobo-daemon` publishes live runtime status to `%APPDATA%\Musicrobo\daemon_state.json`, locking Studio edits until `Esc` or `Ctrl+Shift+E` locks the canvas back behind desktop icons, and Studio preserves on-disk `bounds` when saving styles so positions never reset.
2. **Media Tracking & Per-Process Audio (`musicrobo-media`, `musicrobo-audio`):**
   - A background worker polls Windows SMTC every 250 ms, extrapolating playback position locally via `Position + (UtcNow - LastUpdatedTime) * PlaybackRate`.
   - When the active track changes, encoded album art is read from SMTC `Thumbnail`, decoded (`image`), and quantized into primary/secondary accent colors (`palette.rs`).
   - When the active playing `SourceAppUserModelId` changes (under `AutoActiveSmtc`), WASAPI Process Loopback (`ActivateAudioInterfaceAsync` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`) rebinds to the exact root player process tree (`msedge.exe`, `Spotify.exe`, etc.) with `SystemDefaultRender` fallback. Users can also force `SystemDefault` or lock to a specific running `ProcessName` via `profile.audio_source`.
3. **Kinetic Lyrics Pipeline (`musicrobo-lyrics`, `musicrobo-render`):**
   - A dedicated non-blocking lyrics worker normalizes SMTC/YouTube titles (`normalize.rs`), checks `%APPDATA%\Musicrobo\lyrics_cache` (`v4` cache), queries `lrcmux` (`https://api.lrcmux.dev/get`, word-level sync primary with `429` `Retry-After` cooldown) with automatic fallback to `LRCLIB` (`/api/get` then `/api/search`) over `ureq` + `NativeTls`, parses `.lrc`, `.elrc`, and `.ttml` (`roxmltree`), and optionally invokes a user-provided `%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe` forced-alignment sidecar if only plain lyrics exist.
   - `planner.rs` groups each active line into a multi-line editorial hierarchy (`Connector` / `Normal` / `Emphasis` scales and spring-overshoot reveal timings).
   - `msdf.rs` (`cosmic-text` + `fdsm` + `ttf-parser`) caches linear `Rgba8Unorm` MSDF glyph tiles on demand into a `2048x2048` GPU atlas (`MSDF_RANGE_PX = 12.0`, pre-baked in the background when a track loads to prevent first-reveal frame drops), rendered via `lyrics.wgsl` with `fwidth` screen-space anti-aliasing, independent MSDF contour `border`, optional per-character backdrop (`background-color` / `background-transparency`), drop shadow, and glow.
   - In Edit Mode, `[` / `]` (or `Left` / `Right` arrows) adjust `lyrics_offset_ms` in 100 ms steps.
4. **Custom Geometry & Per-Widget DirectComposition GPU Widgets (`musicrobo-render`):**
   - **Visualizer Widget:** Supports classic `RadialCircle` (`radial.wgsl`) plus instanced customizable shapes and bars (`shape.wgsl`) via `kurbo` + `usvg`: variable bar counts (`16..128`), 5 bar shapes (`Capsule`, `Sharp`, `Dots`, `Needle`, `Ribbon`), growth directions (`Outward`, `Inward`, `Mirror`), flexible SVG styling (`contour_thickness`, `rotation_deg`, `Fit`/`Stretch` aspect modes, `pulse_strength`, `preserve_svg_colors`), and per-bar Style Script rules (`hsl`/`hsla`, `rainbow`, `palette`, `bar_t`, `%`, named CSS colors).
   - **Kinetic Lyrics Widget:** Editorial multi-scale MSDF phrase typography synchronized to a monotonic `PlaybackClock`, enhanced by a two-pass shaped word/character reflow pass (preventing inter-word, inter-row, and intra-word glyph overlap across arbitrary `size`, `font-family`, `weight`, `letter-spacing`, and per-character `size` overrides) and the CSS-like Lyrics Style Script engine (`solid`/`neon`/`gradient` MSDF modes, `transparency = 1` + `border` hollow outlines, per-character `background-color`/`background-transparency`/`padding`/`border-radius`, `hsl`/`rainbow`/`palette`, `word_t`/`char_t`, deterministic `randint`/`randfloat`, shadow/blur/rotation/skew/mirror, BiDi RTL row layout, custom fonts/weights/italics/letter-spacing/decorations).
   - **Playback Controls Widget:** Responsive frosted-glass card (automatically morphing into a single-row compact pill when resized narrow or short) with selectable `System` (Windows `AppsUseLightTheme`), `Light`, or `Dark` themes, `Custom HEX` or `Wallpaper`-extracted main accent color, direct custom `Background` `#RRGGBBAA` tint/alpha control, event-driven wallpaper backdrop capture (one-shot `WorkerW` capture on startup, `WM_SETTINGCHANGE` / `SPI_SETDESKWALLPAPER`, or card move for exact multi-monitor/non-Fill/solid-color pixels with `StaticWallpaperCache` fallback; cheap 4 s live-wallpaper window-tree probe without `PrintWindow`; 15 s or track-change refresh only while playing on live wallpapers) with 2-pass separable Gaussian blur (`22 px`) + CSS `saturate(1.5)` or pure translucent live pass-through, `resvg`-rasterized vector transport icons, `cosmic-text` weighted/tracked typography, progress/seek bar, and always-100% native DPI rendering.
   - **Clock Widget:** Local `HH:MM` clock (`GetLocalTime`) rendered via the shared MSDF GPU pipeline (`lyrics.wgsl`) with configurable font size (`clock_font_size`) and full Style Script customization (`clock_style_script`, including per-character rules, hollow outlines, gradients, borders, glow, audio reactivity, and continuous wall-clock `time`).
   - **Low-GPU Guards:** Uses reusable persistent GPU vertex buffers, tight widget-bounded quads (no fullscreen visualizer fragment pass), splits Locked Mode into per-widget `IDCompositionVisual` child swapchains sized strictly to each widget's `compute_widget_surface_rect` bounds with independent dirty-signature skipping (including `1/255`-quantized Visualizer `bands`/`rms`/`spin` frame skipping so visually unchanged audio frames skip GPU draw and DWM present completely, while empty Lyrics visuals detach during breaks, expanding to a single interactive canvas in Edit Mode), supports internal swapchain resolution scaling (`50%`, `75%`, `100%` via `render_scale`) with hardware DirectComposition upscaling, enforces motion-aware `ControlFlow::WaitUntil` FPS capping (`5–60` FPS in steps of 5 during active audio/lyrics, dropping to `15` FPS for spin-only art, `10` FPS fallback for silent/steady playback, and `1` FPS when paused/silent), and pauses rendering/backdrop capture completely when any maximized or fullscreen window covers the target monitor's work area (`is_desktop_monitor_occluded`).
5. **On-Demand Control Center & Hot-Reload (`apps/studio-ui`, `musicrobo-daemon`):**
   - Choosing **Open Musicrobo Studio...** in the Win32 system tray spawns `musicrobo-studio.exe` (Tauri v2 + React/TypeScript over WebView2), which manages a unified preset library (seeding `Cosmic Clarity` and `Minimal Wave` on first launch with save/rename/delete/restore-defaults), custom HEX/HEXA popover color pickers with alpha sliders, flexible SVG/bar styling, pre-flight SVG GPU complexity warnings, live syntax-checked Style Script authoring for Lyrics, Clock, and Visualizer bars, monitor targeting, and WASAPI audio source selection, then exits completely when closed for zero idle memory overhead.
   - `musicrobo-daemon` watches `%APPDATA%\Musicrobo\profile.json` timestamps every 300 ms and hot-reloads layout, shape, palette, lyrics, and audio source updates live without restarting.

## Platform Support Status

- **Windows 10 (Build 20348+) / Windows 11 (24H2+ / 26H2):** Phases 0–3b implemented and unit/clippy verified; Studio visual verification in progress.
- **Linux / macOS / Android:** Not yet implemented or tested (planned in Phases 4–5).
