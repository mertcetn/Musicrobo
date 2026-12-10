# Reference Documentation & Dependency Assessment

**Retrieved:** 2026-12-10

## 1. Phase 0 Dependency Assessment

| Crate | Target Version | License | Maintainer / Source | RustSec Advisory Check (2026-12-10) | Compatibility & Risks |
|---|---|---|---|---|---|
| `wgpu` | `31.0.1` | `MIT OR Apache-2.0` | `gfx-rs/wgpu` (established OSS org) | No critical active advisory noted for 31.0.1; full transitive check pending `cargo audit` / lockfile inspection. | MSRV 1.87.0 (local `rustc` is 1.99.1). Provides DX12 `DxgiFromVisual` DirectComposition swapchains for transparent overlays. |
| `winit` | `0.30` | `Apache-2.0` | `rust-windowing/winit` | Standard windowing crate; avoid `0.31.0-beta.5` to prevent pre-release churn. | Compatible with `wgpu` 31 via `raw-window-handle` 0.6. |
| `windows` | `0.101.0` | `MIT OR Apache-2.0` | `microsoft/windows-rs` (official Microsoft bindings) | Historical `RUSTSEC-2022-0008` patched in `0.32.0`; no active critical advisories found for `0.101.0`. Watch against typosquats (`windowsservice`, etc.). | MSRV 1.85. Requires `unsafe` FFI/COM blocks (`Progman` `SetParent`, `ActivateAudioInterfaceAsync`, SMTC WinRT). Every `unsafe` boundary must enforce strict null/lifetime invariants. |
| `realfft` | `3.5.1` | `MIT` | `HEnquist/realfft` (wraps `rustfft`) | No active RustSec advisories found. | Pure Rust SIMD-accelerated real-to-complex FFT; zero native C deps. |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | `Lokathor/bytemuck` | No active RustSec advisories found. | Used with `derive` feature (`Pod`, `Zeroable`) for safe GPU buffer casting. |
| `pollster` | `1.0.3` | `MIT OR Apache-2.0` | `zesterer/pollster` | Minimal blocking future executor; low surface area. | Used only to block on `wgpu::Instance::request_adapter` / `request_device` and WinRT async handles in Phase 0. |

**Unresolved Security Uncertainty:**
- `cargo-audit` is not currently installed in this environment, so full transitive advisory scanning against `Cargo.lock` has not yet been executed locally. Install/run `cargo audit` or inspect `Cargo.lock` once crates are fetched.

## 1b. Phase 1 Dependency Assessment (2026-12-10)

| Crate | Target Version | License | Maintainer / Source | RustSec Advisory Check (2026-12-10) | Compatibility & Risks |
|---|---|---|---|---|---|
| `serde` | `1.0` (`1.0.230`) | `MIT OR Apache-2.0` | `serde-rs/serde` | No direct advisory on `serde`. | Standard derive serialization for widget profiles. |
| `serde_json` | `>=1.0.157` | `MIT OR Apache-2.0` | `serde-rs/json` | **CRITICAL:** Dec 2026 advisories `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, `RUSTSEC-2026-0659` patched in **`>=1.0.157`**. Pin `1.0.157+`. | Used for local widget profile JSON persistence. |
| `image` | `0.25.10` | `MIT OR Apache-2.0` | `image-rs/image` | No direct advisory on `0.25.x` (`imageproc` avoided due to `RUSTSEC-2026-0115/116/117`). | Disable default features; enable only `png`, `jpeg`, `bmp`, `webp` to minimize decoder surface. |
| `cosmic-text` | `0.19.0` | `MIT OR Apache-2.0` | `pop-os/cosmic-text` | No active RustSec advisories found. | Pure Rust text shaping/rasterization (`swash`) for UI timer/track text and future Phase 2 MSDF shaping. |

## 1c. Phase 2 Dependency Assessment (2026-12-10)

| Crate | Target Version | License | Maintainer / Source | RustSec Advisory Check (2026-12-10) | Compatibility & Risks |
|---|---|---|---|---|---|
| `ureq` | `3.6.0` | `MIT OR Apache-2.0` | `algesten/ureq` | No direct RustSec advisories; forbids `unsafe` code. | Configured with `native-tls` + `gzip` + `json` (uses Windows Schannel, avoiding `aws-lc-rs` C/asm build deps). |
| `roxmltree` | `>=0.21.2` | `MIT OR Apache-2.0` | `RazrFalcon/roxmltree` | **CRITICAL:** `<=0.21.1` vulnerable to `CVE-2026-92987` (quadratic DoS). Pin **`0.21.2+`**. | Pure Rust read-only XML parser for Apple TTML word/syllable-synced lyrics. |
| `fdsm` | `0.8.0` | `MIT` | `Kyarei/fdsm` | No active RustSec advisories found. | Pure Rust Chlumský multi-channel signed distance field generator for crisp kinetic typography. |
| `fdsm-ttf-parser` | `0.2.0` | `MIT` | `Kyarei/fdsm` | No active RustSec advisories found. | Bridges `ttf-parser` font outlines into `fdsm` shapes. |
| `ttf-parser` | `0.25.1` | `MIT OR Apache-2.0` | `harfbuzz/ttf-parser` | No active RustSec advisories found (already in `Cargo.lock`). | Safe, zero-allocation OpenType/TrueType outline parser. |

## 1d. Phase 3 Dependency Assessment (2026-12-10)

| Crate / Package | Target Version | License | Maintainer / Source | RustSec Advisory Check (2026-12-10) | Compatibility & Risks |
|---|---|---|---|---|---|
| `kurbo` | `0.13.1` | `Apache-2.0 OR MIT` | `linebender/kurbo` | No active RustSec advisories found. | Pure Rust 2D Bezier curve math (`ParamCurveArclen`, `eval`, `deriv`) for custom visualizer paths. |
| `usvg` | `0.51.0` | `Apache-2.0 OR MIT` | `linebender/resvg` | No active RustSec advisories found. | `default-features = false` disables `text`/`system-fonts`/`fontdb` bloat; parses user `.svg` files into normalized paths. |
| `tauri` / `tauri-build` | `2.13.0` / `2.8.0` | `Apache-2.0 OR MIT` | `tauri-apps/tauri` | No active RustSec advisories on Tauri v2 core (historical `RUSTSEC-2022-0088/0091` only affected v1; avoid `tauri 3.0.0-alpha`). | On-demand Studio UI only (`studio-ui` binary); zero overhead when closed. |
| `@tauri-apps/api`, `react`, `vite` | `^2.2` / `^18.3` / `^6.0` | `MIT` | Official npm orgs | `npm audit` on 75 installed packages reported **0 vulnerabilities** (2026-12-10); `esbuild@0.25.12` install script not allow-listed during sandbox warning, Vite production build verified working cleanly. | Bundled into static assets for Tauri v2 WebView2 on Windows. |

---

## 2. Technical Reference Summary (2026-12-10)

### Windows 11 24H2+ / 26H2 (Build 26300) Raised Desktop `Progman` Layering
- Sending `SendMessageTimeoutW(progman_hwnd, 0x052C, 0, 0, SMTO_NORMAL, 100, None)` ensures the Raised Desktop hierarchy under `Progman` is active.
- `Progman` (`WS_EX_NOREDIRECTIONBITMAP`) hosts `SHELLDLL_DefView` (`WS_EX_LAYERED`, icons) and a child `WorkerW` (system wallpaper).
- To sit behind icons and above the user's wallpaper:
  1. `SetParent(overlay_hwnd, progman_hwnd)`
  2. `SetWindowPos(overlay_hwnd, shelldll_defview_hwnd, ..., SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)` inserts the overlay immediately *below* `SHELLDLL_DefView` in Z-order.
  3. Apply `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` for click-through.
- **PoC Verification Target:** Confirm empirically on Windows Build 26300 whether `wgpu` DX12 `Dx12SwapchainKind::DxgiFromVisual` (`CompositeAlphaMode::PreMultiplied`) inside a `Progman` child HWND blends transparently over `WorkerW`, or whether `WS_EX_LAYERED` / fallback ordering is required.

### `wgpu` 31 DX12 DirectComposition
- Set `InstanceDescriptor { backends: Backends::DX12, backend_options: BackendOptions { dx12: Dx12BackendOptions { presentation_system: Dx12SwapchainKind::DxgiFromVisual, ..Default::default() }, ..Default::default() }, ..Default::default() }`.
- Configure surface with `CompositeAlphaMode::PreMultiplied` (checking `caps.alpha_modes`) and output premultiplied RGBA from shaders.

### WASAPI Process Loopback (`windows` crate)
- Requires Windows 10 Build 20348+ (`VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`).
- Populate `AUDIOCLIENT_ACTIVATION_PARAMS` with `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` and `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`, wrap in `PROPVARIANT` (`VT_BLOB`), and invoke `ActivateAudioInterfaceAsync` with an `IActivateAudioInterfaceCompletionHandler` implementation.
- Initialize returned `IAudioClient` with `AUDCLNT_STREAMFLAGS_LOOPBACK` + `AUDCLNT_STREAMFLAGS_EVENTCALLBACK` (or polling) and `WAVEFORMATEX` (48 kHz / 44.1 kHz float32 stereo).

### Windows SMTC (`windows::Media::Control`)
- `GlobalSystemMediaTransportControlsSessionManager::RequestAsync()` enumerates sessions; `GetCurrentSession()` returns the active session.
- `SourceAppUserModelId()` identifies the playing app (e.g., `Spotify.exe`, `chrome.exe`).
- `TryGetMediaPropertiesAsync()` provides `Title`, `Artist`, `AlbumTitle`, `Thumbnail`.
- `GetTimelineProperties()` provides `Position`, `LastUpdatedTime`, `EndTime`; `GetPlaybackInfo().PlaybackRate()` provides playback rate for local interpolation:
  `LivePosition = Position + (UtcNow - LastUpdatedTime) * PlaybackRate`.
