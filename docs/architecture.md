# Musicrobo Architecture

> This document reflects the **implemented** architecture in the repository. Planned future phases are outlined in [PROJECT_PLAN.md](PROJECT_PLAN.md) and are not marked as supported until implemented and verified.

## Current Scope (Phase 0 — Windows Proof of Concept)

Phase 0 validates the three foundational technical risks on Windows 11 (tested environment: Build 26300 / 26H2):

1. **Desktop Layering (`musicrobo-platform`)**: Placing a transparent, click-through `winit` window inside `Progman` below `SHELLDLL_DefView` (desktop icons) and above the child `WorkerW` (user's existing wallpaper), plus a foreground-window fullscreen occlusion detector.
2. **Audio Capture & DSP (`musicrobo-audio`)**: Capturing audio exclusively from a target process tree via WASAPI Process Loopback (`ActivateAudioInterfaceAsync` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`) and computing a 64-band smoothed FFT spectrum via `realfft`.
3. **Media Session & Timeline Sync (`musicrobo-media`)**: Reading active track metadata, app ID, and timeline properties via Windows SMTC (`GlobalSystemMediaTransportControlsSessionManager`) and measuring extrapolated playback timeline drift.
4. **GPU Renderer (`musicrobo-render`)**: Shared `wgpu` (DX12 `DxgiFromVisual` DirectComposition, `CompositeAlphaMode::PreMultiplied`) rendering a radial 64-band spectrum ring to validate visual transparency and low-GPU operation.
5. **Phase 0 Runner (`musicrobo-poc`)**: CLI/desktop executable supporting `--mode overlay`, `--mode probe-smtc`, and `--mode probe-audio` to isolate and verify each subsystem independently.

## Workspace Crate Graph

```text
musicrobo-poc (binary)
├── musicrobo-platform  (Win32 Progman layering, click-through styles, fullscreen check)
├── musicrobo-audio     (WASAPI Process Loopback + Hann-windowed 64-band realfft DSP)
├── musicrobo-media     (Windows SMTC session reader + timeline extrapolator)
└── musicrobo-render    (wgpu DX12 DxgiFromVisual transparent radial visualizer)
```

## Platform Support Status

- **Windows 10 (Build 20348+) / Windows 11 (24H2+ / 26H2):** Active Phase 0 target.
- **Linux / macOS / Android:** Not yet implemented or tested (planned in Phases 4–5).
