# Musicrobo Architecture

> This document reflects the **implemented** architecture in the repository. Planned future phases are outlined in [PROJECT_PLAN.md](PROJECT_PLAN.md) and are not marked as supported until implemented and verified.

## Implemented System (Phase 0–2 on Windows)

Musicrobo runs as a lightweight native desktop widget daemon on Windows 10 (Build 20348+) and Windows 11 (24H2+ / 26H2), rendering transparently behind desktop icons and above the user's existing wallpaper.

### Workspace Crate Graph

```text
musicrobo-daemon (desktop widget daemon: tray, Edit Mode, media/audio/lyrics workers, event loop)
├── musicrobo-core      (WidgetProfile JSON persistence, NormalizedRect, Edit Mode hit-testing & snapping)
├── musicrobo-platform  (Win32 Progman/SHELLDLL_DefView layering, Edit Mode raise/lower, tray + Ctrl+Shift+E, fullscreen check)
├── musicrobo-audio     (WASAPI Process Loopback + Hann-windowed 64-band realfft DSP)
├── musicrobo-media     (Windows SMTC session reader, thumbnail bytes, transport commands, timeline extrapolator)
├── musicrobo-lyrics    (LRCLIB HTTP client, LRC/ELRC/TTML parsers, disk cache, editorial phrase planner, optional sidecar hook)
└── musicrobo-render    (Single-device wgpu DX12 DxgiFromVisual renderer, album palette extractor, cosmic-text UI + fdsm MSDF kinetic lyrics)

musicrobo-poc (diagnostic CLI & Phase 0 validation runner: inspect, probe-smtc, probe-audio, overlay)
```

### Key Runtime Data Flows

1. **Desktop Layering & Edit Mode (`musicrobo-platform`):**
   - On startup, `musicrobo-daemon` attaches its single transparent `wgpu` window inside `Progman` immediately below `SHELLDLL_DefView` and above the child `WorkerW`, with `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`.
   - Pressing `Ctrl+Shift+E` or choosing **Toggle Edit Mode** from the Win32 system tray temporarily removes `WS_EX_TRANSPARENT` and lifts the canvas above `SHELLDLL_DefView` so widgets can be dragged, resized, snapped to a 16 px grid / center axes, and saved to `%APPDATA%\Musicrobo\profile.json`. Pressing `Esc` or `Ctrl+Shift+E` locks the canvas back behind desktop icons.
2. **Media Tracking & Per-Process Audio (`musicrobo-media`, `musicrobo-audio`):**
   - A background worker polls Windows SMTC every 250 ms, extrapolating playback position locally via `Position + (UtcNow - LastUpdatedTime) * PlaybackRate`.
   - When the active track changes, encoded album art is read from SMTC `Thumbnail`, decoded (`image`), and quantized into primary/secondary accent colors (`palette.rs`).
   - When the active playing `SourceAppUserModelId` changes, WASAPI Process Loopback (`ActivateAudioInterfaceAsync` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`) rebinds to the exact root player process tree (`msedge.exe`, `Spotify.exe`, etc.) with `SystemDefaultRender` fallback.
3. **Kinetic Lyrics Pipeline (`musicrobo-lyrics`, `musicrobo-render`):**
   - A dedicated non-blocking lyrics worker normalizes SMTC/YouTube titles (`normalize.rs`), checks `%APPDATA%\Musicrobo\lyrics_cache`, queries LRCLIB (`/api/get` then `/api/search` over `ureq` + `NativeTls`), parses `.lrc`, `.elrc`, and `.ttml` (`roxmltree`), and optionally invokes a user-provided `%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe` forced-alignment sidecar if only plain lyrics exist.
   - `planner.rs` groups each active line into a multi-line editorial hierarchy (`Connector` / `Normal` / `Emphasis` scales and spring-overshoot reveal timings).
   - `msdf.rs` (`cosmic-text` + `fdsm` + `ttf-parser`) caches linear `Rgba8Unorm` MSDF glyph tiles on demand into a `1024x1024` GPU atlas, rendered via `lyrics.wgsl` with `fwidth` screen-space anti-aliasing, drop shadow, and beat-reactive glow.
   - In Edit Mode, `[` / `]` (or `Left` / `Right` arrows) adjust `lyrics_offset_ms` in 100 ms steps.
4. **Single-Surface GPU Widgets & Low-GPU Pacing (`musicrobo-render`):**
   - **Visualizer Widget:** 64-band radial spectrum + analytic SDF glow + circular spinning album art core tinted dynamically by the album palette.
   - **Kinetic Lyrics Widget:** Editorial multi-scale MSDF phrase typography synchronized to extrapolated SMTC playback time.
   - **Playback Controls Widget:** Frosted-glass card with `cosmic-text` track title/timer, progress/seek bar, and SDF Play/Pause/Next/Prev buttons.
   - **Clock Widget:** Minimal `HH:MM` local clock (`GetLocalTime`).
   - **Low-GPU Guards:** Pauses rendering when a foreground app covers the monitor (`is_foreground_fullscreen`), and drops to 1 FPS clock-only wakeups when paused/silent.

## Platform Support Status

- **Windows 10 (Build 20348+) / Windows 11 (24H2+ / 26H2):** Phase 0 & Phase 1 verified; Phase 2 Kinetic Lyrics Engine implemented and pending user visual verification on live playback.
- **Linux / macOS / Android:** Not yet implemented or tested (planned in Phases 4–5).
