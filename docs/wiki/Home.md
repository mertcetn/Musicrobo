# Musicrobo Wiki

Musicrobo is a low-GPU native desktop audio visualizer and synced kinetic lyrics widget engine. Currently implemented and supported on **Windows 10 (Build 20348+) / Windows 11 (24H2+ / 26H2)**. *(Linux, macOS, and Android support are planned in future roadmap phases.)*

## Implemented Capabilities (Windows)

- **Wallpaper-Layer Rendering:** Renders directly behind desktop icons (`SHELLDLL_DefView`) and above your existing wallpaper via per-widget DirectComposition swapchains (`wgpu` DX12).
- **On-Demand Control Center (`musicrobo-studio`):** Configure monitors, audio sources, SVG shapes, flexible bar styles, custom user presets, and Style Scripts; exits completely when closed for zero idle memory overhead.
- **Process-Specific Audio & SMTC Tracking:** Tracks active Windows SMTC sessions (`Title`, `Artist`, `Thumbnail` album art palette, timeline extrapolation) and captures per-process audio via WASAPI Process Loopback.
- **Synced Kinetic Lyrics:** Fetches `.elrc` / `.lrc` from LRCLIB, shapes multi-word typographic hierarchies, renders crisp MSDF text (`2048x2048` GPU atlas), and supports per-word / per-character CSS-like scripting.

## Shortcuts & Interaction

- **`Ctrl + Shift + E`** (or tray **Toggle Edit Mode**): Lifts widgets above desktop icons so you can drag, corner-resize, snap to grid/center axes, or adjust lyrics timing.
- **`[` / `]`** or **`Left` / `Right`** (in Edit Mode): Adjusts `lyrics_offset_ms` in `100 ms` steps.
- **`Esc`** or **`Ctrl + Shift + E`**: Locks widgets back onto the desktop wallpaper layer.

## Documentation Pages

- **[Style Script Reference](Style-Script-Reference)** — Complete syntax, exact color formats, ranges, units, defaults, functions, variables, and ready-to-use recipes for **Kinetic Lyrics** and **Visualizer Bars**.
- **[Custom Shapes and SVG Guide](Custom-Shapes-and-SVG-Guide)** — Authoring Bezier splines and `.svg` contours, tuning bar geometry, and keeping GPU usage under control.
