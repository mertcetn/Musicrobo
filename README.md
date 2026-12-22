<p align="center">
  <img src="docs/assets/icon.svg" alt="Musicrobo Logo" width="88" height="88" />
</p>

<h1 align="center">Musicrobo</h1>

<p align="center">
  A lightweight, <strong>highly customizable</strong> desktop music visualizer, kinetic lyrics display, playback controller, and clock overlay rendered directly behind your Windows desktop icons.
</p>

<p align="center">
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0" /></a>
  <a href="#platform-support"><img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078D6.svg" alt="Platform: Windows 10 / 11" /></a>
</p>

<p align="center">
  <img src="docs/assets/showcase1.png" alt="Musicrobo desktop showcase" width="900" />
</p>

---

## Features

| Feature | Description |
| --- | --- |
| **Desktop-Layered Widgets** | Renders behind desktop icons and above static or live wallpapers with multi-monitor targeting and interactive **Edit Mode** (`Ctrl+Shift+E`) snapping to a grid, center axes, and other widgets. |
| **Audio-Reactive Visualizer** | Tracks audio per player app (auto-following active media, system output, or a pinned process) with SVG-based built-in templates, custom Bezier paths, and `.svg` import. Includes 6 bar styles (`Capsule`, `Sharp`, `Dots`, `Needle`, `Ribbon`, and smooth `Curve`), `Outward` / `Inward` / `Mirror` growth, and per-bar Style Scripts. |
| **Kinetic Lyrics** | Fetches word-synced lyrics from [`lrcmux.dev`](https://lrcmux.dev) and [`LRCLIB`](https://lrclib.net) with selectable provider mode (`Auto`, `LrcMux`, or `LRCLIB`), local caching, crisp scalable text, hollow/border outlines, shadows, glow, gradients, BiDi/CJK support, and per-word or per-character Style Scripts. |
| **Frosted-Glass Playback Controls** | Responsive media card that automatically compacts into a single-row pill when resized smaller. Supports `System`, `Light`, and `Dark` themes, custom HEX or wallpaper-matched accent color, `#RRGGBBAA` background tint/alpha, and blurred wallpaper backdrop. |
| **Customizable Clock** | Local `HH:MM` clock widget with adjustable size and full Style Script customization (hollow outlines, gradients, glow, borders, audio reactivity, and per-character styling). |
| **On-Demand Studio Console** | Separate control center for presets, favorites, live syntax-checked Style Scripts, color pickers, SVG GPU-impact warnings, monitor selection, and audio source settings. Closes completely when idle for zero background memory overhead. |
| **Low-GPU Design** | Per-widget surfaces with frame-skipping for visually unchanged frames, motion-aware FPS capping (`5–60` FPS), resolution scaling (`50%` / `75%` / `100%`), automatic pause when covered by a fullscreen or maximized window, and event-driven static wallpaper captures. |

---

## Highly Customizable

Almost every visual detail in Musicrobo can be tailored without touching source code:

- **Style Script Engine:** Write rule-based scripts for lyrics, clock, and visualizer bars with conditional logic (`if` / `else`), colors (`#hex`, `rgb`, `hsl`, `rainbow()`, `palette()`, `album_primary`, `album_secondary`, `wallpaper-primary`, `reverse()`), hollow outlines, glow, shadows, gradients, rotations, and animations.
- **Unified SVG & Bezier Shape Studio:** Built-in shapes (`Radial circle`, `Linear wave`, `Star`, `Heart`, `Hexagon`) use editable `<svg>` templates—sculpt Bezier paths directly, tweak thickness/rotation/scale/aspect, or drop in your own `.svg` files with live GPU-impact warnings.
- **Interactive Desktop Edit Mode:** Drag, resize, and snap widgets directly on your desktop with grid guides and `Ctrl+Z` undo.
- **Presets & Favorites:** Save, rename, favorite, and switch complete desktop setups in one click; built-in presets (`Cosmic Clarity`, `Minimal Wave`, `Clock Circle`) use the exact same customization system as your own.
- **Theme & Glass Controls:** Choose `System`, `Light`, or `Dark` themes, custom HEX or wallpaper-matched accents, and `#RRGGBBAA` background tint/opacity.

<p align="center">
  <img src="docs/assets/showcase2.png" alt="Musicrobo interactive Edit Mode with grid snapping and Minimal Wave visualizer" width="900" />
  <br />
  <sub><em>Interactive Edit Mode with grid snapping, Minimal Wave visualizer, kinetic lyrics, clock, and frosted-glass playback controls.</em></sub>
</p>

<p align="center">
  <img src="docs/assets/showcase3.png" alt="Musicrobo Studio Style Scripts editor with live syntax validation" width="900" />
  <br />
  <sub><em>Musicrobo Studio Style Scripts editor with live syntax validation, quick examples, and built-in reference.</em></sub>
</p>

---

## Live Wallpaper Compatible

Musicrobo renders **behind your desktop icons and above your wallpaper**, so you can use it with your favorite live wallpaper apps (such as Wallpaper Engine, Lively Wallpaper, and similar tools).

> **Looking for a lightweight live wallpaper engine?**
> Check out **[frame-rust](https://github.com/aliumutidiz/frame-rust)** — a lightweight Windows 10/11 live wallpaper engine in Rust that supports Wallpaper Engine scenes, Live2D (Cubism 3/4/5), video, web & apps with low RAM/GPU usage.

---

## Platform Support

| Platform | Status |
| --- | --- |
| Windows 10 / 11 | Supported (active development) |
| Linux | Not yet supported (planned) |
| macOS | Not yet supported (planned) |
| Android | Not yet supported (planned) |

---

## Quick Start

### Download & Install (Windows)

Each GitHub Release ships two builds of the single `musicrobo.exe` binary:

- **Installer (`musicrobo-*-windows-x64-setup.exe`):** Standard Windows setup with Start Menu shortcuts, optional desktop shortcut, and clean uninstall. User data is stored under `%APPDATA%\Musicrobo`.
- **Portable (`musicrobo-*-windows-x64-portable.zip`):** Extract anywhere and run `musicrobo.exe`. A `portable` marker file is included so **all** settings, presets, lyrics cache, daemon state, optional aligner sidecar, and WebView2 data stay inside `.\data\` next to `musicrobo.exe`.

### Prerequisites

- **Rust** toolchain with the **MSVC** target and Visual Studio Build Tools (C++)
- **Node.js** (with `npm`) for the Studio UI
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11 and modern Windows 10)

### Build and Run

```powershell
# 1. Build the Studio UI frontend
npm --prefix apps/studio-ui run build

# 2. Build the unified Musicrobo executable
cargo build --bin musicrobo

# 3. Launch Musicrobo (double-click again while running to open Studio)
.\target\debug\musicrobo.exe
```

Right-click the **Musicrobo** icon in the Windows system tray and select **Open Musicrobo Studio...** to customize widgets, presets, and Style Scripts.

---

## Controls & Shortcuts

| Shortcut / Action | Effect |
| --- | --- |
| `Ctrl+Shift+E` (or double-click tray icon) | Toggle **Edit Mode** (drag, resize, and snap widgets) |
| `Ctrl+Z` (in Edit Mode) | Undo the last widget move, resize, or adjustment |
| `Esc` (in Edit Mode) | Exit Edit Mode and lock widgets behind desktop icons |
| `[` / `]` or `Left` / `Right` (in Edit Mode) | Adjust lyrics timing offset in 100 ms steps |
| Mouse wheel (in Edit Mode) | Adjust visualizer sensitivity |
| System tray icon | Open Studio, toggle Edit Mode, Play/Pause, Next/Previous track, Reset Layout, Exit |

---

## Known Limitations

- **Windows only (for now):** Linux, macOS, and Android support are not yet implemented.
- **Lyrics availability & sync accuracy:** Word-level timing and coverage depend on upstream providers (`lrcmux.dev` and `LRCLIB`). Noisy video titles or live versions may occasionally mismatch or need a manual offset adjustment in Edit Mode.
- **Live wallpaper backdrop capture:** Some protected or hardware-accelerated live wallpaper surfaces cannot be read directly for the blurred card backdrop and will fall back to translucent glass. On live wallpapers, the blurred backdrop refreshes on track changes or periodically (every 15 s while playing) to avoid excessive GPU/DWM overhead.
- **Pre-1.0 source builds:** Prebuilt installers and automated release artifacts are not yet published; build from source using the steps above.

---

## Documentation

- [Documentation Wiki](docs/wiki/Home.md)
- [Style Script Reference](docs/wiki/Style-Script-Reference.md)
- [Custom Shapes & SVG Guide](docs/wiki/Custom-Shapes-and-SVG-Guide.md)
- [Architecture Overview](docs/architecture.md)

---

## Contributing & Community

- Please review our [Code of Conduct](CODE_OF_CONDUCT.md) before contributing.
- Use the issue and pull request templates in `.github/` when reporting bugs or submitting changes.
- Report security vulnerabilities privately via [SECURITY.md](SECURITY.md).

---

## License

Musicrobo is dual-licensed under either of:

- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- **MIT License** ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
