pub mod msdf;
pub mod palette;
pub mod shape;
pub mod text;

use bytemuck::{Pod, Zeroable};
use msdf::{MSDF_ATLAS_SIZE, MSDF_RANGE_PX, MsdfAtlas};
use musicrobo_core::{
    CustomShapeDef, LyricsRevealMode, PaletteMode, PixelRect, ShapeMode, SnapGuides, WidgetConfig,
    WidgetKind, WidgetProfile, compute_widget_surface_rect,
};
use musicrobo_lyrics::planner::{
    KineticPhraseLayout, WordTier, active_line_at, evaluate_word_motion, plan_kinetic_phrase,
};
use musicrobo_lyrics::{LyricsTrack, parse_elrc_or_lrc};
use palette::{DecodedAlbumArt, decode_album_art_and_palette};
use shape::{SHAPE_CONTOUR_COUNT, SHAPE_SAMPLE_COUNT, ShapeSampleSet};
use std::collections::HashMap;
use std::sync::Arc;
use text::{LabelSpec, TextRasterizer};
use wgpu::util::DeviceExt;
use winit::window::Window;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RadialUniforms {
    screen_size: [f32; 2],
    widget_center: [f32; 2],
    widget_half_size: f32,
    inner_radius_ratio: f32,
    sensitivity: f32,
    glow_intensity: f32,
    primary_color: [f32; 4],
    secondary_color: [f32; 4],
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    _pad: f32,
    bands: [[f32; 4]; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShapeUniforms {
    screen_size: [f32; 2],
    widget_center: [f32; 2],
    widget_scale: [f32; 2],
    sensitivity: f32,
    glow_intensity: f32,
    primary_color: [f32; 4],
    secondary_color: [f32; 4],
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    show_center_art: f32,
    is_closed: f32,
    show_contour: f32,
    is_linear_wave: f32,
    _pad: f32,
    bands: [[f32; 4]; 16],
    samples: [[f32; 4]; SHAPE_SAMPLE_COUNT],
    contours: [[f32; 4]; SHAPE_CONTOUR_COUNT],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct UiUniforms {
    screen_size: [f32; 2],
    _pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LyricsUniforms {
    screen_size: [f32; 2],
    atlas_size: f32,
    px_range: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LyricsInstance {
    rect: [f32; 4],
    uv_rect: [f32; 4],
    color: [f32; 4],
    glow_color: [f32; 4],
}

impl LyricsInstance {
    fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<LyricsInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct UiInstance {
    rect: [f32; 4],         // left, top, width, height
    color: [f32; 4],        // straight RGBA
    border_color: [f32; 4], // straight RGBA
    params: [f32; 4],       // radius_px, border_px, kind, extra
}

impl UiInstance {
    fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<UiInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Interactive button regions inside a `PlaybackControls` widget.
#[derive(Debug, Clone, Copy)]
pub struct ControlsLayout {
    pub prev_btn: PixelRect,
    pub play_btn: PixelRect,
    pub next_btn: PixelRect,
    pub progress_bar: PixelRect,
    pub title_area: PixelRect,
    pub timer_area: PixelRect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlButton {
    Previous,
    PlayPause,
    Next,
    SeekBar,
}

/// Computes pixel layout for the `PlaybackControls` widget (shared between rendering and hit-testing).
pub fn controls_layout(rect: PixelRect) -> ControlsLayout {
    controls_layout_scaled(rect, 1.0)
}

fn controls_layout_scaled(rect: PixelRect, scale: f32) -> ControlsLayout {
    let s = scale.clamp(0.5, 1.0);
    let pad_x = 18.0 * s;
    let pad_y = 12.0 * s;
    let inner_w = (rect.width() - pad_x * 2.0).max(120.0 * s);
    let inner_h = (rect.height() - pad_y * 2.0).max(56.0 * s);

    let title_h = (inner_h * 0.34).clamp(18.0 * s, 28.0 * s);
    let timer_w = (104.0 * s).min(inner_w * 0.36);

    let title_area = PixelRect {
        left: rect.left + pad_x,
        top: rect.top + pad_y,
        right: (rect.right - pad_x - timer_w - 8.0 * s).max(rect.left + pad_x + 40.0 * s),
        bottom: rect.top + pad_y + title_h,
    };

    let timer_area = PixelRect {
        left: rect.right - pad_x - timer_w,
        top: rect.top + pad_y,
        right: rect.right - pad_x,
        bottom: rect.top + pad_y + title_h,
    };

    let bar_top = title_area.bottom + 8.0 * s;
    let progress_bar = PixelRect {
        left: rect.left + pad_x,
        top: bar_top,
        right: rect.right - pad_x,
        bottom: bar_top + 6.0 * s,
    };

    let btn_y = (progress_bar.bottom + 10.0 * s + rect.bottom - pad_y) * 0.5;
    let btn_r = 15.0 * s;
    let cx = rect.center_x();
    let spacing = 44.0 * s;

    let prev_btn = PixelRect {
        left: cx - spacing - btn_r,
        top: btn_y - btn_r,
        right: cx - spacing + btn_r,
        bottom: btn_y + btn_r,
    };
    let play_btn = PixelRect {
        left: cx - btn_r - 2.0 * s,
        top: btn_y - btn_r - 2.0 * s,
        right: cx + btn_r + 2.0 * s,
        bottom: btn_y + btn_r + 2.0 * s,
    };
    let next_btn = PixelRect {
        left: cx + spacing - btn_r,
        top: btn_y - btn_r,
        right: cx + spacing + btn_r,
        bottom: btn_y + btn_r,
    };

    ControlsLayout {
        prev_btn,
        play_btn,
        next_btn,
        progress_bar,
        title_area,
        timer_area,
    }
}

/// Hit-tests interactive transport controls inside a `PlaybackControls` widget.
pub fn hit_test_controls(rect: PixelRect, px: f32, py: f32) -> Option<(ControlButton, f32)> {
    let layout = controls_layout(rect);
    if layout.prev_btn.contains(px, py) {
        return Some((ControlButton::Previous, 0.0));
    }
    if layout.play_btn.contains(px, py) {
        return Some((ControlButton::PlayPause, 0.0));
    }
    if layout.next_btn.contains(px, py) {
        return Some((ControlButton::Next, 0.0));
    }
    // Expand seek bar hit area vertically for comfortable clicking.
    let seek_hit = PixelRect {
        left: layout.progress_bar.left,
        top: layout.progress_bar.top - 8.0,
        right: layout.progress_bar.right,
        bottom: layout.progress_bar.bottom + 8.0,
    };
    if seek_hit.contains(px, py) {
        let ratio = ((px - layout.progress_bar.left) / layout.progress_bar.width()).clamp(0.0, 1.0);
        return Some((ControlButton::SeekBar, ratio));
    }
    None
}

/// Per-frame state passed to [`VisualizerSceneRenderer::render`].
pub struct SceneRenderState<'a> {
    pub profile: &'a WidgetProfile,
    pub bands: &'a [f32; 64],
    pub rms: f32,
    pub is_playing: bool,
    pub track_title: &'a str,
    pub track_artist: &'a str,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub timer_text: &'a str,
    pub clock_text: &'a str,
    pub spin_angle: f32,
    pub edit_mode: bool,
    pub selected_widget: Option<usize>,
    pub hovered_control: Option<ControlButton>,
    pub snap_guides: SnapGuides,
    pub lyrics_track: Option<&'a LyricsTrack>,
    pub monitor_size: (f32, f32),
    pub viewport_origin: (f32, f32),
    pub render_scale: f32,
}

struct CachedPhrase {
    cache_key: String,
    line_index: usize,
    width_px: i32,
    font_bits: u32,
    emphasis_bits: u32,
    layout: KineticPhraseLayout,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
struct LyricsDirtyInfo {
    phrase_key: String,
    line_idx: usize,
    words: Vec<(u8, u16, u8)>,
}

struct CachedLabel {
    text: String,
    width: u32,
    height: u32,
    font_bits: u32,
    bind_group: wgpu::BindGroup,
}

struct CachedShape {
    mode: ShapeMode,
    custom: CustomShapeDef,
    sample_set: ShapeSampleSet,
}

#[cfg(target_os = "windows")]
struct DCompVisualState {
    device: windows::Win32::Graphics::DirectComposition::IDCompositionDevice,
    _target: windows::Win32::Graphics::DirectComposition::IDCompositionTarget,
    root_visual: windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
    edit_visual: windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
    edit_scale: windows::Win32::Graphics::DirectComposition::IDCompositionScaleTransform,
    mode_is_edit: bool,
    attached_widget_ids: Vec<String>,
}

#[cfg(target_os = "windows")]
impl DCompVisualState {
    fn create_child_visual_on(
        device: &windows::Win32::Graphics::DirectComposition::IDCompositionDevice,
    ) -> Result<
        (
            windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
            windows::Win32::Graphics::DirectComposition::IDCompositionScaleTransform,
        ),
        String,
    > {
        use windows::Win32::Graphics::DirectComposition::DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR;

        unsafe {
            let visual = device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual failed: {e}"))?;
            visual
                .SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)
                .map_err(|e| format!("SetBitmapInterpolationMode failed: {e}"))?;
            let scale_transform = device
                .CreateScaleTransform()
                .map_err(|e| format!("CreateScaleTransform failed: {e}"))?;
            scale_transform
                .SetScaleX2(1.0)
                .map_err(|e| format!("SetScaleX2 failed: {e}"))?;
            scale_transform
                .SetScaleY2(1.0)
                .map_err(|e| format!("SetScaleY2 failed: {e}"))?;
            visual
                .SetTransform(&scale_transform)
                .map_err(|e| format!("SetTransform failed: {e}"))?;
            Ok((visual, scale_transform))
        }
    }

    fn new(window: &Window) -> Result<Self, String> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::DirectComposition::{
            DCompositionCreateDevice, IDCompositionDevice,
        };
        use windows::Win32::Graphics::Dxgi::IDXGIDevice;
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let handle = window
            .window_handle()
            .map_err(|e| format!("window_handle failed: {e}"))?;
        let hwnd = match handle.as_raw() {
            RawWindowHandle::Win32(h) => HWND(h.hwnd.get() as *mut core::ffi::c_void),
            other => {
                return Err(format!("Unsupported window handle for DComp: {other:?}"));
            }
        };

        unsafe {
            let device: IDCompositionDevice =
                DCompositionCreateDevice::<Option<&IDXGIDevice>, IDCompositionDevice>(None)
                    .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
            let target = device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
            let root_visual = device
                .CreateVisual()
                .map_err(|e| format!("CreateVisual (root) failed: {e}"))?;
            target
                .SetRoot(&root_visual)
                .map_err(|e| format!("SetRoot failed: {e}"))?;

            let (edit_visual, edit_scale) = Self::create_child_visual_on(&device)?;
            root_visual
                .AddVisual(&edit_visual, false, None)
                .map_err(|e| format!("AddVisual (edit) failed: {e}"))?;

            Ok(Self {
                device,
                _target: target,
                root_visual,
                edit_visual,
                edit_scale,
                mode_is_edit: true,
                attached_widget_ids: Vec::new(),
            })
        }
    }

    fn edit_visual_raw(&self) -> *mut core::ffi::c_void {
        windows_core::Interface::as_raw(&self.edit_visual)
    }

    fn create_child_visual(
        &self,
    ) -> Result<
        (
            windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
            windows::Win32::Graphics::DirectComposition::IDCompositionScaleTransform,
        ),
        String,
    > {
        Self::create_child_visual_on(&self.device)
    }

    fn set_edit_scale_and_commit(&self, scale_x: f32, scale_y: f32) {
        unsafe {
            let _ = self.edit_scale.SetScaleX2(scale_x);
            let _ = self.edit_scale.SetScaleY2(scale_y);
            let _ = self.device.Commit();
        }
    }

    fn attach_edit_mode(&mut self) {
        if self.mode_is_edit {
            return;
        }
        unsafe {
            let _ = self.root_visual.RemoveAllVisuals();
            let _ = self.root_visual.AddVisual(&self.edit_visual, false, None);
        }
        self.mode_is_edit = true;
        self.attached_widget_ids.clear();
        self.commit();
    }

    fn sync_locked_visuals(
        &mut self,
        ordered: &[(&str, &windows::Win32::Graphics::DirectComposition::IDCompositionVisual)],
    ) -> bool {
        let same_tree = !self.mode_is_edit
            && self.attached_widget_ids.len() == ordered.len()
            && self
                .attached_widget_ids
                .iter()
                .zip(ordered.iter())
                .all(|(a, (b, _))| a == b);
        if same_tree {
            return false;
        }

        unsafe {
            let _ = self.root_visual.RemoveAllVisuals();
            for (_, vis) in ordered {
                let _ = self.root_visual.AddVisual(*vis, false, None);
            }
        }
        self.mode_is_edit = false;
        self.attached_widget_ids = ordered.iter().map(|(id, _)| (*id).to_string()).collect();
        true
    }

    fn commit(&self) {
        unsafe {
            let _ = self.device.Commit();
        }
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, PartialEq)]
struct VisualizerStaticKey {
    rect: (i32, i32, u32, u32),
    scale_bits: u32,
    shape_mode: ShapeMode,
    palette_mode: PaletteMode,
    primary_bits: [u32; 3],
    secondary_bits: [u32; 3],
    has_album_art: bool,
    show_album_art: bool,
    inner_radius_bits: u32,
    sensitivity_bits: u32,
    glow_bits: u32,
    spin_bits: u32,
    custom_shape: CustomShapeDef,
}

#[cfg(target_os = "windows")]
#[derive(Clone, PartialEq)]
enum WidgetDirtySignature {
    Visualizer {
        idle_static: bool,
        key: VisualizerStaticKey,
    },
    Clock {
        text: String,
        rect: (i32, i32, u32, u32),
        scale_bits: u32,
    },
    PlaybackControls {
        title: String,
        artist: String,
        timer: String,
        is_playing: bool,
        progress_px: i32,
        show_timer: bool,
        show_progress_bar: bool,
        glass_bits: u32,
        accent_bits: [u32; 3],
        rect: (i32, i32, u32, u32),
        scale_bits: u32,
    },
    Lyrics {
        phrase_key: String,
        line_idx: usize,
        words: Vec<(u8, u16, u8)>,
        accent_bits: [u32; 3],
        accent_hi_bits: [u32; 3],
        font_bits: u32,
        emphasis_bits: u32,
        glow_bits: u32,
        rect: (i32, i32, u32, u32),
        scale_bits: u32,
    },
}

#[cfg(target_os = "windows")]
impl WidgetDirtySignature {
    fn matches_cached(&self, prev: Option<&Self>) -> bool {
        let Some(prev) = prev else {
            return false;
        };
        match (prev, self) {
            (
                Self::Visualizer {
                    idle_static: true,
                    key: prev_key,
                },
                Self::Visualizer {
                    idle_static: true,
                    key: curr_key,
                },
            ) => prev_key == curr_key,
            (Self::Visualizer { .. }, _) | (_, Self::Visualizer { .. }) => false,
            _ => prev == self,
        }
    }
}

#[cfg(target_os = "windows")]
struct WidgetSurfaceSlot {
    // Declare `surface` before `visual` so `surface` drops before its DComp visual.
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    visual: windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
    scale_transform: windows::Win32::Graphics::DirectComposition::IDCompositionScaleTransform,
    physical_rect: (i32, i32, u32, u32),
    render_scale_bits: u32,
    last_dirty: Option<WidgetDirtySignature>,
}

/// Unified single-device `wgpu` renderer for modular desktop widgets.
pub struct VisualizerSceneRenderer {
    // Drop child surfaces before `dcomp` and `device`/`instance`.
    #[cfg(target_os = "windows")]
    widget_surfaces: HashMap<String, WidgetSurfaceSlot>,
    surface: wgpu::Surface<'static>,
    #[cfg(target_os = "windows")]
    dcomp: DCompVisualState,
    device: wgpu::Device,
    queue: wgpu::Queue,
    instance: wgpu::Instance,
    config: wgpu::SurfaceConfiguration,
    alpha_mode: wgpu::CompositeAlphaMode,
    backend: wgpu::Backend,

    radial_pipeline: wgpu::RenderPipeline,
    radial_uniform_buf: wgpu::Buffer,
    radial_bind_layout: wgpu::BindGroupLayout,
    radial_bind_group: wgpu::BindGroup,
    shape_pipeline: wgpu::RenderPipeline,
    shape_uniform_buf: wgpu::Buffer,
    shape_bind_group: wgpu::BindGroup,
    cached_shape: Option<CachedShape>,
    album_sampler: wgpu::Sampler,
    has_album_art: bool,
    target_primary: [f32; 3],
    target_secondary: [f32; 3],
    current_primary: [f32; 3],
    current_secondary: [f32; 3],

    ui_pipeline: wgpu::RenderPipeline,
    ui_uniform_buf: wgpu::Buffer,
    ui_uniform_bind_group: wgpu::BindGroup,
    ui_tex_bind_layout: wgpu::BindGroupLayout,
    ui_sampler: wgpu::Sampler,
    dummy_label_bind_group: wgpu::BindGroup,
    label_cache: HashMap<String, CachedLabel>,
    text_rasterizer: TextRasterizer,
    ui_vertex_buf: wgpu::Buffer,
    ui_vertex_cap: usize,

    lyrics_pipeline: wgpu::RenderPipeline,
    lyrics_uniform_buf: wgpu::Buffer,
    lyrics_uniform_bind_group: wgpu::BindGroup,
    msdf_atlas: MsdfAtlas,
    cached_phrase: Option<CachedPhrase>,
    preview_line: musicrobo_lyrics::SyncedLine,
    lyrics_vertex_buf: wgpu::Buffer,
    lyrics_vertex_cap: usize,
}

impl VisualizerSceneRenderer {
    pub fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let width = size.width.max(1);
        let height = size.height.max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            backend_options: wgpu::BackendOptions {
                dx12: wgpu::Dx12BackendOptions {
                    presentation_system: wgpu::Dx12SwapchainKind::DxgiFromVisual,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        #[cfg(target_os = "windows")]
        let dcomp = DCompVisualState::new(&window)?;

        #[cfg(target_os = "windows")]
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                dcomp.edit_visual_raw(),
            ))
        }
        .map_err(|e| format!("create_surface_unsafe failed: {e}"))?;

        #[cfg(not(target_os = "windows"))]
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("create_surface failed: {e}"))?;

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("request_adapter failed: {e:?}"))?;

        let backend = adapter.get_info().backend;
        let required_limits = wgpu::Limits::default().using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("musicrobo-device"),
            required_features: wgpu::Features::empty(),
            required_limits,
            ..Default::default()
        }))
        .map_err(|e| format!("request_device failed: {e}"))?;
        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let width = width.min(max_dim);
        let height = height.min(max_dim);

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                *f == wgpu::TextureFormat::Bgra8UnormSrgb || *f == wgpu::TextureFormat::Bgra8Unorm
            })
            .unwrap_or(caps.formats[0]);

        let alpha_mode = if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else if caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
        {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else {
            caps.alpha_modes[0]
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&device, &config);
        #[cfg(target_os = "windows")]
        dcomp.commit();

        // --- Radial Visualizer Pipeline ---
        let default_primary = [0.24, 0.84, 0.96];
        let default_secondary = [0.78, 0.98, 0.92];
        let initial_radial = RadialUniforms {
            screen_size: [width as f32, height as f32],
            widget_center: [width as f32 * 0.5, height as f32 * 0.5],
            widget_half_size: 200.0,
            inner_radius_ratio: 0.42,
            sensitivity: 1.25,
            glow_intensity: 0.75,
            primary_color: [default_primary[0], default_primary[1], default_primary[2], 1.0],
            secondary_color: [default_secondary[0], default_secondary[1], default_secondary[2], 1.0],
            rms: 0.0,
            spin_angle: 0.0,
            has_album_art: 0.0,
            _pad: 0.0,
            bands: [[0.0; 4]; 16],
        };

        let radial_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("radial-uniforms"),
            contents: bytemuck::bytes_of(&initial_radial),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let album_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("album-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let radial_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("radial-bind-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let placeholder_art = create_rgba_texture(&device, &queue, 1, 1, &[0, 0, 0, 0], "placeholder-art");
        let radial_bind_group = create_radial_bind_group(
            &device,
            &radial_bind_layout,
            &radial_uniform_buf,
            &placeholder_art,
            &album_sampler,
        );

        let radial_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("radial-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("radial.wgsl").into()),
        });
        let radial_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("radial-pipeline-layout"),
                bind_group_layouts: &[Some(&radial_bind_layout)],
                immediate_size: 0,
            });
        let radial_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("radial-pipeline"),
            layout: Some(&radial_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &radial_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &radial_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let initial_shape_samples =
            ShapeSampleSet::from_style(ShapeMode::LinearWave, &CustomShapeDef::default())
                .expect("builtin linear wave must succeed");
        let initial_shape = ShapeUniforms {
            screen_size: [width as f32, height as f32],
            widget_center: [width as f32 * 0.5, height as f32 * 0.47],
            widget_scale: [160.0, 160.0],
            sensitivity: 1.25,
            glow_intensity: 0.75,
            primary_color: [default_primary[0], default_primary[1], default_primary[2], 1.0],
            secondary_color: [
                default_secondary[0],
                default_secondary[1],
                default_secondary[2],
                1.0,
            ],
            rms: 0.0,
            spin_angle: 0.0,
            has_album_art: 0.0,
            show_center_art: 0.0,
            is_closed: 0.0,
            show_contour: 1.0,
            is_linear_wave: 1.0,
            _pad: 0.0,
            bands: [[0.0; 4]; 16],
            samples: initial_shape_samples.samples,
            contours: initial_shape_samples.contours,
        };
        let shape_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shape-uniforms"),
            contents: bytemuck::bytes_of(&initial_shape),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let shape_bind_group = create_radial_bind_group(
            &device,
            &radial_bind_layout,
            &shape_uniform_buf,
            &placeholder_art,
            &album_sampler,
        );
        let shape_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shape-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shape.wgsl").into()),
        });
        let shape_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shape-pipeline"),
            layout: Some(&radial_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shape_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shape_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // --- UI & Label Pipeline ---
        let ui_uniforms = UiUniforms {
            screen_size: [width as f32, height as f32],
            _pad: [0.0; 2],
        };
        let ui_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui-uniforms"),
            contents: bytemuck::bytes_of(&ui_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let ui_uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let ui_uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui-uniform-bind"),
            layout: &ui_uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: ui_uniform_buf.as_entire_binding(),
            }],
        });

        let ui_tex_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui-tex-layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let ui_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let dummy_tex = create_rgba_texture(&device, &queue, 1, 1, &[255, 255, 255, 255], "dummy-ui-tex");
        let dummy_label_bind_group =
            create_tex_bind_group(&device, &ui_tex_bind_layout, &dummy_tex, &ui_sampler);

        let ui_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui.wgsl").into()),
        });
        let ui_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui-pipeline-layout"),
            bind_group_layouts: &[Some(&ui_uniform_layout), Some(&ui_tex_bind_layout)],
            immediate_size: 0,
        });
        let ui_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui-pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &ui_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(UiInstance::vertex_layout())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &ui_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // --- Kinetic Lyrics MSDF Pipeline ---
        let lyrics_uniforms = LyricsUniforms {
            screen_size: [width as f32, height as f32],
            atlas_size: MSDF_ATLAS_SIZE as f32,
            px_range: MSDF_RANGE_PX as f32,
        };
        let lyrics_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("lyrics-uniforms"),
            contents: bytemuck::bytes_of(&lyrics_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let lyrics_uniform_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lyrics-uniform-bind"),
            layout: &ui_uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: lyrics_uniform_buf.as_entire_binding(),
            }],
        });

        let lyrics_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lyrics-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("lyrics.wgsl").into()),
        });
        let lyrics_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lyrics-pipeline"),
            layout: Some(&ui_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &lyrics_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(LyricsInstance::vertex_layout())],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &lyrics_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let initial_ui_cap = 64usize;
        let ui_vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui-instances"),
            size: (initial_ui_cap * std::mem::size_of::<UiInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let initial_lyrics_cap = 256usize;
        let lyrics_vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lyrics-instances"),
            size: (initial_lyrics_cap * std::mem::size_of::<LyricsInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let msdf_atlas = MsdfAtlas::new(&device, &queue, &ui_tex_bind_layout, &ui_sampler);
        let preview_line = parse_elrc_or_lrc("[00:00.00] If our love's insanity, why are you my clarity?")
            .into_iter()
            .next()
            .expect("preview phrase must parse");

        Ok(Self {
            #[cfg(target_os = "windows")]
            widget_surfaces: HashMap::new(),
            surface,
            #[cfg(target_os = "windows")]
            dcomp,
            device,
            queue,
            instance,
            config,
            alpha_mode,
            backend,
            radial_pipeline,
            radial_uniform_buf,
            radial_bind_layout,
            radial_bind_group,
            shape_pipeline,
            shape_uniform_buf,
            shape_bind_group,
            cached_shape: None,
            album_sampler,
            has_album_art: false,
            target_primary: default_primary,
            target_secondary: default_secondary,
            current_primary: default_primary,
            current_secondary: default_secondary,
            ui_pipeline,
            ui_uniform_buf,
            ui_uniform_bind_group,
            ui_tex_bind_layout,
            ui_sampler,
            dummy_label_bind_group,
            label_cache: HashMap::new(),
            text_rasterizer: TextRasterizer::new(),
            ui_vertex_buf,
            ui_vertex_cap: initial_ui_cap,
            lyrics_pipeline,
            lyrics_uniform_buf,
            lyrics_uniform_bind_group,
            msdf_atlas,
            cached_phrase: None,
            preview_line,
            lyrics_vertex_buf,
            lyrics_vertex_cap: initial_lyrics_cap,
        })
    }

    pub fn alpha_mode(&self) -> wgpu::CompositeAlphaMode {
        self.alpha_mode
    }

    pub fn backend(&self) -> wgpu::Backend {
        self.backend
    }

    pub fn surface_size(&self) -> (f32, f32) {
        (self.config.width as f32, self.config.height as f32)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.resize_scaled(width, height, width, height);
    }

    pub fn resize_scaled(
        &mut self,
        swapchain_w: u32,
        swapchain_h: u32,
        display_w: u32,
        display_h: u32,
    ) {
        if swapchain_w == 0 || swapchain_h == 0 {
            return;
        }
        let max_dim = self.device.limits().max_texture_dimension_2d.max(1);
        let sw = swapchain_w.min(max_dim);
        let sh = swapchain_h.min(max_dim);
        self.config.width = sw;
        self.config.height = sh;
        self.surface.configure(&self.device, &self.config);

        #[cfg(target_os = "windows")]
        {
            let scale_x = (display_w.max(1) as f32) / (sw as f32);
            let scale_y = (display_h.max(1) as f32) / (sh as f32);
            self.dcomp.set_edit_scale_and_commit(scale_x, scale_y);
        }

        self.write_screen_uniforms(sw as f32, sh as f32);
    }

    fn write_screen_uniforms(&self, width: f32, height: f32) {
        let screen = [width, height];
        let ui_uniforms = UiUniforms {
            screen_size: screen,
            _pad: [0.0; 2],
        };
        self.queue
            .write_buffer(&self.ui_uniform_buf, 0, bytemuck::bytes_of(&ui_uniforms));

        let lyrics_uniforms = LyricsUniforms {
            screen_size: screen,
            atlas_size: MSDF_ATLAS_SIZE as f32,
            px_range: MSDF_RANGE_PX as f32,
        };
        self.queue.write_buffer(
            &self.lyrics_uniform_buf,
            0,
            bytemuck::bytes_of(&lyrics_uniforms),
        );
    }

    /// Updates album art texture and target palette from encoded image bytes (or resets to default).
    pub fn set_album_art_bytes(&mut self, encoded: Option<&[u8]>) {
        match encoded.and_then(|bytes| decode_album_art_and_palette(bytes).ok()) {
            Some(DecodedAlbumArt {
                width,
                height,
                rgba,
                primary_rgb,
                secondary_rgb,
            }) => {
                let tex = create_rgba_texture(
                    &self.device,
                    &self.queue,
                    width,
                    height,
                    &rgba,
                    "album-art-tex",
                );
                self.radial_bind_group = create_radial_bind_group(
                    &self.device,
                    &self.radial_bind_layout,
                    &self.radial_uniform_buf,
                    &tex,
                    &self.album_sampler,
                );
                self.shape_bind_group = create_radial_bind_group(
                    &self.device,
                    &self.radial_bind_layout,
                    &self.shape_uniform_buf,
                    &tex,
                    &self.album_sampler,
                );
                self.has_album_art = true;
                self.target_primary = primary_rgb;
                self.target_secondary = secondary_rgb;
            }
            None => {
                self.has_album_art = false;
                self.target_primary = [0.24, 0.84, 0.96];
                self.target_secondary = [0.78, 0.98, 0.92];
            }
        }
    }

    fn ensure_label_bind_group(&mut self, slot: &str, text: &str, spec: LabelSpec) {
        let w = spec.width.max(4);
        let h = spec.height.max(4);
        let font_bits = spec.font_size.to_bits();
        let needs_rebuild = match self.label_cache.get(slot) {
            Some(existing) => {
                existing.text != text
                    || existing.width != w
                    || existing.height != h
                    || existing.font_bits != font_bits
            }
            None => true,
        };
        if !needs_rebuild {
            return;
        }

        let rgba = self.text_rasterizer.rasterize(
            text,
            LabelSpec {
                width: w,
                height: h,
                ..spec
            },
        );
        let tex = create_rgba_texture(&self.device, &self.queue, w, h, &rgba, slot);
        let bind_group =
            create_tex_bind_group(&self.device, &self.ui_tex_bind_layout, &tex, &self.ui_sampler);

        self.label_cache.insert(
            slot.to_string(),
            CachedLabel {
                text: text.to_string(),
                width: w,
                height: h,
                font_bits,
                bind_group,
            },
        );
    }

    /// Pre-warms MSDF glyph tiles in the background for every word in `track`.
    pub fn prewarm_lyrics(&mut self, track: &LyricsTrack) {
        for line in &track.lines {
            for word in &line.words {
                self.msdf_atlas.prewarm_text(&word.text, false);
                self.msdf_atlas.prewarm_text(&word.text, true);
            }
        }
    }

    pub fn render(&mut self, state: &SceneRenderState<'_>) -> Result<(), String> {
        self.msdf_atlas.drain_baked(&self.queue, 16);

        // Smooth palette transition when switching tracks.
        for c in 0..3 {
            self.current_primary[c] += (self.target_primary[c] - self.current_primary[c]) * 0.12;
            self.current_secondary[c] +=
                (self.target_secondary[c] - self.current_secondary[c]) * 0.12;
        }

        let mut packed = [[0.0f32; 4]; 16];
        for (i, slot) in packed.iter_mut().enumerate() {
            *slot = [
                state.bands[i * 4],
                state.bands[i * 4 + 1],
                state.bands[i * 4 + 2],
                state.bands[i * 4 + 3],
            ];
        }

        #[cfg(target_os = "windows")]
        if !state.edit_mode {
            return self.render_locked_multi_visual(state, packed);
        }

        #[cfg(target_os = "windows")]
        self.dcomp.attach_edit_mode();

        let screen_w = self.config.width as f32;
        let screen_h = self.config.height as f32;
        self.write_screen_uniforms(screen_w, screen_h);

        // Collect UI draw batches: (instances, optional_label_key)
        let mut solid_instances: Vec<UiInstance> = Vec::new();
        let mut label_draws: Vec<(String, UiInstance)> = Vec::new();
        let mut lyrics_instances: Vec<LyricsInstance> = Vec::new();
        let mut radial_widget: Option<&WidgetConfig> = None;

        let mut sorted_indices: Vec<usize> = (0..state.profile.widgets.len()).collect();
        sorted_indices.sort_by_key(|&i| state.profile.widgets[i].z_index);

        let accent = self.current_primary;
        let accent_hi = self.current_secondary;

        // Pre-prepare Edit Mode banner label if active.
        if state.edit_mode {
            let banner_w = 560.0f32.min(screen_w - 40.0);
            let banner_left = (screen_w - banner_w) * 0.5;
            solid_instances.push(UiInstance {
                rect: [banner_left, 16.0, banner_w, 36.0],
                color: [0.06, 0.08, 0.13, 0.85],
                border_color: [accent[0], accent[1], accent[2], 0.85],
                params: [18.0, 1.5, 0.0, 0.0],
            });
            self.ensure_label_bind_group(
                "edit_banner",
                "EDIT MODE  •  Drag widgets, resize corner, or click Controls  •  Ctrl+Shift+E / Esc to Lock",
                LabelSpec {
                    width: banner_w as u32,
                    height: 26,
                    font_size: 14.0,
                    bold: true,
                    color_rgba: [255, 255, 255, 255],
                    centered: true,
                },
            );
            label_draws.push((
                "edit_banner".to_string(),
                UiInstance {
                    rect: [banner_left, 23.0, banner_w, 26.0],
                    color: [0.95, 0.98, 1.0, 1.0],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 1.0, 0.0],
                },
            ));

            if state.snap_guides.vertical_center {
                solid_instances.push(UiInstance {
                    rect: [screen_w * 0.5 - 1.0, 0.0, 2.0, screen_h],
                    color: [accent[0], accent[1], accent[2], 0.45],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 0.0, 0.0],
                });
            }
            if state.snap_guides.horizontal_center {
                solid_instances.push(UiInstance {
                    rect: [0.0, screen_h * 0.5 - 1.0, screen_w, 2.0],
                    color: [accent[0], accent[1], accent[2], 0.45],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 0.0, 0.0],
                });
            }
        }

        let ui_scale = state.render_scale.clamp(0.5, 1.0);
        let mon_w = if state.monitor_size.0 > 1.0 {
            state.monitor_size.0
        } else {
            screen_w
        };
        let mon_h = if state.monitor_size.1 > 1.0 {
            state.monitor_size.1
        } else {
            screen_h
        };
        let (vp_x, vp_y) = state.viewport_origin;
        let to_viewport_rect = |bounds| {
            let r = PixelRect::from_normalized(bounds, mon_w, mon_h);
            PixelRect {
                left: r.left - vp_x,
                top: r.top - vp_y,
                right: r.right - vp_x,
                bottom: r.bottom - vp_y,
            }
        };

        for idx in sorted_indices {
            let widget = &state.profile.widgets[idx];
            if !widget.visible {
                continue;
            }
            let rect = to_viewport_rect(widget.bounds);

            match widget.kind {
                WidgetKind::Visualizer => {
                    radial_widget = Some(widget);
                }
                WidgetKind::PlaybackControls => {
                    self.prepare_playback_controls(
                        widget,
                        rect,
                        ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut solid_instances,
                        &mut label_draws,
                    );
                }
                WidgetKind::ClockInfo => {
                    self.prepare_clock(widget, rect, ui_scale, state.clock_text, &mut label_draws);
                }
                WidgetKind::KineticLyrics => {
                    let _ = self.prepare_lyrics(
                        widget,
                        rect,
                        ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut lyrics_instances,
                    );
                }
            }

            // Edit mode selection frame + corner resize handle.
            if state.edit_mode {
                let is_sel = state.selected_widget == Some(idx);
                solid_instances.push(UiInstance {
                    rect: [rect.left, rect.top, rect.width(), rect.height()],
                    color: [accent[0], accent[1], accent[2], if is_sel { 0.12 } else { 0.04 }],
                    border_color: [
                        accent[0],
                        accent[1],
                        accent[2],
                        if is_sel { 0.95 } else { 0.45 },
                    ],
                    params: [12.0, if is_sel { 2.0 } else { 1.2 }, 0.0, 0.0],
                });
                solid_instances.push(UiInstance {
                    rect: [rect.right - 14.0, rect.bottom - 14.0, 14.0, 14.0],
                    color: [accent_hi[0], accent_hi[1], accent_hi[2], 0.95],
                    border_color: [0.04, 0.06, 0.10, 1.0],
                    params: [4.0, 1.0, 0.0, 0.0],
                });
            }
        }

        // Update radial or custom-shape uniforms if Visualizer widget is visible.
        let mut has_radial = false;
        let mut has_shape = false;
        if let Some(vis) = radial_widget {
            let r = to_viewport_rect(vis.bounds);
            let (rad, shp, _, _) = self.prepare_visualizer(
                vis,
                r,
                screen_w,
                screen_h,
                ui_scale,
                packed,
                state.rms,
                state.spin_angle,
            );
            has_radial = rad;
            has_shape = shp;
        }

        let lyrics_count = lyrics_instances.len() as u32;
        if lyrics_count > 0 {
            upload_vertex_instances(
                &self.device,
                &self.queue,
                &mut self.lyrics_vertex_buf,
                &mut self.lyrics_vertex_cap,
                &lyrics_instances,
                "lyrics-instances",
            );
        }

        // Build unified instance buffer: [solid_instances..., label_instances...]
        let solid_count = solid_instances.len() as u32;
        let mut all_instances = solid_instances;
        let mut label_ranges: Vec<(String, u32)> = Vec::with_capacity(label_draws.len());
        for (key, inst) in label_draws {
            let start = all_instances.len() as u32;
            all_instances.push(inst);
            label_ranges.push((key, start));
        }

        let ui_count = all_instances.len() as u32;
        if ui_count > 0 {
            upload_vertex_instances(
                &self.device,
                &self.queue,
                &mut self.ui_vertex_buf,
                &mut self.ui_vertex_cap,
                &all_instances,
                "ui-instances",
            );
        }

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                #[cfg(target_os = "windows")]
                self.dcomp.commit();
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("Surface validation error".to_string());
            }
        };

        self.encode_and_present_frame(
            frame,
            has_radial,
            has_shape,
            lyrics_count,
            ui_count,
            solid_count,
            &label_ranges,
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_playback_controls(
        &mut self,
        widget: &WidgetConfig,
        rect: PixelRect,
        ui_scale: f32,
        state: &SceneRenderState<'_>,
        accent: [f32; 3],
        accent_hi: [f32; 3],
        solid_instances: &mut Vec<UiInstance>,
        label_draws: &mut Vec<(String, UiInstance)>,
    ) -> i32 {
        let layout = controls_layout_scaled(rect, ui_scale);
        let glass_a = widget.style.glass_opacity.clamp(0.15, 0.92);
        solid_instances.push(UiInstance {
            rect: [rect.left, rect.top, rect.width(), rect.height()],
            color: [0.05, 0.07, 0.11, glass_a],
            border_color: [1.0, 1.0, 1.0, 0.16],
            params: [18.0 * ui_scale, 1.2 * ui_scale, 0.0, 0.0],
        });

        let display_title = if state.track_title.is_empty() {
            "No Active Media Session".to_string()
        } else if state.track_artist.is_empty() {
            state.track_title.to_string()
        } else {
            format!("{} — {}", state.track_artist, state.track_title)
        };
        let title_slot = format!("{}:track_title", widget.id);
        self.ensure_label_bind_group(
            &title_slot,
            &display_title,
            LabelSpec {
                width: layout.title_area.width() as u32,
                height: layout.title_area.height() as u32,
                font_size: 15.0 * ui_scale,
                bold: true,
                color_rgba: [255, 255, 255, 255],
                centered: false,
            },
        );
        label_draws.push((
            title_slot,
            UiInstance {
                rect: [
                    layout.title_area.left,
                    layout.title_area.top,
                    layout.title_area.width(),
                    layout.title_area.height(),
                ],
                color: [0.95, 0.97, 1.0, 0.96],
                border_color: [0.0; 4],
                params: [0.0, 0.0, 1.0, 0.0],
            },
        ));

        if widget.style.show_timer {
            let timer_slot = format!("{}:timer", widget.id);
            self.ensure_label_bind_group(
                &timer_slot,
                state.timer_text,
                LabelSpec {
                    width: layout.timer_area.width() as u32,
                    height: layout.timer_area.height() as u32,
                    font_size: 13.0 * ui_scale,
                    bold: false,
                    color_rgba: [255, 255, 255, 255],
                    centered: true,
                },
            );
            label_draws.push((
                timer_slot,
                UiInstance {
                    rect: [
                        layout.timer_area.left,
                        layout.timer_area.top + 1.0 * ui_scale,
                        layout.timer_area.width(),
                        layout.timer_area.height(),
                    ],
                    color: [0.76, 0.84, 0.92, 0.88],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 1.0, 0.0],
                },
            ));
        }

        let mut progress_px = 0;
        if widget.style.show_progress_bar {
            let pb = layout.progress_bar;
            solid_instances.push(UiInstance {
                rect: [pb.left, pb.top, pb.width(), pb.height()],
                color: [1.0, 1.0, 1.0, 0.14],
                border_color: [0.0; 4],
                params: [3.0 * ui_scale, 0.0, 0.0, 0.0],
            });
            let progress = if state.duration_ms > 0 {
                (state.position_ms as f32 / state.duration_ms as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let fill_w = (pb.width() * progress).max(4.0 * ui_scale);
            progress_px = fill_w.round() as i32;
            solid_instances.push(UiInstance {
                rect: [pb.left, pb.top, fill_w, pb.height()],
                color: [accent[0], accent[1], accent[2], 0.95],
                border_color: [0.0; 4],
                params: [3.0 * ui_scale, 0.0, 0.0, 0.0],
            });
        }

        let prev_hover = state.hovered_control == Some(ControlButton::Previous);
        let play_hover = state.hovered_control == Some(ControlButton::PlayPause);
        let next_hover = state.hovered_control == Some(ControlButton::Next);

        solid_instances.push(UiInstance {
            rect: [
                layout.prev_btn.left,
                layout.prev_btn.top,
                layout.prev_btn.width(),
                layout.prev_btn.height(),
            ],
            color: if prev_hover {
                [accent_hi[0], accent_hi[1], accent_hi[2], 1.0]
            } else {
                [0.88, 0.92, 0.98, 0.85]
            },
            border_color: [0.0; 4],
            params: [0.0, 0.0, 4.0, 0.0],
        });

        solid_instances.push(UiInstance {
            rect: [
                layout.play_btn.left,
                layout.play_btn.top,
                layout.play_btn.width(),
                layout.play_btn.height(),
            ],
            color: if play_hover {
                [accent[0], accent[1], accent[2], 0.35]
            } else {
                [1.0, 1.0, 1.0, 0.12]
            },
            border_color: [accent[0], accent[1], accent[2], 0.55],
            params: [17.0 * ui_scale, 1.0 * ui_scale, 0.0, 0.0],
        });
        let inset = 4.0 * ui_scale;
        solid_instances.push(UiInstance {
            rect: [
                layout.play_btn.left + inset,
                layout.play_btn.top + inset,
                layout.play_btn.width() - inset * 2.0,
                layout.play_btn.height() - inset * 2.0,
            ],
            color: [0.97, 0.99, 1.0, 1.0],
            border_color: [0.0; 4],
            params: [0.0, 0.0, if state.is_playing { 3.0 } else { 2.0 }, 0.0],
        });

        solid_instances.push(UiInstance {
            rect: [
                layout.next_btn.left,
                layout.next_btn.top,
                layout.next_btn.width(),
                layout.next_btn.height(),
            ],
            color: if next_hover {
                [accent_hi[0], accent_hi[1], accent_hi[2], 1.0]
            } else {
                [0.88, 0.92, 0.98, 0.85]
            },
            border_color: [0.0; 4],
            params: [0.0, 0.0, 5.0, 0.0],
        });

        progress_px
    }

    fn prepare_clock(
        &mut self,
        widget: &WidgetConfig,
        rect: PixelRect,
        ui_scale: f32,
        clock_text: &str,
        label_draws: &mut Vec<(String, UiInstance)>,
    ) {
        let cw = rect.width().max(80.0 * ui_scale);
        let ch = rect.height().max(40.0 * ui_scale);
        let clock_slot = format!("{}:clock", widget.id);
        self.ensure_label_bind_group(
            &clock_slot,
            clock_text,
            LabelSpec {
                width: cw as u32,
                height: ch as u32,
                font_size: (ch * 0.58).clamp(12.0 * ui_scale, 48.0 * ui_scale),
                bold: false,
                color_rgba: [255, 255, 255, 255],
                centered: true,
            },
        );
        label_draws.push((
            clock_slot,
            UiInstance {
                rect: [rect.left, rect.top, cw, ch],
                color: [0.92, 0.96, 1.0, 0.92],
                border_color: [0.0; 4],
                params: [0.0, 0.0, 1.0, 0.0],
            },
        ));
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_lyrics(
        &mut self,
        widget: &WidgetConfig,
        rect: PixelRect,
        ui_scale: f32,
        state: &SceneRenderState<'_>,
        accent: [f32; 3],
        accent_hi: [f32; 3],
        lyrics_instances: &mut Vec<LyricsInstance>,
    ) -> Option<LyricsDirtyInfo> {
        let adjusted_pos = state.position_ms + widget.style.lyrics_offset_ms;
        let active = state
            .lyrics_track
            .and_then(|t| active_line_at(t, adjusted_pos));

        let (phrase_key, line_idx, line_ref, effective_pos) = if let Some((idx, line)) = active {
            let key = state
                .lyrics_track
                .map(|t| t.cache_key.as_str())
                .unwrap_or("");
            (format!("{}:{key}", widget.id), idx, line.clone(), adjusted_pos)
        } else if state.edit_mode {
            (
                format!("{}:__edit_preview__", widget.id),
                0,
                self.preview_line.clone(),
                4_000,
            )
        } else {
            return None;
        };

        let scaled_font = widget.style.lyrics_font_size * ui_scale;
        let width_px = rect.width().round() as i32;
        let font_bits = scaled_font.to_bits();
        let emph_bits = widget.style.lyrics_emphasis_scale.to_bits();
        let cache_hit = self.cached_phrase.as_ref().is_some_and(|c| {
            c.cache_key == phrase_key
                && c.line_index == line_idx
                && c.width_px == width_px
                && c.font_bits == font_bits
                && c.emphasis_bits == emph_bits
        });
        if !cache_hit {
            let layout = plan_kinetic_phrase(
                &line_ref,
                rect.width(),
                scaled_font,
                widget.style.lyrics_emphasis_scale,
            );
            self.cached_phrase = Some(CachedPhrase {
                cache_key: phrase_key.clone(),
                line_index: line_idx,
                width_px,
                font_bits,
                emphasis_bits: emph_bits,
                layout,
            });
        }

        let mut word_sig: Vec<(u8, u16, u8)> = Vec::new();
        if let Some(ref cached) = self.cached_phrase {
            let layout = &cached.layout;
            let vert_pad = ((rect.height() - layout.total_height) * 0.5).max(8.0 * ui_scale);
            let base_font = scaled_font;
            let instant_line = !line_ref.has_word_timings
                && widget.style.lyrics_reveal_mode == LyricsRevealMode::InstantLine;

            for (word_idx, word) in layout.words.iter().enumerate() {
                let (anim_scale, alpha, glow_boost) = if instant_line {
                    let mut quick_word = word.clone();
                    quick_word.start_ms = layout.line_start_ms + (word_idx as i64 * 40).min(320);
                    quick_word.end_ms = layout.line_end_ms;
                    evaluate_word_motion(&quick_word, layout.line_end_ms, effective_pos)
                } else {
                    evaluate_word_motion(word, layout.line_end_ms, effective_pos)
                };
                if alpha <= 0.01 {
                    continue;
                }

                let font_px = base_font * word.scale * anim_scale;
                let shaped = self.msdf_atlas.shape_word_em(&word.text, word.bold);
                let word_w_px = shaped.advance_em * font_px;
                let baseline_x = rect.left + word.rel_x - word_w_px * 0.5;
                let baseline_y = rect.top + vert_pad + word.rel_y + font_px * 0.25;

                let (color_rgb, glow_rgb) = match word.tier {
                    WordTier::Connector => ([0.84, 0.88, 0.94], accent),
                    WordTier::Normal => ([0.95, 0.96, 0.98], accent),
                    WordTier::Emphasis => (
                        [
                            (0.95 + accent_hi[0] * 0.15).min(1.0),
                            (0.92 + accent_hi[1] * 0.12).min(1.0),
                            (0.86 + accent_hi[2] * 0.14).min(1.0),
                        ],
                        accent_hi,
                    ),
                };
                let glow_alpha = ((word.glow_weight + glow_boost + state.rms * 0.45)
                    * widget.style.glow_intensity)
                    .clamp(0.0, 1.5);

                word_sig.push((
                    (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (anim_scale * 1000.0).round().clamp(0.0, u16::MAX as f32) as u16,
                    (glow_alpha * 30.0).round().clamp(0.0, 255.0) as u8,
                ));

                for g in &shaped.glyphs {
                    let Some(entry) = self.msdf_atlas.get_or_insert_glyph(
                        &self.queue,
                        g.font_id,
                        g.glyph_id,
                    ) else {
                        continue;
                    };

                    let quad_left =
                        baseline_x + (g.x_em + entry.bbox_x_min_em - entry.pad_em) * font_px;
                    let quad_top = baseline_y - (entry.bbox_y_max_em + entry.pad_em) * font_px;
                    let quad_w = entry.tile_w * entry.em_per_tile_px * font_px;
                    let quad_h = entry.tile_h * entry.em_per_tile_px * font_px;

                    lyrics_instances.push(LyricsInstance {
                        rect: [quad_left, quad_top, quad_w, quad_h],
                        uv_rect: entry.uv_rect,
                        color: [color_rgb[0], color_rgb[1], color_rgb[2], alpha],
                        glow_color: [glow_rgb[0], glow_rgb[1], glow_rgb[2], glow_alpha],
                    });
                }
            }
        }

        if lyrics_instances.is_empty() {
            None
        } else {
            Some(LyricsDirtyInfo {
                phrase_key,
                line_idx,
                words: word_sig,
            })
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_visualizer(
        &mut self,
        vis: &WidgetConfig,
        r: PixelRect,
        screen_w: f32,
        screen_h: f32,
        ui_scale: f32,
        packed: [[f32; 4]; 16],
        rms: f32,
        spin_angle: f32,
    ) -> (bool, bool, [f32; 3], [f32; 3]) {
        let (p_col, s_col) = match vis.style.palette_mode {
            PaletteMode::AlbumArt => (self.current_primary, self.current_secondary),
            PaletteMode::Custom => (vis.style.primary_color, vis.style.secondary_color),
        };
        let spin = if vis.style.spin_album_art {
            spin_angle
        } else {
            0.0
        };

        if vis.style.shape_mode == ShapeMode::RadialCircle {
            let half = (r.width().min(r.height()) * 0.5).max(40.0 * ui_scale);
            let uniforms = RadialUniforms {
                screen_size: [screen_w, screen_h],
                widget_center: [r.center_x(), r.center_y()],
                widget_half_size: half,
                inner_radius_ratio: vis.style.inner_radius_ratio,
                sensitivity: vis.style.sensitivity,
                glow_intensity: vis.style.glow_intensity,
                primary_color: [p_col[0], p_col[1], p_col[2], 1.0],
                secondary_color: [s_col[0], s_col[1], s_col[2], 1.0],
                rms,
                spin_angle: spin,
                has_album_art: if self.has_album_art && vis.style.show_album_art {
                    1.0
                } else {
                    0.0
                },
                _pad: 0.0,
                bands: packed,
            };
            self.queue
                .write_buffer(&self.radial_uniform_buf, 0, bytemuck::bytes_of(&uniforms));
            (true, false, p_col, s_col)
        } else {
            let cache_hit = self.cached_shape.as_ref().is_some_and(|c| {
                c.mode == vis.style.shape_mode && c.custom == vis.style.custom_shape
            });
            if !cache_hit {
                let sample_set = match ShapeSampleSet::from_style(
                    vis.style.shape_mode,
                    &vis.style.custom_shape,
                ) {
                    Ok(set) => set,
                    Err(_) => ShapeSampleSet::from_style(
                        ShapeMode::RadialCircle,
                        &vis.style.custom_shape,
                    )
                    .expect("circle shape fallback must succeed"),
                };
                self.cached_shape = Some(CachedShape {
                    mode: vis.style.shape_mode,
                    custom: vis.style.custom_shape.clone(),
                    sample_set,
                });
            }

            let sample_set = &self
                .cached_shape
                .as_ref()
                .expect("cached_shape populated above")
                .sample_set;

            let half_min = (r.width().min(r.height()) * 0.5).max(40.0 * ui_scale);
            let scale = if sample_set.is_linear_wave {
                [
                    (r.width() * 0.5).max(80.0 * ui_scale),
                    (r.height() * 0.5).max(40.0 * ui_scale),
                ]
            } else {
                [half_min, half_min]
            };

            let show_center_art = vis.style.show_album_art && !sample_set.is_linear_wave;
            let uniforms = ShapeUniforms {
                screen_size: [screen_w, screen_h],
                widget_center: [r.center_x(), r.center_y()],
                widget_scale: scale,
                sensitivity: vis.style.sensitivity,
                glow_intensity: vis.style.glow_intensity,
                primary_color: [p_col[0], p_col[1], p_col[2], 1.0],
                secondary_color: [s_col[0], s_col[1], s_col[2], 1.0],
                rms,
                spin_angle: spin,
                has_album_art: if self.has_album_art { 1.0 } else { 0.0 },
                show_center_art: if show_center_art { 1.0 } else { 0.0 },
                is_closed: if sample_set.closed { 1.0 } else { 0.0 },
                show_contour: if sample_set.show_contour { 1.0 } else { 0.0 },
                is_linear_wave: if sample_set.is_linear_wave { 1.0 } else { 0.0 },
                _pad: 0.0,
                bands: packed,
                samples: sample_set.samples,
                contours: sample_set.contours,
            };
            self.queue
                .write_buffer(&self.shape_uniform_buf, 0, bytemuck::bytes_of(&uniforms));
            (false, true, p_col, s_col)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_and_present_frame(
        &self,
        frame: wgpu::SurfaceTexture,
        has_radial: bool,
        has_shape: bool,
        lyrics_count: u32,
        ui_count: u32,
        solid_count: u32,
        label_ranges: &[(String, u32)],
    ) {
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("scene-encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if has_radial {
                pass.set_pipeline(&self.radial_pipeline);
                pass.set_bind_group(0, &self.radial_bind_group, &[]);
                pass.draw(0..6, 0..1);
            }
            if has_shape {
                pass.set_pipeline(&self.shape_pipeline);
                pass.set_bind_group(0, &self.shape_bind_group, &[]);
                pass.draw(0..6, 0..193);
            }

            if lyrics_count > 0 {
                pass.set_pipeline(&self.lyrics_pipeline);
                pass.set_bind_group(0, &self.lyrics_uniform_bind_group, &[]);
                pass.set_bind_group(1, self.msdf_atlas.bind_group(), &[]);
                pass.set_vertex_buffer(0, self.lyrics_vertex_buf.slice(..));
                pass.draw(0..6, 0..lyrics_count);
            }

            if ui_count > 0 {
                pass.set_pipeline(&self.ui_pipeline);
                pass.set_bind_group(0, &self.ui_uniform_bind_group, &[]);
                pass.set_vertex_buffer(0, self.ui_vertex_buf.slice(..));

                if solid_count > 0 {
                    pass.set_bind_group(1, &self.dummy_label_bind_group, &[]);
                    pass.draw(0..6, 0..solid_count);
                }

                for (key, inst_idx) in label_ranges {
                    if let Some(cached) = self.label_cache.get(key) {
                        pass.set_bind_group(1, &cached.bind_group, &[]);
                        pass.draw(0..6, *inst_idx..(*inst_idx + 1));
                    }
                }
            }
        }

        self.queue.submit(Some(encoder.finish()));
        self.queue.present(frame);
    }

    #[cfg(target_os = "windows")]
    fn render_locked_multi_visual(
        &mut self,
        state: &SceneRenderState<'_>,
        packed: [[f32; 4]; 16],
    ) -> Result<(), String> {
        let mon_w = if state.monitor_size.0 > 1.0 {
            state.monitor_size.0.round() as u32
        } else {
            self.config.width.max(32)
        };
        let mon_h = if state.monitor_size.1 > 1.0 {
            state.monitor_size.1.round() as u32
        } else {
            self.config.height.max(32)
        };
        let rscale = state.render_scale.clamp(0.5, 1.0);
        let scale_bits = rscale.to_bits();
        let max_dim = self.device.limits().max_texture_dimension_2d.max(1);

        // Drop slots for widgets removed from the profile (surface drops before visual).
        self.widget_surfaces
            .retain(|id, _| state.profile.widgets.iter().any(|w| w.visible && &w.id == id));

        let mut sorted_indices: Vec<usize> = (0..state.profile.widgets.len()).collect();
        sorted_indices.sort_by_key(|&i| state.profile.widgets[i].z_index);

        let accent = self.current_primary;
        let accent_hi = self.current_secondary;
        let mut ordered_active_ids: Vec<String> = Vec::with_capacity(sorted_indices.len());
        let mut needs_commit = false;

        for idx in sorted_indices {
            let widget = &state.profile.widgets[idx];
            if !widget.visible {
                continue;
            }

            let phys_vp = compute_widget_surface_rect(widget, mon_w, mon_h);
            let (wx, wy, ww, wh) = phys_vp;
            let sw = ((ww as f32 * rscale).round().max(32.0) as u32).min(max_dim);
            let sh = ((wh as f32 * rscale).round().max(32.0) as u32).min(max_dim);
            let sx = (sw as f32) / (ww as f32);
            let sy = (sh as f32) / (wh as f32);
            let local_ui_scale = sx.min(sy).clamp(0.5, 1.0);

            let phys_widget = PixelRect::from_normalized(widget.bounds, mon_w as f32, mon_h as f32);
            let local_rect = PixelRect {
                left: (phys_widget.left - wx as f32) * sx,
                top: (phys_widget.top - wy as f32) * sy,
                right: (phys_widget.right - wx as f32) * sx,
                bottom: (phys_widget.bottom - wy as f32) * sy,
            };

            let mut solid_instances: Vec<UiInstance> = Vec::new();
            let mut label_draws: Vec<(String, UiInstance)> = Vec::new();
            let mut lyrics_instances: Vec<LyricsInstance> = Vec::new();
            let mut has_radial = false;
            let mut has_shape = false;

            let sig = match widget.kind {
                WidgetKind::Visualizer => {
                    let (rad, shp, p_col, s_col) = self.prepare_visualizer(
                        widget,
                        local_rect,
                        sw as f32,
                        sh as f32,
                        local_ui_scale,
                        packed,
                        state.rms,
                        state.spin_angle,
                    );
                    has_radial = rad;
                    has_shape = shp;

                    let is_quiet =
                        state.rms < 0.0015 && state.bands.iter().all(|&b| b < 0.0015);
                    let idle_static = !state.is_playing && is_quiet;
                    WidgetDirtySignature::Visualizer {
                        idle_static,
                        key: VisualizerStaticKey {
                            rect: phys_vp,
                            scale_bits,
                            shape_mode: widget.style.shape_mode,
                            palette_mode: widget.style.palette_mode,
                            primary_bits: p_col.map(f32::to_bits),
                            secondary_bits: s_col.map(f32::to_bits),
                            has_album_art: self.has_album_art,
                            show_album_art: widget.style.show_album_art,
                            inner_radius_bits: widget.style.inner_radius_ratio.to_bits(),
                            sensitivity_bits: widget.style.sensitivity.to_bits(),
                            glow_bits: widget.style.glow_intensity.to_bits(),
                            spin_bits: if widget.style.spin_album_art {
                                state.spin_angle.to_bits()
                            } else {
                                0
                            },
                            custom_shape: widget.style.custom_shape.clone(),
                        },
                    }
                }
                WidgetKind::ClockInfo => {
                    self.prepare_clock(
                        widget,
                        local_rect,
                        local_ui_scale,
                        state.clock_text,
                        &mut label_draws,
                    );
                    WidgetDirtySignature::Clock {
                        text: state.clock_text.to_string(),
                        rect: phys_vp,
                        scale_bits,
                    }
                }
                WidgetKind::PlaybackControls => {
                    let progress_px = self.prepare_playback_controls(
                        widget,
                        local_rect,
                        local_ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut solid_instances,
                        &mut label_draws,
                    );
                    WidgetDirtySignature::PlaybackControls {
                        title: state.track_title.to_string(),
                        artist: state.track_artist.to_string(),
                        timer: state.timer_text.to_string(),
                        is_playing: state.is_playing,
                        progress_px,
                        show_timer: widget.style.show_timer,
                        show_progress_bar: widget.style.show_progress_bar,
                        glass_bits: widget.style.glass_opacity.to_bits(),
                        accent_bits: accent.map(f32::to_bits),
                        rect: phys_vp,
                        scale_bits,
                    }
                }
                WidgetKind::KineticLyrics => {
                    let Some(info) = self.prepare_lyrics(
                        widget,
                        local_rect,
                        local_ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut lyrics_instances,
                    ) else {
                        // Detach empty Lyrics visual during instrumental breaks / no lyrics.
                        continue;
                    };
                    WidgetDirtySignature::Lyrics {
                        phrase_key: info.phrase_key,
                        line_idx: info.line_idx,
                        words: info.words,
                        accent_bits: accent.map(f32::to_bits),
                        accent_hi_bits: accent_hi.map(f32::to_bits),
                        font_bits: widget.style.lyrics_font_size.to_bits(),
                        emphasis_bits: widget.style.lyrics_emphasis_scale.to_bits(),
                        glow_bits: widget.style.glow_intensity.to_bits(),
                        rect: phys_vp,
                        scale_bits,
                    }
                }
            };

            let mut slot = if let Some(existing) = self.widget_surfaces.remove(&widget.id) {
                existing
            } else {
                let (visual, scale_transform) = self.dcomp.create_child_visual()?;
                let slot_surface = unsafe {
                    self.instance.create_surface_unsafe(
                        wgpu::SurfaceTargetUnsafe::CompositionVisual(
                            windows_core::Interface::as_raw(&visual),
                        ),
                    )
                }
                .map_err(|e| format!("create_surface_unsafe (widget '{}') failed: {e}", widget.id))?;
                let slot_config = wgpu::SurfaceConfiguration {
                    width: sw,
                    height: sh,
                    view_formats: vec![],
                    ..self.config
                };
                slot_surface.configure(&self.device, &slot_config);
                unsafe {
                    let _ = visual.SetOffsetX2(wx as f32);
                    let _ = visual.SetOffsetY2(wy as f32);
                    let _ = scale_transform.SetScaleX2((ww as f32) / (sw as f32));
                    let _ = scale_transform.SetScaleY2((wh as f32) / (sh as f32));
                }
                needs_commit = true;
                WidgetSurfaceSlot {
                    surface: slot_surface,
                    config: slot_config,
                    visual,
                    scale_transform,
                    physical_rect: phys_vp,
                    render_scale_bits: scale_bits,
                    last_dirty: None,
                }
            };

            if slot.physical_rect != phys_vp
                || slot.config.width != sw
                || slot.config.height != sh
                || slot.render_scale_bits != scale_bits
            {
                slot.config.width = sw;
                slot.config.height = sh;
                slot.surface.configure(&self.device, &slot.config);
                unsafe {
                    let _ = slot.visual.SetOffsetX2(wx as f32);
                    let _ = slot.visual.SetOffsetY2(wy as f32);
                    let _ = slot.scale_transform.SetScaleX2((ww as f32) / (sw as f32));
                    let _ = slot.scale_transform.SetScaleY2((wh as f32) / (sh as f32));
                }
                slot.physical_rect = phys_vp;
                slot.render_scale_bits = scale_bits;
                slot.last_dirty = None;
                needs_commit = true;
            }

            ordered_active_ids.push(widget.id.clone());

            if sig.matches_cached(slot.last_dirty.as_ref()) {
                self.widget_surfaces.insert(widget.id.clone(), slot);
                continue;
            }

            let lyrics_count = lyrics_instances.len() as u32;
            if lyrics_count > 0 {
                upload_vertex_instances(
                    &self.device,
                    &self.queue,
                    &mut self.lyrics_vertex_buf,
                    &mut self.lyrics_vertex_cap,
                    &lyrics_instances,
                    "lyrics-instances",
                );
            }

            let solid_count = solid_instances.len() as u32;
            let mut all_instances = solid_instances;
            let mut label_ranges: Vec<(String, u32)> = Vec::with_capacity(label_draws.len());
            for (key, inst) in label_draws {
                let start = all_instances.len() as u32;
                all_instances.push(inst);
                label_ranges.push((key, start));
            }
            let ui_count = all_instances.len() as u32;
            if ui_count > 0 {
                upload_vertex_instances(
                    &self.device,
                    &self.queue,
                    &mut self.ui_vertex_buf,
                    &mut self.ui_vertex_cap,
                    &all_instances,
                    "ui-instances",
                );
            }

            self.write_screen_uniforms(sw as f32, sh as f32);

            let frame_result = slot.surface.get_current_texture();
            let mut render_err: Option<String> = None;
            match frame_result {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    self.encode_and_present_frame(
                        frame,
                        has_radial,
                        has_shape,
                        lyrics_count,
                        ui_count,
                        solid_count,
                        &label_ranges,
                    );
                    slot.last_dirty = Some(sig);
                }
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                    slot.surface.configure(&self.device, &slot.config);
                    slot.last_dirty = None;
                    needs_commit = true;
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
                wgpu::CurrentSurfaceTexture::Validation => {
                    render_err = Some(format!(
                        "Surface validation error for widget '{}'",
                        widget.id
                    ));
                }
            }

            self.widget_surfaces.insert(widget.id.clone(), slot);
            if let Some(err) = render_err {
                return Err(err);
            }
        }

        let ordered_refs: Vec<(
            &str,
            &windows::Win32::Graphics::DirectComposition::IDCompositionVisual,
        )> = ordered_active_ids
            .iter()
            .filter_map(|id| self.widget_surfaces.get(id).map(|s| (id.as_str(), &s.visual)))
            .collect();
        if self.dcomp.sync_locked_visuals(&ordered_refs) || needs_commit {
            self.dcomp.commit();
        }

        Ok(())
    }
}

fn upload_vertex_instances<T: Pod>(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buf: &mut wgpu::Buffer,
    cap: &mut usize,
    items: &[T],
    label: &str,
) {
    if items.len() > *cap {
        let next_cap = items.len().next_power_of_two().max(64);
        *buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: (next_cap * std::mem::size_of::<T>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        *cap = next_cap;
    }
    queue.write_buffer(buf, 0, bytemuck::cast_slice(items));
}

fn create_rgba_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u32,
    height: u32,
    rgba: &[u8],
    label: &str,
) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    tex
}

fn create_radial_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    art_tex: &wgpu::Texture,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let view = art_tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("radial-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn create_tex_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    tex: &wgpu::Texture,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ui-tex-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}
