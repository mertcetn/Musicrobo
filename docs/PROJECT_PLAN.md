# Musicrobo — Detailed Architecture & Project Plan

> **Goal:** A Windows-first (with Linux, macOS, and future Android Live Wallpaper support), player-agnostic (automatically compatible with Spotify Desktop, browser-based YouTube/YouTube Music, Apple Music, or local players), low-GPU desktop music visualizer and kinetic-lyrics widget application that renders transparently behind desktop icons and above the user's existing wallpaper.

---

## 1. Product Vision & Core Requirements

1. **Desktop Layering:**
   - Renders as a transparent layer **above** the user's existing static or dynamic wallpaper and **behind** desktop icons (`SHELLDLL_DefView`) and normal application windows without replacing the user's wallpaper.
   - Fully **click-through** in locked mode; supports drag-and-drop, resizing, snapping, and custom shape editing in **Edit Mode**.
2. **Modular Widget Architecture:**
   - Every visual element is an independent, customizable widget:
     - **Audio Visualizer Widget:** Radial, linear, waveform, particle, or custom user-drawn / imported SVG/Bezier path spectrum.
     - **Kinetic Lyrics Widget:** Dynamic editorial typography engine where words appear with varying sizes, font weights, positions, and glow effects aligned with rhythm and emphasis rather than flat scrolling lines.
     - **Playback Controls & Progress Widget:** Extensible widgets including play/pause/next/previous controls, duration timer, progress/seek bar, album art, clock/date, and quick status orbs.
3. **Player-Agnostic Universal Compatibility:**
   - Users continue listening in their preferred player or browser (Spotify Desktop, YouTube / YouTube Music in Chrome/Edge/Firefox, Apple Music, foobar2000, etc.); Musicrobo does not bundle a heavy media player.
   - Track metadata, album artwork, and playback timeline are read directly via **OS Media Session APIs**, while audio spectrum data is captured via **Per-Process Audio Loopback** targeting only the active music process (PID).
4. **Low GPU / CPU Budget:**
   - The always-on desktop layer **never runs a browser or WebView**; all widgets share a single Rust + `wgpu` GPU context and drop to **0 FPS** sleep mode during silence or when a fullscreen game/application is active.

---

## 2. Recommended Technology Stack & Rationale

Based on research into WebView2/Chromium memory overhead, Spotify's 2024–2026 API restrictions, Windows 11 24H2 `Progman` architecture changes, and future Android `WallpaperService` compatibility, the optimal architecture is a **Split Always-On Native Renderer + On-Demand Studio UI**:

### A. Core Stack: Rust + `wgpu` (Always-On Desktop Rendering Daemon)
| Layer | Chosen Technology / Crate | Rationale |
|---|---|---|
| **Language & Core** | **Rust** | Zero GC pauses, minimal RAM footprint (~15–35 MB), native Win32/macOS/Linux/Android FFI, single binary. |
| **GPU Abstraction** | **`wgpu`** (DX12 / Metal / Vulkan) | Runs the **same WGSL shader codebase** over DirectComposition (`DxgiFromVisual`) on Windows, Metal on macOS, Vulkan on Linux, and future Android `WallpaperService`. |
| **Windowing & Event Loop** | **`winit`** + platform Win32/Cocoa/Wayland bridges | Handles desktop-layer window flags (`SetParent`, `NSWindow.Level`, `zwlr_layer_shell_v1`). |
| **Kinetic Typography (Lyrics)** | **`cosmic-text`** (shaping/layout) + **MSDF Glyph Atlas** + **WGSL Shader** | Standard bitmap atlases blur during dynamic scaling or thrash the CPU atlas. Multi-channel Signed Distance Field (MSDF) glyphs stay razor-sharp at any scale, spring overshoot, or glow without CPU re-rasterization. |
| **Custom Shape & SVG Pipeline** | **`usvg`** + **`kurbo`** + **`lyon`** | Samples user-drawn Bezier curves (`kurbo::BezPath`) or imported `.svg` files uniformly by arc length (`ParamCurveArclen`), extracting position and tangent/normal vectors to extrude FFT bars along any custom shape. |
| **Audio Analysis (DSP / FFT)** | **`rustfft`** / **`realfft`** + Hann/Blackman windowing | Low-latency spectrum, logarithmic frequency band grouping (sub-bass / bass / mid / treble), beat/onset detection, and EMA smoothing. |
| **Settings & Shape Editor UI** | **Tauri v2 (React + TypeScript)** *(On-Demand)* | Zero RAM/GPU overhead while desktop widgets are running; launched only when the user opens Settings, Widget Layout Manager, or Shape Studio, and completely unloaded when closed. |

> **Why Not Pure Electron / Tauri WebViews for Desktop Widgets?**
> Each WebView2/Chromium instance spawns multiple processes (Manager, GPU, Renderer, Utility) consuming **~100–300 MB+ baseline RAM** and introduces DWM alpha-composition / readback risks inside `Progman` on Windows 11 24H2. A single shared `wgpu` surface renders all widgets on one GPU device and queue while remaining directly portable to Android.

---

## 3. Cross-Platform Desktop Layering (Behind Icons, Above Wallpaper)

### 3.1. Windows 10 & Windows 11 24H2+ (Primary Target)
Windows 11 24H2 introduced the **"Raised Desktop"** composition model, breaking legacy top-level `WorkerW` parenting:
- **Architectural Change:** `Progman` uses `WS_EX_NOREDIRECTIONBITMAP`, `SHELLDLL_DefView` (`SysListView32`) is a `WS_EX_LAYERED` child window inside `Progman`, and `WorkerW` is dynamically managed as a child window inside `Progman`.
- **Implementation Strategy:**
  1. Send `SendMessageTimeout(hProgman, 0x052C, 0, 0, SMTO_NORMAL, 100, nullptr)` to initialize the Raised Desktop hierarchy.
  2. Create one transparent `wgpu` overlay window per monitor and attach it directly via `SetParent(overlayHwnd, hProgman)`.
  3. Position its Z-order with `SetWindowPos` **below `SHELLDLL_DefView`** and **above the child `WorkerW`**:
     ```text
     Progman (WS_EX_NOREDIRECTIONBITMAP)
     ├── SHELLDLL_DefView   (WS_EX_LAYERED — Desktop icons [TOP])
     ├── Musicrobo Canvas   (Transparent wgpu/DirectComposition surface [MIDDLE])
     └── WorkerW            (User's existing wallpaper [BOTTOM])
     ```
  4. **Locked vs. Edit Mode:**
     - *Locked Mode:* Enable `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`.
     - *Edit Mode:* Because `SHELLDLL_DefView` sits above the canvas and intercepts mouse clicks, entering Edit Mode temporarily raises `Musicrobo Canvas` above `SHELLDLL_DefView` (removing `WS_EX_TRANSPARENT`) so widgets can be dragged, resized, and snapped, then returns it behind desktop icons when locked.
  5. **Day-1 PoC Verification:** Validate on Win11 24H2+ hardware whether a `DxgiFromVisual` (`WS_EX_NOREDIRECTIONBITMAP`) + `CompositeAlphaMode::PreMultiplied` child window under `Progman` alpha-composites transparently over the child `WorkerW` or requires a `WS_EX_LAYERED` bridge.

### 3.2. macOS
- Window level: `NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)) - 1)` (above `kCGDesktopWindowLevelKey`, below `kCGDesktopIconWindowLevelKey`).
- `collectionBehavior = [.canJoinAllSpaces, .stationary]` keeps widgets pinned across Spaces and unaffected by Mission Control animations.
- `ignoresMouseEvents = true` in locked mode.

### 3.3. Linux (X11 & Wayland)
- **Wayland (KDE KWin / wlroots):** Uses `zwlr_layer_shell_v1` on the `bottom` layer (`layer = 1`, above the `background = 0` wallpaper layer).
- **X11:** Uses `_NET_WM_WINDOW_TYPE_DESKTOP` EWMH hints and bottom stacking order.
- **GNOME Mutter Limitation:** GNOME Mutter intentionally does not support `wlr-layer-shell`. Supporting behind-icon placement on GNOME in Phase 4 requires a lightweight **GNOME Shell Companion Extension** (communicating via IPC/Unix socket) or a standard window fallback.

### 3.4. Future Phase: Android Live Wallpaper
- Reuses the exact `wgpu` rendering core. A Kotlin `WallpaperService.Engine` passes `SurfaceHolder.surface` via JNI -> `ANativeWindow_fromSurface` -> `raw-window-handle` (`AndroidNdkWindowHandle`) -> `wgpu::Backends::VULKAN` surface, pausing on `onVisibilityChanged(false)` and releasing cleanly on `surfaceDestroyed`.

---

## 4. Player-Agnostic Media Tracking & Real-Time Audio Capture

### 4.1. Why OS Integration Instead of Embedded Spotify/YouTube Players?
- **Spotify DRM & API Limits:** Spotify's Web Playback SDK uses Widevine/FairPlay DRM (blocking raw PCM access and failing in macOS `WKWebView` / Linux `WebKit2GTK` without Widevine), while Spotify's 2024–2026 Web API updates deprecated `audio-features`/`audio-analysis` and capped Development Mode at 5 allowlisted users.
- **YouTube BotGuard & Zero Friction:** Users already run YouTube/YouTube Music in their preferred browser (with their existing sessions/extensions) and Spotify in its official desktop app. Avoiding embedded WebView players keeps RAM minimal and eliminates DRM/BotGuard maintenance risk.

### 4.2. Architecture: OS Media Sessions + Automatic Per-Process Audio Loopback
```mermaid
flowchart LR
    subgraph Sources ["User's Existing Players"]
        S1["Spotify Desktop"]
        S2["Browser (YouTube / YT Music / Spotify Web)"]
        S3["Apple Music / foobar2000 / VLC"]
    end

    subgraph Capture ["Metadata & Audio Capture (Rust Core)"]
        M["OS Media Session<br/>Win: SMTC | Linux: MPRIS2 | macOS: App/Browser Bridge"]
        A["Per-Process Loopback<br/>Win: WASAPI Process Loopback<br/>macOS: CoreAudio Process Tap<br/>Linux: PipeWire Node Link"]
    end

    subgraph DSP ["DSP & Sync Engine"]
        FFT["RealFFT + Band Shaping + Beat Detect"]
        SYNC["Timeline Extrapolator<br/>LivePos = Pos + (Now - LastUpdate) * Rate"]
        LRC["LRCLIB + Local Cache + Optional CTC Align"]
    end

    S1 & S2 & S3 --> M
    S1 & S2 & S3 --> A
    A --> FFT
    M --> SYNC
    SYNC --> LRC
    FFT & LRC & M --> GPU["wgpu Single-Surface Widget Engine"]
```

1. **Playback Controls & Metadata (Title, Artist, Duration, Position, Album Art):**
   - **Windows:** `GlobalSystemMediaTransportControlsSessionManager` (**SMTC**, via `windows` / `smtc-suite`). Automatically detects Spotify Desktop and browser YouTube/YT Music tabs and dispatches play/pause/next/prev/seek commands.
   - **Linux:** **MPRIS2** (`org.mpris.MediaPlayer2.Player`) over D-Bus via `zbus`.
   - **macOS Note:** Due to macOS 15.4+ restrictions on private `MediaRemote.framework`, `Spotify.app`/`Music.app` are queried via AppleScript/ScriptingBridge, with an optional lightweight browser extension bridge (Native Messaging/WebSocket) planned in Phase 4 for browser YouTube tabs.
2. **Music-Only Real-Time Audio Capture (Per-Process Loopback):**
   - **Automatic Process Binding:** The active media session's app identifier from SMTC (`SourceAppUserModelId`, e.g., `Spotify.exe`, `chrome.exe`) automatically targets that application's PID for audio loopback, with a manual override in Settings to pin a specific app or master output.
   - **Windows (Win10 Build 20348+ / Win11):** **WASAPI Process Loopback** (`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` + `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`). Isolates the music process tree from games, Discord, and system sounds without virtual audio drivers.
   - **macOS (14.2+):** **Core Audio Process Taps** (`CATapDescription` + `AudioHardwareCreateProcessTap`), including silent-buffer detection when permission is denied.
   - **Linux:** **`pipewire-rs`** linking directly to the target application node (`application.name`).

---

## 5. Kinetic Lyrics & Synchronization Engine

### 5.1. Lyrics Sources & Formats
- **Primary Backend — LRCLIB (`lrclib.net`):** Free, open-source (Rust), requires no API key (`User-Agent` header required), serves plain lyrics, line-synced `.lrc`, and word-synced **Enhanced LRC (`.elrc`)**, with official SQLite database dumps available for optional self-hosting.
- **Supported Formats:**
  - `LRC` (`[mm:ss.xx] Line`)
  - `ELRC` (`[00:12.34] Word <00:12.50> by <00:12.80> word`)
  - `TTML` (`itunes:timing="Word"` word/syllable-timed XML)
- **Timeline Synchronization (<50 ms target):**
  - Extrapolate live position locally per frame from SMTC/MPRIS events:
    $$\text{LivePosition} = \text{Position} + (\text{UtcNow} - \text{LastUpdatedTime}) \times \text{PlaybackRate}$$
  - Reset baseline on `TimelinePropertiesChanged` (Windows) and `Seeked` (MPRIS2), with a user-adjustable fine sync offset slider.
- **Optional Local Alignment Add-on (for unsynced lyrics):**
  - When only plain text lyrics are available, an optional downloadable **CTC Forced Alignment (`ctc-forced-aligner` / ONNX `wav2vec2` or `MMS-300M`)** sidecar can generate tight word timestamps (avoiding raw Whisper's ~20 ms token grid drift).

### 5.2. Kinetic Typography Engine
Inspired by expressive editorial lyric overlays (varying word scale, weight, and emphasis within a phrase block):
1. **Phrase Layout Planner:**
   - Scores words within a 2–3 line phrase block using word duration, RMS/beat energy, punctuation, and capitalization:
     - Connector/short words → smaller scale (`0.6x`), light/regular weight, subtle opacity.
     - Emphasis words → larger scale (`1.6x–2.2x`), bold/black weight, stronger glow or accent color.
2. **GPU MSDF Rendering & Motion:**
   - `cosmic-text` computes glyph layout coordinates; glyphs are drawn from an **MSDF glyph atlas** as instanced quads using `fwidth` + `smoothstep` in WGSL.
   - **Built-in Motion Presets:** *Pop & Spring Scale*, *Word-by-Word Stagger Reveal*, and *Beat-Reactive SDF Glow*.

### 5.3. Lyrics & Bar Style Script Engine (CSS-like Rule Syntax)
To unlock full visual freedom without heavy WebView/DOM overhead, both **Kinetic Lyrics** and **Visualizer Bars** will support a lightweight, zero-overhead CSS-like expression language compiled on rule/line changes and evaluated via `wgpu` uniforms/instances:
- **Syntax & Deterministic Logic:**
  - `property = expr if condition; expr if condition; fallback else` (newline-separated rules, no trailing `;` ambiguity).
  - Deterministic PRNG functions `randint(min, max)` and `randfloat(min, max)` seeded cleanly by `(line_idx, word_idx)` or `(bar_idx)` so per-element variation never flickers across frames.
  - Built-in states & audio variables: `connector`, `emphasis`, `normal`, `active`, `past`, `upcoming`, `first`, `last`, `bar_idx`, `freq`, `rms`, `bass`, `mid`, `high`, `beat`, `time`, `album_primary`, `album_secondary`.
- **Lyrics Customization Properties:**
  - Rendering style: `type` (`solid`, `hollow`, `neon`, `gradient`), `color`, `outline-color`, `outline-width`, `transparency`, `glow`, `glow-color`, `shadow`, `blur` (MSDF edge softness).
  - Transform & Box: `rotation`, `skew`, `mirrored` (`x`/`y`/`xy`), `position`/`offset`, `background-color`, `background-transparency`, `border`, `border-radius`, `padding`, `text-decoration` (`underline`, `overline`, `strike`, combinations).
  - Typography & BiDi: `size`, `font-family`, `weight`, `italic`, `letter-spacing`, `text-case`, `direction` (`ltr`, `rtl`, `auto` for Arabic/Hebrew/Persian via `cosmic-text`/`harfrust`), and `anim` (`spring`, `fade`, `slide-up`, `typewriter`, `bounce`).
- **Studio Dual UX:** One-click visual preset cards & sliders for everyday users, plus an inline **Style Script Editor** with live syntax diagnostics and ~300 ms desktop hot-reload.

---

## 6. Custom Shape Visualizer & Modular Widget System

### 6.1. Custom Shape Engine (`usvg` + `kurbo` + `lyon` + WGSL)
1. **Built-in & User-Defined Shapes:**
   - **Parametric Presets:** Radial Circle (album art core + radial spectrum), Dual Mirror Line, Polygon/Star, Waveform Ribbon.
   - **Freehand & SVG Import:** Users draw Bezier curves or drop `.svg` files in **Shape Studio**.
2. **Arc-Length FFT Mapping (`kurbo`), Flexible SVG Styling & Bar Customization:**
   - `usvg` normalizes imported SVGs into `kurbo::BezPath` (applying `abs_transform`, filtering invisible spacer paths, and supporting live scale, `rotation`, `aspect_mode` fit vs. stretch, `contour_thickness`, `pulse_strength`, optional SVG palette/fill rendering, and expanded contour budgets).
   - **Pre-Flight GPU Complexity Analyzer & Warning:** Whenever a user imports or edits an `.svg`, Studio inspects subpath count, total Bezier segments, bar/contour counts, and fill/overdraw complexity; if an SVG risks pushing integrated GPU utilization past ~10%, Studio displays a non-blocking warning banner with complexity telemetry and a quick auto-simplify / cap option.
   - `ParamCurveArclen` (`arclen` / `inv_arclen`) samples `N` equidistant points (customizable bar count `16..128`) along each subpath independently; `eval(t)` and `deriv(t).normalize()` precompute positions and outward normal vectors once whenever the shape changes.
   - The WGSL vertex/fragment shader reads `fft_bins[i]` each frame and extrudes customizable geometry along each point's normal vector: configurable `bar_width`, `bar_spacing`/corner roundness, `bar_shape` (`capsule`, `sharp`, `dots`, `needle`, `ribbon`), `bar_direction` (`outward`, `inward`, `mirror`), plus custom rule expressions via the shared Style Script engine (`color`, height scale, opacity, glow per `bar_idx` / `freq` / `rms`).
3. **Custom Masks & SDF Glow:**
   - `kurbo::ParamCurveNearest` bakes a one-time SDF mask texture for custom album-art cutouts and single-pass analytic SDF glow.

### 6.2. Modular Widget JSON Schema
All widgets are nodes inside the shared `wgpu` scene graph and persist to a single profile JSON:

```json
{
  "profileName": "Cosmic Clarity",
  "monitorId": "DISPLAY1",
  "widgets": [
    {
      "id": "vis-main",
      "type": "visualizer",
      "position": { "x": 0.5, "y": 0.5, "anchor": "center" },
      "size": { "w": 420, "h": 420 },
      "zIndex": 1,
      "style": {
        "shapeMode": "custom_svg_or_radial",
        "shapeSource": "builtin://circle",
        "barCount": 96,
        "barWidth": 4.0,
        "innerRadius": 115.0,
        "sensitivity": 1.35,
        "colorMode": "album_art_palette",
        "glowIntensity": 0.65,
        "centerAlbumArt": { "enabled": true, "mask": "circle", "spinOnPlay": true }
      }
    },
    {
      "id": "lyrics-kinetic",
      "type": "kinetic_lyrics",
      "position": { "x": 0.18, "y": 0.35, "anchor": "center" },
      "size": { "w": 520, "h": 260 },
      "zIndex": 2,
      "style": {
        "preset": "editorial_emphasis",
        "fontFamily": "Montserrat",
        "baseFontSize": 24,
        "emphasisScale": 1.9,
        "animation": "spring_pop",
        "align": "center",
        "glow": true
      }
    },
    {
      "id": "controls-mini",
      "type": "playback_controls",
      "position": { "x": 0.5, "y": 0.82, "anchor": "center" },
      "style": { "showProgressBar": true, "showTimer": true, "theme": "glass_minimal" }
    }
  ]
}
```

### 6.3. Built-in Widget Catalog (v1)
1. **Visualizer Widget** (Radial, Linear, Wave, Custom SVG/Bezier Path, Center Album Art)
2. **Kinetic Lyrics Widget** (Editorial emphasis, word-level glow, minimal 2-line, offset control)
3. **Playback Controls & Progress Widget** (Play/Pause, Next/Prev, timer, seek/progress bar)
4. **Clock & Track Info Widget** (Minimal desktop clock + track title/artist)
5. **Quick Launcher / Status Orb** (Optional theme switcher / status indicator)

---

## 7. Low-GPU Performance Budget & Optimization Rules

1. **Single `wgpu` Device, One Swapchain per Monitor:** Avoids per-widget OS window and GPU context multiplication.
2. **Dynamic Frame Pacing:**
   - Active audio playback → `PresentMode::AutoVsync` (60 FPS default or user-capped 30/60 FPS).
   - Paused or silent (>2s below noise floor) → **0 FPS** event-driven sleep (waking once per second/minute only if a clock widget is visible).
3. **Fullscreen Game / App Auto-Pause:**
   - Compares `GetForegroundWindow()` bounds (`GetWindowRect()`) against `GetMonitorInfo()` to detect both **Exclusive Fullscreen** and **Borderless Windowed** apps reliably (since `SHQueryUserNotificationState` misses many borderless games). Pauses rendering to **0 FPS** and suspends FFT processing on occluded monitors.
4. **Single-Pass Analytic SDF Glow:** Avoids expensive multi-pass Gaussian blur/bloom on transparent desktop surfaces.
5. **Minimal Per-Frame CPU → GPU Uploads:** Transfers only a compact uniform + FFT buffer (~1–2 KB/frame); text shaping and custom shape geometry update only on track, line, or shape changes.

---

## 8. Proposed Monorepo Structure

```text
Musicrobo/
├── Cargo.toml                        # Rust workspace
├── crates/
│   ├── musicrobo-core/               # State machine, widget profile JSON schema, IPC, shared types
│   ├── musicrobo-platform/           # Win11 24H2 Progman, macOS NSWindow, Linux LayerShell, Fullscreen detector
│   ├── musicrobo-audio/              # WASAPI Process Loopback, CoreAudio Tap, PipeWire, RealFFT & Beat DSP
│   ├── musicrobo-media/              # SMTC, MPRIS2, AppleScript bridges + Timeline extrapolator
│   ├── musicrobo-lyrics/             # LRCLIB client, LRC/ELRC/TTML parser, local cache, optional CTC hook
│   ├── musicrobo-render/             # wgpu engine, MSDF text shaders, kurbo/usvg custom shape visualizer, widget scene graph
│   └── musicrobo-daemon/             # Background desktop daemon (system tray + IPC server)
├── apps/
│   ├── studio-ui/                    # Tauri v2 + React/TS (Settings, Widget Editor, Bezier/SVG Shape Studio)
│   └── android-wallpaper/            # (Phase 5) Kotlin WallpaperService + JNI -> musicrobo-render
└── docs/
    └── PROJECT_PLAN.md
```

---

## 9. Phased Roadmap (Milestones)

### Phase 0: Technical Validation / PoC (Completed on Win11 26H2 / Build 26300)
- [x] **Win11 24H2+ `Progman` PoC:** Verified transparent `winit` + `wgpu` (`DxgiFromVisual`, `PreMultiplied`) overlay parented to `Progman` below `SHELLDLL_DefView` and above child `WorkerW`, keeping the user's wallpaper visible behind desktop icons.
- [x] **WASAPI Process Loopback PoC:** Verified `ActivateAudioInterfaceAsync` (`VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`) PCM capture and 64-band `realfft` spectrum analysis.
- [x] **SMTC Timeline Benchmark:** Verified on `MSEdge` — `LastUpdatedTime` can remain static (`raw=3196ms`, staleness `35.7s–45.5s`) between player state changes, confirming local `Position + (UtcNow - LastUpdatedTime) * PlaybackRate` extrapolation is essential.

### Phase 1: Core Renderer & Modular Widget Engine — MVP (Completed on Windows 11)
- [x] Shared `wgpu` scene graph + JSON widget profile load/save (`musicrobo-core`).
- [x] **Edit Mode:** Temporarily raise canvas above desktop icons for drag, resize, 16px grid/center snapping, and lock/unlock toggle (`Ctrl+Shift+E` / Tray).
- [x] **Core Visualizer Widget:** Radial spectrum + spinning center album art + dominant palette extraction.
- [x] **Core Controls Widget:** SMTC-backed Play/Pause/Next/Prev + seekable progress bar + timer + local clock.
- [x] **Low-GPU Guards:** Idle clock-only sleep + foreground fullscreen app auto-pause.

### Phase 2: Kinetic Lyrics Engine (Completed on Windows 11)
- [x] `LRCLIB` integration (`/api/get`, `/api/search`), local cache (`%APPDATA%\Musicrobo\lyrics_cache`), LRC/ELRC/TTML parsers.
- [x] `cosmic-text` + pure-Rust `fdsm` MSDF glyph atlas pipeline (with background pre-warmer) and WGSL spring/glow shaders.
- [x] **Editorial Emphasis Layout Planner** (multi-scale word hierarchy + staggered kinetic reveals).
- [x] Optional CTC Forced Aligner sidecar hook (`%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe`) for plain-only lyrics.

### Phase 3: Custom Shape Studio & Tauri v2 Control Center (In Progress on Windows 11)
- [x] On-demand **Tauri v2 (React/TS)** app: System tray menu, preset browser, font/color/sensitivity controls, multi-monitor selector, and FPS GPU budget selector.
- [x] **Shape Studio:** `.svg` import + interactive Bezier curve editor -> live `usvg`/`kurbo` preview with live SVG scale control.
- [x] **Audio Source Manager:** Automatic active SMTC session tracking plus manual process/master-output override.

### Phase 3b: Scriptable Lyrics, Flexible SVG & Custom Bar Styling Engine (Completed on Windows 11)
- [x] **Lyrics Style Script Engine:** Zero-allocation CSS-like parser & evaluator supporting deterministic `randint`/`randfloat`, audio/tier conditionals (`connector`, `emphasis`, `normal`, `active`, `rms`, `beat`), `hollow`/`neon`/`gradient` MSDF modes, RTL `direction`, `rotation`, `mirrored`, `text-decoration`, `shadow`, `blur`, and box `background`/`border` styling.
- [x] **Flexible SVG & Visualizer Bar Customization:** Configurable `contour_thickness`, `rotation`, `aspect_mode` (fit/stretch), `pulse_strength`, optional SVG `fill`/color retention, variable bar count (`16..128`), bar width/shape (`capsule`, `sharp`, `dots`, `needle`, `ribbon`), growth direction (`outward`, `inward`, `mirror`), and custom per-bar Style Script overrides.
- [x] **SVG GPU Impact Warning:** Pre-flight complexity analyzer in Shape Studio inspecting subpaths, segment counts, and overdraw to warn users before heavy SVGs degrade GPU efficiency.
- [x] **User Presets Manager & Studio Editor:** Save/rename/delete custom user presets plus live syntax-checked Style Script editor tab in Studio UI.

### Phase 4: Cross-Platform Desktop Expansion (3–4 Weeks)
- [ ] **Linux:** `pipewire-rs` capture, `zbus` MPRIS2, `zwlr_layer_shell_v1` (KDE/wlroots) + X11 support + GNOME Shell companion extension evaluation.
- [ ] **macOS:** `CGWindowLevelForKey(.desktopIconWindow) - 1`, Core Audio Process Taps (`CATapDescription`), `Spotify.app`/`Music.app` AppleScript + optional browser extension bridge.

### Phase 5: Android Live Wallpaper (Future)
- [ ] Bind `musicrobo-render` and Android `Visualizer` / media session hooks to Kotlin `WallpaperService.Engine` + `ANativeWindow` + Vulkan `wgpu`.

### Pre-Release Gate (Required Before Merging / Pushing to `release`)
- [ ] **Complete Documentation (`docs/`):** Comprehensive English documentation covering architecture, installation, Edit Mode, Shape Studio, Style Script syntax reference, audio source selection, and troubleshooting.
- [ ] **Polished `README.md`:** Clear repository landing page with feature overview, visual showcase, supported platforms, build/run steps, and performance highlights.
- [ ] **Graphical Hardware-Verified Performance Benchmarks:** Measure real GPU utilization (%), CPU (%), RAM (MB), and FPS across idle sleep, active RadialCircle, active Multi-Subpath SVG, Kinetic Lyrics playback, and fullscreen auto-pause modes in `--release` builds; document exact test hardware (CPU, iGPU/dGPU, OS build, monitor resolution) and embed chart visuals (e.g., generated SVG/PNG or Mermaid `xychart-beta` graphs) in `README.md` / `docs/`.
- [ ] **Release CI Pipeline:** Verify GitHub Actions workflow triggered on `release` pushes cleanly builds and attaches binaries to GitHub Releases.

---

## 10. Known Risks & Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| **Future Windows 11 updates altering `Progman`/`WorkerW`** | Desktop layering may break | Isolate desktop layering behind a clean platform trait; maintain a fallback `WS_EX_LAYERED` bottommost top-level mode. |
| **Spotify Web API / DRM policy shifts** | API-dependent features break | Remain player-agnostic via OS Media Sessions (SMTC/MPRIS2) + per-process audio loopback. |
| **macOS 15.4+ `MediaRemote` restriction** | Browser YouTube tabs cannot be read natively system-wide | Use AppleScript for `Spotify.app`/`Music.app` and offer an optional lightweight browser extension bridge for browser playback. |
| **GNOME Wayland lacking `wlr-layer-shell`** | Cannot place behind GNOME desktop icons natively | Provide a lightweight GNOME Shell companion extension or standard desktop fallback in Phase 4. |
