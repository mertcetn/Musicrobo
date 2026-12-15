use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Visualizer,
    PlaybackControls,
    ClockInfo,
    KineticLyrics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PaletteMode {
    #[default]
    AlbumArt,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LyricsRevealMode {
    #[default]
    PacedWords,
    InstantLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeMode {
    #[default]
    RadialCircle,
    LinearWave,
    StarPolygon,
    Heart,
    Hexagon,
    CustomSvg,
}

fn default_shape_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomShapeDef {
    pub name: String,
    /// SVG `<path d="...">` string or full `<svg>...</svg>` document.
    pub svg_path_or_doc: String,
    /// Optional interactive spline anchor points `[[x, y], ...]` in `[0.0, 1.0]` canvas space.
    pub control_points: Vec<[f32; 2]>,
    pub closed: bool,
    pub show_contour: bool,
    #[serde(default = "default_shape_scale")]
    pub scale: f32,
}

impl Default for CustomShapeDef {
    fn default() -> Self {
        Self {
            name: "Custom Wave".to_string(),
            svg_path_or_doc:
                "M 0.12 0.52 C 0.28 0.20, 0.44 0.80, 0.50 0.50 C 0.56 0.20, 0.72 0.80, 0.88 0.48"
                    .to_string(),
            control_points: vec![
                [0.12, 0.52],
                [0.31, 0.30],
                [0.50, 0.50],
                [0.69, 0.70],
                [0.88, 0.48],
            ],
            closed: false,
            show_contour: true,
            scale: default_shape_scale(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "mode", content = "process", rename_all = "snake_case")]
pub enum AudioSourcePreference {
    #[default]
    AutoActiveSmtc,
    SystemDefault,
    ProcessName(String),
}

/// Center-anchored normalized rectangle relative to the target monitor `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetStyle {
    pub bar_count: u32,
    pub inner_radius_ratio: f32,
    pub sensitivity: f32,
    pub glow_intensity: f32,
    pub palette_mode: PaletteMode,
    pub primary_color: [f32; 3],
    pub secondary_color: [f32; 3],
    pub show_album_art: bool,
    pub spin_album_art: bool,
    pub show_progress_bar: bool,
    pub show_timer: bool,
    pub glass_opacity: f32,
    pub lyrics_font_size: f32,
    pub lyrics_emphasis_scale: f32,
    pub lyrics_offset_ms: i64,
    pub lyrics_reveal_mode: LyricsRevealMode,
    pub shape_mode: ShapeMode,
    pub custom_shape: CustomShapeDef,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        Self {
            bar_count: 64,
            inner_radius_ratio: 0.42,
            sensitivity: 1.25,
            glow_intensity: 0.75,
            palette_mode: PaletteMode::AlbumArt,
            primary_color: [0.24, 0.84, 0.96],
            secondary_color: [0.78, 0.98, 0.92],
            show_album_art: true,
            spin_album_art: true,
            show_progress_bar: true,
            show_timer: true,
            glass_opacity: 0.52,
            lyrics_font_size: 26.0,
            lyrics_emphasis_scale: 1.78,
            lyrics_offset_ms: 0,
            lyrics_reveal_mode: LyricsRevealMode::PacedWords,
            shape_mode: ShapeMode::RadialCircle,
            custom_shape: CustomShapeDef::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetConfig {
    pub id: String,
    pub kind: WidgetKind,
    pub bounds: NormalizedRect,
    pub z_index: i32,
    pub visible: bool,
    #[serde(default)]
    pub style: WidgetStyle,
}

fn default_max_fps() -> u32 {
    30
}

fn default_render_scale() -> f32 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetProfile {
    pub version: u32,
    pub profile_name: String,
    #[serde(default)]
    pub target_monitor: Option<String>,
    #[serde(default = "default_max_fps")]
    pub max_fps: u32,
    #[serde(default = "default_render_scale")]
    pub render_scale: f32,
    #[serde(default)]
    pub audio_source: AudioSourcePreference,
    pub widgets: Vec<WidgetConfig>,
}

impl WidgetProfile {
    /// Lists the built-in curated aesthetic presets available in Studio.
    pub fn preset_names() -> &'static [&'static str] {
        &[
            "Cosmic Clarity",
            "Neon Heartbeat",
            "Starlight Pulse",
            "Minimal Wave",
        ]
    }

    /// Builds one of the built-in curated presets by display name.
    pub fn preset_by_name(name: &str) -> Option<Self> {
        match name {
            "Cosmic Clarity" => Some(Self::default_cosmic_clarity()),
            "Neon Heartbeat" => {
                let mut profile = Self::default_cosmic_clarity();
                profile.profile_name = "Neon Heartbeat".to_string();
                if let Some(vis) = profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::Visualizer)
                {
                    vis.style.shape_mode = ShapeMode::Heart;
                    vis.style.palette_mode = PaletteMode::Custom;
                    vis.style.primary_color = [1.0, 0.24, 0.56];
                    vis.style.secondary_color = [0.26, 0.92, 1.0];
                    vis.style.glow_intensity = 0.96;
                    vis.style.sensitivity = 1.35;
                    vis.style.show_album_art = true;
                    vis.style.spin_album_art = false;
                }
                Some(profile)
            }
            "Starlight Pulse" => {
                let mut profile = Self::default_cosmic_clarity();
                profile.profile_name = "Starlight Pulse".to_string();
                if let Some(vis) = profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::Visualizer)
                {
                    vis.style.shape_mode = ShapeMode::StarPolygon;
                    vis.style.palette_mode = PaletteMode::Custom;
                    vis.style.primary_color = [0.98, 0.78, 0.26];
                    vis.style.secondary_color = [0.58, 0.42, 1.0];
                    vis.style.bar_count = 64;
                    vis.style.glow_intensity = 0.90;
                }
                Some(profile)
            }
            "Minimal Wave" => {
                let mut profile = Self::default_cosmic_clarity();
                profile.profile_name = "Minimal Wave".to_string();
                if let Some(vis) = profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::Visualizer)
                {
                    vis.bounds = NormalizedRect {
                        x: 0.50,
                        y: 0.68,
                        width: 0.56,
                        height: 0.24,
                    };
                    vis.style.shape_mode = ShapeMode::LinearWave;
                    vis.style.palette_mode = PaletteMode::Custom;
                    vis.style.primary_color = [0.22, 0.86, 0.96];
                    vis.style.secondary_color = [0.92, 0.97, 1.0];
                    vis.style.show_album_art = false;
                    vis.style.glow_intensity = 0.65;
                }
                Some(profile)
            }
            _ => None,
        }
    }

    /// Default layout inspired by the Cosmic Clarity desktop aesthetic:
    /// center radial visualizer with album art, bottom glass controls, top-left clock.
    pub fn default_cosmic_clarity() -> Self {
        Self {
            version: 1,
            profile_name: "Cosmic Clarity".to_string(),
            target_monitor: None,
            max_fps: default_max_fps(),
            render_scale: default_render_scale(),
            audio_source: AudioSourcePreference::AutoActiveSmtc,
            widgets: vec![
                WidgetConfig {
                    id: "vis-main".to_string(),
                    kind: WidgetKind::Visualizer,
                    bounds: NormalizedRect {
                        x: 0.50,
                        y: 0.47,
                        width: 0.34,
                        height: 0.56,
                    },
                    z_index: 1,
                    visible: true,
                    style: WidgetStyle::default(),
                },
                WidgetConfig {
                    id: "controls-main".to_string(),
                    kind: WidgetKind::PlaybackControls,
                    bounds: NormalizedRect {
                        x: 0.50,
                        y: 0.86,
                        width: 0.30,
                        height: 0.12,
                    },
                    z_index: 2,
                    visible: true,
                    style: WidgetStyle::default(),
                },
                WidgetConfig {
                    id: "clock-top".to_string(),
                    kind: WidgetKind::ClockInfo,
                    bounds: NormalizedRect {
                        x: 0.08,
                        y: 0.07,
                        width: 0.11,
                        height: 0.07,
                    },
                    z_index: 3,
                    visible: true,
                    style: WidgetStyle::default(),
                },
                WidgetConfig {
                    id: "lyrics-kinetic".to_string(),
                    kind: WidgetKind::KineticLyrics,
                    bounds: NormalizedRect {
                        x: 0.19,
                        y: 0.36,
                        width: 0.30,
                        height: 0.28,
                    },
                    z_index: 4,
                    visible: true,
                    style: WidgetStyle::default(),
                },
            ],
        }
    }
}

/// Resolves the per-user profile file path (`%APPDATA%\Musicrobo\profile.json` on Windows).
pub fn default_profile_path() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("Musicrobo").join("profile.json")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home)
            .join(".config")
            .join("musicrobo")
            .join("profile.json")
    } else {
        PathBuf::from("musicrobo-profile.json")
    }
}

pub fn load_or_create_profile(path: &Path) -> Result<WidgetProfile, String> {
    if path.exists() {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read profile '{}': {e}", path.display()))?;
        let mut profile: WidgetProfile = serde_json::from_str(&raw)
            .map_err(|e| format!("Failed to parse profile '{}': {e}", path.display()))?;
        if !profile
            .widgets
            .iter()
            .any(|w| w.kind == WidgetKind::KineticLyrics)
            && let Some(default_lyrics) = WidgetProfile::default_cosmic_clarity()
                .widgets
                .into_iter()
                .find(|w| w.kind == WidgetKind::KineticLyrics)
        {
            profile.widgets.push(default_lyrics);
            let _ = save_profile(path, &profile);
        }
        return Ok(profile);
    }

    let profile = WidgetProfile::default_cosmic_clarity();
    save_profile(path, &profile)?;
    Ok(profile)
}

pub fn save_profile(path: &Path, profile: &WidgetProfile) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create profile dir '{}': {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(profile)
        .map_err(|e| format!("Failed to serialize profile: {e}"))?;
    fs::write(path, json)
        .map_err(|e| format!("Failed to write profile '{}': {e}", path.display()))
}

/// Computes a tight monitor-local pixel rectangle `(x, y, width, height)` for a single widget,
/// including shader extrusion, glow, and scale margins, clamped to monitor bounds.
pub fn compute_widget_surface_rect(
    widget: &WidgetConfig,
    monitor_w: u32,
    monitor_h: u32,
) -> (i32, i32, u32, u32) {
    let mon_w = monitor_w.max(32) as i32;
    let mon_h = monitor_h.max(32) as i32;
    let mw = mon_w as f32;
    let mh = mon_h as f32;

    let cx = widget.bounds.x * mw;
    let cy = widget.bounds.y * mh;
    let hw = (widget.bounds.width * mw * 0.5).max(16.0);
    let hh = (widget.bounds.height * mh * 0.5).max(16.0);

    let (min_x, min_y, max_x, max_y) = match widget.kind {
        WidgetKind::Visualizer => {
            if widget.style.shape_mode == ShapeMode::RadialCircle {
                let half = hw.min(hh);
                let reach = half * 1.40 + 8.0;
                (cx - reach, cy - reach, cx + reach, cy + reach)
            } else {
                let extra_scale = if widget.style.shape_mode == ShapeMode::CustomSvg {
                    widget.style.custom_shape.scale.clamp(0.4, 2.5)
                } else {
                    1.0
                };
                let reach = hw.min(hh) * (0.38 + 0.80 * (extra_scale - 1.0).max(0.0));
                let pad = reach + 28.0;
                (cx - hw - pad, cy - hh - pad, cx + hw + pad, cy + hh + pad)
            }
        }
        WidgetKind::KineticLyrics => (cx - hw - 36.0, cy - hh - 36.0, cx + hw + 36.0, cy + hh + 36.0),
        WidgetKind::PlaybackControls => (cx - hw - 8.0, cy - hh - 8.0, cx + hw + 8.0, cy + hh + 8.0),
        WidgetKind::ClockInfo => {
            let chw = hw.max(40.0);
            let chh = hh.max(20.0);
            (cx - chw - 8.0, cy - chh - 8.0, cx + chw + 8.0, cy + chh + 8.0)
        }
    };

    let x0 = (min_x.floor() as i32).clamp(0, mon_w - 32);
    let y0 = (min_y.floor() as i32).clamp(0, mon_h - 32);
    let x1 = (max_x.ceil() as i32).clamp(x0 + 32, mon_w);
    let y1 = (max_y.ceil() as i32).clamp(y0 + 32, mon_h);

    (x0, y0, (x1 - x0) as u32, (y1 - y0) as u32)
}

/// Computes a tight monitor-local pixel rectangle `(x, y, width, height)` enclosing all visible
/// widgets (plus glow/extrusion margins) so DWM only alpha-composites the active region in Locked Mode.
pub fn compute_locked_viewport_rect(
    profile: &WidgetProfile,
    monitor_w: u32,
    monitor_h: u32,
) -> (i32, i32, u32, u32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for w in &profile.widgets {
        if !w.visible {
            continue;
        }
        let (x, y, rw, rh) = compute_widget_surface_rect(w, monitor_w, monitor_h);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x + rw as i32);
        max_y = max_y.max(y + rh as i32);
    }

    if min_x == i32::MAX {
        return (0, 0, 64, 64);
    }

    (
        min_x,
        min_y,
        (max_x - min_x).max(64) as u32,
        (max_y - min_y).max(64) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_profile_roundtrips_through_json() {
        let profile = WidgetProfile::default_cosmic_clarity();
        let json = serde_json::to_string_pretty(&profile).unwrap();
        let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(profile, decoded);
        assert_eq!(decoded.widgets.len(), 4);
    }

    #[test]
    fn legacy_profile_without_shape_or_audio_source_deserializes() {
        let legacy_json = r#"{
            "version": 1,
            "profile_name": "Legacy",
            "widgets": [
                {
                    "id": "vis-main",
                    "kind": "visualizer",
                    "bounds": { "x": 0.5, "y": 0.5, "width": 0.3, "height": 0.5 },
                    "z_index": 1,
                    "visible": true,
                    "style": {
                        "bar_count": 64
                    }
                },
                {
                    "id": "lyrics-kinetic",
                    "kind": "kinetic_lyrics",
                    "bounds": { "x": 0.2, "y": 0.3, "width": 0.3, "height": 0.2 },
                    "z_index": 2,
                    "visible": true
                }
            ]
        }"#;
        let decoded: WidgetProfile = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(decoded.audio_source, AudioSourcePreference::AutoActiveSmtc);
        assert_eq!(decoded.widgets[0].style.shape_mode, ShapeMode::RadialCircle);
        assert!(decoded.widgets[0].style.custom_shape.show_contour);
    }

    #[test]
    fn presets_and_audio_source_roundtrip() {
        for name in WidgetProfile::preset_names() {
            let mut preset = WidgetProfile::preset_by_name(name).expect("preset should exist");
            preset.audio_source = AudioSourcePreference::ProcessName("Spotify.exe".to_string());
            let json = serde_json::to_string(&preset).unwrap();
            let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, preset);
        }
    }

    #[test]
    fn per_widget_surfaces_cover_less_area_than_union() {
        let profile = WidgetProfile::default_cosmic_clarity();
        let (_, _, uw, uh) = compute_locked_viewport_rect(&profile, 1920, 1080);
        let union_area = (uw as u64) * (uh as u64);
        let widget_area: u64 = profile
            .widgets
            .iter()
            .filter(|w| w.visible)
            .map(|w| {
                let (_, _, ww, wh) = compute_widget_surface_rect(w, 1920, 1080);
                (ww as u64) * (wh as u64)
            })
            .sum();
        let vis_area = profile
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::Visualizer)
            .map(|w| {
                let (_, _, ww, wh) = compute_widget_surface_rect(w, 1920, 1080);
                (ww as u64) * (wh as u64)
            })
            .unwrap();
        assert!(
            widget_area < union_area,
            "expected per-widget pixel sum ({widget_area}) to be smaller than union ({union_area})"
        );
        assert!(
            vis_area * 100 < union_area * 60,
            "expected per-frame visualizer area ({vis_area}) to be under 60% of union ({union_area})"
        );

        // With wide corner placement, per-widget sum eliminates >50% empty middle space.
        let mut spread = profile.clone();
        if let Some(vis) = spread.widgets.iter_mut().find(|w| w.kind == WidgetKind::Visualizer) {
            vis.bounds.x = 0.85;
            vis.bounds.y = 0.78;
            vis.bounds.width = 0.20;
            vis.bounds.height = 0.30;
        }
        let (_, _, suw, suh) = compute_locked_viewport_rect(&spread, 1920, 1080);
        let spread_union = (suw as u64) * (suh as u64);
        let spread_sum: u64 = spread
            .widgets
            .iter()
            .filter(|w| w.visible)
            .map(|w| {
                let (_, _, ww, wh) = compute_widget_surface_rect(w, 1920, 1080);
                (ww as u64) * (wh as u64)
            })
            .sum();
        assert!(
            spread_sum < spread_union / 2,
            "expected corner-spread pixel sum ({spread_sum}) to be under half of union ({spread_union})"
        );
    }
}
