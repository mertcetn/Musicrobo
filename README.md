# Musicrobo

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)
[![Platform: Windows 10/11](https://img.shields.io/badge/platform-Windows%2010%2F11-0078D6.svg)](#platform-support)
[![Built with Rust & Tauri v2](https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-orange.svg)](#project-structure)

**Musicrobo** is a low-overhead desktop music visualizer, kinetic lyrics display, playback controller, and clock overlay rendered directly behind your Windows desktop icons using `wgpu` (DirectX 12) and DirectComposition.

---

## Features

- **Desktop-Layered Modular Widgets**
  - Attaches inside `Progman`/`WorkerW` behind desktop icons and above static or live wallpapers (such as Wallpaper Engine, Lively, or `frame-rust`).
  - Supports multi-monitor targeting with a first-launch monitor picker when multiple displays are detected.
  - Press `Ctrl+Shift+E` to enter **Edit Mode** to drag, resize, and snap widgets to a 16 px grid, monitor center axes, or peer-widget edges/centers.

- **Audio-Reactive Visualizer (`shape.wgsl`, `radial.wgsl`)**
  - Captures audio per player process via WASAPI Process Loopback (auto-following the active Windows SMTC session, system default output, or a pinned process).
  - Built-in shapes (`RadialCircle`, `LinearWave`, `StarPolygon`, `Heart`, `Hexagon`) plus custom Bezier curves and full SVG documents (`kurbo` / `usvg` / `resvg`).
  - Variable bar counts (`16..128`), 6 bar styles (`Capsule`, `Sharp`, `Dots`, `Needle`, `Ribbon`, and smooth monotone bell-curve `Curve`), and `Outward` / `Inward` / `Mirror` directions.
  - Scriptable per-bar styling via the built-in Style Script engine.

- **Kinetic Lyrics (`musicrobo-lyrics`, `lyrics.wgsl`)**
  - Fetches word-synced lyrics from [`lrcmux.dev`](https://lrcmux.dev) as the primary source with automatic fallback to [`LRCLIB`](https://lrclib.net) (plus `429` `Retry-After` cooldown handling and `v4` disk cache under `%APPDATA%\Musicrobo\lyrics_cache\`).
  - Parses `.lrc`, `.elrc`, and `.ttml`, with an optional local sidecar hook (`%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe`) for plain-lyrics alignment.
  - Renders crisp MSDF typography (`fdsm` + `cosmic-text`) with background glyph pre-warming, hollow/border outlines, shadows, glow, gradients, per-word/per-character Style Script rules, and BiDi/CJK support.

- **Frosted-Glass Playback Controls**
  - Responsive card that automatically collapses into a single-row compact pill when resized narrow or short.
  - `System`, `Light`, and `Dark` themes, custom HEX or wallpaper-extracted accent color, and `#RRGGBBAA` background tint/alpha.
  - Event-driven wallpaper backdrop capture: refreshes once on startup, wallpaper change (`WM_SETTINGCHANGE` / `SPI_SETDESKWALLPAPER`), or widget move on static wallpapers; probes cheaply every 4 s for live wallpapers and refreshes at most every 15 s or on track change while playing.

- **Customizable Clock Widget**
  - Displays local `HH:MM` time via the shared MSDF GPU pipeline with configurable font size and full Style Script support.

- **On-Demand Studio Control Center (`musicrobo-studio`)**
  - Built with Tauri v2 + React/TypeScript over WebView2. Exits completely when closed for zero idle memory overhead.
  - Unified preset library (with built-in `Cosmic Clarity`, `Minimal Wave`, and `Clock Circle`, plus favorites, save, rename, delete, and restore defaults).
  - Live syntax-checked Style Script editor, HEX/HEXA color pickers, SVG GPU complexity warnings, monitor targeting, and audio source selector.

- **Low-GPU Design**
  - Locked Mode uses per-widget `IDCompositionVisual` child swapchains with dirty-signature skipping (`1/255`-quantized Visualizer `bands`/`rms`/`spin` comparison).
  - Motion-aware `ControlFlow::WaitUntil` FPS capping (`5–60` FPS during active audio/lyrics, dropping to `15` FPS for spin-only album art, `10` FPS fallback for silent/steady playback, and `1` FPS when paused/silent).
  - Pauses rendering and backdrop capture automatically when a maximized or fullscreen window covers the target monitor.

---

## Platform Support

| Platform | Status |
| --- | --- |
| Windows 10 (Build 20348+) / Windows 11 | **Supported** (active development; primary target) |
| Linux | Not yet supported (planned) |
| macOS | Not yet supported (planned) |
| Android | Not yet supported (planned) |

---

## Quick Start

### Prerequisites

- **Rust** toolchain (edition 2024) with the **MSVC** target and Visual Studio Build Tools (`C++`)
- **Node.js** (with `npm`) for building the Studio UI
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11 and modern Windows 10)

### Build and Run

```powershell
# 1. Build the Studio UI frontend
npm --prefix apps/studio-ui run build

# 2. Build the desktop daemon and Studio app
cargo build --bin musicrobo-daemon --bin musicrobo-studio --offline

# 3. Start the desktop overlay daemon
.\target\debug\musicrobo-daemon.exe
```

*(Omit `--offline` on the first build so Cargo can download dependencies.)*

To open **Musicrobo Studio**, right-click the Musicrobo icon in the Windows system tray and choose **Open Musicrobo Studio...**.

### Verify & Test

```powershell
npm --prefix apps/studio-ui run build
cargo clippy --workspace -- -D warnings
cargo test --workspace
```

---

## Controls & Shortcuts

| Shortcut / Action | Effect |
| --- | --- |
| `Ctrl+Shift+E` | Toggle **Edit Mode** (drag, resize, and snap widgets) |
| `Esc` (in Edit Mode) | Exit Edit Mode and lock widgets behind desktop icons |
| `[` / `]` or `Left` / `Right` (in Edit Mode) | Adjust `lyrics_offset_ms` in 100 ms steps |
| Mouse wheel (in Edit Mode) | Adjust visualizer sensitivity |
| System tray icon | Open Studio, toggle Edit Mode, Play/Pause, Next/Previous track, Reset Layout, Exit |

---

## Project Structure

```text
crates/
  musicrobo-core       Widget profiles, Style Script evaluator, SVG complexity analyzer, layout snapping
  musicrobo-platform   Win32 desktop layering, multi-monitor helpers, tray icon, global hotkey, occlusion
  musicrobo-audio      WASAPI Process Loopback capture and 64-band FFT DSP
  musicrobo-media      Windows SMTC session reader, thumbnails, transport commands, playback clock
  musicrobo-lyrics     lrcmux + LRCLIB fallback clients, LRC/ELRC/TTML parsers, v4 cache, phrase planner
  musicrobo-render     Single-device wgpu DX12 renderer, WGSL shaders, MSDF atlas, backdrop blur
  musicrobo-daemon     Background desktop widget daemon and hot-reload loop
  musicrobo-poc        Diagnostic CLI for platform, SMTC, audio, and overlay probes
apps/
  studio-ui            On-demand Tauri v2 + React/TypeScript Control Center
docs/
  architecture.md      Architecture overview and runtime data flows
  wiki/                User guides and Style Script reference
```

---

## Documentation

- [Architecture Overview](docs/architecture.md)
- [Documentation Wiki Home](docs/wiki/Home.md)
- [Style Script Reference](docs/wiki/Style-Script-Reference.md)
- [Custom Shapes & SVG Guide](docs/wiki/Custom-Shapes-and-SVG-Guide.md)

---

## Contributing & Community

- Please review our [Code of Conduct](CODE_OF_CONDUCT.md) before participating.
- Use the issue and pull request templates in `.github/` when reporting bugs, requesting features, or submitting patches.
- Report security vulnerabilities privately following [SECURITY.md](SECURITY.md).

---

## License

Musicrobo is dual-licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- **MIT License** ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
