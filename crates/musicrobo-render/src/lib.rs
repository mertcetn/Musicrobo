pub mod backdrop;
pub mod msdf;
pub mod palette;
pub mod shape;
pub mod text;

use backdrop::fallback_glass_backdrop;
use bytemuck::{Pod, Zeroable};
use msdf::{MSDF_ATLAS_SIZE, MSDF_RANGE_PX, MsdfAtlas, TextShapeOptions};
use musicrobo_core::{
    BarDirection, BarShape, ControlsAccentMode, ControlsThemeMode, CustomShapeDef, EvalContext,
    EvaluatedStyle, LyricsRevealMode, PaletteMode, ParsedStyleScript, PixelRect, ShapeAspectMode,
    ShapeMode, SnapGuides, WidgetConfig, WidgetKind, WidgetProfile, compute_widget_surface_rect,
    evaluate_script, parse_style_script,
};
use musicrobo_lyrics::planner::{
    KineticPhraseLayout, PlannedWord, WordTier, active_line_at, evaluate_word_motion,
    plan_kinetic_phrase,
};
use musicrobo_lyrics::{LyricsTrack, parse_elrc_or_lrc};
use palette::{DecodedAlbumArt, decode_album_art_and_palette};
use shape::ShapeSampleSet;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use text::{LabelSpec, TextAlign, TextRasterizer};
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
    show_center_core: f32,
    bands: [[f32; 4]; 16],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShapeUniforms {
    screen_size: [f32; 2],
    widget_center: [f32; 2],
    widget_scale: [f32; 2],
    glow_intensity: f32,
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    pulse_strength: f32,
    _pad: f32,
    primary_color: [f32; 4],
    secondary_color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShapeInstance {
    seg_a: [f32; 2],
    seg_b: [f32; 2],
    color: [f32; 4],
    tip_color: [f32; 4],
    params: [f32; 4],
    glow_color: [f32; 4],
}

impl ShapeInstance {
    fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ShapeInstance>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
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
    border_color: [f32; 4],
    bg_color: [f32; 4],
    style_params: [f32; 4],
    xform: [f32; 4],
    pivot_anim: [f32; 4],
    bg_meta: [f32; 4],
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
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 80,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 96,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 112,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 128,
                    shader_location: 8,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 144,
                    shader_location: 9,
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

/// Interactive regions inside a `PlaybackControls` widget.
#[derive(Debug, Clone, Copy)]
pub struct ControlsLayout {
    pub compact: bool,
    pub eq_area: PixelRect,
    pub eyebrow_area: PixelRect,
    pub timer_area: PixelRect,
    pub title_area: PixelRect,
    pub artist_area: PixelRect,
    pub prev_btn: PixelRect,
    pub play_btn: PixelRect,
    pub next_btn: PixelRect,
    pub progress_bar: PixelRect,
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
    let w = rect.width();
    let h = rect.height();
    let compact = h < 96.0 * s || w < 390.0 * s;

    if compact {
        let play_size = (h * 0.72).clamp(26.0 * s, 44.0 * s).min(w * 0.28);
        let small_size = (h * 0.56).clamp(22.0 * s, 36.0 * s).min(w * 0.22);
        let gap = (4.0 * s).min((w * 0.015).max(2.0 * s));
        let pad_left = (h * 0.26).clamp(8.0 * s, 18.0 * s);
        let pad_right = (h * 0.34).clamp(10.0 * s, 24.0 * s);
        let cy = rect.center_y() - 1.0 * s;

        let prev_btn = PixelRect {
            left: rect.left + pad_left,
            top: cy - small_size * 0.5,
            right: rect.left + pad_left + small_size,
            bottom: cy + small_size * 0.5,
        };
        let play_btn = PixelRect {
            left: prev_btn.right + gap,
            top: cy - play_size * 0.5,
            right: prev_btn.right + gap + play_size,
            bottom: cy + play_size * 0.5,
        };
        let next_btn = PixelRect {
            left: play_btn.right + gap,
            top: cy - small_size * 0.5,
            right: play_btn.right + gap + small_size,
            bottom: cy + small_size * 0.5,
        };

        let pb_inset = (h * 0.42).clamp(12.0 * s, 26.0 * s).min(w * 0.20);
        let progress_bar = PixelRect {
            left: rect.left + pb_inset,
            top: rect.bottom - 3.5 * s,
            right: (rect.right - pb_inset).max(rect.left + pb_inset + 8.0 * s),
            bottom: rect.bottom - 0.5 * s,
        };

        let content_right = rect.right - pad_right;
        let text_left = next_btn.right + 10.0 * s;
        let timer_w = if w >= 310.0 * s {
            (78.0 * s).min(w * 0.24)
        } else {
            0.0
        };
        let timer_h = (h * 0.34).clamp(14.0 * s, 18.0 * s);
        let timer_area = PixelRect {
            left: content_right - timer_w,
            top: cy - timer_h * 0.5,
            right: content_right,
            bottom: cy + timer_h * 0.5,
        };

        let text_right = if timer_w > 0.0 {
            (timer_area.left - 10.0 * s).max(text_left)
        } else {
            content_right.max(text_left)
        };
        let title_h = (h * 0.44).clamp(18.0 * s, 26.0 * s);
        let title_area = PixelRect {
            left: text_left,
            top: cy - title_h * 0.5,
            right: text_right,
            bottom: cy + title_h * 0.5,
        };
        let empty = PixelRect {
            left: text_left,
            top: cy,
            right: text_left,
            bottom: cy,
        };

        return ControlsLayout {
            compact: true,
            eq_area: empty,
            eyebrow_area: empty,
            timer_area,
            title_area,
            artist_area: empty,
            prev_btn,
            play_btn,
            next_btn,
            progress_bar,
        };
    }

    let pad_x = 24.0 * s;
    let pad_top = 16.0 * s;
    let pad_bottom = 18.0 * s;
    let content_left = rect.left + pad_x;
    let content_right = (rect.right - pad_x).max(content_left + 160.0 * s);

    let eyebrow_h = 14.0 * s;
    let eyebrow_top = rect.top + pad_top;
    let eq_w = 13.0 * s; // 3 bars * 3px + 2 gaps * 2px
    let eq_h = 12.0 * s;
    let eq_area = PixelRect {
        left: content_left,
        top: eyebrow_top + (eyebrow_h - eq_h) * 0.5,
        right: content_left + eq_w,
        bottom: eyebrow_top + (eyebrow_h + eq_h) * 0.5,
    };

    let timer_w = (96.0 * s).min((content_right - content_left) * 0.34);
    let timer_area = PixelRect {
        left: content_right - timer_w,
        top: eyebrow_top,
        right: content_right,
        bottom: eyebrow_top + eyebrow_h,
    };

    let eyebrow_left = eq_area.right + 8.0 * s;
    let eyebrow_area = PixelRect {
        left: eyebrow_left,
        top: eyebrow_top,
        right: (timer_area.left - 8.0 * s).max(eyebrow_left + 40.0 * s),
        bottom: eyebrow_top + eyebrow_h,
    };

    let pb_bottom = rect.bottom - pad_bottom;
    let progress_bar = PixelRect {
        left: content_left,
        top: pb_bottom - 4.0 * s,
        right: content_right,
        bottom: pb_bottom,
    };

    let mid_top = eyebrow_top + eyebrow_h + 4.0 * s;
    let mid_bottom = (progress_bar.top - 6.0 * s).max(mid_top + 48.0 * s);
    let mid_cy = (mid_top + mid_bottom) * 0.5;

    let small_size = 44.0 * s;
    let play_size = 52.0 * s;
    let gap = 6.0 * s;

    let next_btn = PixelRect {
        left: content_right - small_size,
        top: mid_cy - small_size * 0.5,
        right: content_right,
        bottom: mid_cy + small_size * 0.5,
    };
    let play_btn = PixelRect {
        left: next_btn.left - gap - play_size,
        top: mid_cy - play_size * 0.5,
        right: next_btn.left - gap,
        bottom: mid_cy + play_size * 0.5,
    };
    let prev_btn = PixelRect {
        left: play_btn.left - gap - small_size,
        top: mid_cy - small_size * 0.5,
        right: play_btn.left - gap,
        bottom: mid_cy + small_size * 0.5,
    };

    let text_right = (prev_btn.left - 14.0 * s).max(content_left + 48.0 * s);
    let title_h = 30.0 * s;
    let artist_h = 19.0 * s;
    let text_total_h = title_h + 2.0 * s + artist_h;
    let text_top = mid_cy - text_total_h * 0.5;

    let title_area = PixelRect {
        left: content_left,
        top: text_top,
        right: text_right,
        bottom: text_top + title_h,
    };
    let artist_area = PixelRect {
        left: content_left,
        top: title_area.bottom + 2.0 * s,
        right: text_right,
        bottom: title_area.bottom + 2.0 * s + artist_h,
    };

    ControlsLayout {
        compact: false,
        eq_area,
        eyebrow_area,
        timer_area,
        title_area,
        artist_area,
        prev_btn,
        play_btn,
        next_btn,
        progress_bar,
    }
}

/// Computes the normalized seek ratio (`0.0..=1.0`) for horizontal cursor coordinate `px`
/// relative to the `PlaybackControls` progress bar (clamped past either end for dragging).
pub fn seek_ratio_for_x(rect: PixelRect, px: f32) -> f32 {
    let layout = controls_layout(rect);
    ((px - layout.progress_bar.left) / layout.progress_bar.width().max(1.0)).clamp(0.0, 1.0)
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
    pub track_source: &'a str,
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
    pub system_dark_theme: bool,
    pub wallpaper_accent_rgb: [f32; 3],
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
    words: Vec<(u8, u8, u16, u8, i16)>,
    script_hash: u64,
    dynamic_tick: u32,
}

struct CachedLabel {
    text: String,
    width: u32,
    height: u32,
    font_bits: u32,
    weight: u16,
    letter_spacing_bits: u32,
    line_height_bits: u32,
    color_rgba: [u8; 4],
    monospace: bool,
    single_line: bool,
    align: TextAlign,
    bind_group: wgpu::BindGroup,
}

/// Backdrop compositing mode for the `PlaybackControls` frosted glass card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ControlsBackdropMode {
    /// Pure real-alpha translucent frosted glass (lets live wallpapers shine through directly).
    PureTranslucent = 0,
    /// Verified static Windows wallpaper blurred (`22px`) + saturated (`1.5`).
    StaticBlurred = 1,
    /// Verified live wallpaper capture blurred (`22px`) + saturated (`1.5`).
    LiveBlurred = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UiTexSource {
    Dummy,
    ControlsBackdrop,
    IconPrev,
    IconPlay,
    IconPause,
    IconNext,
    Label(String),
}

struct CachedShape {
    mode: ShapeMode,
    custom: CustomShapeDef,
    bar_count: u32,
    inner_radius_bits: u32,
    sample_set: ShapeSampleSet,
}

#[cfg(target_os = "windows")]
struct DCompVisualState {
    hwnd_raw: isize,
    device: windows::Win32::Graphics::DirectComposition::IDCompositionDevice,
    _target: Option<windows::Win32::Graphics::DirectComposition::IDCompositionTarget>,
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
                hwnd_raw: hwnd.0 as isize,
                device,
                _target: Some(target),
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

    fn invalidate_tree(&mut self) {
        self.attached_widget_ids.clear();
    }

    fn rebind_target(&mut self) -> Result<(), String> {
        use windows::Win32::Foundation::HWND;

        let hwnd = HWND(self.hwnd_raw as *mut core::ffi::c_void);
        unsafe {
            // Release the previous target first so CreateTargetForHwnd does not fail with
            // DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED after SetParent changes.
            self._target = None;
            let target = self
                .device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd (rebind) failed: {e}"))?;
            target
                .SetRoot(&self.root_visual)
                .map_err(|e| format!("SetRoot (rebind) failed: {e}"))?;
            self._target = Some(target);
            self.attached_widget_ids.clear();
            let _ = self.device.Commit();
        }
        Ok(())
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
    wallpaper_bits: [u32; 3],
    has_album_art: bool,
    show_album_art: bool,
    inner_radius_bits: u32,
    sensitivity_bits: u32,
    glow_bits: u32,
    custom_shape: CustomShapeDef,
    bar_count: u32,
    bar_width_bits: u32,
    bar_spacing_bits: u32,
    bar_shape: BarShape,
    bar_direction: BarDirection,
    bar_script_hash: u64,
}

#[cfg(target_os = "windows")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct VisualizerDynamicQuant {
    bands_q: [u8; 64],
    rms_q: u8,
    spin_q: u16,
    script_time_tick: u32,
}

#[cfg(target_os = "windows")]
fn quantize_visualizer_dynamic(
    bands: &[f32; 64],
    rms: f32,
    sensitivity: f32,
    spin_angle: f32,
    show_spinning_art: bool,
    position_ms: i64,
    script_uses_time: bool,
) -> VisualizerDynamicQuant {
    let mut bands_q = [0u8; 64];
    for (dst, &b) in bands_q.iter_mut().zip(bands.iter()) {
        let scaled = (b * sensitivity).clamp(0.0, 1.25) / 1.25;
        *dst = (scaled * 255.0).round() as u8;
    }
    let rms_q = (rms.clamp(0.0, 1.0) * 255.0).round() as u8;
    let spin_q = if show_spinning_art {
        let tau = std::f32::consts::TAU;
        ((spin_angle.rem_euclid(tau) / tau) * 720.0).round() as u16 % 720
    } else {
        0
    };
    let script_time_tick = if script_uses_time {
        (position_ms.max(0) / 100) as u32
    } else {
        0
    };
    VisualizerDynamicQuant {
        bands_q,
        rms_q,
        spin_q,
        script_time_tick,
    }
}

#[cfg(target_os = "windows")]
#[derive(Clone, PartialEq)]
enum WidgetDirtySignature {
    Visualizer {
        dynamic: VisualizerDynamicQuant,
        key: VisualizerStaticKey,
    },
    Clock {
        text: String,
        script_hash: u64,
        font_bits: u32,
        accent_bits: [u32; 3],
        accent_hi_bits: [u32; 3],
        wallpaper_bits: [u32; 3],
        dynamic_tick: u32,
        rect: (i32, i32, u32, u32),
        scale_bits: u32,
    },
    PlaybackControls {
        title: String,
        artist: String,
        source: String,
        timer: String,
        is_playing: bool,
        progress_px: i32,
        hovered_control: Option<ControlButton>,
        show_timer: bool,
        show_progress_bar: bool,
        bg_rgba_bits: [u32; 4],
        is_dark: bool,
        main_accent_bits: [u32; 3],
        backdrop_mode: u8,
        backdrop_gen: u64,
        rect: (i32, i32, u32, u32),
        scale_bits: u32,
    },
    Lyrics {
        phrase_key: String,
        line_idx: usize,
        words: Vec<(u8, u8, u16, u8, i16)>,
        accent_bits: [u32; 3],
        accent_hi_bits: [u32; 3],
        wallpaper_bits: [u32; 3],
        font_bits: u32,
        emphasis_bits: u32,
        glow_bits: u32,
        script_hash: u64,
        dynamic_tick: u32,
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
        prev == self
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
    shape_bind_layout: wgpu::BindGroupLayout,
    shape_bind_group: wgpu::BindGroup,
    shape_vertex_buf: wgpu::Buffer,
    shape_vertex_cap: usize,
    cached_shape: Option<CachedShape>,
    cached_bar_script: (String, ParsedStyleScript),
    album_tex: wgpu::Texture,
    dummy_svg_tex: wgpu::Texture,
    svg_artwork_tex: Option<wgpu::Texture>,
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
    controls_backdrop_tex: wgpu::Texture,
    controls_backdrop_bg: wgpu::BindGroup,
    controls_backdrop_mode: ControlsBackdropMode,
    controls_backdrop_gen: u64,
    icon_prev_bg: wgpu::BindGroup,
    icon_play_bg: wgpu::BindGroup,
    icon_pause_bg: wgpu::BindGroup,
    icon_next_bg: wgpu::BindGroup,
    label_cache: HashMap<String, CachedLabel>,
    text_rasterizer: TextRasterizer,
    ui_vertex_buf: wgpu::Buffer,
    ui_vertex_cap: usize,

    lyrics_pipeline: wgpu::RenderPipeline,
    lyrics_uniform_buf: wgpu::Buffer,
    lyrics_uniform_bind_group: wgpu::BindGroup,
    msdf_atlas: MsdfAtlas,
    cached_phrase: Option<CachedPhrase>,
    cached_lyrics_script: (String, ParsedStyleScript),
    cached_clock_script: (String, ParsedStyleScript),
    start_instant: std::time::Instant,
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
            show_center_core: 1.0,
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

        let initial_shape = ShapeUniforms {
            screen_size: [width as f32, height as f32],
            widget_center: [width as f32 * 0.5, height as f32 * 0.47],
            widget_scale: [160.0, 160.0],
            glow_intensity: 0.75,
            rms: 0.0,
            spin_angle: 0.0,
            has_album_art: 0.0,
            pulse_strength: 1.0,
            _pad: 0.0,
            primary_color: [default_primary[0], default_primary[1], default_primary[2], 1.0],
            secondary_color: [
                default_secondary[0],
                default_secondary[1],
                default_secondary[2],
                1.0,
            ],
        };
        let shape_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("shape-uniforms"),
            contents: bytemuck::bytes_of(&initial_shape),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let initial_shape_cap = 256usize;
        let shape_vertex_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shape-instances"),
            size: (initial_shape_cap * std::mem::size_of::<ShapeInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shape_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shape-bind-layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let dummy_svg_tex =
            create_rgba_texture(&device, &queue, 1, 1, &[0, 0, 0, 0], "dummy-svg-artwork");
        let shape_bind_group = create_shape_bind_group(
            &device,
            &shape_bind_layout,
            &shape_uniform_buf,
            &placeholder_art,
            &album_sampler,
            &dummy_svg_tex,
        );
        let shape_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shape-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shape.wgsl").into()),
        });
        let shape_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shape-pipeline-layout"),
                bind_group_layouts: &[Some(&shape_bind_layout)],
                immediate_size: 0,
            });
        let shape_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shape-pipeline"),
            layout: Some(&shape_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shape_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(ShapeInstance::vertex_layout())],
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

        let initial_backdrop = fallback_glass_backdrop(150, 30, [28, 52, 138]);
        let controls_backdrop_tex = create_rgba_texture(
            &device,
            &queue,
            150,
            30,
            &initial_backdrop,
            "controls-backdrop-tex",
        );
        let controls_backdrop_bg = create_tex_bind_group(
            &device,
            &ui_tex_bind_layout,
            &controls_backdrop_tex,
            &ui_sampler,
        );

        let icon_prev_bg = rasterize_svg_icon_unorm(
            &device,
            &queue,
            &ui_tex_bind_layout,
            &ui_sampler,
            ICON_PREV_SVG,
            "icon-prev",
        );
        let icon_play_bg = rasterize_svg_icon_unorm(
            &device,
            &queue,
            &ui_tex_bind_layout,
            &ui_sampler,
            ICON_PLAY_SVG,
            "icon-play",
        );
        let icon_pause_bg = rasterize_svg_icon_unorm(
            &device,
            &queue,
            &ui_tex_bind_layout,
            &ui_sampler,
            ICON_PAUSE_SVG,
            "icon-pause",
        );
        let icon_next_bg = rasterize_svg_icon_unorm(
            &device,
            &queue,
            &ui_tex_bind_layout,
            &ui_sampler,
            ICON_NEXT_SVG,
            "icon-next",
        );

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
            shape_bind_layout,
            shape_bind_group,
            shape_vertex_buf,
            shape_vertex_cap: initial_shape_cap,
            cached_shape: None,
            cached_bar_script: (String::new(), ParsedStyleScript::default()),
            album_tex: placeholder_art,
            dummy_svg_tex,
            svg_artwork_tex: None,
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
            controls_backdrop_tex,
            controls_backdrop_bg,
            controls_backdrop_mode: ControlsBackdropMode::PureTranslucent,
            controls_backdrop_gen: 0,
            icon_prev_bg,
            icon_play_bg,
            icon_pause_bg,
            icon_next_bg,
            label_cache: HashMap::new(),
            text_rasterizer: TextRasterizer::new(),
            ui_vertex_buf,
            ui_vertex_cap: initial_ui_cap,
            lyrics_pipeline,
            lyrics_uniform_buf,
            lyrics_uniform_bind_group,
            msdf_atlas,
            cached_phrase: None,
            cached_lyrics_script: (String::new(), ParsedStyleScript::default()),
            cached_clock_script: (String::new(), ParsedStyleScript::default()),
            start_instant: std::time::Instant::now(),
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

    /// Rebinds the DirectComposition HWND target after reparenting the overlay window
    /// (for example when entering or exiting Edit Mode).
    pub fn rebind_dcomp_target(&mut self) {
        #[cfg(target_os = "windows")]
        if let Err(e) = self.dcomp.rebind_target() {
            musicrobo_core::log_warn("render", &format!("DComp target rebind failed: {e}"));
        }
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

    fn rebuild_shape_bind_group(&mut self) {
        let svg_tex = self.svg_artwork_tex.as_ref().unwrap_or(&self.dummy_svg_tex);
        self.shape_bind_group = create_shape_bind_group(
            &self.device,
            &self.shape_bind_layout,
            &self.shape_uniform_buf,
            &self.album_tex,
            &self.album_sampler,
            svg_tex,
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
                self.album_tex = tex;
                self.rebuild_shape_bind_group();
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

    /// Updates the blurred desktop/wallpaper backdrop sampled by `PlaybackControls`.
    pub fn set_controls_backdrop_rgba(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        mode: ControlsBackdropMode,
        generation: u64,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        if rgba.len() < (w as usize) * (h as usize) * 4 {
            return;
        }
        let tex = create_rgba_texture(
            &self.device,
            &self.queue,
            w,
            h,
            &rgba[..(w as usize) * (h as usize) * 4],
            "controls-backdrop-tex",
        );
        self.controls_backdrop_bg = create_tex_bind_group(
            &self.device,
            &self.ui_tex_bind_layout,
            &tex,
            &self.ui_sampler,
        );
        self.controls_backdrop_tex = tex;
        self.controls_backdrop_mode = mode;
        self.controls_backdrop_gen = generation;
    }

    /// Switches `PlaybackControls` to pure real-alpha translucent frosted glass so live
    /// wallpapers behind the overlay shine straight through without a static fallback slab.
    pub fn set_controls_backdrop_translucent(&mut self, generation: u64) {
        self.controls_backdrop_mode = ControlsBackdropMode::PureTranslucent;
        self.controls_backdrop_gen = generation;
    }

    fn ensure_label_bind_group(&mut self, slot: &str, text: &str, spec: LabelSpec) {
        let w = spec.width.max(4);
        let h = spec.height.max(4);
        let font_bits = spec.font_size.to_bits();
        let ls_bits = spec.letter_spacing_em.to_bits();
        let lh_bits = spec.line_height_mult.to_bits();
        let needs_rebuild = match self.label_cache.get(slot) {
            Some(existing) => {
                existing.text != text
                    || existing.width != w
                    || existing.height != h
                    || existing.font_bits != font_bits
                    || existing.weight != spec.weight
                    || existing.letter_spacing_bits != ls_bits
                    || existing.line_height_bits != lh_bits
                    || existing.color_rgba != spec.color_rgba
                    || existing.monospace != spec.monospace
                    || existing.single_line != spec.single_line
                    || existing.align != spec.align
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
                weight: spec.weight,
                letter_spacing_bits: ls_bits,
                line_height_bits: lh_bits,
                color_rgba: spec.color_rgba,
                monospace: spec.monospace,
                single_line: spec.single_line,
                align: spec.align,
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

        // Collect UI draw batches in exact paint order so cards, backdrop, SVG icons, and labels
        // compose cleanly without breaking layering.
        let mut ui_draws: Vec<(UiTexSource, UiInstance)> = Vec::new();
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
            ui_draws.push((
                UiTexSource::Dummy,
                UiInstance {
                    rect: [banner_left, 16.0, banner_w, 36.0],
                    color: [0.06, 0.08, 0.13, 0.85],
                    border_color: [accent[0], accent[1], accent[2], 0.85],
                    params: [18.0, 1.5, 0.0, 0.0],
                },
            ));
            self.ensure_label_bind_group(
                "edit_banner",
                "EDIT MODE  ·  Drag widgets, resize corner, or click controls  ·  Ctrl+Shift+E / Esc to lock",
                LabelSpec {
                    width: banner_w as u32,
                    height: 26,
                    font_size: 13.0,
                    weight: 400,
                    letter_spacing_em: 0.0,
                    line_height_mult: 1.25,
                    monospace: false,
                    single_line: true,
                    color_rgba: [237, 237, 237, 255],
                    align: TextAlign::Center,
                },
            );
            ui_draws.push((
                UiTexSource::Label("edit_banner".to_string()),
                UiInstance {
                    rect: [banner_left, 23.0, banner_w, 26.0],
                    color: [0.95, 0.98, 1.0, 1.0],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 1.0, 0.0],
                },
            ));

            let mut gx = 64.0f32;
            while gx < screen_w {
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [gx, 0.0, 1.0, screen_h],
                        color: [1.0, 1.0, 1.0, 0.06],
                        border_color: [0.0; 4],
                        params: [0.0; 4],
                    },
                ));
                gx += 64.0;
            }
            let mut gy = 64.0f32;
            while gy < screen_h {
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [0.0, gy, screen_w, 1.0],
                        color: [1.0, 1.0, 1.0, 0.06],
                        border_color: [0.0; 4],
                        params: [0.0; 4],
                    },
                ));
                gy += 64.0;
            }

            if let Some(vx) = state.snap_guides.vertical_line_x {
                let col = if state.snap_guides.vertical_center { accent } else { accent_hi };
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [vx - 1.0, 0.0, 2.0, screen_h],
                        color: [col[0], col[1], col[2], 0.55],
                        border_color: [0.0; 4],
                        params: [0.0; 4],
                    },
                ));
            }
            if let Some(hy) = state.snap_guides.horizontal_line_y {
                let col = if state.snap_guides.horizontal_center { accent } else { accent_hi };
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [0.0, hy - 1.0, screen_w, 2.0],
                        color: [col[0], col[1], col[2], 0.55],
                        border_color: [0.0; 4],
                        params: [0.0; 4],
                    },
                ));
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
                        &mut ui_draws,
                    );
                }
                WidgetKind::ClockInfo => {
                    let _ = self.prepare_clock(
                        widget,
                        rect,
                        ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut lyrics_instances,
                    );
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
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [rect.left, rect.top, rect.width(), rect.height()],
                        color: [accent[0], accent[1], accent[2], if is_sel { 0.12 } else { 0.04 }],
                        border_color: [
                            accent[0],
                            accent[1],
                            accent[2],
                            if is_sel { 0.95 } else { 0.45 },
                        ],
                        params: [12.0, if is_sel { 2.0 } else { 1.2 }, 0.0, 0.0],
                    },
                ));
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [rect.right - 14.0, rect.bottom - 14.0, 14.0, 14.0],
                        color: [accent_hi[0], accent_hi[1], accent_hi[2], 0.95],
                        border_color: [0.04, 0.06, 0.10, 1.0],
                        params: [4.0, 1.0, 0.0, 0.0],
                    },
                ));
            }
        }

        // Update radial or custom-shape uniforms if Visualizer widget is visible.
        let mut has_radial = false;
        let mut shape_count = 0u32;
        if let Some(vis) = radial_widget {
            let r = to_viewport_rect(vis.bounds);
            let (rad, shape_instances, _, _, _) = self.prepare_visualizer(
                vis,
                r,
                screen_w,
                screen_h,
                ui_scale,
                packed,
                state.bands,
                state.rms,
                state.spin_angle,
                state.position_ms,
                state.wallpaper_accent_rgb,
            );
            has_radial = rad;
            shape_count = shape_instances.len() as u32;
            if shape_count > 0 {
                upload_vertex_instances(
                    &self.device,
                    &self.queue,
                    &mut self.shape_vertex_buf,
                    &mut self.shape_vertex_cap,
                    &shape_instances,
                    "shape-instances",
                );
            }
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

        let (all_instances, ui_batches) = pack_ui_batches(ui_draws);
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
            shape_count,
            lyrics_count,
            ui_count,
            &ui_batches,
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
        _accent: [f32; 3],
        _accent_hi: [f32; 3],
        ui_draws: &mut Vec<(UiTexSource, UiInstance)>,
    ) -> (i32, bool, [u32; 3], [u32; 4]) {
        let layout = controls_layout_scaled(rect, ui_scale);

        let is_dark = match widget.style.controls_theme {
            ControlsThemeMode::System => state.system_dark_theme,
            ControlsThemeMode::Light => false,
            ControlsThemeMode::Dark => true,
        };
        let accent_srgb = match widget.style.controls_accent_mode {
            ControlsAccentMode::Custom => widget.style.controls_accent_color,
            ControlsAccentMode::Wallpaper => state.wallpaper_accent_rgb,
        };
        let main_accent = srgb_f32_to_linear(accent_srgb);
        let main_accent_hover = srgb_f32_to_linear([
            (accent_srgb[0] + 0.06).min(1.0),
            (accent_srgb[1] + 0.06).min(1.0),
            (accent_srgb[2] + 0.06).min(1.0),
        ]);
        let main_accent_bits = accent_srgb.map(f32::to_bits);

        let bg_a = widget.style.controls_bg_rgba[3].clamp(0.0, 1.0);
        let bg_rgb_srgb = if widget.style.controls_use_custom_bg {
            [
                widget.style.controls_bg_rgba[0].clamp(0.0, 1.0),
                widget.style.controls_bg_rgba[1].clamp(0.0, 1.0),
                widget.style.controls_bg_rgba[2].clamp(0.0, 1.0),
            ]
        } else if is_dark {
            [18.0 / 255.0, 23.0 / 255.0, 36.0 / 255.0]
        } else {
            [1.0, 1.0, 1.0]
        };
        let bg_rgba_bits = [bg_rgb_srgb[0], bg_rgb_srgb[1], bg_rgb_srgb[2], bg_a].map(f32::to_bits);

        // Adapt text/border contrast cleanly when a custom dark or light background tint is chosen.
        let effective_dark = if widget.style.controls_use_custom_bg {
            srgb_luminance(bg_rgb_srgb) < 0.42
        } else {
            is_dark
        };

        let (
            primary_ink,
            title_rgba,
            secondary_rgba,
            border_rgba_lin,
            shadow_col,
            shadow_alpha,
            track_rgba,
            hover_circle_rgba,
            eq_muted,
        ) = if effective_dark {
            (
                srgb_rgb(248, 250, 252),
                [248, 250, 252, 255],
                [203, 213, 225, 255],
                [1.0, 1.0, 1.0, 0.18],
                [0.0, 0.0, 0.0],
                0.48,
                [1.0, 1.0, 1.0, 0.18],
                [1.0, 1.0, 1.0, 0.12],
                srgb_rgb(148, 163, 184),
            )
        } else {
            let p_ink = srgb_rgb(11, 18, 38);
            (
                p_ink,
                [11, 18, 38, 255],
                [30, 41, 59, 255],
                [1.0, 1.0, 1.0, 0.80],
                srgb_rgb(3, 10, 50),
                0.32,
                [p_ink[0], p_ink[1], p_ink[2], 0.20],
                [p_ink[0], p_ink[1], p_ink[2], 0.10],
                srgb_rgb(90, 99, 122),
            )
        };
        let play_icon_col = if srgb_luminance(accent_srgb) > 0.62 {
            srgb_rgb(11, 18, 38)
        } else {
            [1.0, 1.0, 1.0]
        };
        let radius = if layout.compact {
            rect.height() * 0.5
        } else {
            26.0 * ui_scale
        };

        // 1. Soft Gaussian outer card drop shadow.
        let card_spread = if layout.compact {
            22.0 * ui_scale
        } else {
            32.0 * ui_scale
        };
        ui_draws.push((
            UiTexSource::Dummy,
            UiInstance {
                rect: [
                    rect.left - card_spread,
                    rect.top - card_spread + (if layout.compact { 8.0 } else { 14.0 }) * ui_scale,
                    rect.width() + card_spread * 2.0,
                    rect.height() + card_spread * 2.0,
                ],
                color: [shadow_col[0], shadow_col[1], shadow_col[2], shadow_alpha],
                border_color: [0.0; 4],
                params: [radius, 0.0, 8.0, card_spread],
            },
        ));

        // 2. Translucent frosted glass card driven directly by sRGB Background RGBA.
        ui_draws.push((
            UiTexSource::ControlsBackdrop,
            UiInstance {
                rect: [rect.left, rect.top, rect.width(), rect.height()],
                color: [bg_rgb_srgb[0], bg_rgb_srgb[1], bg_rgb_srgb[2], bg_a],
                border_color: border_rgba_lin,
                params: [
                    radius,
                    1.0 * ui_scale,
                    7.0,
                    self.controls_backdrop_mode as u8 as f32,
                ],
            },
        ));

        let (eyebrow_text, display_title, display_artist) = format_playback_labels(
            state.track_title,
            state.track_artist,
            state.track_source,
            state.is_playing,
        );

        if layout.compact {
            let title_span = layout.title_area.right - layout.title_area.left;
            if title_span >= 36.0 * ui_scale {
                let title_font =
                    (rect.height() * 0.29).clamp(13.0 * ui_scale, 18.0 * ui_scale);
                let artist_font = (title_font * 0.88).clamp(12.0 * ui_scale, 16.0 * ui_scale);
                let measured_title = self
                    .text_rasterizer
                    .measure_single_line_width(&display_title, title_font, 700, -0.01)
                    .ceil()
                    + 2.0 * ui_scale;
                let title_w = measured_title.min(title_span).max(4.0);
                let title_h = layout.title_area.height();

                let title_slot = format!("{}:track_title", widget.id);
                self.ensure_label_bind_group(
                    &title_slot,
                    &display_title,
                    LabelSpec {
                        width: title_w.round() as u32,
                        height: title_h.round() as u32,
                        font_size: title_font,
                        weight: 700,
                        letter_spacing_em: -0.01,
                        line_height_mult: 1.15,
                        monospace: false,
                        single_line: true,
                        color_rgba: title_rgba,
                        align: TextAlign::Left,
                    },
                );
                ui_draws.push((
                    UiTexSource::Label(title_slot),
                    UiInstance {
                        rect: [layout.title_area.left, layout.title_area.top, title_w, title_h],
                        color: [1.0, 1.0, 1.0, 1.0],
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 1.0, 0.0],
                    },
                ));

                let artist_left = layout.title_area.left + title_w + 8.0 * ui_scale;
                let artist_span = layout.title_area.right - artist_left;
                if artist_span >= 42.0 * ui_scale {
                    let artist_slot = format!("{}:track_artist", widget.id);
                    let artist_h = artist_font * 1.25;
                    let artist_top =
                        layout.title_area.top + (title_font - artist_font) * 0.55;
                    self.ensure_label_bind_group(
                        &artist_slot,
                        &display_artist,
                        LabelSpec {
                            width: artist_span.round() as u32,
                            height: artist_h.round() as u32,
                            font_size: artist_font,
                            weight: 400,
                            letter_spacing_em: 0.0,
                            line_height_mult: 1.2,
                            monospace: false,
                            single_line: true,
                            color_rgba: secondary_rgba,
                            align: TextAlign::Left,
                        },
                    );
                    ui_draws.push((
                        UiTexSource::Label(artist_slot),
                        UiInstance {
                            rect: [artist_left, artist_top, artist_span, artist_h],
                            color: [1.0, 1.0, 1.0, 1.0],
                            border_color: [0.0; 4],
                            params: [0.0, 0.0, 1.0, 0.0],
                        },
                    ));
                }
            }

            let timer_span = layout.timer_area.right - layout.timer_area.left;
            if widget.style.show_timer && timer_span >= 48.0 * ui_scale {
                let timer_slot = format!("{}:timer", widget.id);
                self.ensure_label_bind_group(
                    &timer_slot,
                    state.timer_text,
                    LabelSpec {
                        width: timer_span.round() as u32,
                        height: layout.timer_area.height().round() as u32,
                        font_size: 12.0 * ui_scale,
                        weight: 400,
                        letter_spacing_em: 0.0,
                        line_height_mult: 1.15,
                        monospace: false,
                        single_line: true,
                        color_rgba: secondary_rgba,
                        align: TextAlign::Right,
                    },
                );
                ui_draws.push((
                    UiTexSource::Label(timer_slot),
                    UiInstance {
                        rect: [
                            layout.timer_area.left,
                            layout.timer_area.top,
                            timer_span,
                            layout.timer_area.height(),
                        ],
                        color: [1.0, 1.0, 1.0, 1.0],
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 1.0, 0.0],
                    },
                ));
            }
        } else {
            // 3. 3-bar accent equalizer glyph in top-left corner (3px bars, 2px gap, heights 0.59/0.92/0.99 of 12px).
            let eq_col = if state.is_playing {
                main_accent
            } else {
                eq_muted
            };
            let eq_h_full = layout.eq_area.height();
            let eq_heights = [eq_h_full * 0.59, eq_h_full * 0.92, eq_h_full * 0.99];
            let bar_w = 3.0 * ui_scale;
            let bar_gap = 2.0 * ui_scale;
            for (idx, h) in eq_heights.iter().enumerate() {
                let x = layout.eq_area.left + idx as f32 * (bar_w + bar_gap);
                let y = layout.eq_area.bottom - *h;
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [x, y, bar_w, *h],
                        color: [eq_col[0], eq_col[1], eq_col[2], 1.0],
                        border_color: [0.0; 4],
                        params: [1.5 * ui_scale, 0.0, 0.0, 0.0],
                    },
                ));
            }

            let eyebrow_slot = format!("{}:eyebrow", widget.id);
            self.ensure_label_bind_group(
                &eyebrow_slot,
                &eyebrow_text,
                LabelSpec {
                    width: layout.eyebrow_area.width() as u32,
                    height: layout.eyebrow_area.height() as u32,
                    font_size: 11.0 * ui_scale,
                    weight: 600,
                    letter_spacing_em: 0.08,
                    line_height_mult: 1.15,
                    monospace: false,
                    single_line: true,
                    color_rgba: secondary_rgba,
                    align: TextAlign::Left,
                },
            );
            ui_draws.push((
                UiTexSource::Label(eyebrow_slot),
                UiInstance {
                    rect: [
                        layout.eyebrow_area.left,
                        layout.eyebrow_area.top,
                        layout.eyebrow_area.width(),
                        layout.eyebrow_area.height(),
                    ],
                    color: [1.0, 1.0, 1.0, 1.0],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 1.0, 0.0],
                },
            ));

            let height_fit = (rect.height() / (118.0 * ui_scale)).clamp(0.75, 1.0);
            let title_font =
                (26.0 * ui_scale * height_fit).clamp(16.0 * ui_scale, 28.0 * ui_scale);
            let title_slot = format!("{}:track_title", widget.id);
            self.ensure_label_bind_group(
                &title_slot,
                &display_title,
                LabelSpec {
                    width: layout.title_area.width() as u32,
                    height: layout.title_area.height() as u32,
                    font_size: title_font,
                    weight: 700,
                    letter_spacing_em: -0.01,
                    line_height_mult: 1.10,
                    monospace: false,
                    single_line: true,
                    color_rgba: title_rgba,
                    align: TextAlign::Left,
                },
            );
            ui_draws.push((
                UiTexSource::Label(title_slot),
                UiInstance {
                    rect: [
                        layout.title_area.left,
                        layout.title_area.top,
                        layout.title_area.width(),
                        layout.title_area.height(),
                    ],
                    color: [1.0, 1.0, 1.0, 1.0],
                    border_color: [0.0; 4],
                    params: [0.0, 0.0, 1.0, 0.0],
                },
            ));

            let artist_slot = format!("{}:track_artist", widget.id);
            self.ensure_label_bind_group(
                &artist_slot,
                &display_artist,
                LabelSpec {
                    width: layout.artist_area.width() as u32,
                    height: layout.artist_area.height() as u32,
                    font_size: 14.0 * ui_scale,
                    weight: 400,
                    letter_spacing_em: 0.0,
                    line_height_mult: 1.25,
                    monospace: false,
                    single_line: true,
                    color_rgba: secondary_rgba,
                    align: TextAlign::Left,
                },
            );
            ui_draws.push((
                UiTexSource::Label(artist_slot),
                UiInstance {
                    rect: [
                        layout.artist_area.left,
                        layout.artist_area.top,
                        layout.artist_area.width(),
                        layout.artist_area.height(),
                    ],
                    color: [1.0, 1.0, 1.0, 1.0],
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
                        font_size: 12.0 * ui_scale,
                        weight: 400,
                        letter_spacing_em: 0.0,
                        line_height_mult: 1.15,
                        monospace: false,
                        single_line: true,
                        color_rgba: secondary_rgba,
                        align: TextAlign::Right,
                    },
                );
                ui_draws.push((
                    UiTexSource::Label(timer_slot),
                    UiInstance {
                        rect: [
                            layout.timer_area.left,
                            layout.timer_area.top,
                            layout.timer_area.width(),
                            layout.timer_area.height(),
                        ],
                        color: [1.0, 1.0, 1.0, 1.0],
                        border_color: [0.0; 4],
                        params: [0.0, 0.0, 1.0, 0.0],
                    },
                ));
            }
        }

        let seek_hover = state.hovered_control == Some(ControlButton::SeekBar);
        let mut progress_px = 0;
        if widget.style.show_progress_bar {
            let pb = layout.progress_bar;
            let pb_radius = if layout.compact {
                1.5 * ui_scale
            } else {
                2.0 * ui_scale
            };
            ui_draws.push((
                UiTexSource::Dummy,
                UiInstance {
                    rect: [pb.left, pb.top, pb.width(), pb.height()],
                    color: track_rgba,
                    border_color: [0.0; 4],
                    params: [pb_radius, 0.0, 0.0, 0.0],
                },
            ));
            let progress = if state.duration_ms > 0 {
                (state.position_ms as f32 / state.duration_ms as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let fill_w = (pb.width() * progress).max(6.0 * ui_scale).min(pb.width());
            progress_px = fill_w.round() as i32;
            ui_draws.push((
                UiTexSource::Dummy,
                UiInstance {
                    rect: [pb.left, pb.top, fill_w, pb.height()],
                    color: [main_accent[0], main_accent[1], main_accent[2], 1.0],
                    border_color: [0.0; 4],
                    params: [pb_radius, 0.0, 0.0, 0.0],
                },
            ));

            if seek_hover {
                let dot_d = 9.0 * ui_scale;
                ui_draws.push((
                    UiTexSource::Dummy,
                    UiInstance {
                        rect: [
                            pb.left + fill_w - dot_d * 0.5,
                            pb.center_y() - dot_d * 0.5,
                            dot_d,
                            dot_d,
                        ],
                        color: [
                            main_accent_hover[0],
                            main_accent_hover[1],
                            main_accent_hover[2],
                            1.0,
                        ],
                        border_color: [1.0, 1.0, 1.0, 0.9],
                        params: [dot_d * 0.5, 1.0 * ui_scale, 0.0, 0.0],
                    },
                ));
            }
        }

        let prev_hover = state.hovered_control == Some(ControlButton::Previous);
        let play_hover = state.hovered_control == Some(ControlButton::PlayPause);
        let next_hover = state.hovered_control == Some(ControlButton::Next);

        let small_icon = if layout.compact {
            (layout.prev_btn.width() * 0.52).clamp(12.0 * ui_scale, 19.0 * ui_scale)
        } else {
            20.0 * ui_scale
        };
        let play_icon = if layout.compact {
            (layout.play_btn.width() * 0.48).clamp(13.0 * ui_scale, 20.0 * ui_scale)
        } else {
            22.0 * ui_scale
        };

        // Previous icon button.
        if prev_hover {
            ui_draws.push((
                UiTexSource::Dummy,
                UiInstance {
                    rect: [
                        layout.prev_btn.left,
                        layout.prev_btn.top,
                        layout.prev_btn.width(),
                        layout.prev_btn.height(),
                    ],
                    color: hover_circle_rgba,
                    border_color: [0.0; 4],
                    params: [layout.prev_btn.width() * 0.5, 0.0, 0.0, 0.0],
                },
            ));
        }
        ui_draws.push((
            UiTexSource::IconPrev,
            UiInstance {
                rect: [
                    layout.prev_btn.center_x() - small_icon * 0.5,
                    layout.prev_btn.center_y() - small_icon * 0.5,
                    small_icon,
                    small_icon,
                ],
                color: [primary_ink[0], primary_ink[1], primary_ink[2], 1.0],
                border_color: [0.0; 4],
                params: [0.0, 0.0, 9.0, 0.0],
            },
        ));

        // Play/Pause shadow colored by main accent.
        let play_spread = if layout.compact {
            10.0 * ui_scale
        } else {
            14.0 * ui_scale
        };
        ui_draws.push((
            UiTexSource::Dummy,
            UiInstance {
                rect: [
                    layout.play_btn.left - play_spread,
                    layout.play_btn.top - play_spread + (if layout.compact { 4.0 } else { 6.0 }) * ui_scale,
                    layout.play_btn.width() + play_spread * 2.0,
                    layout.play_btn.height() + play_spread * 2.0,
                ],
                color: [
                    main_accent[0],
                    main_accent[1],
                    main_accent[2],
                    if play_hover { 0.50 } else { 0.40 },
                ],
                border_color: [0.0; 4],
                params: [layout.play_btn.width() * 0.5, 0.0, 8.0, play_spread],
            },
        ));

        // Play/Pause circle + contrast SVG glyph.
        let play_fill = if play_hover {
            main_accent_hover
        } else {
            main_accent
        };
        ui_draws.push((
            UiTexSource::Dummy,
            UiInstance {
                rect: [
                    layout.play_btn.left,
                    layout.play_btn.top,
                    layout.play_btn.width(),
                    layout.play_btn.height(),
                ],
                color: [play_fill[0], play_fill[1], play_fill[2], 1.0],
                border_color: [0.0; 4],
                params: [layout.play_btn.width() * 0.5, 0.0, 0.0, 0.0],
            },
        ));
        ui_draws.push((
            if state.is_playing {
                UiTexSource::IconPause
            } else {
                UiTexSource::IconPlay
            },
            UiInstance {
                rect: [
                    layout.play_btn.center_x() - play_icon * 0.5,
                    layout.play_btn.center_y() - play_icon * 0.5,
                    play_icon,
                    play_icon,
                ],
                color: [play_icon_col[0], play_icon_col[1], play_icon_col[2], 1.0],
                border_color: [0.0; 4],
                params: [0.0, 0.0, 9.0, 0.0],
            },
        ));

        // Next icon button.
        if next_hover {
            ui_draws.push((
                UiTexSource::Dummy,
                UiInstance {
                    rect: [
                        layout.next_btn.left,
                        layout.next_btn.top,
                        layout.next_btn.width(),
                        layout.next_btn.height(),
                    ],
                    color: hover_circle_rgba,
                    border_color: [0.0; 4],
                    params: [layout.next_btn.width() * 0.5, 0.0, 0.0, 0.0],
                },
            ));
        }
        ui_draws.push((
            UiTexSource::IconNext,
            UiInstance {
                rect: [
                    layout.next_btn.center_x() - small_icon * 0.5,
                    layout.next_btn.center_y() - small_icon * 0.5,
                    small_icon,
                    small_icon,
                ],
                color: [primary_ink[0], primary_ink[1], primary_ink[2], 1.0],
                border_color: [0.0; 4],
                params: [0.0, 0.0, 9.0, 0.0],
            },
        ));

        (progress_px, effective_dark, main_accent_bits, bg_rgba_bits)
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_clock(
        &mut self,
        widget: &WidgetConfig,
        rect: PixelRect,
        ui_scale: f32,
        state: &SceneRenderState<'_>,
        accent: [f32; 3],
        accent_hi: [f32; 3],
        lyrics_instances: &mut Vec<LyricsInstance>,
    ) -> (u64, u32) {
        let raw_script = widget.style.clock_style_script.as_str();
        if self.cached_clock_script.0 != raw_script {
            self.cached_clock_script = (
                raw_script.to_string(),
                parse_style_script(raw_script),
            );
        }
        let mut h = DefaultHasher::new();
        raw_script.hash(&mut h);
        let script_hash = h.finish();

        let has_script = !self.cached_clock_script.1.is_empty();
        let bass: f32 = state.bands[..8].iter().sum::<f32>() / 8.0;
        let mid: f32 = state.bands[8..28].iter().sum::<f32>() / 20.0;
        let high: f32 = state.bands[28..64].iter().sum::<f32>() / 36.0;
        let beat = (bass * 1.4 - state.rms * 0.6).clamp(0.0, 1.5);
        let time_sec = self.start_instant.elapsed().as_secs_f32();
        let album_p4 = [accent[0], accent[1], accent[2], 1.0];
        let album_s4 = [accent_hi[0], accent_hi[1], accent_hi[2], 1.0];
        let wall_p4 = [
            state.wallpaper_accent_rgb[0],
            state.wallpaper_accent_rgb[1],
            state.wallpaper_accent_rgb[2],
            1.0,
        ];
        let total_chars = state.clock_text.chars().count().max(1);

        let base_ctx = EvalContext {
            seed_a: 0,
            seed_b: 0,
            connector: false,
            emphasis: false,
            normal: true,
            active: true,
            past: false,
            upcoming: false,
            first: true,
            last: true,
            word_idx: 0,
            word_count: 1,
            char_idx: 0,
            char_count: total_chars,
            line_idx: 0,
            rms: state.rms,
            bass,
            mid,
            high,
            beat,
            time: time_sec,
            album_primary: album_p4,
            album_secondary: album_s4,
            wallpaper_primary: wall_p4,
            ..Default::default()
        };
        let clock_eval = if has_script {
            evaluate_script(&self.cached_clock_script.1, &base_ctx)
        } else {
            Default::default()
        };

        let type_ident = clock_eval.get_ident("type").map(str::to_ascii_lowercase);
        let is_legacy_hollow = type_ident.as_deref() == Some("hollow");
        let render_mode = match type_ident.as_deref() {
            Some("neon") => 2.0,
            Some("gradient") => 3.0,
            _ => 0.0,
        };

        let mut fill_opacity = 1.0f32;
        if let Some(tr) = clock_eval.get_f32("transparency") {
            fill_opacity *= (1.0 - tr).clamp(0.0, 1.0);
        } else if let Some(op) = clock_eval.get_f32("opacity") {
            fill_opacity *= op.clamp(0.0, 1.0);
        }
        if is_legacy_hollow {
            fill_opacity = 0.0;
        }

        let default_rgb = [0.94, 0.96, 1.0];
        let default_glow_rgb = accent;
        let has_explicit_color = clock_eval.get_color("color").is_some();
        let (color_rgb, color_a) = match clock_eval.get_color("color") {
            Some(c) => ([c[0], c[1], c[2]], fill_opacity * c[3]),
            None => (default_rgb, fill_opacity),
        };

        let mut border_w = clock_eval
            .get_f32("border")
            .or_else(|| clock_eval.get_f32("outline_width"))
            .unwrap_or(0.0)
            .clamp(0.0, 12.0)
            * ui_scale;
        if is_legacy_hollow && border_w < 0.05 {
            border_w = 1.6 * ui_scale;
        }
        let border_color = clock_eval
            .get_color("border_color")
            .or_else(|| clock_eval.get_color("outline_color"))
            .unwrap_or_else(|| {
                if border_w > 0.05 {
                    [color_rgb[0], color_rgb[1], color_rgb[2], 1.0]
                } else {
                    [0.0; 4]
                }
            });

        let bg_col_opt = clock_eval.get_color("background_color");
        let bg_trans_opt = clock_eval.get_f32("background_transparency");
        let bg_color = if bg_col_opt.is_some() || bg_trans_opt.is_some() {
            let base_bg = bg_col_opt.unwrap_or([0.06, 0.08, 0.13, 0.55]);
            let bg_a = bg_trans_opt
                .map(|t| (1.0 - t).clamp(0.0, 1.0))
                .unwrap_or_else(|| base_bg[3].clamp(0.0, 1.0));
            [base_bg[0], base_bg[1], base_bg[2], bg_a]
        } else {
            [0.0; 4]
        };

        let bg_padding_px = clock_eval
            .get_f32("padding")
            .unwrap_or(2.0)
            .clamp(0.0, 24.0)
            * ui_scale;
        let bg_radius_px = clock_eval
            .get_f32("border_radius")
            .unwrap_or(4.0)
            .clamp(0.0, 32.0)
            * ui_scale;

        let base_font = widget.style.clock_font_size.clamp(12.0, 120.0) * ui_scale;
        let clock_scale = eval_word_scale_value(&clock_eval, 1.0);
        let rest_font_px = base_font * clock_scale;

        let display_text = apply_text_case(
            state.clock_text,
            clock_eval.get_ident("text_case"),
        );

        let deco_str = clock_eval
            .get_ident("text_decoration")
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let italic = clock_eval.get_bool("italic").unwrap_or(false)
            || deco_str.contains("italic");
        let weight = if clock_eval.get_f32("weight").is_some() || clock_eval.get_ident("weight").is_some() {
            parse_weight_value(&clock_eval, true)
        } else {
            600
        };
        let letter_spacing = clock_eval.get_f32("letter_spacing").unwrap_or(0.0);
        let shape_opts = TextShapeOptions::from_style(
            clock_eval.get_ident("font_family"),
            weight,
            italic,
            letter_spacing,
        );
        let shaped = self.msdf_atlas.shape_word_em_styled(&display_text, &shape_opts);

        let per_char_script = has_script && script_uses_per_char(raw_script);

        let scale_x = eval_axis_scale(&clock_eval, "scale_x", "stretch_x", 1.0);
        let scale_y = eval_axis_scale(&clock_eval, "scale_y", "stretch_y", 1.0);

        let mut char_evals = Vec::new();
        let mut char_offsets = Vec::new();
        let mut has_custom_char_offsets = false;
        let mut max_font_px = rest_font_px;

        let total_w_px = if per_char_script && !shaped.glyphs.is_empty() {
            char_evals.reserve(shaped.glyphs.len());
            let mut char_scales = Vec::with_capacity(shaped.glyphs.len());
            let mut char_scales_x = Vec::with_capacity(shaped.glyphs.len());
            for g_idx in 0..shaped.glyphs.len() {
                let c_idx = g_idx.min(total_chars.saturating_sub(1));
                let char_ctx = EvalContext {
                    seed_a: 0,
                    seed_b: c_idx as u64,
                    char_idx: c_idx,
                    char_count: total_chars,
                    first: true,
                    last: true,
                    rms: state.rms,
                    bass,
                    mid,
                    high,
                    beat,
                    time: time_sec,
                    album_primary: album_p4,
                    album_secondary: album_s4,
                    wallpaper_primary: wall_p4,
                    ..Default::default()
                };
                let ce = evaluate_script(&self.cached_clock_script.1, &char_ctx);
                let c_scale = eval_word_scale_value(&ce, clock_scale);
                let c_scale_x = eval_axis_scale(&ce, "scale_x", "stretch_x", scale_x);
                if (c_scale - clock_scale).abs() > 0.001 || (c_scale_x - scale_x).abs() > 0.001 {
                    has_custom_char_offsets = true;
                }
                max_font_px = max_font_px.max(base_font * c_scale);
                char_scales.push(c_scale);
                char_scales_x.push(c_scale_x);
                char_evals.push(ce);
            }

            let is_ltr_shaped = shaped
                .glyphs
                .windows(2)
                .all(|w| w[1].x_em >= w[0].x_em - 0.001);
            if has_custom_char_offsets && is_ltr_shaped {
                char_offsets.reserve(shaped.glyphs.len());
                let mut cursor_x = 0.0f32;
                for (idx, g) in shaped.glyphs.iter().enumerate() {
                    let g_rest_font = base_font * char_scales[idx];
                    let adv_em = if idx + 1 < shaped.glyphs.len() {
                        (shaped.glyphs[idx + 1].x_em - g.x_em).max(g.w_em * 0.6)
                    } else {
                        (shaped.advance_em - g.x_em).max(g.w_em)
                    };
                    char_offsets.push((cursor_x, g_rest_font));
                    cursor_x +=
                        adv_em * g_rest_font * (char_scales_x[idx] / scale_x.max(0.2)).max(0.2);
                }
                cursor_x
            } else {
                has_custom_char_offsets = false;
                shaped.advance_em * rest_font_px
            }
        } else {
            shaped.advance_em * rest_font_px
        };

        let (glow_rgb, glow_alpha) = resolve_text_glow(
            &clock_eval,
            has_script,
            render_mode,
            color_rgb,
            has_explicit_color,
            default_glow_rgb,
            0.0,
        );

        let default_shadow = if has_script { 0.0 } else { 0.65 };
        let shadow_style = eval_shadow_style(&clock_eval, default_shadow, ui_scale);
        let blur_softness = clock_eval.get_f32("blur").unwrap_or(0.0).clamp(0.0, 4.0);

        let rot_rad = clock_eval.get_f32("rotation").unwrap_or(0.0).to_radians();
        let skew_x = clock_eval.get_f32("skew").unwrap_or(0.0).clamp(-1.5, 1.5);
        let (mirror_x, mirror_y) = parse_mirrored(&clock_eval);

        let (align_v, align_h) = parse_box_start_alignment(clock_eval.get_ident("start"));
        let pad = 6.0 * ui_scale;
        let off_x = clock_eval.get_f32("offset_x").unwrap_or(0.0) * ui_scale;
        let off_y = (clock_eval.get_f32("offset_y").unwrap_or(0.0)
            + clock_eval.get_f32("position").unwrap_or(0.0))
            * ui_scale;
        let baseline_x = match align_h {
            AlignH::Left => rect.left + pad + off_x,
            AlignH::Center => rect.center_x() - total_w_px * 0.5 + off_x,
            AlignH::Right => (rect.right - pad - total_w_px).max(rect.left + pad) + off_x,
        };
        let baseline_y = match align_v {
            AlignV::Top => rect.top + pad + max_font_px * 0.85 + off_y,
            AlignV::Middle => rect.center_y() + max_font_px * 0.34 + off_y,
            AlignV::Bottom => (rect.bottom - pad - max_font_px * 0.28)
                .max(rect.top + pad + max_font_px * 0.85)
                + off_y,
        };
        let pivot = [baseline_x + total_w_px * 0.5, baseline_y - max_font_px * 0.34];

        let mut clock_shadows = Vec::with_capacity(shaped.glyphs.len());
        let mut clock_glyphs = Vec::with_capacity(shaped.glyphs.len());

        for (g_idx, g) in shaped.glyphs.iter().enumerate() {
            let Some(entry) = self.msdf_atlas.get_or_insert_glyph(
                &self.queue,
                g.font_id,
                g.glyph_id,
            ) else {
                continue;
            };

            let mut g_render_mode = render_mode;
            let mut g_color_rgb = color_rgb;
            let mut g_color_a = color_a;
            let mut g_border_w = border_w;
            let mut g_border_color = border_color;
            let mut g_glow_rgb = glow_rgb;
            let mut g_glow_alpha = glow_alpha;
            let mut g_bg_color = bg_color;
            let mut g_bg_padding_px = bg_padding_px;
            let mut g_bg_radius_px = bg_radius_px;
            let mut g_shadow = shadow_style;
            let mut g_blur_softness = blur_softness;
            let mut g_rot_rad = rot_rad;
            let mut g_skew_x = skew_x;
            let mut g_mirror_x = mirror_x;
            let mut g_mirror_y = mirror_y;
            let mut g_scale_x = scale_x;
            let mut g_scale_y = scale_y;
            let mut g_off_x = off_x;
            let mut g_off_y = off_y;

            if let Some(char_eval) = char_evals.get(g_idx) {
                let c_type = char_eval.get_ident("type").map(str::to_ascii_lowercase);
                let c_hollow = c_type.as_deref() == Some("hollow");
                g_render_mode = match c_type.as_deref() {
                    Some("neon") => 2.0,
                    Some("gradient") => 3.0,
                    _ => 0.0,
                };
                let mut c_fill_op = 1.0f32;
                if let Some(tr) = char_eval.get_f32("transparency") {
                    c_fill_op *= (1.0 - tr).clamp(0.0, 1.0);
                } else if let Some(op) = char_eval.get_f32("opacity") {
                    c_fill_op *= op.clamp(0.0, 1.0);
                }
                if c_hollow {
                    c_fill_op = 0.0;
                }
                let c_explicit_color = char_eval.get_color("color").is_some();
                (g_color_rgb, g_color_a) = match char_eval.get_color("color") {
                    Some(c) => ([c[0], c[1], c[2]], c_fill_op * c[3]),
                    None => (default_rgb, c_fill_op),
                };
                g_border_w = char_eval
                    .get_f32("border")
                    .or_else(|| char_eval.get_f32("outline_width"))
                    .unwrap_or(0.0)
                    .clamp(0.0, 12.0)
                    * ui_scale;
                if c_hollow && g_border_w < 0.05 {
                    g_border_w = 1.6 * ui_scale;
                }
                g_border_color = char_eval
                    .get_color("border_color")
                    .or_else(|| char_eval.get_color("outline_color"))
                    .unwrap_or_else(|| {
                        if g_border_w > 0.05 {
                            [g_color_rgb[0], g_color_rgb[1], g_color_rgb[2], 1.0]
                        } else {
                            [0.0; 4]
                        }
                    });
                let c_bg_col = char_eval.get_color("background_color");
                let c_bg_tr = char_eval.get_f32("background_transparency");
                g_bg_color = if c_bg_col.is_some() || c_bg_tr.is_some() {
                    let base_bg = c_bg_col.unwrap_or([0.06, 0.08, 0.13, 0.55]);
                    let bg_a = c_bg_tr
                        .map(|t| (1.0 - t).clamp(0.0, 1.0))
                        .unwrap_or_else(|| base_bg[3].clamp(0.0, 1.0));
                    [base_bg[0], base_bg[1], base_bg[2], bg_a]
                } else {
                    [0.0; 4]
                };
                g_bg_padding_px = char_eval
                    .get_f32("padding")
                    .unwrap_or(2.0)
                    .clamp(0.0, 24.0)
                    * ui_scale;
                g_bg_radius_px = char_eval
                    .get_f32("border_radius")
                    .unwrap_or(4.0)
                    .clamp(0.0, 32.0)
                    * ui_scale;
                (g_glow_rgb, g_glow_alpha) = resolve_text_glow(
                    char_eval,
                    true,
                    g_render_mode,
                    g_color_rgb,
                    c_explicit_color,
                    default_glow_rgb,
                    0.0,
                );
                g_shadow = eval_shadow_style(char_eval, 0.0, ui_scale);
                g_blur_softness = char_eval.get_f32("blur").unwrap_or(0.0).clamp(0.0, 4.0);
                g_rot_rad = char_eval.get_f32("rotation").unwrap_or(0.0).to_radians();
                g_skew_x = char_eval.get_f32("skew").unwrap_or(0.0).clamp(-1.5, 1.5);
                (g_mirror_x, g_mirror_y) = parse_mirrored(char_eval);
                g_scale_x = eval_axis_scale(char_eval, "scale_x", "stretch_x", scale_x);
                g_scale_y = eval_axis_scale(char_eval, "scale_y", "stretch_y", scale_y);
                g_off_x = char_eval.get_f32("offset_x").unwrap_or(0.0) * ui_scale;
                g_off_y = (char_eval.get_f32("offset_y").unwrap_or(0.0)
                    + char_eval.get_f32("position").unwrap_or(0.0))
                    * ui_scale;
            }

            if g_color_a <= 0.01 && g_border_w <= 0.05 && g_bg_color[3] <= 0.01 {
                continue;
            }

            let (gx_px, g_font_px) = if has_custom_char_offsets {
                char_offsets[g_idx]
            } else {
                (g.x_em * rest_font_px, rest_font_px)
            };

            let delta_off_x = g_off_x - off_x;
            let delta_off_y = g_off_y - off_y;
            let quad_left =
                baseline_x + gx_px + delta_off_x + (entry.bbox_x_min_em - entry.pad_em) * g_font_px;
            let quad_top =
                baseline_y + delta_off_y - (entry.bbox_y_max_em + entry.pad_em) * g_font_px;
            let quad_w = entry.tile_w * entry.em_per_tile_px * g_font_px;
            let quad_h = entry.tile_h * entry.em_per_tile_px * g_font_px;
            let pad_px = entry.pad_em * g_font_px;
            let bg_inset_px = (pad_px - g_bg_padding_px).max(1.0);
            let char_has_local_xform = (g_scale_x - scale_x).abs() > 0.001
                || (g_scale_y - scale_y).abs() > 0.001
                || (g_rot_rad - rot_rad).abs() > 0.001
                || (g_skew_x - skew_x).abs() > 0.001
                || (g_mirror_x - mirror_x).abs() > 0.001
                || (g_mirror_y - mirror_y).abs() > 0.001
                || delta_off_x.abs() > 0.001
                || delta_off_y.abs() > 0.001;
            let g_pivot = if char_has_local_xform {
                [quad_left + quad_w * 0.5, quad_top + quad_h * 0.5]
            } else {
                pivot
            };

            let glyph_inst = LyricsInstance {
                rect: [quad_left, quad_top, quad_w, quad_h],
                uv_rect: entry.uv_rect,
                color: [g_color_rgb[0], g_color_rgb[1], g_color_rgb[2], g_color_a],
                glow_color: [g_glow_rgb[0], g_glow_rgb[1], g_glow_rgb[2], g_glow_alpha],
                border_color: g_border_color,
                bg_color: g_bg_color,
                style_params: [g_render_mode, g_border_w, 0.0, g_blur_softness],
                xform: [g_rot_rad, g_skew_x, g_mirror_x * g_scale_x, g_mirror_y * g_scale_y],
                pivot_anim: [g_pivot[0], g_pivot[1], 1.0, bg_inset_px],
                bg_meta: [g_bg_radius_px, 0.0, 0.0, 0.0],
            };
            if let Some(sh) = build_shadow_instance(&glyph_inst, g_shadow, ui_scale) {
                clock_shadows.push(sh);
            }
            clock_glyphs.push(glyph_inst);
        }
        lyrics_instances.extend(clock_shadows);
        lyrics_instances.extend(clock_glyphs);

        let deco_thickness = (rest_font_px * 0.065).max(1.5 * ui_scale);
        let (deco_rgb, deco_a) = if color_a < 0.08 && border_w > 0.05 {
            ([border_color[0], border_color[1], border_color[2]], border_color[3])
        } else {
            (color_rgb, color_a)
        };
        if deco_a > 0.01 {
            let deco_col = [deco_rgb[0], deco_rgb[1], deco_rgb[2], deco_a];
            let xform = [rot_rad, skew_x, mirror_x * scale_x, mirror_y * scale_y];
            let pivot_anim = [pivot[0], pivot[1], 1.0, 0.0];
            if deco_str.contains("underline") {
                lyrics_instances.push(LyricsInstance {
                    rect: [baseline_x, baseline_y + rest_font_px * 0.14, total_w_px, deco_thickness],
                    uv_rect: [0.0; 4],
                    color: deco_col,
                    glow_color: [0.0; 4],
                    border_color: [0.0; 4],
                    bg_color: [0.0; 4],
                    style_params: [-1.0, 0.0, 0.0, 0.0],
                    xform,
                    pivot_anim,
                    bg_meta: [0.0; 4],
                });
            }
            if deco_str.contains("overline") {
                lyrics_instances.push(LyricsInstance {
                    rect: [baseline_x, baseline_y - rest_font_px * 0.86, total_w_px, deco_thickness],
                    uv_rect: [0.0; 4],
                    color: deco_col,
                    glow_color: [0.0; 4],
                    border_color: [0.0; 4],
                    bg_color: [0.0; 4],
                    style_params: [-1.0, 0.0, 0.0, 0.0],
                    xform,
                    pivot_anim,
                    bg_meta: [0.0; 4],
                });
            }
            if deco_str.contains("strike") {
                lyrics_instances.push(LyricsInstance {
                    rect: [baseline_x, baseline_y - rest_font_px * 0.30, total_w_px, deco_thickness],
                    uv_rect: [0.0; 4],
                    color: deco_col,
                    glow_color: [0.0; 4],
                    border_color: [0.0; 4],
                    bg_color: [0.0; 4],
                    style_params: [-1.0, 0.0, 0.0, 0.0],
                    xform,
                    pivot_anim,
                    bg_meta: [0.0; 4],
                });
            }
        }

        let dynamic_tick = if !has_script {
            0
        } else if raw_script.contains("time") {
            ((self.start_instant.elapsed().as_millis() / 50) as u32 & 0x7fff_ffff)
                ^ ((state.rms * 64.0).round() as u32)
        } else if raw_script.contains("rms")
            || raw_script.contains("bass")
            || raw_script.contains("mid")
            || raw_script.contains("high")
            || raw_script.contains("beat")
        {
            ((state.rms * 64.0).round() as u32) ^ ((state.position_ms / 50) as u32 & 0xffff)
        } else {
            0
        };

        (script_hash, dynamic_tick)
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

        let raw_script = widget.style.lyrics_style_script.as_str();
        if self.cached_lyrics_script.0 != raw_script {
            self.cached_lyrics_script = (
                raw_script.to_string(),
                parse_style_script(raw_script),
            );
        }
        let mut h = DefaultHasher::new();
        raw_script.hash(&mut h);
        let script_hash = h.finish();

        let bass: f32 = state.bands[..8].iter().sum::<f32>() / 8.0;
        let mid: f32 = state.bands[8..28].iter().sum::<f32>() / 20.0;
        let high: f32 = state.bands[28..64].iter().sum::<f32>() / 36.0;
        let beat = (bass * 1.4 - state.rms * 0.6).clamp(0.0, 1.5);
        let time_sec = (state.position_ms.max(0) as f32) / 1000.0;
        let album_p4 = [accent[0], accent[1], accent[2], 1.0];
        let album_s4 = [accent_hi[0], accent_hi[1], accent_hi[2], 1.0];
        let wall_p4 = [
            state.wallpaper_accent_rgb[0],
            state.wallpaper_accent_rgb[1],
            state.wallpaper_accent_rgb[2],
            1.0,
        ];

        let line_ctx = EvalContext {
            seed_a: line_idx as u64,
            seed_b: 0,
            line_idx,
            rms: state.rms,
            bass,
            mid,
            high,
            beat,
            time: time_sec,
            album_primary: album_p4,
            album_secondary: album_s4,
            wallpaper_primary: wall_p4,
            ..Default::default()
        };
        let has_script = !self.cached_lyrics_script.1.is_empty();
        let line_eval = if has_script {
            evaluate_script(&self.cached_lyrics_script.1, &line_ctx)
        } else {
            Default::default()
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

        let mut word_sig: Vec<(u8, u8, u16, u8, i16)> = Vec::new();
        if let Some(ref cached) = self.cached_phrase {
            let layout = &cached.layout;
            let base_font = scaled_font;
            let instant_line = !line_ref.has_word_timings
                && widget.style.lyrics_reveal_mode == LyricsRevealMode::InstantLine;

            let is_rtl = match line_eval.get_ident("direction").map(str::to_ascii_lowercase).as_deref() {
                Some("rtl") => true,
                Some("ltr") => false,
                _ => line_ref.words.iter().any(|w| {
                    w.text.chars().any(|c| {
                        ('\u{0590}'..='\u{08FF}').contains(&c)
                            || ('\u{FB1D}'..='\u{FEFF}').contains(&c)
                    })
                }),
            };

            let word_count = layout.words.len().max(1);
            let total_chars = layout
                .words
                .iter()
                .map(|w| w.text.chars().count().max(1))
                .sum::<usize>()
                .max(1);
            let per_char_script = has_script && script_uses_per_char(raw_script);
            let mut phrase_char_cursor = 0usize;

            let mut measured_words: Vec<MeasuredWord> = Vec::with_capacity(layout.words.len());
            let mut prepared_words: Vec<PreparedLyricWord> =
                Vec::with_capacity(layout.words.len());

            // Pass 1: Evaluate styling & measure true shaped word dimensions at resting scale.
            for (word_idx, word) in layout.words.iter().enumerate() {
                let word_char_len = word.text.chars().count().max(1);
                let word_char_start = phrase_char_cursor;
                phrase_char_cursor += word_char_len;

                let eff_start = if instant_line {
                    layout.line_start_ms + (word_idx as i64 * 40).min(320)
                } else {
                    word.start_ms
                };
                let eff_end = if instant_line {
                    layout.line_end_ms
                } else {
                    word.end_ms
                };
                let is_past = effective_pos > eff_end;
                let is_upcoming = effective_pos < eff_start;
                let is_active = !is_past && !is_upcoming;

                let word_eval = if has_script {
                    let ctx = EvalContext {
                        seed_a: line_idx as u64,
                        seed_b: word_idx as u64,
                        connector: word.tier == WordTier::Connector,
                        emphasis: word.tier == WordTier::Emphasis,
                        normal: word.tier == WordTier::Normal,
                        active: is_active,
                        past: is_past,
                        upcoming: is_upcoming,
                        first: word_idx == 0,
                        last: word_idx + 1 == word_count,
                        word_idx,
                        word_count,
                        char_idx: word_char_start,
                        char_count: total_chars,
                        line_idx,
                        rms: state.rms,
                        bass,
                        mid,
                        high,
                        beat,
                        time: time_sec,
                        album_primary: album_p4,
                        album_secondary: album_s4,
                        wallpaper_primary: wall_p4,
                        ..Default::default()
                    };
                    evaluate_script(&self.cached_lyrics_script.1, &ctx)
                } else {
                    Default::default()
                };

                let anim_mode = word_eval
                    .get_ident("anim")
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_else(|| "spring".to_string());
                let (anim_scale, anim_alpha, glow_boost, anim_y_off) =
                    eval_scripted_word_motion(
                        &anim_mode,
                        word,
                        eff_start,
                        eff_end,
                        layout.line_end_ms,
                        effective_pos,
                        ui_scale,
                    );
                let anim_alpha = if has_script {
                    let tier_base = match word.tier {
                        WordTier::Connector => 0.80,
                        WordTier::Normal => 0.94,
                        WordTier::Emphasis => 1.0,
                    };
                    (anim_alpha / tier_base).clamp(0.0, 1.0)
                } else {
                    anim_alpha
                };

                let type_ident = word_eval.get_ident("type").map(str::to_ascii_lowercase);
                let is_legacy_hollow = type_ident.as_deref() == Some("hollow");
                let render_mode = match type_ident.as_deref() {
                    Some("neon") => 2.0,
                    Some("gradient") => 3.0,
                    _ => 0.0,
                };

                let mut fill_opacity = 1.0f32;
                if let Some(tr) = word_eval.get_f32("transparency") {
                    fill_opacity *= (1.0 - tr).clamp(0.0, 1.0);
                } else if let Some(op) = word_eval.get_f32("opacity") {
                    fill_opacity *= op.clamp(0.0, 1.0);
                }
                if is_legacy_hollow {
                    fill_opacity = 0.0;
                }

                let (default_rgb, default_glow_rgb) = match word.tier {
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
                let has_explicit_color = word_eval.get_color("color").is_some();
                let (color_rgb, color_a) = match word_eval.get_color("color") {
                    Some(c) => ([c[0], c[1], c[2]], fill_opacity * c[3]),
                    None => (default_rgb, fill_opacity),
                };

                let mut border_w = word_eval
                    .get_f32("border")
                    .or_else(|| word_eval.get_f32("outline_width"))
                    .unwrap_or(0.0)
                    .clamp(0.0, 12.0)
                    * ui_scale;
                if is_legacy_hollow && border_w < 0.05 {
                    border_w = 1.6 * ui_scale;
                }
                let border_color = word_eval
                    .get_color("border_color")
                    .or_else(|| word_eval.get_color("outline_color"))
                    .unwrap_or_else(|| {
                        if border_w > 0.05 {
                            [color_rgb[0], color_rgb[1], color_rgb[2], 1.0]
                        } else {
                            [0.0; 4]
                        }
                    });

                let bg_col_opt = word_eval.get_color("background_color");
                let bg_trans_opt = word_eval.get_f32("background_transparency");
                let bg_color = if bg_col_opt.is_some() || bg_trans_opt.is_some() {
                    let base_bg = bg_col_opt.unwrap_or([0.06, 0.08, 0.13, 0.55]);
                    let bg_a = bg_trans_opt
                        .map(|t| (1.0 - t).clamp(0.0, 1.0))
                        .unwrap_or_else(|| base_bg[3].clamp(0.0, 1.0));
                    [base_bg[0], base_bg[1], base_bg[2], bg_a]
                } else {
                    [0.0; 4]
                };

                let bg_padding_px = word_eval
                    .get_f32("padding")
                    .unwrap_or(2.0)
                    .clamp(0.0, 24.0)
                    * ui_scale;
                let bg_radius_px = word_eval
                    .get_f32("border_radius")
                    .unwrap_or(4.0)
                    .clamp(0.0, 32.0)
                    * ui_scale;

                let word_scale = eval_word_scale_value(&word_eval, word.scale);
                let rest_font_px = base_font * word_scale;

                let display_word = apply_text_case(
                    &word.text,
                    word_eval.get_ident("text_case"),
                );

                let deco_str = word_eval
                    .get_ident("text_decoration")
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let italic = word_eval.get_bool("italic").unwrap_or(false)
                    || deco_str.contains("italic");
                let weight = parse_weight_value(&word_eval, word.bold);
                let letter_spacing = word_eval.get_f32("letter_spacing").unwrap_or(0.0);
                let shape_opts = TextShapeOptions::from_style(
                    word_eval.get_ident("font_family"),
                    weight,
                    italic,
                    letter_spacing,
                );
                let shaped = self.msdf_atlas.shape_word_em_styled(&display_word, &shape_opts);

                let mut char_evals = Vec::new();
                let mut char_offsets = Vec::new();
                let mut has_custom_char_offsets = false;
                let mut max_char_font_px = rest_font_px;
                let mut extra_char_pad_y = 0.0f32;
                let scale_x = eval_axis_scale(&word_eval, "scale_x", "stretch_x", 1.0);
                let scale_y = eval_axis_scale(&word_eval, "scale_y", "stretch_y", 1.0);
                let mut max_char_scale_y = scale_y;

                let rest_word_w_px = if per_char_script && !shaped.glyphs.is_empty() {
                    char_evals.reserve(shaped.glyphs.len());
                    let mut char_scales = Vec::with_capacity(shaped.glyphs.len());
                    let mut char_scales_x = Vec::with_capacity(shaped.glyphs.len());
                    for g_idx in 0..shaped.glyphs.len() {
                        let global_char =
                            (word_char_start + g_idx).min(total_chars.saturating_sub(1));
                        let char_ctx = EvalContext {
                            seed_a: line_idx as u64,
                            seed_b: global_char as u64,
                            connector: word.tier == WordTier::Connector,
                            emphasis: word.tier == WordTier::Emphasis,
                            normal: word.tier == WordTier::Normal,
                            active: is_active,
                            past: is_past,
                            upcoming: is_upcoming,
                            first: word_idx == 0,
                            last: word_idx + 1 == word_count,
                            word_idx,
                            word_count,
                            char_idx: global_char,
                            char_count: total_chars,
                            line_idx,
                            rms: state.rms,
                            bass,
                            mid,
                            high,
                            beat,
                            time: time_sec,
                            album_primary: album_p4,
                            album_secondary: album_s4,
                            wallpaper_primary: wall_p4,
                            ..Default::default()
                        };
                        let ce = evaluate_script(&self.cached_lyrics_script.1, &char_ctx);
                        let c_scale = eval_word_scale_value(&ce, word_scale);
                        let c_scale_x = eval_axis_scale(&ce, "scale_x", "stretch_x", scale_x);
                        if (c_scale - word_scale).abs() > 0.001
                            || (c_scale_x - scale_x).abs() > 0.001
                        {
                            has_custom_char_offsets = true;
                        }
                        max_char_font_px = max_char_font_px.max(base_font * c_scale);
                        max_char_scale_y = max_char_scale_y
                            .max(eval_axis_scale(&ce, "scale_y", "stretch_y", scale_y));
                        if ce.get_color("background_color").is_some()
                            || ce.get_f32("background_transparency").is_some()
                        {
                            extra_char_pad_y = extra_char_pad_y.max(bg_padding_px);
                        }
                        char_scales.push(c_scale);
                        char_scales_x.push(c_scale_x);
                        char_evals.push(ce);
                    }

                    let is_ltr_shaped = shaped
                        .glyphs
                        .windows(2)
                        .all(|w| w[1].x_em >= w[0].x_em - 0.001);
                    if has_custom_char_offsets && is_ltr_shaped {
                        char_offsets.reserve(shaped.glyphs.len());
                        let mut cursor_x = 0.0f32;
                        for (idx, g) in shaped.glyphs.iter().enumerate() {
                            let g_rest_font = base_font * char_scales[idx];
                            let adv_em = if idx + 1 < shaped.glyphs.len() {
                                (shaped.glyphs[idx + 1].x_em - g.x_em).max(g.w_em * 0.6)
                            } else {
                                (shaped.advance_em - g.x_em).max(g.w_em)
                            };
                            char_offsets.push((cursor_x, g_rest_font));
                            cursor_x += adv_em
                                * g_rest_font
                                * (char_scales_x[idx] / scale_x.max(0.2)).max(0.2);
                        }
                        cursor_x
                    } else {
                        has_custom_char_offsets = false;
                        shaped.advance_em * rest_font_px
                    }
                } else {
                    shaped.advance_em * rest_font_px
                };

                let unscripted_default_glow =
                    (word.glow_weight + glow_boost + state.rms * 0.45) * widget.style.glow_intensity;
                let (glow_rgb, glow_alpha) = resolve_text_glow(
                    &word_eval,
                    has_script,
                    render_mode,
                    color_rgb,
                    has_explicit_color,
                    default_glow_rgb,
                    unscripted_default_glow,
                );

                let default_shadow = if has_script { 0.0 } else { 0.85 };
                let shadow = eval_shadow_style(&word_eval, default_shadow, ui_scale);
                let blur_softness = word_eval.get_f32("blur").unwrap_or(0.0).clamp(0.0, 4.0);

                let rot_rad = word_eval.get_f32("rotation").unwrap_or(0.0).to_radians();
                let skew_x = word_eval.get_f32("skew").unwrap_or(0.0).clamp(-1.5, 1.5);
                let (mirror_x, mirror_y) = parse_mirrored(&word_eval);
                let off_x = word_eval.get_f32("offset_x").unwrap_or(0.0) * ui_scale;
                let off_y = (word_eval.get_f32("offset_y").unwrap_or(0.0)
                    + word_eval.get_f32("position").unwrap_or(0.0))
                    * ui_scale;

                let has_word_bg = bg_color[3] > 0.01;
                let box_pad_y = if has_word_bg { bg_padding_px } else { extra_char_pad_y };
                let box_pad_x = if has_word_bg {
                    bg_padding_px * 2.0
                } else {
                    extra_char_pad_y * 2.0
                };
                measured_words.push(MeasuredWord {
                    width_px: rest_word_w_px * scale_x,
                    max_font_px: max_char_font_px * max_char_scale_y,
                    extra_x: border_w * 2.0 + box_pad_x,
                    extra_y: border_w + box_pad_y,
                });

                prepared_words.push(PreparedLyricWord {
                    shaped,
                    word_scale,
                    rest_font_px,
                    rest_word_w_px,
                    char_offsets,
                    char_evals,
                    has_custom_char_offsets,
                    anim_scale,
                    anim_alpha,
                    anim_y_off,
                    render_mode,
                    color_rgb,
                    color_a,
                    border_w,
                    border_color,
                    bg_color,
                    bg_padding_px,
                    bg_radius_px,
                    glow_rgb,
                    glow_alpha,
                    shadow,
                    blur_softness,
                    rot_rad,
                    skew_x,
                    mirror_x,
                    mirror_y,
                    scale_x,
                    scale_y,
                    off_x,
                    off_y,
                    deco_str,
                    default_rgb,
                    default_glow_rgb,
                });
            }

            // Pass 2: Reflow all words from true shaped sizes so words and rows never collide.
            let (align_v, align_h) = parse_box_start_alignment(line_eval.get_ident("start"));
            let max_line_width = (rect.width() - 12.0 * ui_scale).max(60.0 * ui_scale);
            let (positions, total_height) = reflow_measured_words(
                &measured_words,
                rect.width(),
                max_line_width,
                base_font * 0.34,
                6.0 * ui_scale,
                is_rtl,
                align_h,
                6.0 * ui_scale,
            );
            let vert_pad = match align_v {
                AlignV::Top => 4.0 * ui_scale,
                AlignV::Middle => ((rect.height() - total_height) * 0.5).max(4.0 * ui_scale),
                AlignV::Bottom => {
                    (rect.height() - total_height - 4.0 * ui_scale).max(4.0 * ui_scale)
                }
            };

            // Pass 3: Emit GPU glyph & decoration instances.
            for (w_idx, prep) in prepared_words.into_iter().enumerate() {
                if prep.anim_alpha <= 0.01 {
                    continue;
                }
                let has_visible_chars = prep.color_a > 0.01
                    || prep.border_w > 0.05
                    || prep.bg_color[3] > 0.01
                    || !prep.char_evals.is_empty();
                if !has_visible_chars {
                    continue;
                }

                let pos = positions[w_idx];
                let font_px = prep.rest_font_px * prep.anim_scale;
                let word_w_px = prep.rest_word_w_px * prep.anim_scale;
                let baseline_x = rect.left + pos.center_x - word_w_px * 0.5 + prep.off_x;
                let baseline_y = rect.top + vert_pad + pos.baseline_y + prep.off_y + prep.anim_y_off;
                let pivot = [baseline_x + word_w_px * 0.5, baseline_y - font_px * 0.30];

                word_sig.push((
                    (prep.color_a.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (prep.anim_alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (prep.anim_scale * prep.word_scale * 500.0)
                        .round()
                        .clamp(0.0, u16::MAX as f32) as u16,
                    (prep.glow_alpha * 30.0).round().clamp(0.0, 255.0) as u8,
                    (prep.anim_y_off * 10.0)
                        .round()
                        .clamp(i16::MIN as f32, i16::MAX as f32) as i16,
                ));

                let mut word_shadows = Vec::with_capacity(prep.shaped.glyphs.len());
                let mut word_glyphs = Vec::with_capacity(prep.shaped.glyphs.len());

                for (g_idx, g) in prep.shaped.glyphs.iter().enumerate() {
                    let Some(entry) = self.msdf_atlas.get_or_insert_glyph(
                        &self.queue,
                        g.font_id,
                        g.glyph_id,
                    ) else {
                        continue;
                    };

                    let mut g_render_mode = prep.render_mode;
                    let mut g_color_rgb = prep.color_rgb;
                    let mut g_color_a = prep.color_a;
                    let mut g_border_w = prep.border_w;
                    let mut g_border_color = prep.border_color;
                    let mut g_glow_rgb = prep.glow_rgb;
                    let mut g_glow_alpha = prep.glow_alpha;
                    let mut g_bg_color = prep.bg_color;
                    let mut g_bg_padding_px = prep.bg_padding_px;
                    let mut g_bg_radius_px = prep.bg_radius_px;
                    let mut g_shadow = prep.shadow;
                    let mut g_blur_softness = prep.blur_softness;
                    let mut g_rot_rad = prep.rot_rad;
                    let mut g_skew_x = prep.skew_x;
                    let mut g_mirror_x = prep.mirror_x;
                    let mut g_mirror_y = prep.mirror_y;
                    let mut g_scale_x = prep.scale_x;
                    let mut g_scale_y = prep.scale_y;
                    let mut g_off_x = prep.off_x;
                    let mut g_off_y = prep.off_y;

                    if let Some(char_eval) = prep.char_evals.get(g_idx) {
                        let c_type = char_eval.get_ident("type").map(str::to_ascii_lowercase);
                        let c_hollow = c_type.as_deref() == Some("hollow");
                        g_render_mode = match c_type.as_deref() {
                            Some("neon") => 2.0,
                            Some("gradient") => 3.0,
                            _ => 0.0,
                        };
                        let mut c_fill_op = 1.0f32;
                        if let Some(tr) = char_eval.get_f32("transparency") {
                            c_fill_op *= (1.0 - tr).clamp(0.0, 1.0);
                        } else if let Some(op) = char_eval.get_f32("opacity") {
                            c_fill_op *= op.clamp(0.0, 1.0);
                        }
                        if c_hollow {
                            c_fill_op = 0.0;
                        }
                        let c_explicit_color = char_eval.get_color("color").is_some();
                        (g_color_rgb, g_color_a) = match char_eval.get_color("color") {
                            Some(c) => ([c[0], c[1], c[2]], c_fill_op * c[3]),
                            None => (prep.default_rgb, c_fill_op),
                        };
                        g_border_w = char_eval
                            .get_f32("border")
                            .or_else(|| char_eval.get_f32("outline_width"))
                            .unwrap_or(0.0)
                            .clamp(0.0, 12.0)
                            * ui_scale;
                        if c_hollow && g_border_w < 0.05 {
                            g_border_w = 1.6 * ui_scale;
                        }
                        g_border_color = char_eval
                            .get_color("border_color")
                            .or_else(|| char_eval.get_color("outline_color"))
                            .unwrap_or_else(|| {
                                if g_border_w > 0.05 {
                                    [g_color_rgb[0], g_color_rgb[1], g_color_rgb[2], 1.0]
                                } else {
                                    [0.0; 4]
                                }
                            });
                        let c_bg_col = char_eval.get_color("background_color");
                        let c_bg_tr = char_eval.get_f32("background_transparency");
                        g_bg_color = if c_bg_col.is_some() || c_bg_tr.is_some() {
                            let base_bg = c_bg_col.unwrap_or([0.06, 0.08, 0.13, 0.55]);
                            let bg_a = c_bg_tr
                                .map(|t| (1.0 - t).clamp(0.0, 1.0))
                                .unwrap_or_else(|| base_bg[3].clamp(0.0, 1.0));
                            [base_bg[0], base_bg[1], base_bg[2], bg_a]
                        } else {
                            [0.0; 4]
                        };
                        g_bg_padding_px = char_eval
                            .get_f32("padding")
                            .unwrap_or(2.0)
                            .clamp(0.0, 24.0)
                            * ui_scale;
                        g_bg_radius_px = char_eval
                            .get_f32("border_radius")
                            .unwrap_or(4.0)
                            .clamp(0.0, 32.0)
                            * ui_scale;
                        (g_glow_rgb, g_glow_alpha) = resolve_text_glow(
                            char_eval,
                            true,
                            g_render_mode,
                            g_color_rgb,
                            c_explicit_color,
                            prep.default_glow_rgb,
                            0.0,
                        );
                        g_shadow = eval_shadow_style(char_eval, 0.0, ui_scale);
                        g_blur_softness = char_eval.get_f32("blur").unwrap_or(0.0).clamp(0.0, 4.0);
                        g_rot_rad = char_eval.get_f32("rotation").unwrap_or(0.0).to_radians();
                        g_skew_x = char_eval.get_f32("skew").unwrap_or(0.0).clamp(-1.5, 1.5);
                        (g_mirror_x, g_mirror_y) = parse_mirrored(char_eval);
                        g_scale_x = eval_axis_scale(char_eval, "scale_x", "stretch_x", prep.scale_x);
                        g_scale_y = eval_axis_scale(char_eval, "scale_y", "stretch_y", prep.scale_y);
                        g_off_x = char_eval.get_f32("offset_x").unwrap_or(0.0) * ui_scale;
                        g_off_y = (char_eval.get_f32("offset_y").unwrap_or(0.0)
                            + char_eval.get_f32("position").unwrap_or(0.0))
                            * ui_scale;
                    }

                    if g_color_a <= 0.01 && g_border_w <= 0.05 && g_bg_color[3] <= 0.01 {
                        continue;
                    }

                    let (gx_px, g_font_px) = if prep.has_custom_char_offsets {
                        let (rest_x, rest_font) = prep.char_offsets[g_idx];
                        (rest_x * prep.anim_scale, rest_font * prep.anim_scale)
                    } else {
                        (g.x_em * font_px, font_px)
                    };

                    let delta_off_x = g_off_x - prep.off_x;
                    let delta_off_y = g_off_y - prep.off_y;
                    let quad_left = baseline_x
                        + gx_px
                        + delta_off_x
                        + (entry.bbox_x_min_em - entry.pad_em) * g_font_px;
                    let quad_top = baseline_y
                        + delta_off_y
                        - (entry.bbox_y_max_em + entry.pad_em) * g_font_px;
                    let quad_w = entry.tile_w * entry.em_per_tile_px * g_font_px;
                    let quad_h = entry.tile_h * entry.em_per_tile_px * g_font_px;
                    let pad_px = entry.pad_em * g_font_px;
                    let bg_inset_px = (pad_px - g_bg_padding_px).max(1.0);
                    let char_has_local_xform = (g_scale_x - prep.scale_x).abs() > 0.001
                        || (g_scale_y - prep.scale_y).abs() > 0.001
                        || (g_rot_rad - prep.rot_rad).abs() > 0.001
                        || (g_skew_x - prep.skew_x).abs() > 0.001
                        || (g_mirror_x - prep.mirror_x).abs() > 0.001
                        || (g_mirror_y - prep.mirror_y).abs() > 0.001
                        || delta_off_x.abs() > 0.001
                        || delta_off_y.abs() > 0.001;
                    let g_pivot = if char_has_local_xform {
                        [quad_left + quad_w * 0.5, quad_top + quad_h * 0.5]
                    } else {
                        pivot
                    };

                    let glyph_inst = LyricsInstance {
                        rect: [quad_left, quad_top, quad_w, quad_h],
                        uv_rect: entry.uv_rect,
                        color: [g_color_rgb[0], g_color_rgb[1], g_color_rgb[2], g_color_a],
                        glow_color: [g_glow_rgb[0], g_glow_rgb[1], g_glow_rgb[2], g_glow_alpha],
                        border_color: g_border_color,
                        bg_color: g_bg_color,
                        style_params: [g_render_mode, g_border_w, 0.0, g_blur_softness],
                        xform: [
                            g_rot_rad,
                            g_skew_x,
                            g_mirror_x * g_scale_x,
                            g_mirror_y * g_scale_y,
                        ],
                        pivot_anim: [g_pivot[0], g_pivot[1], prep.anim_alpha, bg_inset_px],
                        bg_meta: [g_bg_radius_px, 0.0, 0.0, 0.0],
                    };
                    if let Some(sh) = build_shadow_instance(&glyph_inst, g_shadow, ui_scale) {
                        word_shadows.push(sh);
                    }
                    word_glyphs.push(glyph_inst);
                }
                lyrics_instances.extend(word_shadows);
                lyrics_instances.extend(word_glyphs);

                // Optional text-decoration lines (underline, overline, strike) transformed with the word.
                let deco_thickness = (font_px * 0.065).max(1.5 * ui_scale);
                let (deco_rgb, deco_a) = if prep.color_a < 0.08 && prep.border_w > 0.05 {
                    (
                        [prep.border_color[0], prep.border_color[1], prep.border_color[2]],
                        prep.border_color[3],
                    )
                } else {
                    (prep.color_rgb, prep.color_a)
                };
                if deco_a > 0.01 {
                    let deco_col = [deco_rgb[0], deco_rgb[1], deco_rgb[2], deco_a];
                    let xform = [
                        prep.rot_rad,
                        prep.skew_x,
                        prep.mirror_x * prep.scale_x,
                        prep.mirror_y * prep.scale_y,
                    ];
                    let pivot_anim = [pivot[0], pivot[1], prep.anim_alpha, 0.0];
                    if prep.deco_str.contains("underline") {
                        lyrics_instances.push(LyricsInstance {
                            rect: [baseline_x, baseline_y + font_px * 0.14, word_w_px, deco_thickness],
                            uv_rect: [0.0; 4],
                            color: deco_col,
                            glow_color: [0.0; 4],
                            border_color: [0.0; 4],
                            bg_color: [0.0; 4],
                            style_params: [-1.0, 0.0, 0.0, 0.0],
                            xform,
                            pivot_anim,
                            bg_meta: [0.0; 4],
                        });
                    }
                    if prep.deco_str.contains("overline") {
                        lyrics_instances.push(LyricsInstance {
                            rect: [baseline_x, baseline_y - font_px * 0.86, word_w_px, deco_thickness],
                            uv_rect: [0.0; 4],
                            color: deco_col,
                            glow_color: [0.0; 4],
                            border_color: [0.0; 4],
                            bg_color: [0.0; 4],
                            style_params: [-1.0, 0.0, 0.0, 0.0],
                            xform,
                            pivot_anim,
                            bg_meta: [0.0; 4],
                        });
                    }
                    if prep.deco_str.contains("strike") {
                        lyrics_instances.push(LyricsInstance {
                            rect: [baseline_x, baseline_y - font_px * 0.30, word_w_px, deco_thickness],
                            uv_rect: [0.0; 4],
                            color: deco_col,
                            glow_color: [0.0; 4],
                            border_color: [0.0; 4],
                            bg_color: [0.0; 4],
                            style_params: [-1.0, 0.0, 0.0, 0.0],
                            xform,
                            pivot_anim,
                            bg_meta: [0.0; 4],
                        });
                    }
                }
            }
        }

        if lyrics_instances.is_empty() {
            None
        } else {
            let dynamic_tick = if has_script
                && (raw_script.contains("rms")
                    || raw_script.contains("bass")
                    || raw_script.contains("mid")
                    || raw_script.contains("high")
                    || raw_script.contains("beat")
                    || raw_script.contains("time"))
            {
                ((state.rms * 64.0).round() as u32) ^ ((state.position_ms / 50) as u32 & 0xffff)
            } else {
                0
            };
            Some(LyricsDirtyInfo {
                phrase_key,
                line_idx,
                words: word_sig,
                script_hash,
                dynamic_tick,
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
        bands: &[f32; 64],
        rms: f32,
        spin_angle: f32,
        position_ms: i64,
        wallpaper_accent_rgb: [f32; 3],
    ) -> (bool, Vec<ShapeInstance>, [f32; 3], [f32; 3], u64) {
        let (p_col, s_col) = match vis.style.palette_mode {
            PaletteMode::AlbumArt => (self.current_primary, self.current_secondary),
            PaletteMode::Custom => (vis.style.primary_color, vis.style.secondary_color),
        };
        let spin = if vis.style.spin_album_art {
            spin_angle
        } else {
            0.0
        };

        let raw_bar_script = vis.style.bar_style_script.as_str();
        let mut h = DefaultHasher::new();
        raw_bar_script.hash(&mut h);
        let bar_script_hash = h.finish();

        let use_classic_radial = vis.style.shape_mode == ShapeMode::RadialCircle
            && vis.style.bar_count.clamp(16, 128) == 64
            && vis.style.bar_shape == BarShape::Capsule
            && vis.style.bar_direction == BarDirection::Outward
            && (vis.style.bar_width - 1.0).abs() < 0.01
            && (vis.style.bar_spacing - 1.0).abs() < 0.01
            && raw_bar_script.trim().is_empty()
            && vis.style.custom_shape.rotation_deg.abs() < 0.01
            && (vis.style.custom_shape.pulse_strength - 1.0).abs() < 0.01;

        if use_classic_radial {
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
                show_center_core: if vis.style.show_album_art { 1.0 } else { 0.0 },
                bands: packed,
            };
            self.queue
                .write_buffer(&self.radial_uniform_buf, 0, bytemuck::bytes_of(&uniforms));
            return (true, Vec::new(), p_col, s_col, bar_script_hash);
        }

        let bar_count = vis.style.bar_count.clamp(16, 128);
        let inner_radius_bits = vis.style.inner_radius_ratio.to_bits();
        let cache_hit = self.cached_shape.as_ref().is_some_and(|c| {
            c.mode == vis.style.shape_mode
                && c.custom == vis.style.custom_shape
                && c.bar_count == bar_count
                && c.inner_radius_bits == inner_radius_bits
        });
        if !cache_hit {
            let sample_set = match ShapeSampleSet::from_style(
                vis.style.shape_mode,
                &vis.style.custom_shape,
                bar_count,
                vis.style.inner_radius_ratio,
            ) {
                Ok(set) => set,
                Err(_) => ShapeSampleSet::from_style(
                    ShapeMode::RadialCircle,
                    &vis.style.custom_shape,
                    bar_count,
                    vis.style.inner_radius_ratio,
                )
                .expect("circle shape fallback must succeed"),
            };
            self.svg_artwork_tex = sample_set.svg_artwork.as_ref().map(|art| {
                create_rgba_texture(
                    &self.device,
                    &self.queue,
                    art.width,
                    art.height,
                    &art.rgba,
                    "custom-svg-artwork",
                )
            });
            self.rebuild_shape_bind_group();
            self.cached_shape = Some(CachedShape {
                mode: vis.style.shape_mode,
                custom: vis.style.custom_shape.clone(),
                bar_count,
                inner_radius_bits,
                sample_set,
            });
        }

        if self.cached_bar_script.0 != raw_bar_script {
            self.cached_bar_script = (
                raw_bar_script.to_string(),
                parse_style_script(raw_bar_script),
            );
        }

        let sample_set = &self
            .cached_shape
            .as_ref()
            .expect("cached_shape populated above")
            .sample_set;

        let is_wide_stretch = sample_set.is_linear_wave
            || (vis.style.shape_mode == ShapeMode::CustomSvg
                && vis.style.custom_shape.aspect_mode == ShapeAspectMode::Stretch);
        let half_min = (r.width().min(r.height()) * 0.5).max(40.0 * ui_scale);
        let scale = if is_wide_stretch {
            [
                (r.width() * 0.5).max(80.0 * ui_scale),
                (r.height() * 0.5).max(40.0 * ui_scale),
            ]
        } else {
            [half_min, half_min]
        };

        let show_center_art = vis.style.show_album_art && !is_wide_stretch;
        let pulse_strength = vis.style.custom_shape.pulse_strength.clamp(0.0, 3.0);

        let bass: f32 = bands[..8].iter().sum::<f32>() / 8.0;
        let mid: f32 = bands[8..28].iter().sum::<f32>() / 20.0;
        let high: f32 = bands[28..64].iter().sum::<f32>() / 36.0;
        let beat = (bass * 1.4 - rms * 0.6).clamp(0.0, 1.5);
        let time_sec = (position_ms.max(0) as f32) / 1000.0;
        let album_p4 = [p_col[0], p_col[1], p_col[2], 1.0];
        let album_s4 = [s_col[0], s_col[1], s_col[2], 1.0];
        let wall_p4 = [
            wallpaper_accent_rgb[0],
            wallpaper_accent_rgb[1],
            wallpaper_accent_rgb[2],
            1.0,
        ];
        let has_bar_script = !self.cached_bar_script.1.is_empty();

        let show_svg_art = vis.style.custom_shape.show_svg_artwork && sample_set.svg_artwork.is_some();
        let mut instances = Vec::with_capacity(
            sample_set.contours.len()
                + sample_set.samples.len()
                + usize::from(show_center_art)
                + usize::from(show_svg_art),
        );

        // 0. Full rasterized SVG document artwork (fills, strokes, gradients) aligned 1:1 with bars.
        if vis.style.custom_shape.show_svg_artwork
            && let Some(ref art) = sample_set.svg_artwork
        {
            instances.push(ShapeInstance {
                seg_a: [
                    art.extent,
                    if vis.style.custom_shape.preserve_svg_colors {
                        1.0
                    } else {
                        0.0
                    },
                ],
                seg_b: [0.0, 0.0],
                color: [p_col[0], p_col[1], p_col[2], 1.0],
                tip_color: [1.0; 4],
                params: [3.0, 0.0, 0.0, 0.0],
                glow_color: [0.0; 4],
            });
        }

        // 1. Contour polyline segments.
        if sample_set.show_contour {
            let contour_thick = vis.style.custom_shape.contour_thickness.clamp(0.25, 4.0);
            for seg in &sample_set.contours {
                let c = seg.color.unwrap_or(p_col);
                instances.push(ShapeInstance {
                    seg_a: [seg.ax, seg.ay],
                    seg_b: [seg.bx, seg.by],
                    color: [c[0], c[1], c[2], 1.0],
                    tip_color: [s_col[0], s_col[1], s_col[2], 1.0],
                    params: [1.0, contour_thick, 0.0, 0.0],
                    glow_color: [0.0; 4],
                });
            }
        }

        // 2. Spectrum bar instances (or continuous Curve splines) with custom shapes, directions, and Style Script overrides.
        let sample_len = sample_set.samples.len().max(1);
        let base_radius = if sample_set.is_linear_wave {
            0.0085
        } else {
            0.011
        };
        let spacing_scale = vis.style.bar_spacing.clamp(0.4, 2.5);
        let default_shape_idx = bar_shape_to_f32(vis.style.bar_shape);
        let fallback_subpaths = [(0usize, sample_set.samples.len(), sample_set.closed)];
        let subpath_slice = if sample_set.sample_subpaths.is_empty() {
            &fallback_subpaths[..]
        } else {
            &sample_set.sample_subpaths[..]
        };

        let mut max_bar_glow = 0.0f32;
        for &(sub_start, sub_count, sub_closed) in subpath_slice {
            if sub_count == 0 || sub_start >= sample_set.samples.len() {
                continue;
            }
            let clamped_count = sub_count.min(sample_set.samples.len() - sub_start);
            let mut primary_run: Vec<CurveSample> = Vec::new();
            let mut mirror_run: Vec<CurveSample> = Vec::new();
            let mut all_primary_curve = true;
            let mut all_mirror_curve = true;

            for local_idx in 0..clamped_count {
                let bar_idx = sub_start + local_idx;
                let samp = sample_set.samples[bar_idx];
                let band_pos = if sample_len > 1 {
                    (bar_idx as f32 / (sample_len - 1) as f32) * 63.0
                } else {
                    0.0
                };
                let b0 = (band_pos.floor() as usize).min(63);
                let b1 = (b0 + 1).min(63);
                let frac = band_pos - b0 as f32;
                let freq = bands[b0] + (bands[b1] - bands[b0]) * frac;

                let bar_eval = if has_bar_script {
                    let ctx = EvalContext {
                        seed_a: 1,
                        seed_b: bar_idx as u64,
                        bar_idx,
                        bar_count: sample_len,
                        freq,
                        rms,
                        bass,
                        mid,
                        high,
                        beat,
                        time: time_sec,
                        album_primary: album_p4,
                        album_secondary: album_s4,
                        wallpaper_primary: wall_p4,
                        ..Default::default()
                    };
                    evaluate_script(&self.cached_bar_script.1, &ctx)
                } else {
                    Default::default()
                };

                let height_mult = bar_eval
                    .get_f32("height")
                    .or_else(|| bar_eval.get_f32("scale"))
                    .unwrap_or(1.0)
                    .clamp(0.05, 4.0);
                let energy = (freq * vis.style.sensitivity).clamp(0.0, 1.25);
                let base_len = if is_wide_stretch {
                    0.03 + energy * 0.58
                } else {
                    0.025 + energy * 0.36
                } * height_mult;

                let shape_id = match bar_eval.get_ident("shape").map(str::to_ascii_lowercase).as_deref() {
                    Some("capsule") => 0.0,
                    Some("sharp") => 1.0,
                    Some("dots") => 2.0,
                    Some("needle") => 3.0,
                    Some("ribbon") => 4.0,
                    Some("curve") => 5.0,
                    _ => default_shape_idx,
                };
                let is_curve = (shape_id - 5.0).abs() < 0.5;

                let dir = match bar_eval.get_ident("direction").map(str::to_ascii_lowercase).as_deref() {
                    Some("inward") => BarDirection::Inward,
                    Some("mirror") => BarDirection::Mirror,
                    Some("outward") => BarDirection::Outward,
                    _ => {
                        if sample_set.is_linear_wave
                            && vis.style.bar_direction == BarDirection::Outward
                            && !is_curve
                        {
                            BarDirection::Mirror
                        } else {
                            vis.style.bar_direction
                        }
                    }
                };

                let resolved = resolve_bar_style(
                    &bar_eval,
                    has_bar_script,
                    p_col,
                    s_col,
                    vis.style.glow_intensity,
                    vis.style.bar_width,
                );
                max_bar_glow = max_bar_glow.max(resolved.glow_color[3]);
                let anchor = [samp[0], samp[1]];
                let normal = [samp[2], samp[3]];

                if is_curve {
                    let t_e = (energy * 0.72).clamp(0.0, 1.0);
                    let pt_col = [
                        resolved.base_col[0] + (resolved.tip_col[0] - resolved.base_col[0]) * t_e,
                        resolved.base_col[1] + (resolved.tip_col[1] - resolved.base_col[1]) * t_e,
                        resolved.base_col[2] + (resolved.tip_col[2] - resolved.base_col[2]) * t_e,
                        resolved.base_col[3],
                    ];
                    let curve_r = (base_radius * 0.72 * resolved.eff_bar_width).clamp(0.0025, 0.055);
                    match dir {
                        BarDirection::Outward => {
                            primary_run.push(CurveSample {
                                anchor,
                                normal,
                                disp: base_len,
                                color: pt_col,
                                glow_color: resolved.glow_color,
                                radius: curve_r,
                                energy,
                            });
                            if !mirror_run.is_empty() {
                                emit_curve_instances(&mirror_run, false, &mut instances);
                                mirror_run.clear();
                            }
                            all_mirror_curve = false;
                        }
                        BarDirection::Inward => {
                            primary_run.push(CurveSample {
                                anchor,
                                normal,
                                disp: -base_len,
                                color: pt_col,
                                glow_color: resolved.glow_color,
                                radius: curve_r,
                                energy,
                            });
                            if !mirror_run.is_empty() {
                                emit_curve_instances(&mirror_run, false, &mut instances);
                                mirror_run.clear();
                            }
                            all_mirror_curve = false;
                        }
                        BarDirection::Mirror => {
                            let front = base_len * 0.75;
                            let back = base_len * 0.45;
                            primary_run.push(CurveSample {
                                anchor,
                                normal,
                                disp: front,
                                color: pt_col,
                                glow_color: resolved.glow_color,
                                radius: curve_r,
                                energy,
                            });
                            mirror_run.push(CurveSample {
                                anchor,
                                normal,
                                disp: -back,
                                color: pt_col,
                                glow_color: resolved.glow_color,
                                radius: curve_r,
                                energy,
                            });
                        }
                    }
                    continue;
                }

                all_primary_curve = false;
                all_mirror_curve = false;
                if !primary_run.is_empty() {
                    emit_curve_instances(&primary_run, false, &mut instances);
                    primary_run.clear();
                }
                if !mirror_run.is_empty() {
                    emit_curve_instances(&mirror_run, false, &mut instances);
                    mirror_run.clear();
                }

                let (seg_a, seg_b) = match dir {
                    BarDirection::Outward => (
                        anchor,
                        [
                            anchor[0] + normal[0] * base_len,
                            anchor[1] + normal[1] * base_len,
                        ],
                    ),
                    BarDirection::Inward => (
                        anchor,
                        [
                            anchor[0] - normal[0] * base_len,
                            anchor[1] - normal[1] * base_len,
                        ],
                    ),
                    BarDirection::Mirror => {
                        let back = base_len * 0.45;
                        let front = base_len * 0.75;
                        (
                            [anchor[0] - normal[0] * back, anchor[1] - normal[1] * back],
                            [anchor[0] + normal[0] * front, anchor[1] + normal[1] * front],
                        )
                    }
                };
                let bar_r = base_radius * (resolved.eff_bar_width / spacing_scale);
                instances.push(ShapeInstance {
                    seg_a,
                    seg_b,
                    color: resolved.base_col,
                    tip_color: resolved.tip_col,
                    params: [0.0, bar_r, shape_id, energy],
                    glow_color: resolved.glow_color,
                });
            }

            if !primary_run.is_empty() {
                emit_curve_instances(
                    &primary_run,
                    sub_closed && all_primary_curve,
                    &mut instances,
                );
            }
            if !mirror_run.is_empty() {
                emit_curve_instances(
                    &mirror_run,
                    sub_closed && all_mirror_curve,
                    &mut instances,
                );
            }
        }

        // 3. Optional center album art medallion.
        if show_center_art {
            let art_radius = if matches!(
                vis.style.shape_mode,
                ShapeMode::RadialCircle | ShapeMode::CustomSvg
            ) {
                (vis.style.inner_radius_ratio - 0.03).clamp(0.14, 0.58)
            } else {
                0.25
            };
            instances.push(ShapeInstance {
                seg_a: [art_radius, 0.0],
                seg_b: [0.0, 0.0],
                color: [1.0; 4],
                tip_color: [1.0; 4],
                params: [2.0, 0.0, 0.0, 0.0],
                glow_color: [0.0; 4],
            });
        }

        let uniforms = ShapeUniforms {
            screen_size: [screen_w, screen_h],
            widget_center: [r.center_x(), r.center_y()],
            widget_scale: scale,
            glow_intensity: resolve_contour_glow(
                has_bar_script,
                max_bar_glow,
                vis.style.glow_intensity,
            ),
            rms,
            spin_angle: spin,
            has_album_art: if self.has_album_art { 1.0 } else { 0.0 },
            pulse_strength,
            _pad: 0.0,
            primary_color: [p_col[0], p_col[1], p_col[2], 1.0],
            secondary_color: [s_col[0], s_col[1], s_col[2], 1.0],
        };
        self.queue
            .write_buffer(&self.shape_uniform_buf, 0, bytemuck::bytes_of(&uniforms));

        (false, instances, p_col, s_col, bar_script_hash)
    }

    #[allow(clippy::too_many_arguments)]
    fn encode_and_present_frame(
        &self,
        frame: wgpu::SurfaceTexture,
        has_radial: bool,
        shape_count: u32,
        lyrics_count: u32,
        ui_count: u32,
        ui_batches: &[(UiTexSource, std::ops::Range<u32>)],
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
            if shape_count > 0 {
                pass.set_pipeline(&self.shape_pipeline);
                pass.set_bind_group(0, &self.shape_bind_group, &[]);
                pass.set_vertex_buffer(0, self.shape_vertex_buf.slice(..));
                pass.draw(0..6, 0..shape_count);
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

                for (src, range) in ui_batches {
                    let bg = match src {
                        UiTexSource::Dummy => Some(&self.dummy_label_bind_group),
                        UiTexSource::ControlsBackdrop => Some(&self.controls_backdrop_bg),
                        UiTexSource::IconPrev => Some(&self.icon_prev_bg),
                        UiTexSource::IconPlay => Some(&self.icon_play_bg),
                        UiTexSource::IconPause => Some(&self.icon_pause_bg),
                        UiTexSource::IconNext => Some(&self.icon_next_bg),
                        UiTexSource::Label(key) => {
                            self.label_cache.get(key).map(|c| &c.bind_group)
                        }
                    };
                    if let Some(bind_group) = bg {
                        pass.set_bind_group(1, bind_group, &[]);
                        pass.draw(0..6, range.clone());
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

            // Always keep PlaybackControls and ClockInfo at 100% native DPI for razor-sharp text & vectors.
            let widget_rscale = if matches!(
                widget.kind,
                WidgetKind::PlaybackControls | WidgetKind::ClockInfo
            ) {
                1.0
            } else {
                rscale
            };
            let widget_scale_bits = widget_rscale.to_bits();

            let phys_vp = compute_widget_surface_rect(widget, mon_w, mon_h);
            let (wx, wy, ww, wh) = phys_vp;
            let sw = ((ww as f32 * widget_rscale).round().max(32.0) as u32).min(max_dim);
            let sh = ((wh as f32 * widget_rscale).round().max(32.0) as u32).min(max_dim);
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

            let mut ui_draws: Vec<(UiTexSource, UiInstance)> = Vec::new();
            let mut lyrics_instances: Vec<LyricsInstance> = Vec::new();
            let mut shape_instances: Vec<ShapeInstance> = Vec::new();
            let mut has_radial = false;

            let sig = match widget.kind {
                WidgetKind::Visualizer => {
                    let (rad, shapes, p_col, s_col, bar_script_hash) = self.prepare_visualizer(
                        widget,
                        local_rect,
                        sw as f32,
                        sh as f32,
                        local_ui_scale,
                        packed,
                        state.bands,
                        state.rms,
                        state.spin_angle,
                        state.position_ms,
                        state.wallpaper_accent_rgb,
                    );
                    has_radial = rad;
                    shape_instances = shapes;

                    let raw_script = widget.style.bar_style_script.as_str();
                    let script_uses_time =
                        !raw_script.trim().is_empty() && raw_script.contains("time");
                    let show_spinning_art = self.has_album_art
                        && widget.style.show_album_art
                        && widget.style.spin_album_art;
                    let dynamic = quantize_visualizer_dynamic(
                        state.bands,
                        state.rms,
                        widget.style.sensitivity,
                        state.spin_angle,
                        show_spinning_art,
                        state.position_ms,
                        script_uses_time,
                    );
                    WidgetDirtySignature::Visualizer {
                        dynamic,
                        key: VisualizerStaticKey {
                            rect: phys_vp,
                            scale_bits: widget_scale_bits,
                            shape_mode: widget.style.shape_mode,
                            palette_mode: widget.style.palette_mode,
                            primary_bits: p_col.map(f32::to_bits),
                            secondary_bits: s_col.map(f32::to_bits),
                            wallpaper_bits: state.wallpaper_accent_rgb.map(f32::to_bits),
                            has_album_art: self.has_album_art,
                            show_album_art: widget.style.show_album_art,
                            inner_radius_bits: widget.style.inner_radius_ratio.to_bits(),
                            sensitivity_bits: widget.style.sensitivity.to_bits(),
                            glow_bits: widget.style.glow_intensity.to_bits(),
                            custom_shape: widget.style.custom_shape.clone(),
                            bar_count: widget.style.bar_count,
                            bar_width_bits: widget.style.bar_width.to_bits(),
                            bar_spacing_bits: widget.style.bar_spacing.to_bits(),
                            bar_shape: widget.style.bar_shape,
                            bar_direction: widget.style.bar_direction,
                            bar_script_hash,
                        },
                    }
                }
                WidgetKind::ClockInfo => {
                    let (script_hash, dynamic_tick) = self.prepare_clock(
                        widget,
                        local_rect,
                        local_ui_scale,
                        state,
                        accent,
                        accent_hi,
                        &mut lyrics_instances,
                    );
                    WidgetDirtySignature::Clock {
                        text: state.clock_text.to_string(),
                        script_hash,
                        font_bits: widget.style.clock_font_size.to_bits(),
                        accent_bits: accent.map(f32::to_bits),
                        accent_hi_bits: accent_hi.map(f32::to_bits),
                        wallpaper_bits: state.wallpaper_accent_rgb.map(f32::to_bits),
                        dynamic_tick,
                        rect: phys_vp,
                        scale_bits: widget_scale_bits,
                    }
                }
                WidgetKind::PlaybackControls => {
                    let (progress_px, is_dark, main_accent_bits, bg_rgba_bits) = self
                        .prepare_playback_controls(
                            widget,
                            local_rect,
                            local_ui_scale,
                            state,
                            accent,
                            accent_hi,
                            &mut ui_draws,
                        );
                    WidgetDirtySignature::PlaybackControls {
                        title: state.track_title.to_string(),
                        artist: state.track_artist.to_string(),
                        source: state.track_source.to_string(),
                        timer: state.timer_text.to_string(),
                        is_playing: state.is_playing,
                        progress_px,
                        hovered_control: state.hovered_control,
                        show_timer: widget.style.show_timer,
                        show_progress_bar: widget.style.show_progress_bar,
                        bg_rgba_bits,
                        is_dark,
                        main_accent_bits,
                        backdrop_mode: self.controls_backdrop_mode as u8,
                        backdrop_gen: self.controls_backdrop_gen,
                        rect: phys_vp,
                        scale_bits: widget_scale_bits,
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
                        // Clear the surface to transparent before detaching so the previous phrase
                        // never flashes briefly when re-attaching for the next line.
                        if let Some(mut slot) = self.widget_surfaces.remove(&widget.id) {
                            if slot.last_dirty.is_some() {
                                match slot.surface.get_current_texture() {
                                    wgpu::CurrentSurfaceTexture::Success(frame)
                                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                                        self.encode_and_present_frame(frame, false, 0, 0, 0, &[]);
                                        slot.last_dirty = None;
                                    }
                                    wgpu::CurrentSurfaceTexture::Lost
                                    | wgpu::CurrentSurfaceTexture::Outdated => {
                                        slot.surface.configure(&self.device, &slot.config);
                                        slot.last_dirty = None;
                                        needs_commit = true;
                                    }
                                    _ => {}
                                }
                            }
                            self.widget_surfaces.insert(widget.id.clone(), slot);
                        }
                        continue;
                    };
                    WidgetDirtySignature::Lyrics {
                        phrase_key: info.phrase_key,
                        line_idx: info.line_idx,
                        words: info.words,
                        accent_bits: accent.map(f32::to_bits),
                        accent_hi_bits: accent_hi.map(f32::to_bits),
                        wallpaper_bits: state.wallpaper_accent_rgb.map(f32::to_bits),
                        font_bits: widget.style.lyrics_font_size.to_bits(),
                        emphasis_bits: widget.style.lyrics_emphasis_scale.to_bits(),
                        glow_bits: widget.style.glow_intensity.to_bits(),
                        script_hash: info.script_hash,
                        dynamic_tick: info.dynamic_tick,
                        rect: phys_vp,
                        scale_bits: widget_scale_bits,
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
                    render_scale_bits: widget_scale_bits,
                    last_dirty: None,
                }
            };

            if slot.config.width != sw || slot.config.height != sh {
                // Recreate the DComp visual + DXGI swapchain cleanly on resize so resizing
                // during Reset Default Layout never leaves a stale/blank DX12 surface.
                drop(slot);
                let (visual, scale_transform) = self.dcomp.create_child_visual()?;
                let slot_surface = unsafe {
                    self.instance.create_surface_unsafe(
                        wgpu::SurfaceTargetUnsafe::CompositionVisual(
                            windows_core::Interface::as_raw(&visual),
                        ),
                    )
                }
                .map_err(|e| {
                    format!(
                        "create_surface_unsafe (resize widget '{}') failed: {e}",
                        widget.id
                    )
                })?;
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
                slot = WidgetSurfaceSlot {
                    surface: slot_surface,
                    config: slot_config,
                    visual,
                    scale_transform,
                    physical_rect: phys_vp,
                    render_scale_bits: widget_scale_bits,
                    last_dirty: None,
                };
                self.dcomp.invalidate_tree();
                needs_commit = true;
            } else if slot.physical_rect != phys_vp || slot.render_scale_bits != widget_scale_bits {
                unsafe {
                    let _ = slot.visual.SetOffsetX2(wx as f32);
                    let _ = slot.visual.SetOffsetY2(wy as f32);
                    let _ = slot.scale_transform.SetScaleX2((ww as f32) / (sw as f32));
                    let _ = slot.scale_transform.SetScaleY2((wh as f32) / (sh as f32));
                }
                slot.physical_rect = phys_vp;
                slot.render_scale_bits = widget_scale_bits;
                slot.last_dirty = None;
                needs_commit = true;
            }

            ordered_active_ids.push(widget.id.clone());

            if sig.matches_cached(slot.last_dirty.as_ref()) {
                self.widget_surfaces.insert(widget.id.clone(), slot);
                continue;
            }

            let shape_count = shape_instances.len() as u32;
            if shape_count > 0 {
                upload_vertex_instances(
                    &self.device,
                    &self.queue,
                    &mut self.shape_vertex_buf,
                    &mut self.shape_vertex_cap,
                    &shape_instances,
                    "shape-instances",
                );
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

            let (all_instances, ui_batches) = pack_ui_batches(ui_draws);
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
                        shape_count,
                        lyrics_count,
                        ui_count,
                        &ui_batches,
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

const ICON_PREV_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff" stroke="#ffffff" stroke-width="1.5" stroke-linejoin="round"><path d="M6 5h2v14H6z"/><path d="M20 5v14L9 12z"/></svg>"##;
const ICON_PAUSE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff" stroke="#ffffff" stroke-width="1.5" stroke-linejoin="round"><path d="M7 5h3.6v14H7z"/><path d="M13.4 5H17v14h-3.6z"/></svg>"##;
const ICON_PLAY_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff" stroke="#ffffff" stroke-width="1.5" stroke-linejoin="round"><path d="M7 5v14l12-7z"/></svg>"##;
const ICON_NEXT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#ffffff" stroke="#ffffff" stroke-width="1.5" stroke-linejoin="round"><path d="M16 5h2v14h-2z"/><path d="M4 5v14l11-7z"/></svg>"##;

fn pack_ui_batches(
    draws: Vec<(UiTexSource, UiInstance)>,
) -> (Vec<UiInstance>, Vec<(UiTexSource, std::ops::Range<u32>)>) {
    let mut instances = Vec::with_capacity(draws.len());
    let mut batches: Vec<(UiTexSource, std::ops::Range<u32>)> = Vec::new();
    for (src, inst) in draws {
        let idx = instances.len() as u32;
        instances.push(inst);
        if let Some((last_src, last_range)) = batches.last_mut()
            && *last_src == src
        {
            last_range.end = idx + 1;
            continue;
        }
        batches.push((src, idx..(idx + 1)));
    }
    (instances, batches)
}

fn rasterize_svg_icon_unorm(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    svg_doc: &str,
    label: &str,
) -> wgpu::BindGroup {
    let dim = 64u32;
    let mut rgba = vec![0u8; (dim * dim * 4) as usize];
    if let Ok(tree) = usvg::Tree::from_str(
        svg_doc,
        &usvg::Options::default(),
        &usvg::Resolvers::default(),
    ) && let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(dim, dim)
    {
        let size = tree.size();
        let sx = dim as f32 / size.width().max(1.0);
        let sy = dim as f32 / size.height().max(1.0);
        let ts = resvg::tiny_skia::Transform::from_scale(sx, sy);
        resvg::render(&tree, ts, &mut pixmap.as_mut());
        rgba = pixmap.take();
        // Un-premultiply RGB so `Rgba8Unorm` holds crisp straight white alpha coverage.
        for px in rgba.as_chunks_mut::<4>().0 {
            let alpha = px[3];
            if alpha > 0 && alpha < 255 {
                let a_u32 = alpha as u32;
                let half = a_u32 / 2;
                px[0] = ((px[0] as u32 * 255 + half) / a_u32).min(255) as u8;
                px[1] = ((px[1] as u32 * 255 + half) / a_u32).min(255) as u8;
                px[2] = ((px[2] as u32 * 255 + half) / a_u32).min(255) as u8;
            }
        }
    }
    let tex = create_rgba_unorm_texture(device, queue, dim, dim, &rgba, label);
    create_tex_bind_group(device, layout, &tex, sampler)
}

fn create_rgba_unorm_texture(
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
        format: wgpu::TextureFormat::Rgba8Unorm,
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

fn create_shape_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniform_buf: &wgpu::Buffer,
    art_tex: &wgpu::Texture,
    sampler: &wgpu::Sampler,
    svg_tex: &wgpu::Texture,
) -> wgpu::BindGroup {
    let art_view = art_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let svg_view = svg_tex.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shape-bind-group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&art_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&svg_view),
            },
        ],
    })
}

struct MeasuredWord {
    width_px: f32,
    max_font_px: f32,
    extra_x: f32,
    extra_y: f32,
}

#[derive(Debug, Clone, Copy)]
struct ReflowedWordPos {
    center_x: f32,
    baseline_y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AlignH {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AlignV {
    Top,
    Middle,
    Bottom,
}

fn parse_box_start_alignment(raw: Option<&str>) -> (AlignV, AlignH) {
    let mut v = AlignV::Middle;
    let mut h = AlignH::Center;
    let Some(text) = raw else {
        return (v, h);
    };
    for tok in text.split([',', ' ', '\t', '-', '_']) {
        match tok.trim().to_ascii_lowercase().as_str() {
            "top" | "up" => v = AlignV::Top,
            "bottom" | "down" => v = AlignV::Bottom,
            "middle" | "center" => {
                // Keep vertical middle unless another vertical token already specified it,
                // and leave horizontal center unless left/right was explicitly set.
            }
            "left" => h = AlignH::Left,
            "right" => h = AlignH::Right,
            _ => {}
        }
    }
    (v, h)
}

/// Wraps and aligns pre-measured words into rows using their true shaped widths and heights
/// so script `size`, `font-family`, `weight`, `letter-spacing`, or per-character `size` overrides
/// never cause words or lines to overlap.
#[allow(clippy::too_many_arguments)]
fn reflow_measured_words(
    words: &[MeasuredWord],
    rect_width: f32,
    max_line_width: f32,
    space_gap_base: f32,
    line_gap_min: f32,
    is_rtl: bool,
    align_h: AlignH,
    pad_x: f32,
) -> (Vec<ReflowedWordPos>, f32) {
    if words.is_empty() {
        return (Vec::new(), 0.0);
    }

    let word_pair_gap = |a: &MeasuredWord, b: &MeasuredWord| -> f32 {
        (a.max_font_px.max(b.max_font_px) * 0.34).max(space_gap_base)
            + (a.extra_x + b.extra_x) * 0.5
    };

    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut current_row: Vec<usize> = Vec::new();
    let mut current_w = 0.0f32;

    for (idx, w) in words.iter().enumerate() {
        if current_row.is_empty() {
            current_row.push(idx);
            current_w = w.width_px;
        } else {
            let prev_idx = *current_row.last().expect("row non-empty");
            let gap = word_pair_gap(&words[prev_idx], w);
            if current_w + gap + w.width_px <= max_line_width {
                current_w += gap + w.width_px;
                current_row.push(idx);
            } else {
                rows.push(std::mem::take(&mut current_row));
                current_row.push(idx);
                current_w = w.width_px;
            }
        }
    }
    if !current_row.is_empty() {
        rows.push(current_row);
    }

    let mut positions = vec![
        ReflowedWordPos {
            center_x: 0.0,
            baseline_y: 0.0,
        };
        words.len()
    ];

    let mut y_cursor = 0.0f32;
    let row_count = rows.len();
    for (r_idx, row) in rows.iter().enumerate() {
        let mut row_w = 0.0f32;
        let mut row_ascent = 0.0f32;
        let mut row_descent = 0.0f32;
        let mut row_max_font = 0.0f32;

        for (pos_in_row, &w_idx) in row.iter().enumerate() {
            let w = &words[w_idx];
            row_w += w.width_px;
            if pos_in_row > 0 {
                let prev = &words[row[pos_in_row - 1]];
                row_w += word_pair_gap(prev, w);
            }
            row_ascent = row_ascent.max(w.max_font_px * 0.85 + w.extra_y);
            row_descent = row_descent.max(w.max_font_px * 0.28 + w.extra_y);
            row_max_font = row_max_font.max(w.max_font_px);
        }

        let baseline_y = y_cursor + row_ascent;
        let row_gap = if r_idx + 1 < row_count {
            (row_max_font * 0.26).max(line_gap_min)
        } else {
            0.0
        };
        y_cursor += row_ascent + row_descent + row_gap;

        if is_rtl {
            let mut x_right = match align_h {
                AlignH::Left => pad_x + row_w,
                AlignH::Center => (rect_width + row_w) * 0.5,
                AlignH::Right => (rect_width - pad_x).max(row_w),
            };
            for (pos_in_row, &w_idx) in row.iter().enumerate() {
                let w = &words[w_idx];
                let center_x = x_right - w.width_px * 0.5;
                positions[w_idx] = ReflowedWordPos {
                    center_x,
                    baseline_y,
                };
                x_right -= w.width_px;
                if pos_in_row + 1 < row.len() {
                    let next = &words[row[pos_in_row + 1]];
                    x_right -= word_pair_gap(w, next);
                }
            }
        } else {
            let mut x_left = match align_h {
                AlignH::Left => pad_x,
                AlignH::Center => (rect_width - row_w) * 0.5,
                AlignH::Right => (rect_width - pad_x - row_w).max(pad_x),
            };
            for (pos_in_row, &w_idx) in row.iter().enumerate() {
                let w = &words[w_idx];
                let center_x = x_left + w.width_px * 0.5;
                positions[w_idx] = ReflowedWordPos {
                    center_x,
                    baseline_y,
                };
                x_left += w.width_px;
                if pos_in_row + 1 < row.len() {
                    let next = &words[row[pos_in_row + 1]];
                    x_left += word_pair_gap(w, next);
                }
            }
        }
    }

    (positions, y_cursor)
}

fn eval_axis_scale(eval: &EvaluatedStyle, primary: &str, alias: &str, fallback: f32) -> f32 {
    eval.get_f32(primary)
        .or_else(|| eval.get_f32(alias))
        .unwrap_or(fallback)
        .clamp(0.2, 4.0)
}

fn eval_word_scale_value(eval: &EvaluatedStyle, fallback_scale: f32) -> f32 {
    eval.get_f32("size")
        .map(|s| s.clamp(0.1, 12.0))
        .unwrap_or(fallback_scale)
}

#[derive(Clone, Copy, Debug)]
struct ShadowStyle {
    strength: f32,
    blur_px: f32,
    color: [f32; 4],
    offset_x_px: f32,
    offset_y_px: f32,
}

fn eval_shadow_style(
    eval: &EvaluatedStyle,
    default_strength: f32,
    ui_scale: f32,
) -> ShadowStyle {
    let has_shadow_detail = eval.get_f32("shadow_blur").is_some()
        || eval.get_color("shadow_color").is_some()
        || eval.get_f32("shadow_offset_x").is_some()
        || eval.get_f32("shadow_offset_y").is_some();
    let fallback_strength = if has_shadow_detail { 1.0 } else { default_strength };
    let strength = eval
        .get_f32("shadow")
        .unwrap_or(fallback_strength)
        .clamp(0.0, 2.0);
    let blur_px = eval
        .get_f32("shadow_blur")
        .unwrap_or(4.0)
        .clamp(0.0, 32.0)
        * ui_scale;
    let color = eval
        .get_color("shadow_color")
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let offset_x_px = eval
        .get_f32("shadow_offset_x")
        .unwrap_or(3.0)
        .clamp(-64.0, 64.0)
        * ui_scale;
    let offset_y_px = eval
        .get_f32("shadow_offset_y")
        .unwrap_or(4.0)
        .clamp(-64.0, 64.0)
        * ui_scale;
    ShadowStyle {
        strength,
        blur_px,
        color,
        offset_x_px,
        offset_y_px,
    }
}

fn build_shadow_instance(
    glyph: &LyricsInstance,
    shadow: ShadowStyle,
    ui_scale: f32,
) -> Option<LyricsInstance> {
    let g_color_a = glyph.color[3];
    let g_border_w = glyph.style_params[1];
    let g_border_a = glyph.border_color[3];
    let visible_weight = g_color_a.max(if g_border_w > 0.05 { g_border_a } else { 0.0 });
    let shadow_a = (0.48 * shadow.strength * shadow.color[3] * visible_weight).clamp(0.0, 1.0);
    if shadow.strength <= 0.01 || shadow_a <= 0.005 {
        return None;
    }
    let is_hollow = if g_color_a < 0.08 && g_border_w > 0.05 && g_border_a > 0.005 {
        1.0
    } else {
        0.0
    };
    let effective_blur_px =
        (shadow.blur_px + glyph.style_params[3] * 1.5 * ui_scale).clamp(0.0, 48.0 * ui_scale);
    let expand_px = (effective_blur_px * 1.35).clamp(0.0, 48.0 * ui_scale);

    Some(LyricsInstance {
        rect: [
            glyph.rect[0] + shadow.offset_x_px,
            glyph.rect[1] + shadow.offset_y_px,
            glyph.rect[2],
            glyph.rect[3],
        ],
        uv_rect: glyph.uv_rect,
        color: [shadow.color[0], shadow.color[1], shadow.color[2], shadow_a],
        glow_color: [0.0; 4],
        border_color: [0.0; 4],
        bg_color: [0.0; 4],
        style_params: [4.0, g_border_w, is_hollow, effective_blur_px],
        xform: glyph.xform,
        pivot_anim: [
            glyph.pivot_anim[0] + shadow.offset_x_px,
            glyph.pivot_anim[1] + shadow.offset_y_px,
            glyph.pivot_anim[2],
            0.0,
        ],
        bg_meta: [0.0, expand_px, 0.0, 0.0],
    })
}

#[derive(Clone, Copy, Debug)]
struct ResolvedBarStyle {
    base_col: [f32; 4],
    tip_col: [f32; 4],
    glow_color: [f32; 4],
    eff_bar_width: f32,
}

fn resolve_contour_glow(has_bar_script: bool, max_bar_glow: f32, studio_glow: f32) -> f32 {
    if has_bar_script {
        max_bar_glow.clamp(0.0, 3.0)
    } else {
        studio_glow.clamp(0.0, 3.0)
    }
}

fn resolve_bar_style(
    bar_eval: &EvaluatedStyle,
    has_bar_script: bool,
    studio_primary: [f32; 3],
    studio_secondary: [f32; 3],
    studio_glow: f32,
    studio_bar_width: f32,
) -> ResolvedBarStyle {
    let mut alpha = 1.0f32;
    if let Some(tr) = bar_eval.get_f32("transparency") {
        alpha *= (1.0 - tr).clamp(0.0, 1.0);
    } else if let Some(op) = bar_eval.get_f32("opacity") {
        alpha *= op.clamp(0.0, 1.0);
    }

    let script_base = bar_eval.get_color("color");
    let script_tip = bar_eval.get_color("tip_color");
    let base_col = script_base
        .map(|c| [c[0], c[1], c[2], alpha * c[3]])
        .unwrap_or([studio_primary[0], studio_primary[1], studio_primary[2], alpha]);

    // Keep bars solid/flat when `color` is set in script without an explicit `tip-color`.
    let tip_rgb = match (script_tip, script_base) {
        (Some(t), _) => [t[0], t[1], t[2]],
        (None, Some(b)) => [b[0], b[1], b[2]],
        (None, None) => studio_secondary,
    };
    let tip_col = [tip_rgb[0], tip_rgb[1], tip_rgb[2], 1.0];

    let script_glow_num = bar_eval.get_f32("glow");
    let script_glow_as_color = if script_glow_num.is_none() {
        bar_eval.get_color("glow")
    } else {
        None
    };
    let script_glow_col = bar_eval.get_color("glow_color").or(script_glow_as_color);
    let glow_intensity = if let Some(g) = script_glow_num {
        g.clamp(0.0, 3.0)
    } else if script_glow_col.is_some() {
        1.0
    } else if has_bar_script {
        0.0
    } else {
        studio_glow.clamp(0.0, 3.0)
    };
    let (glow_rgb, glow_alpha_mult) = match script_glow_col {
        Some(c) => ([c[0], c[1], c[2]], c[3]),
        None => (tip_rgb, 1.0),
    };
    let glow_color = [
        glow_rgb[0],
        glow_rgb[1],
        glow_rgb[2],
        (glow_intensity * glow_alpha_mult).clamp(0.0, 3.0),
    ];

    let eff_bar_width = bar_eval
        .get_f32("width")
        .map(|w| w.clamp(0.2, 4.0))
        .unwrap_or_else(|| studio_bar_width.clamp(0.3, 3.0));

    ResolvedBarStyle {
        base_col,
        tip_col,
        glow_color,
        eff_bar_width,
    }
}

fn script_uses_per_char(raw_script: &str) -> bool {
    let lower = raw_script.to_ascii_lowercase();
    lower.contains("char_idx")
        || lower.contains("char-idx")
        || lower.contains("char_t")
        || lower.contains("char-t")
        || lower.contains("char_count")
        || lower.contains("char-count")
}

fn parse_mirrored(eval: &EvaluatedStyle) -> (f32, f32) {
    match eval
        .get_ident("mirrored")
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("x") | Some("horizontal") => (-1.0, 1.0),
        Some("y") | Some("vertical") => (1.0, -1.0),
        Some("xy") | Some("both") => (-1.0, -1.0),
        _ if eval.get_bool("mirrored").unwrap_or(false) => (-1.0, 1.0),
        _ => (1.0, 1.0),
    }
}

fn resolve_text_glow(
    eval: &EvaluatedStyle,
    has_script: bool,
    render_mode: f32,
    color_rgb: [f32; 3],
    has_explicit_color: bool,
    default_glow_rgb: [f32; 3],
    unscripted_default_glow: f32,
) -> ([f32; 3], f32) {
    let script_glow_num = eval.get_f32("glow");
    let script_glow_as_color = if script_glow_num.is_none() {
        eval.get_color("glow")
    } else {
        None
    };
    let script_glow_col = eval.get_color("glow_color").or(script_glow_as_color);

    let (glow_rgb, glow_alpha_mult) = match script_glow_col {
        Some(c) => ([c[0], c[1], c[2]], c[3]),
        None if (render_mode - 3.0).abs() < 0.1 => (
            [
                color_rgb[0] * 0.45,
                color_rgb[1] * 0.45,
                color_rgb[2] * 0.45,
            ],
            1.0,
        ),
        None if has_explicit_color => (color_rgb, 1.0),
        None => (default_glow_rgb, 1.0),
    };

    let glow_intensity = if let Some(g) = script_glow_num {
        g.clamp(0.0, 2.0)
    } else if (render_mode - 2.0).abs() < 0.1
        || ((render_mode - 3.0).abs() >= 0.1 && script_glow_col.is_some())
    {
        1.0
    } else if has_script {
        0.0
    } else {
        unscripted_default_glow
    };

    (
        glow_rgb,
        (glow_intensity * glow_alpha_mult).clamp(0.0, 2.0),
    )
}

struct PreparedLyricWord {
    shaped: crate::msdf::ShapedWordEm,
    word_scale: f32,
    rest_font_px: f32,
    rest_word_w_px: f32,
    char_offsets: Vec<(f32, f32)>,
    char_evals: Vec<EvaluatedStyle>,
    has_custom_char_offsets: bool,
    anim_scale: f32,
    anim_alpha: f32,
    anim_y_off: f32,
    render_mode: f32,
    color_rgb: [f32; 3],
    color_a: f32,
    border_w: f32,
    border_color: [f32; 4],
    bg_color: [f32; 4],
    bg_padding_px: f32,
    bg_radius_px: f32,
    glow_rgb: [f32; 3],
    glow_alpha: f32,
    shadow: ShadowStyle,
    blur_softness: f32,
    rot_rad: f32,
    skew_x: f32,
    mirror_x: f32,
    mirror_y: f32,
    scale_x: f32,
    scale_y: f32,
    off_x: f32,
    off_y: f32,
    deco_str: String,
    default_rgb: [f32; 3],
    default_glow_rgb: [f32; 3],
}

fn eval_scripted_word_motion(
    anim_mode: &str,
    word: &PlannedWord,
    eff_start: i64,
    eff_end: i64,
    line_end_ms: i64,
    effective_pos: i64,
    ui_scale: f32,
) -> (f32, f32, f32, f32) {
    let mut temp = word.clone();
    temp.start_ms = eff_start;
    temp.end_ms = eff_end;
    let (spring_scale, spring_alpha, spring_glow) =
        evaluate_word_motion(&temp, line_end_ms, effective_pos);

    let elapsed = effective_pos - eff_start;
    if elapsed < 0 {
        return (spring_scale, 0.0, 0.0, 0.0);
    }

    let t = (elapsed as f32 / 240.0).clamp(0.0, 1.0);
    match anim_mode {
        "fade" => (1.0, spring_alpha, spring_glow * 0.5, 0.0),
        "slide-up" | "slide_up" => {
            let inv = 1.0 - t;
            let y_off = inv * inv * inv * 18.0 * ui_scale;
            (1.0, spring_alpha, spring_glow * 0.6, y_off)
        }
        "typewriter" => {
            let fade_out = if effective_pos > line_end_ms {
                spring_alpha
            } else {
                1.0
            };
            (1.0, fade_out, spring_glow * 0.4, 0.0)
        }
        "bounce" => {
            let bounce_y =
                -(t * std::f32::consts::PI * 2.0).sin().abs() * (1.0 - t) * 14.0 * ui_scale;
            (spring_scale, spring_alpha, spring_glow, bounce_y)
        }
        _ => (spring_scale, spring_alpha, spring_glow, 0.0),
    }
}

fn apply_text_case(text: &str, mode: Option<&str>) -> String {
    match mode.map(str::to_ascii_lowercase).as_deref() {
        Some("upper" | "uppercase") => text.to_uppercase(),
        Some("lower" | "lowercase") => text.to_lowercase(),
        Some("capitalize") => {
            let mut chars = text.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase(),
                None => String::new(),
            }
        }
        _ => text.to_string(),
    }
}

fn parse_weight_value(eval: &EvaluatedStyle, default_bold: bool) -> u16 {
    if let Some(num) = eval.get_f32("weight") {
        return num.round().clamp(100.0, 900.0) as u16;
    }
    if let Some(ident) = eval.get_ident("weight") {
        return match ident.to_ascii_lowercase().as_str() {
            "thin" => 100,
            "extralight" => 200,
            "light" => 300,
            "normal" | "regular" => 400,
            "medium" => 500,
            "semibold" => 600,
            "bold" => 700,
            "extrabold" => 800,
            "black" => 900,
            _ => if default_bold { 700 } else { 400 },
        };
    }
    if default_bold { 700 } else { 400 }
}

fn bar_shape_to_f32(shape: BarShape) -> f32 {
    match shape {
        BarShape::Capsule => 0.0,
        BarShape::Sharp => 1.0,
        BarShape::Dots => 2.0,
        BarShape::Needle => 3.0,
        BarShape::Ribbon => 4.0,
        BarShape::Curve => 5.0,
    }
}

#[derive(Debug, Clone, Copy)]
struct CurveSample {
    anchor: [f32; 2],
    normal: [f32; 2],
    disp: f32,
    color: [f32; 4],
    glow_color: [f32; 4],
    radius: f32,
    energy: f32,
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// Applies 2 passes of a 3-tap Gaussian/binomial kernel (`[0.20, 0.60, 0.20]`)
/// so isolated frequency spikes relax into smooth symmetric bell curves.
fn smooth_curve_displacements(raw: &[f32], closed: bool) -> Vec<f32> {
    let n = raw.len();
    if n < 3 {
        return raw.to_vec();
    }
    let mut cur = raw.to_vec();
    let mut next_buf = vec![0.0; n];
    for _ in 0..2 {
        for i in 0..n {
            let prev = if closed {
                cur[(i + n - 1) % n]
            } else {
                cur[i.saturating_sub(1)]
            };
            let mid = cur[i];
            let next = if closed {
                cur[(i + 1) % n]
            } else {
                cur[(i + 1).min(n - 1)]
            };
            next_buf[i] = 0.20 * prev + 0.60 * mid + 0.20 * next;
        }
        std::mem::swap(&mut cur, &mut next_buf);
    }
    cur
}

/// Computes Fritsch-Carlson monotone cubic Hermite tangents along scalar displacements.
/// Guarantees zero overshoot past peaks and zero undershoot past local valleys.
fn compute_monotone_tangents(y: &[f32], closed: bool) -> Vec<f32> {
    let n = y.len();
    if n < 2 {
        return vec![0.0; n];
    }
    if closed && n >= 3 {
        let diffs: Vec<f32> = (0..n).map(|i| y[(i + 1) % n] - y[i]).collect();
        return (0..n)
            .map(|i| {
                let d0 = diffs[(i + n - 1) % n];
                let d1 = diffs[i];
                if d0 * d1 <= 0.0 || d0.abs() < 1e-7 || d1.abs() < 1e-7 {
                    0.0
                } else {
                    (2.0 * d0 * d1) / (d0 + d1)
                }
            })
            .collect();
    }

    let diffs: Vec<f32> = (0..(n - 1)).map(|i| y[i + 1] - y[i]).collect();
    let mut tangents = vec![0.0; n];
    tangents[0] = diffs[0];
    tangents[n - 1] = diffs[n - 2];
    for i in 1..(n - 1) {
        let d0 = diffs[i - 1];
        let d1 = diffs[i];
        tangents[i] = if d0 * d1 <= 0.0 || d0.abs() < 1e-7 || d1.abs() < 1e-7 {
            0.0
        } else {
            (2.0 * d0 * d1) / (d0 + d1)
        };
    }
    tangents
}

fn hermite_eval(y0: f32, m0: f32, y1: f32, m1: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    h00 * y0 + h10 * m0 + h01 * y1 + h11 * m1
}

fn eval_curve_point(a: &CurveSample, b: &CurveSample, d_t: f32, t: f32) -> [f32; 2] {
    let ax = a.anchor[0] + (b.anchor[0] - a.anchor[0]) * t;
    let ay = a.anchor[1] + (b.anchor[1] - a.anchor[1]) * t;
    let mut nx = a.normal[0] + (b.normal[0] - a.normal[0]) * t;
    let mut ny = a.normal[1] + (b.normal[1] - a.normal[1]) * t;
    let len = nx.hypot(ny);
    if len > 1e-4 {
        nx /= len;
        ny /= len;
    } else {
        nx = a.normal[0];
        ny = a.normal[1];
    }
    [ax + nx * d_t, ay + ny * d_t]
}

fn curve_subdivs_for_count(n: usize) -> usize {
    if n > 80 {
        2
    } else if n > 40 {
        3
    } else {
        4
    }
}

fn emit_curve_instances(pts: &[CurveSample], closed: bool, out: &mut Vec<ShapeInstance>) {
    let n = pts.len();
    if n == 0 {
        return;
    }
    if n == 1 {
        let p = pts[0];
        let pos = [
            p.anchor[0] + p.normal[0] * p.disp,
            p.anchor[1] + p.normal[1] * p.disp,
        ];
        out.push(ShapeInstance {
            seg_a: pos,
            seg_b: pos,
            color: p.color,
            tip_color: p.color,
            params: [0.0, p.radius, 5.0, p.energy],
            glow_color: p.glow_color,
        });
        return;
    }

    let subdivs = curve_subdivs_for_count(n);
    let is_closed = closed && n >= 3;
    let span_count = if is_closed { n } else { n - 1 };
    let raw_disp: Vec<f32> = pts.iter().map(|p| p.disp).collect();
    let smoothed = smooth_curve_displacements(&raw_disp, is_closed);
    let tangents = compute_monotone_tangents(&smoothed, is_closed);

    for i in 0..span_count {
        let i1 = i;
        let i2 = if is_closed { (i + 1) % n } else { i + 1 };
        let v1 = pts[i1];
        let v2 = pts[i2];

        for s in 0..subdivs {
            let t0 = s as f32 / subdivs as f32;
            let t1 = (s + 1) as f32 / subdivs as f32;
            let t_mid = (t0 + t1) * 0.5;
            let d0 = hermite_eval(smoothed[i1], tangents[i1], smoothed[i2], tangents[i2], t0);
            let d1 = hermite_eval(smoothed[i1], tangents[i1], smoothed[i2], tangents[i2], t1);
            let seg_a = eval_curve_point(&v1, &v2, d0, t0);
            let seg_b = eval_curve_point(&v1, &v2, d1, t1);

            out.push(ShapeInstance {
                seg_a,
                seg_b,
                color: lerp4(v1.color, v2.color, t0),
                tip_color: lerp4(v1.color, v2.color, t1),
                params: [
                    0.0,
                    v1.radius + (v2.radius - v1.radius) * t_mid,
                    5.0,
                    v1.energy + (v2.energy - v1.energy) * t_mid,
                ],
                glow_color: lerp4(v1.glow_color, v2.glow_color, t_mid),
            });
        }
    }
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

fn srgb_rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [
        (r as f32 / 255.0).powf(2.2),
        (g as f32 / 255.0).powf(2.2),
        (b as f32 / 255.0).powf(2.2),
    ]
}

fn srgb_f32_to_linear(rgb: [f32; 3]) -> [f32; 3] {
    [
        rgb[0].clamp(0.0, 1.0).powf(2.2),
        rgb[1].clamp(0.0, 1.0).powf(2.2),
        rgb[2].clamp(0.0, 1.0).powf(2.2),
    ]
}

fn srgb_luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0].clamp(0.0, 1.0)
        + 0.7152 * rgb[1].clamp(0.0, 1.0)
        + 0.0722 * rgb[2].clamp(0.0, 1.0)
}

fn strip_video_suffix(title: &str) -> &str {
    let mut s = title.trim();
    for marker in [" (Official", " [Official", " (Lyric", " [Lyric", " (Audio", " [Audio"] {
        if let Some(idx) = s.find(marker) {
            s = s[..idx].trim();
        }
    }
    s
}

fn format_playback_labels(
    raw_title: &str,
    raw_artist: &str,
    raw_source: &str,
    is_playing: bool,
) -> (String, String, String) {
    let state_word = if is_playing { "NOW PLAYING" } else { "PAUSED" };
    if raw_title.trim().is_empty() {
        return (
            "READY · MUSICROBO".to_string(),
            "Nothing playing".to_string(),
            "No active media session".to_string(),
        );
    }

    // YouTube/browser sessions often report channel in `artist` and "Artist - Song" in `title`.
    if let Some((parsed_artist, parsed_title)) = raw_title.split_once(" - ")
        && !parsed_artist.trim().is_empty()
        && !parsed_title.trim().is_empty()
        && !raw_artist.trim().is_empty()
    {
        return (
            format!("{state_word} · {}", raw_artist.trim()),
            strip_video_suffix(parsed_title).to_string(),
            parsed_artist.trim().to_string(),
        );
    }

    let source = if raw_source.trim().is_empty() {
        "Media"
    } else {
        raw_source.trim()
    };
    let artist = if raw_artist.trim().is_empty() {
        "Active media session"
    } else {
        raw_artist.trim()
    };
    (
        format!("{state_word} · {source}"),
        strip_video_suffix(raw_title).to_string(),
        artist.to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        AlignH, AlignV, ControlButton, MeasuredWord, PixelRect, controls_layout,
        eval_shadow_style, eval_word_scale_value, hit_test_controls, parse_box_start_alignment,
        reflow_measured_words, resolve_bar_style, resolve_text_glow, script_uses_per_char,
    };
    use musicrobo_core::style_script::{
        EvalContext, evaluate_script, parse_style_script,
    };

    #[test]
    fn controls_layout_hit_tests_buttons_and_seek_bar_cleanly() {
        let rect = PixelRect {
            left: 100.0,
            top: 800.0,
            right: 676.0,
            bottom: 930.0,
        };
        let layout = controls_layout(rect);
        assert!(!layout.compact);
        assert!(layout.eyebrow_area.width() > 60.0);

        assert_eq!(
            hit_test_controls(rect, layout.prev_btn.center_x(), layout.prev_btn.center_y()),
            Some((ControlButton::Previous, 0.0))
        );
        assert_eq!(
            hit_test_controls(rect, layout.play_btn.center_x(), layout.play_btn.center_y()),
            Some((ControlButton::PlayPause, 0.0))
        );
        assert_eq!(
            hit_test_controls(rect, layout.next_btn.center_x(), layout.next_btn.center_y()),
            Some((ControlButton::Next, 0.0))
        );

        let seek_hit = hit_test_controls(
            rect,
            layout.progress_bar.center_x(),
            layout.progress_bar.center_y(),
        );
        assert!(matches!(seek_hit, Some((ControlButton::SeekBar, r)) if (r - 0.5).abs() < 0.02));
    }

    #[test]
    fn seek_ratio_for_x_clamps_beyond_bar_edges_for_regular_and_compact() {
        use super::seek_ratio_for_x;

        let regular = PixelRect {
            left: 100.0,
            top: 800.0,
            right: 676.0,
            bottom: 930.0,
        };
        let reg_layout = controls_layout(regular);
        assert_eq!(seek_ratio_for_x(regular, reg_layout.progress_bar.left - 120.0), 0.0);
        assert!((seek_ratio_for_x(regular, reg_layout.progress_bar.center_x()) - 0.5).abs() < 0.02);
        assert_eq!(seek_ratio_for_x(regular, reg_layout.progress_bar.right + 120.0), 1.0);

        let compact = PixelRect {
            left: 40.0,
            top: 40.0,
            right: 320.0,
            bottom: 104.0,
        };
        let cmp_layout = controls_layout(compact);
        assert_eq!(seek_ratio_for_x(compact, cmp_layout.progress_bar.left - 80.0), 0.0);
        assert!((seek_ratio_for_x(compact, cmp_layout.progress_bar.center_x()) - 0.5).abs() < 0.02);
        assert_eq!(seek_ratio_for_x(compact, cmp_layout.progress_bar.right + 80.0), 1.0);
    }

    #[test]
    fn controls_layout_switches_to_compact_pill_when_small() {
        let pill = PixelRect {
            left: 40.0,
            top: 40.0,
            right: 520.0,
            bottom: 98.0,
        };
        let layout = controls_layout(pill);
        assert!(layout.compact);
        assert!(layout.prev_btn.right < layout.play_btn.left);
        assert!(layout.play_btn.right < layout.next_btn.left);
        assert!(layout.next_btn.right < layout.title_area.left);
        assert!(layout.title_area.right < layout.timer_area.left);
        assert!(layout.progress_bar.left > pill.left && layout.progress_bar.right < pill.right);

        assert_eq!(
            hit_test_controls(pill, layout.prev_btn.center_x(), layout.prev_btn.center_y()),
            Some((ControlButton::Previous, 0.0))
        );
        assert_eq!(
            hit_test_controls(pill, layout.play_btn.center_x(), layout.play_btn.center_y()),
            Some((ControlButton::PlayPause, 0.0))
        );
        assert_eq!(
            hit_test_controls(pill, layout.next_btn.center_x(), layout.next_btn.center_y()),
            Some((ControlButton::Next, 0.0))
        );
        let seek_hit = hit_test_controls(
            pill,
            layout.progress_bar.center_x(),
            layout.progress_bar.center_y(),
        );
        assert!(matches!(seek_hit, Some((ControlButton::SeekBar, r)) if (r - 0.5).abs() < 0.02));

        // Even at tiny 180x52 dimensions, buttons stay strictly inside bounds without overflowing.
        let tiny = PixelRect {
            left: 0.0,
            top: 0.0,
            right: 180.0,
            bottom: 52.0,
        };
        let tiny_layout = controls_layout(tiny);
        assert!(tiny_layout.compact);
        assert!(tiny_layout.next_btn.right < tiny.right);
        assert!(tiny_layout.timer_area.right == tiny_layout.timer_area.left);
    }

    #[test]
    fn reflow_measured_words_never_overlaps_across_large_and_mixed_sizes() {
        let words = vec![
            MeasuredWord {
                width_px: 110.0,
                max_font_px: 52.0,
                extra_x: 4.0,
                extra_y: 2.0,
            },
            MeasuredWord {
                width_px: 145.0,
                max_font_px: 78.0,
                extra_x: 6.0,
                extra_y: 4.0,
            },
            MeasuredWord {
                width_px: 90.0,
                max_font_px: 34.0,
                extra_x: 2.0,
                extra_y: 1.0,
            },
            MeasuredWord {
                width_px: 180.0,
                max_font_px: 84.0,
                extra_x: 6.0,
                extra_y: 4.0,
            },
        ];

        for is_rtl in [false, true] {
            let (positions, total_h) = reflow_measured_words(
                &words,
                360.0,
                340.0,
                12.0,
                6.0,
                is_rtl,
                AlignH::Center,
                6.0,
            );
            assert!(total_h > 0.0);
            assert_eq!(positions.len(), words.len());

            for i in 0..words.len() {
                let top_i = positions[i].baseline_y - (words[i].max_font_px * 0.85 + words[i].extra_y);
                let bot_i = positions[i].baseline_y + (words[i].max_font_px * 0.28 + words[i].extra_y);
                let left_i = positions[i].center_x - words[i].width_px * 0.5 - words[i].extra_x * 0.5;
                let right_i = positions[i].center_x + words[i].width_px * 0.5 + words[i].extra_x * 0.5;

                for j in (i + 1)..words.len() {
                    let top_j =
                        positions[j].baseline_y - (words[j].max_font_px * 0.85 + words[j].extra_y);
                    let bot_j =
                        positions[j].baseline_y + (words[j].max_font_px * 0.28 + words[j].extra_y);
                    let left_j =
                        positions[j].center_x - words[j].width_px * 0.5 - words[j].extra_x * 0.5;
                    let right_j =
                        positions[j].center_x + words[j].width_px * 0.5 + words[j].extra_x * 0.5;

                    let horiz_overlap = left_i < right_j && right_i > left_j;
                    let vert_overlap = top_i < bot_j && bot_i > top_j;
                    assert!(
                        !(horiz_overlap && vert_overlap),
                        "words {i} and {j} overlapped (rtl={is_rtl}): [{left_i}..{right_i}, {top_i}..{bot_i}] vs [{left_j}..{right_j}, {top_j}..{bot_j}]"
                    );
                }
            }
        }
    }

    #[test]
    fn eval_word_scale_value_is_monotonic_above_four_and_clamped() {
        let ctx = EvalContext::default();

        let script_4 = parse_style_script("size = 4.0");
        let eval_4 = evaluate_script(&script_4, &ctx);
        let scale_4 = eval_word_scale_value(&eval_4, 1.0);

        let script_5 = parse_style_script("size = 5.0");
        let eval_5 = evaluate_script(&script_5, &ctx);
        let scale_5 = eval_word_scale_value(&eval_5, 1.0);
        assert!((scale_5 - 5.0).abs() < 1e-6);
        assert!(scale_5 > scale_4);

        let script_low = parse_style_script("size = 0.0");
        let eval_low = evaluate_script(&script_low, &ctx);
        assert!((eval_word_scale_value(&eval_low, 1.0) - 0.1).abs() < 1e-6);

        let script_high = parse_style_script("size = 20.0");
        let eval_high = evaluate_script(&script_high, &ctx);
        assert!((eval_word_scale_value(&eval_high, 1.0) - 12.0).abs() < 1e-6);
    }

    #[test]
    fn eval_shadow_style_auto_enables_applies_defaults_and_clamps() {
        let ctx = EvalContext::default();

        // Setting shadow-blur without explicit shadow auto-enables shadow strength = 1.0.
        let blur_only = evaluate_script(&parse_style_script("shadow-blur = 8"), &ctx);
        let st = eval_shadow_style(&blur_only, 0.0, 2.0);
        assert!((st.strength - 1.0).abs() < 1e-6);
        assert!((st.blur_px - 16.0).abs() < 1e-6);
        assert!((st.offset_x_px - 6.0).abs() < 1e-6);
        assert!((st.offset_y_px - 8.0).abs() < 1e-6);
        assert_eq!(st.color, [0.0, 0.0, 0.0, 1.0]);

        // Explicit shadow = 0 stays disabled even if shadow-blur is present.
        let disabled = evaluate_script(&parse_style_script("shadow = 0\nshadow-blur = 8"), &ctx);
        let st_off = eval_shadow_style(&disabled, 0.85, 1.0);
        assert!((st_off.strength - 0.0).abs() < 1e-6);

        // Out-of-range values clamp cleanly.
        let extreme = evaluate_script(
            &parse_style_script(
                "shadow = 5\nshadow-blur = 99\nshadow-offset-x = -200\nshadow-offset-y = 200",
            ),
            &ctx,
        );
        let st_clamped = eval_shadow_style(&extreme, 0.0, 1.0);
        assert!((st_clamped.strength - 2.0).abs() < 1e-6);
        assert!((st_clamped.blur_px - 32.0).abs() < 1e-6);
        assert!((st_clamped.offset_x_px + 64.0).abs() < 1e-6);
        assert!((st_clamped.offset_y_px - 64.0).abs() < 1e-6);
    }

    #[test]
    fn resolve_bar_style_avoids_unwanted_gradient_and_glow_and_script_wins() {
        let ctx = EvalContext {
            wallpaper_primary: [0.1, 0.6, 0.9, 1.0],
            ..Default::default()
        };
        let studio_p = [0.9, 0.2, 0.1];
        let studio_s = [0.2, 0.9, 0.3];

        // 1. Only `color = wallpaper-primary` set: tip matches base (no gradient),
        //    glow defaults to 0 even if Studio glow = 1.5, and Studio bar_width still applies.
        let flat = evaluate_script(&parse_style_script("color = wallpaper-primary"), &ctx);
        let r_flat = resolve_bar_style(&flat, true, studio_p, studio_s, 1.5, 1.75);
        assert_eq!(r_flat.base_col, [0.1, 0.6, 0.9, 1.0]);
        assert_eq!(r_flat.tip_col, [0.1, 0.6, 0.9, 1.0]);
        assert!((r_flat.glow_color[3] - 0.0).abs() < 1e-6);
        assert!((r_flat.eff_bar_width - 1.75).abs() < 1e-6);

        // 2. `glow-color = rgb(255, 0, 128)` without `glow` auto-enables glow = 1.0 with that RGB.
        let glow_col_only =
            evaluate_script(&parse_style_script("glow-color = rgb(255, 0, 128)"), &ctx);
        let r_gc = resolve_bar_style(&glow_col_only, true, studio_p, studio_s, 0.0, 1.0);
        assert!((r_gc.glow_color[0] - 1.0).abs() < 1e-3);
        assert!((r_gc.glow_color[1] - 0.0).abs() < 1e-3);
        assert!((r_gc.glow_color[2] - 128.0 / 255.0).abs() < 1e-3);
        assert!((r_gc.glow_color[3] - 1.0).abs() < 1e-6);

        // 3. `glow = 2.0` + `glow-color = rgb(0, 255, 255)` overrides Studio glow = 0.0.
        let glow_both = evaluate_script(
            &parse_style_script("glow = 2.0\nglow-color = rgb(0, 255, 255)"),
            &ctx,
        );
        let r_gb = resolve_bar_style(&glow_both, true, studio_p, studio_s, 0.0, 1.0);
        assert_eq!(r_gb.glow_color, [0.0, 1.0, 1.0, 2.0]);

        // 4. `glow = rgb(0, 128, 255)` shorthand also works as RGB glow with intensity 1.0.
        let glow_shorthand = evaluate_script(&parse_style_script("glow = rgb(0, 128, 255)"), &ctx);
        let r_gs = resolve_bar_style(&glow_shorthand, true, studio_p, studio_s, 0.0, 1.0);
        assert!((r_gs.glow_color[0] - 0.0).abs() < 1e-3);
        assert!((r_gs.glow_color[1] - 128.0 / 255.0).abs() < 1e-3);
        assert!((r_gs.glow_color[2] - 1.0).abs() < 1e-3);
        assert!((r_gs.glow_color[3] - 1.0).abs() < 1e-6);

        // 5. `width = 2.0` overrides `studio_bar_width = 1.5` instead of multiplying to 3.0.
        let width_override = evaluate_script(&parse_style_script("width = 2.0"), &ctx);
        let r_w = resolve_bar_style(&width_override, true, studio_p, studio_s, 1.0, 1.5);
        assert!((r_w.eff_bar_width - 2.0).abs() < 1e-6);

        // 6. Empty script uses Studio palette, glow, and width.
        let empty = Default::default();
        let r_empty = resolve_bar_style(&empty, false, studio_p, studio_s, 1.4, 1.25);
        assert_eq!(r_empty.base_col, [0.9, 0.2, 0.1, 1.0]);
        assert_eq!(r_empty.tip_col, [0.2, 0.9, 0.3, 1.0]);
        assert_eq!(r_empty.glow_color, [0.2, 0.9, 0.3, 1.4]);
        assert!((r_empty.eff_bar_width - 1.25).abs() < 1e-6);
    }

    #[test]
    fn resolve_text_glow_handles_auto_enable_neon_gradient_and_black() {
        let ctx = EvalContext::default();
        let accent = [0.2, 0.8, 0.9];

        // 1. `glow-color = rgb(255, 0, 128)` without `glow` auto-enables glow = 1.0 outside gradient mode.
        let gc = evaluate_script(&parse_style_script("glow-color = rgb(255, 0, 128)"), &ctx);
        let (rgb1, a1) = resolve_text_glow(&gc, true, 0.0, [1.0, 1.0, 1.0], false, accent, 0.0);
        assert!((rgb1[0] - 1.0).abs() < 1e-3);
        assert!((rgb1[1] - 0.0).abs() < 1e-3);
        assert!((rgb1[2] - 128.0 / 255.0).abs() < 1e-3);
        assert!((a1 - 1.0).abs() < 1e-6);

        // 2. `glow = rgb(0, 255, 0)` shorthand also works as RGB glow with intensity 1.0.
        let gs = evaluate_script(&parse_style_script("glow = rgb(0, 255, 0)"), &ctx);
        let (rgb2, a2) = resolve_text_glow(&gs, true, 0.0, [1.0, 1.0, 1.0], false, accent, 0.0);
        assert_eq!(rgb2, [0.0, 1.0, 0.0]);
        assert!((a2 - 1.0).abs() < 1e-6);

        // 3. `type = neon` + `color = red` without `glow-color` uses red (no album accent leak).
        let neon_red = evaluate_script(&parse_style_script("type = neon\ncolor = red"), &ctx);
        let (rgb3, a3) = resolve_text_glow(&neon_red, true, 2.0, [1.0, 0.0, 0.0], true, accent, 0.0);
        assert_eq!(rgb3, [1.0, 0.0, 0.0]);
        assert!((a3 - 1.0).abs() < 1e-6);

        // 4. `type = gradient` + `color = white` (no `glow-color`) sets darker bottom stop (0.45) and glow = 0.
        let grad_white = evaluate_script(&parse_style_script("type = gradient\ncolor = white"), &ctx);
        let (rgb4, a4) =
            resolve_text_glow(&grad_white, true, 3.0, [1.0, 1.0, 1.0], true, accent, 0.0);
        assert!((rgb4[0] - 0.45).abs() < 1e-4);
        assert!((a4 - 0.0).abs() < 1e-6);

        // 5. `type = gradient` + `glow-color = #000000` preserves true black bottom stop and does NOT auto-enable glow.
        let grad_black = evaluate_script(
            &parse_style_script("type = gradient\ncolor = white\nglow-color = #000000"),
            &ctx,
        );
        let (rgb5, a5) =
            resolve_text_glow(&grad_black, true, 3.0, [1.0, 1.0, 1.0], true, accent, 0.0);
        assert_eq!(rgb5, [0.0, 0.0, 0.0]);
        assert!((a5 - 0.0).abs() < 1e-6);
    }

    #[test]
    fn script_uses_per_char_matches_underscore_and_hyphen_forms() {
        assert!(script_uses_per_char("color = rainbow(char_t)"));
        assert!(script_uses_per_char("color = rainbow(char-t)"));
        assert!(script_uses_per_char("rotation = char-idx * 5"));
        assert!(script_uses_per_char("offset-y = sin(CHAR-T * 6.28) * 10"));
        assert!(!script_uses_per_char("color = rainbow(word_t)"));
    }

    #[test]
    fn parse_box_start_alignment_handles_all_corners_and_orders() {
        assert_eq!(parse_box_start_alignment(None), (AlignV::Middle, AlignH::Center));
        assert_eq!(
            parse_box_start_alignment(Some("middle, middle")),
            (AlignV::Middle, AlignH::Center)
        );
        assert_eq!(
            parse_box_start_alignment(Some("top, left")),
            (AlignV::Top, AlignH::Left)
        );
        assert_eq!(
            parse_box_start_alignment(Some("bottom, right")),
            (AlignV::Bottom, AlignH::Right)
        );
        assert_eq!(
            parse_box_start_alignment(Some("right top")),
            (AlignV::Top, AlignH::Right)
        );
    }

    #[test]
    fn reflow_measured_words_respects_left_center_right_alignment() {
        let words = vec![MeasuredWord {
            width_px: 80.0,
            max_font_px: 30.0,
            extra_x: 0.0,
            extra_y: 0.0,
        }];
        let (pos_l, _) =
            reflow_measured_words(&words, 300.0, 280.0, 10.0, 6.0, false, AlignH::Left, 10.0);
        let (pos_c, _) =
            reflow_measured_words(&words, 300.0, 280.0, 10.0, 6.0, false, AlignH::Center, 10.0);
        let (pos_r, _) =
            reflow_measured_words(&words, 300.0, 280.0, 10.0, 6.0, false, AlignH::Right, 10.0);

        assert!((pos_l[0].center_x - 50.0).abs() < 1e-4);
        assert!((pos_c[0].center_x - 150.0).abs() < 1e-4);
        assert!((pos_r[0].center_x - 250.0).abs() < 1e-4);
    }

    #[test]
    fn bar_shape_curve_maps_to_shader_id_5_and_emits_smooth_monotone_bell_curve() {
        use super::{
            bar_shape_to_f32, curve_subdivs_for_count, emit_curve_instances,
            smooth_curve_displacements, BarShape, CurveSample,
        };

        assert!((bar_shape_to_f32(BarShape::Curve) - 5.0).abs() < 1e-6);
        assert_eq!(curve_subdivs_for_count(100), 2);
        assert_eq!(curve_subdivs_for_count(64), 3);
        assert_eq!(curve_subdivs_for_count(24), 4);

        let pts = vec![
            CurveSample {
                anchor: [-0.8, 0.0],
                normal: [0.0, -1.0],
                disp: 0.0,
                color: [1.0, 0.0, 0.0, 1.0],
                glow_color: [0.0; 4],
                radius: 0.008,
                energy: 0.0,
            },
            CurveSample {
                anchor: [-0.4, 0.0],
                normal: [0.0, -1.0],
                disp: 0.0,
                color: [1.0, 0.5, 0.0, 1.0],
                glow_color: [0.0; 4],
                radius: 0.008,
                energy: 0.1,
            },
            CurveSample {
                anchor: [0.0, 0.0],
                normal: [0.0, -1.0],
                disp: 0.5,
                color: [0.0, 1.0, 0.0, 1.0],
                glow_color: [0.0; 4],
                radius: 0.008,
                energy: 0.9,
            },
            CurveSample {
                anchor: [0.4, 0.0],
                normal: [0.0, -1.0],
                disp: 0.0,
                color: [0.0, 0.5, 1.0, 1.0],
                glow_color: [0.0; 4],
                radius: 0.008,
                energy: 0.1,
            },
            CurveSample {
                anchor: [0.8, 0.0],
                normal: [0.0, -1.0],
                disp: 0.0,
                color: [0.0, 0.0, 1.0, 1.0],
                glow_color: [0.0; 4],
                radius: 0.008,
                energy: 0.0,
            },
        ];

        let mut open_out = Vec::new();
        emit_curve_instances(&pts, false, &mut open_out);
        assert_eq!(open_out.len(), 4 * 4);
        assert!(open_out.iter().all(|inst| (inst.params[2] - 5.0).abs() < 1e-6));

        let smoothed = smooth_curve_displacements(&[0.0, 0.0, 0.5, 0.0, 0.0], false);
        let max_disp = smoothed.iter().copied().fold(0.0f32, f32::max);
        for seg in &open_out {
            // Monotonic x progression (no sideways S-loops).
            assert!(seg.seg_b[0] > seg.seg_a[0]);
            // Zero undershoot below baseline y=0 (normal is [0, -1]) and zero overshoot past smoothed peak.
            assert!(seg.seg_a[1] <= 1e-5 && seg.seg_b[1] <= 1e-5);
            assert!(seg.seg_a[1] >= -max_disp - 1e-5 && seg.seg_b[1] >= -max_disp - 1e-5);
        }
        for pair in open_out.windows(2) {
            assert!((pair[0].seg_b[0] - pair[1].seg_a[0]).abs() < 1e-5);
            assert!((pair[0].seg_b[1] - pair[1].seg_a[1]).abs() < 1e-5);
            assert!((pair[0].tip_color[0] - pair[1].color[0]).abs() < 1e-5);
        }

        let mut closed_out = Vec::new();
        emit_curve_instances(&pts[..3], true, &mut closed_out);
        assert_eq!(closed_out.len(), 3 * 4);
        let first = closed_out.first().unwrap();
        let last = closed_out.last().unwrap();
        assert!((last.seg_b[0] - first.seg_a[0]).abs() < 1e-5);
        assert!((last.seg_b[1] - first.seg_a[1]).abs() < 1e-5);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn visualizer_dirty_signature_skips_visually_identical_quantized_frames() {
        use super::{
            BarDirection, BarShape, CustomShapeDef, PaletteMode, ShapeMode, VisualizerStaticKey,
            WidgetDirtySignature, quantize_visualizer_dynamic,
        };

        let base_key = VisualizerStaticKey {
            rect: (0, 0, 400, 400),
            scale_bits: 1.0f32.to_bits(),
            shape_mode: ShapeMode::RadialCircle,
            palette_mode: PaletteMode::AlbumArt,
            primary_bits: [0.2f32.to_bits(), 0.4f32.to_bits(), 0.8f32.to_bits()],
            secondary_bits: [0.8f32.to_bits(), 0.9f32.to_bits(), 1.0f32.to_bits()],
            wallpaper_bits: [0.1f32.to_bits(), 0.2f32.to_bits(), 0.3f32.to_bits()],
            has_album_art: true,
            show_album_art: false,
            inner_radius_bits: 0.42f32.to_bits(),
            sensitivity_bits: 1.0f32.to_bits(),
            glow_bits: 0.5f32.to_bits(),
            custom_shape: CustomShapeDef::default(),
            bar_count: 64,
            bar_width_bits: 1.0f32.to_bits(),
            bar_spacing_bits: 1.0f32.to_bits(),
            bar_shape: BarShape::Capsule,
            bar_direction: BarDirection::Outward,
            bar_script_hash: 0,
        };

        let mut bands_a = [0.25f32; 64];
        let mut bands_b = [0.25f32; 64];
        // Tiny sub-1/255 jitter should quantize identically and skip redraw.
        bands_b[0] = 0.2505;
        let q_a = quantize_visualizer_dynamic(&bands_a, 0.20, 1.0, 0.1, false, 1000, false);
        let q_b = quantize_visualizer_dynamic(&bands_b, 0.2004, 1.0, 1.2, false, 1500, false);
        assert_eq!(q_a, q_b);

        let sig_a = WidgetDirtySignature::Visualizer {
            dynamic: q_a,
            key: base_key.clone(),
        };
        let sig_b = WidgetDirtySignature::Visualizer {
            dynamic: q_b,
            key: base_key.clone(),
        };
        assert!(sig_b.matches_cached(Some(&sig_a)));

        // Visible band jump must trigger a redraw.
        bands_a[4] = 0.60;
        let q_c = quantize_visualizer_dynamic(&bands_a, 0.20, 1.0, 0.1, false, 1000, false);
        let sig_c = WidgetDirtySignature::Visualizer {
            dynamic: q_c,
            key: base_key.clone(),
        };
        assert!(!sig_c.matches_cached(Some(&sig_a)));

        // Spin change only triggers redraw when spinning album art is actually shown.
        let q_spin_a = quantize_visualizer_dynamic(&bands_b, 0.20, 1.0, 0.0, true, 1000, false);
        let q_spin_b = quantize_visualizer_dynamic(&bands_b, 0.20, 1.0, 0.05, true, 1000, false);
        assert_ne!(q_spin_a, q_spin_b);
    }

    #[test]
    fn bar_script_glow_zero_silences_contour_glow() {
        use super::{resolve_bar_style, resolve_contour_glow};
        use musicrobo_core::style_script::{EvalContext, evaluate_script, parse_style_script};

        let studio_primary = [0.2, 0.5, 1.0];
        let studio_secondary = [0.8, 0.9, 1.0];
        let ctx = EvalContext::default();

        // Explicit glow = 0 in script overrides Studio glow_intensity = 0.75.
        let script_zero = parse_style_script("glow = 0");
        let eval_zero = evaluate_script(&script_zero, &ctx);
        let res_zero = resolve_bar_style(
            &eval_zero,
            !script_zero.is_empty(),
            studio_primary,
            studio_secondary,
            0.75,
            1.0,
        );
        assert_eq!(res_zero.glow_color[3], 0.0);
        assert_eq!(resolve_contour_glow(true, res_zero.glow_color[3], 0.75), 0.0);

        // Script omitting glow overrides Studio glow_intensity = 0.75 to 0.0.
        let script_omitted = parse_style_script("color = #ffffff");
        let eval_omitted = evaluate_script(&script_omitted, &ctx);
        let res_omitted = resolve_bar_style(
            &eval_omitted,
            !script_omitted.is_empty(),
            studio_primary,
            studio_secondary,
            0.75,
            1.0,
        );
        assert_eq!(res_omitted.glow_color[3], 0.0);
        assert_eq!(
            resolve_contour_glow(true, res_omitted.glow_color[3], 0.75),
            0.0
        );

        // Explicit positive glow in script propagates to contour glow.
        let script_pos = parse_style_script("glow = 1.2");
        let eval_pos = evaluate_script(&script_pos, &ctx);
        let res_pos = resolve_bar_style(
            &eval_pos,
            !script_pos.is_empty(),
            studio_primary,
            studio_secondary,
            0.75,
            1.0,
        );
        assert!((res_pos.glow_color[3] - 1.2).abs() < 1e-6);
        assert!((resolve_contour_glow(true, res_pos.glow_color[3], 0.75) - 1.2).abs() < 1e-6);

        // Without a script, Studio glow_intensity controls contour glow directly.
        assert_eq!(resolve_contour_glow(false, 0.0, 0.0), 0.0);
        assert!((resolve_contour_glow(false, 0.0, 0.75) - 0.75).abs() < 1e-6);
    }
}
