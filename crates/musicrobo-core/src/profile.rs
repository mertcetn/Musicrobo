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
pub enum LyricsProviderMode {
    #[default]
    Auto,
    #[serde(rename = "lrcmux")]
    LrcMux,
    #[serde(rename = "lrclib")]
    LrcLib,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BarShape {
    #[default]
    Capsule,
    Sharp,
    Dots,
    Needle,
    Ribbon,
    Curve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BarDirection {
    #[default]
    Outward,
    Inward,
    Mirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShapeAspectMode {
    #[default]
    Fit,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ControlsThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ControlsAccentMode {
    #[default]
    Custom,
    Wallpaper,
}

fn default_controls_accent_color() -> [f32; 3] {
    [22.0 / 255.0, 66.0 / 255.0, 208.0 / 255.0]
}

fn default_controls_bg_rgba() -> [f32; 4] {
    [1.0, 1.0, 1.0, 0.55]
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_max_contours() -> u32 {
    128
}

fn default_true() -> bool {
    true
}

fn default_clock_font_size() -> f32 {
    36.0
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
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    #[serde(default = "default_one_f32")]
    pub contour_thickness: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub aspect_mode: ShapeAspectMode,
    #[serde(default = "default_one_f32")]
    pub pulse_strength: f32,
    #[serde(default = "default_true")]
    pub preserve_svg_colors: bool,
    #[serde(default = "default_max_contours")]
    pub max_contours: u32,
    #[serde(default = "default_true")]
    pub show_svg_artwork: bool,
}

impl CustomShapeDef {
    /// Returns an editable `<svg>` template corresponding to one of the built-in Shape Studio shapes.
    pub fn svg_template(mode: ShapeMode) -> Self {
        match mode {
            ShapeMode::RadialCircle => Self {
                name: "Radial Circle".to_string(),
                svg_path_or_doc: "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 100 100\">\n  <circle cx=\"50\" cy=\"50\" r=\"40\" fill=\"none\" stroke=\"white\" stroke-width=\"1.5\" />\n</svg>".to_string(),
                control_points: Vec::new(),
                closed: true,
                show_contour: true,
                scale: 0.56,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Fit,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: default_max_contours(),
                show_svg_artwork: false,
            },
            ShapeMode::LinearWave => Self {
                name: "Linear Wave".to_string(),
                svg_path_or_doc: "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"20\" viewBox=\"0 0 100 20\">\n  <line x1=\"4\" y1=\"10\" x2=\"96\" y2=\"10\" fill=\"none\" stroke=\"white\" stroke-width=\"1.5\" />\n</svg>".to_string(),
                control_points: Vec::new(),
                closed: false,
                show_contour: true,
                scale: 1.1,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Stretch,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: default_max_contours(),
                show_svg_artwork: false,
            },
            ShapeMode::StarPolygon => Self {
                name: "Star".to_string(),
                svg_path_or_doc: "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 100 100\">\n  <polygon points=\"50,6 62,36 95,38 69,58 78,90 50,71 22,90 31,58 5,38 38,36\" fill=\"none\" stroke=\"white\" stroke-width=\"1.5\" />\n</svg>".to_string(),
                control_points: Vec::new(),
                closed: true,
                show_contour: true,
                scale: 0.9,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Fit,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: default_max_contours(),
                show_svg_artwork: false,
            },
            ShapeMode::Heart => Self {
                name: "Heart".to_string(),
                svg_path_or_doc: "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 100 100\">\n  <path d=\"M 50 86 C 22 66 8 46 8 29 C 8 15 19 6 32 6 C 41 6 47 11 50 18 C 53 11 59 6 68 6 C 81 6 92 15 92 29 C 92 46 78 66 50 86 Z\" fill=\"none\" stroke=\"white\" stroke-width=\"1.5\" />\n</svg>".to_string(),
                control_points: Vec::new(),
                closed: true,
                show_contour: true,
                scale: 0.85,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Fit,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: default_max_contours(),
                show_svg_artwork: false,
            },
            ShapeMode::Hexagon => Self {
                name: "Hexagon".to_string(),
                svg_path_or_doc: "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"100\" viewBox=\"0 0 100 100\">\n  <polygon points=\"50,8 86,29 86,71 50,92 14,71 14,29\" fill=\"none\" stroke=\"white\" stroke-width=\"1.5\" />\n</svg>".to_string(),
                control_points: Vec::new(),
                closed: true,
                show_contour: true,
                scale: 0.85,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Fit,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: default_max_contours(),
                show_svg_artwork: false,
            },
            ShapeMode::CustomSvg => Self::default(),
        }
    }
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
            scale: default_one_f32(),
            contour_thickness: default_one_f32(),
            rotation_deg: 0.0,
            aspect_mode: ShapeAspectMode::Fit,
            pulse_strength: default_one_f32(),
            preserve_svg_colors: true,
            max_contours: default_max_contours(),
            show_svg_artwork: true,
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
    #[serde(default = "default_one_f32")]
    pub bar_width: f32,
    #[serde(default = "default_one_f32")]
    pub bar_spacing: f32,
    #[serde(default)]
    pub bar_shape: BarShape,
    #[serde(default)]
    pub bar_direction: BarDirection,
    #[serde(default)]
    pub bar_style_script: String,
    #[serde(default)]
    pub lyrics_style_script: String,
    #[serde(default = "default_clock_font_size")]
    pub clock_font_size: f32,
    #[serde(default)]
    pub clock_style_script: String,
    #[serde(default)]
    pub controls_theme: ControlsThemeMode,
    #[serde(default)]
    pub controls_accent_mode: ControlsAccentMode,
    #[serde(default = "default_controls_accent_color")]
    pub controls_accent_color: [f32; 3],
    #[serde(default)]
    pub controls_use_custom_bg: bool,
    #[serde(default = "default_controls_bg_rgba")]
    pub controls_bg_rgba: [f32; 4],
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
            bar_width: 1.0,
            bar_spacing: 1.0,
            bar_shape: BarShape::Capsule,
            bar_direction: BarDirection::Outward,
            bar_style_script: String::new(),
            lyrics_style_script: String::new(),
            clock_font_size: default_clock_font_size(),
            clock_style_script: String::new(),
            controls_theme: ControlsThemeMode::System,
            controls_accent_mode: ControlsAccentMode::Custom,
            controls_accent_color: default_controls_accent_color(),
            controls_use_custom_bg: false,
            controls_bg_rgba: default_controls_bg_rgba(),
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
    #[serde(default)]
    pub favorite: bool,
    #[serde(default = "default_max_fps")]
    pub max_fps: u32,
    #[serde(default = "default_render_scale")]
    pub render_scale: f32,
    #[serde(default)]
    pub audio_source: AudioSourcePreference,
    #[serde(default)]
    pub lyrics_provider: LyricsProviderMode,
    #[serde(default)]
    pub onboarding_completed: bool,
    pub widgets: Vec<WidgetConfig>,
}

impl WidgetProfile {
    /// Lists the built-in curated aesthetic presets seeded into Studio on first launch.
    pub fn preset_names() -> &'static [&'static str] {
        &["Cosmic Clarity", "Minimal Wave", "Clock Circle"]
    }

    /// Builds one of the built-in curated presets by display name.
    pub fn preset_by_name(name: &str) -> Option<Self> {
        match name {
            "Cosmic Clarity" => Some(Self::default_cosmic_clarity()),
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
                    vis.style.shape_mode = ShapeMode::CustomSvg;
                    vis.style.custom_shape = CustomShapeDef::svg_template(ShapeMode::LinearWave);
                    vis.style.bar_direction = BarDirection::Mirror;
                    vis.style.bar_width = 1.05;
                    vis.style.palette_mode = PaletteMode::Custom;
                    vis.style.primary_color = [0.22, 0.86, 0.96];
                    vis.style.secondary_color = [0.92, 0.97, 1.0];
                    vis.style.show_album_art = false;
                    vis.style.glow_intensity = 0.45;
                    vis.style.bar_style_script =
                        "color = #38dbf5\ntip-color = #ebf7ff\nglow = 0.45\nglow-color = #38dbf5"
                            .to_string();
                }
                if let Some(clock) = profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::ClockInfo)
                {
                    clock.style.clock_style_script =
                        "color = #ebf7ff\nshadow = 0.45\nshadow-blur = 4".to_string();
                }
                if let Some(lyrics) = profile
                    .widgets
                    .iter_mut()
                    .find(|w| w.kind == WidgetKind::KineticLyrics)
                {
                    lyrics.style.lyrics_emphasis_scale = 1.65;
                    lyrics.style.lyrics_style_script =
                        "direction = auto\ncolor = #38dbf5 if emphasis; #ebf7ff else\nglow = 0.45 if emphasis; 0.0 else\nglow-color = #38dbf5\nanim = slide-up"
                            .to_string();
                }
                Some(profile)
            }
            "Clock Circle" => Some(Self::clock_circle()),
            _ => None,
        }
    }

    /// Hollow mono clock framed inside a custom circular sharp-bar ring with bouncing neon lyrics.
    pub fn clock_circle() -> Self {
        let mut profile = Self::default_cosmic_clarity();
        profile.profile_name = "Clock Circle".to_string();

        if let Some(vis) = profile
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::Visualizer)
        {
            vis.bounds = NormalizedRect {
                x: 0.51,
                y: 0.42902777,
                width: 0.22833331,
                height: 0.41740745,
            };
            vis.style.bar_count = 100;
            vis.style.palette_mode = PaletteMode::Custom;
            vis.style.show_album_art = false;
            vis.style.shape_mode = ShapeMode::CustomSvg;
            vis.style.custom_shape = CustomShapeDef {
                name: "Clock Circle".to_string(),
                svg_path_or_doc: "<svg width=\"100\" height=\"100\" viewBox=\"0 0 100 100\" xmlns=\"http://www.w3.org/2000/svg\">\n  <circle cx=\"50\" cy=\"50\" r=\"40\" fill=\"none\" stroke=\"white\" stroke-width=\"0.2\" />\n</svg>\n".to_string(),
                control_points: Vec::new(),
                closed: true,
                show_contour: true,
                scale: 1.15,
                contour_thickness: 1.0,
                rotation_deg: 0.0,
                aspect_mode: ShapeAspectMode::Fit,
                pulse_strength: 1.0,
                preserve_svg_colors: false,
                max_contours: 128,
                show_svg_artwork: true,
            };
            vis.style.bar_width = 1.0;
            vis.style.bar_spacing = 0.55;
            vis.style.bar_shape = BarShape::Sharp;
            vis.style.bar_direction = BarDirection::Outward;
            vis.style.bar_style_script = "color=wallpaper-primary\nglow=1\n".to_string();
        }

        if let Some(ctrl) = profile
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::PlaybackControls)
        {
            ctrl.bounds = NormalizedRect {
                x: 0.51,
                y: 0.8888889,
                width: 0.325,
                height: 0.11851852,
            };
        }

        if let Some(clock) = profile
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::ClockInfo)
        {
            clock.bounds = NormalizedRect {
                x: 0.51,
                y: 0.42902777,
                width: 0.26666668,
                height: 0.35435182,
            };
            clock.style.clock_font_size = 36.0;
            clock.style.clock_style_script =
                "size=3\ntransparency=1\nborder=2\nfont-family=Mono".to_string();
        }

        if let Some(lyrics) = profile
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::KineticLyrics)
        {
            lyrics.bounds = NormalizedRect {
                x: 0.17083333,
                y: 0.42902777,
                width: 0.29166666,
                height: 0.41740745,
            };
            lyrics.style.lyrics_offset_ms = -100;
            lyrics.style.lyrics_style_script =
                "direction = auto\ntype = neon\nglow-color = album_secondary\nglow = 1.3 if emphasis; 0.8 else\nanim=bounce\nrotation=randfloat(-6,6)".to_string();
        }

        profile
    }

    /// Default layout inspired by the Cosmic Clarity desktop aesthetic:
    /// center radial visualizer with album art, bottom glass controls, top-left clock.
    pub fn default_cosmic_clarity() -> Self {
        Self {
            version: 1,
            profile_name: "Cosmic Clarity".to_string(),
            target_monitor: None,
            favorite: false,
            max_fps: default_max_fps(),
            render_scale: default_render_scale(),
            audio_source: AudioSourcePreference::AutoActiveSmtc,
            lyrics_provider: LyricsProviderMode::Auto,
            onboarding_completed: false,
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
                    style: WidgetStyle {
                        glow_intensity: 0.25,
                        shape_mode: ShapeMode::CustomSvg,
                        custom_shape: CustomShapeDef::svg_template(ShapeMode::RadialCircle),
                        bar_style_script: "color = album_primary\ntip-color = album_secondary\nglow = 0.25\nglow-color = album_secondary".to_string(),
                        ..WidgetStyle::default()
                    },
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
                    style: WidgetStyle {
                        clock_style_script: "color = #f8fafc\nglow = 0.2\nglow-color = album_primary\nshadow = 0.6\nshadow-blur = 6".to_string(),
                        ..WidgetStyle::default()
                    },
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
                    style: WidgetStyle {
                        lyrics_style_script: "direction = auto\ncolor = album_secondary if emphasis; #f8fafc else\nglow = 0.45 if emphasis; 0.18 else\nglow-color = album_primary\nanim = spring".to_string(),
                        ..WidgetStyle::default()
                    },
                },
            ],
        }
    }
}

/// Returns `exe_dir/data` when running in portable mode (`cli_portable == true`,
/// or a `portable` / `.portable` marker file sits next to the executable).
pub fn portable_data_dir_for_exe(exe_path: &Path, cli_portable: bool) -> Option<PathBuf> {
    let dir = exe_path.parent()?;
    if cli_portable || dir.join("portable").exists() || dir.join(".portable").exists() {
        Some(dir.join("data"))
    } else {
        None
    }
}

/// Returns `true` when the current process runs in portable mode.
pub fn is_portable_mode() -> bool {
    let cli_portable = std::env::args().any(|a| a == "--portable");
    std::env::current_exe()
        .ok()
        .and_then(|exe| portable_data_dir_for_exe(&exe, cli_portable))
        .is_some()
}

/// Resolves the root data directory (`<exe_dir>\data` in portable mode,
/// `%APPDATA%\Musicrobo` on Windows, or `$HOME/.config/musicrobo`).
pub fn default_data_dir() -> PathBuf {
    let cli_portable = std::env::args().any(|a| a == "--portable");
    if let Ok(exe) = std::env::current_exe()
        && let Some(portable_dir) = portable_data_dir_for_exe(&exe, cli_portable)
    {
        return portable_dir;
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        PathBuf::from(appdata).join("Musicrobo")
    } else if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home).join(".config").join("musicrobo")
    } else {
        PathBuf::from(".")
    }
}

/// Returns the WebView2 user data directory override when running in portable mode.
pub fn default_webview_data_dir() -> Option<PathBuf> {
    is_portable_mode().then(|| default_data_dir().join("webview"))
}

/// Resolves the per-user profile file path (`<data_dir>\profile.json`).
pub fn default_profile_path() -> PathBuf {
    default_data_dir().join("profile.json")
}

/// Resolves the per-user custom presets directory (`<data_dir>\presets`).
pub fn default_presets_dir() -> PathBuf {
    default_data_dir().join("presets")
}

/// Live runtime state published by `musicrobo-daemon` so Studio can lock style edits during Edit Mode.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonRuntimeState {
    pub edit_mode: bool,
    pub daemon_pid: u32,
}

/// Resolves the daemon runtime state path (`<data_dir>\daemon_state.json`).
pub fn default_daemon_state_path() -> PathBuf {
    default_data_dir().join("daemon_state.json")
}

pub fn save_daemon_state(path: &Path, state: &DaemonRuntimeState) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create daemon state dir '{}': {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed to serialize daemon state: {e}"))?;
    fs::write(path, json)
        .map_err(|e| format!("Failed to write daemon state '{}': {e}", path.display()))
}

pub fn load_daemon_state(path: &Path) -> DaemonRuntimeState {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<DaemonRuntimeState>(&raw).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserPresetMeta {
    pub name: String,
    pub file_stem: String,
    #[serde(default)]
    pub favorite: bool,
}

fn sanitize_preset_stem(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Preset name cannot be empty".to_string());
    }
    let mut stem = String::with_capacity(trimmed.len());
    let mut last_sep = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            stem.push(ch.to_ascii_lowercase());
            last_sep = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !last_sep && !stem.is_empty() {
            stem.push('-');
            last_sep = true;
        }
    }
    let stem = stem.trim_matches('-').to_string();
    if stem.is_empty() {
        return Err("Preset name must contain at least one letter or digit".to_string());
    }
    Ok(stem)
}

fn resolve_preset_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let target_stem = sanitize_preset_stem(name)?;
    let direct = dir.join(format!("{target_stem}.json"));
    if direct.exists() {
        return Ok(direct);
    }
    if dir.exists()
        && let Ok(entries) = fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "json")
                && let Ok(raw) = fs::read_to_string(&p)
                && let Ok(prof) = serde_json::from_str::<WidgetProfile>(&raw)
                && prof.profile_name.eq_ignore_ascii_case(name.trim())
            {
                return Ok(p);
            }
        }
    }
    Err(format!("User preset '{name}' not found"))
}

const DEFAULTS_SEEDED_MARKER: &str = ".defaults-seeded";
const DEFAULTS_SEED_VERSION: &str = "2";

fn is_untouched_v1_default(profile: &WidgetProfile) -> bool {
    let vis_legacy = profile
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::Visualizer)
        .is_some_and(|w| {
            w.style.shape_mode != ShapeMode::CustomSvg
                && w.style.bar_style_script.trim().is_empty()
        });
    let clock_empty = profile
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::ClockInfo)
        .is_none_or(|w| w.style.clock_style_script.trim().is_empty());
    let lyrics_empty = profile
        .widgets
        .iter()
        .find(|w| w.kind == WidgetKind::KineticLyrics)
        .is_none_or(|w| w.style.lyrics_style_script.trim().is_empty());
    vis_legacy && clock_empty && lyrics_empty
}

/// Seeds the built-in presets (`Cosmic Clarity`, `Minimal Wave`, `Clock Circle`) as ordinary
/// preset JSON files once per presets directory so users can freely edit, rename, or delete them.
/// When upgrading from seed v1, untouched unscripted `Cosmic Clarity` and `Minimal Wave` files
/// still present on disk are upgraded once to the SVG + Style Script format.
pub fn ensure_default_presets(dir: &Path) -> Result<(), String> {
    let marker = dir.join(DEFAULTS_SEEDED_MARKER);
    if marker.exists() {
        let ver = fs::read_to_string(&marker).unwrap_or_default();
        if ver.trim() == DEFAULTS_SEED_VERSION {
            return Ok(());
        }
        for name in ["Cosmic Clarity", "Minimal Wave"] {
            if let Ok(stem) = sanitize_preset_stem(name) {
                let target = dir.join(format!("{stem}.json"));
                if target.exists()
                    && let Ok(raw) = fs::read_to_string(&target)
                    && let Ok(existing) = serde_json::from_str::<WidgetProfile>(&raw)
                    && is_untouched_v1_default(&existing)
                    && let Some(upgraded) = WidgetProfile::preset_by_name(name)
                {
                    let _ = save_user_preset(dir, name, &upgraded)?;
                }
            }
        }
        fs::write(&marker, DEFAULTS_SEED_VERSION)
            .map_err(|e| format!("Failed to write defaults marker in '{}': {e}", dir.display()))?;
        return Ok(());
    }
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create presets dir '{}': {e}", dir.display()))?;
    for &name in WidgetProfile::preset_names() {
        if let Some(preset) = WidgetProfile::preset_by_name(name)
            && let Ok(stem) = sanitize_preset_stem(name)
        {
            let target = dir.join(format!("{stem}.json"));
            if !target.exists() {
                let _ = save_user_preset(dir, name, &preset)?;
            }
        }
    }
    fs::write(&marker, DEFAULTS_SEED_VERSION)
        .map_err(|e| format!("Failed to write defaults marker in '{}': {e}", dir.display()))?;
    Ok(())
}

/// Restores (or overwrites) the built-in default presets in `dir` and returns the updated list.
pub fn restore_default_presets(dir: &Path) -> Result<Vec<UserPresetMeta>, String> {
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create presets dir '{}': {e}", dir.display()))?;
    for &name in WidgetProfile::preset_names() {
        if let Some(preset) = WidgetProfile::preset_by_name(name) {
            let _ = save_user_preset(dir, name, &preset)?;
        }
    }
    fs::write(dir.join(DEFAULTS_SEEDED_MARKER), DEFAULTS_SEED_VERSION)
        .map_err(|e| format!("Failed to write defaults marker in '{}': {e}", dir.display()))?;
    list_user_presets(dir)
}

pub fn list_user_presets(dir: &Path) -> Result<Vec<UserPresetMeta>, String> {
    ensure_default_presets(dir)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Failed to read presets dir '{}': {e}", dir.display()))?;
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        if stem.is_empty() {
            continue;
        }
        let (display, favorite) = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<WidgetProfile>(&raw).ok())
            .map(|p| {
                let name = if p.profile_name.trim().is_empty() {
                    stem.clone()
                } else {
                    p.profile_name
                };
                (name, p.favorite)
            })
            .unwrap_or_else(|| (stem.clone(), false));
        items.push(UserPresetMeta {
            name: display,
            file_stem: stem,
            favorite,
        });
    }
    items.sort_by(|a, b| {
        b.favorite
            .cmp(&a.favorite)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    Ok(items)
}

pub fn save_user_preset(
    dir: &Path,
    name: &str,
    profile: &WidgetProfile,
) -> Result<UserPresetMeta, String> {
    let display = name.trim();
    if display.is_empty() {
        return Err("Preset name cannot be empty".to_string());
    }
    let stem = sanitize_preset_stem(display)?;
    fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create presets dir '{}': {e}", dir.display()))?;
    let mut stored = profile.clone();
    stored.profile_name = display.to_string();
    let path = dir.join(format!("{stem}.json"));
    if !stored.favorite
        && path.exists()
        && let Ok(raw) = fs::read_to_string(&path)
        && let Ok(prev) = serde_json::from_str::<WidgetProfile>(&raw)
    {
        stored.favorite = prev.favorite;
    }
    save_profile(&path, &stored)?;
    Ok(UserPresetMeta {
        name: display.to_string(),
        file_stem: stem,
        favorite: stored.favorite,
    })
}

pub fn load_user_preset(dir: &Path, name: &str) -> Result<WidgetProfile, String> {
    let path = resolve_preset_path(dir, name)?;
    load_or_create_profile(&path)
}

pub fn rename_user_preset(
    dir: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<UserPresetMeta, String> {
    let new_display = new_name.trim();
    if new_display.is_empty() {
        return Err("New preset name cannot be empty".to_string());
    }
    let new_stem = sanitize_preset_stem(new_display)?;
    let old_path = resolve_preset_path(dir, old_name)?;
    let mut profile = load_or_create_profile(&old_path)?;
    profile.profile_name = new_display.to_string();
    let new_path = dir.join(format!("{new_stem}.json"));
    if new_path != old_path && new_path.exists() {
        return Err(format!("Preset '{new_display}' already exists"));
    }
    save_profile(&new_path, &profile)?;
    if new_path != old_path {
        let _ = fs::remove_file(&old_path);
    }
    Ok(UserPresetMeta {
        name: new_display.to_string(),
        file_stem: new_stem,
        favorite: profile.favorite,
    })
}

pub fn toggle_user_preset_favorite(dir: &Path, name: &str) -> Result<Vec<UserPresetMeta>, String> {
    let path = resolve_preset_path(dir, name)?;
    let mut profile = load_or_create_profile(&path)?;
    profile.favorite = !profile.favorite;
    save_profile(&path, &profile)?;
    list_user_presets(dir)
}

pub fn delete_user_preset(dir: &Path, name: &str) -> Result<(), String> {
    let path = resolve_preset_path(dir, name)?;
    fs::remove_file(&path)
        .map_err(|e| format!("Failed to delete preset '{}': {e}", path.display()))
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
        WidgetKind::PlaybackControls => (cx - hw - 36.0, cy - hh - 24.0, cx + hw + 36.0, cy + hh + 52.0),
        WidgetKind::ClockInfo => {
            let chw = hw.max(40.0);
            let chh = hh.max(20.0);
            (cx - chw - 36.0, cy - chh - 36.0, cx + chw + 36.0, cy + chh + 36.0)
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

    #[test]
    fn user_presets_crud_roundtrip_and_sanitization() {
        let temp_dir = std::env::temp_dir().join(format!(
            "musicrobo-preset-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);

        assert!(save_user_preset(&temp_dir, "../bad", &WidgetProfile::default_cosmic_clarity()).is_ok());
        assert!(save_user_preset(&temp_dir, "   ", &WidgetProfile::default_cosmic_clarity()).is_err());

        let _ = fs::remove_dir_all(&temp_dir);
        let mut prof = WidgetProfile::default_cosmic_clarity();
        prof.widgets[0].style.bar_shape = BarShape::Needle;
        prof.widgets[0].style.bar_direction = BarDirection::Mirror;
        prof.widgets[0].style.custom_shape.contour_thickness = 1.75;

        let meta = save_user_preset(&temp_dir, "My Neon Club", &prof).unwrap();
        assert_eq!(meta.file_stem, "my-neon-club");
        assert_eq!(list_user_presets(&temp_dir).unwrap().len(), 4);

        let loaded = load_user_preset(&temp_dir, "My Neon Club").unwrap();
        assert_eq!(loaded.widgets[0].style.bar_shape, BarShape::Needle);
        assert_eq!(loaded.widgets[0].style.bar_direction, BarDirection::Mirror);

        let renamed = rename_user_preset(&temp_dir, "My Neon Club", "Midnight Drive").unwrap();
        assert_eq!(renamed.file_stem, "midnight-drive");
        assert!(load_user_preset(&temp_dir, "Midnight Drive").is_ok());

        delete_user_preset(&temp_dir, "Midnight Drive").unwrap();
        assert_eq!(list_user_presets(&temp_dir).unwrap().len(), 3);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn default_presets_seed_once_and_can_be_deleted_or_restored() {
        let temp_dir = std::env::temp_dir().join(format!(
            "musicrobo-default-preset-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);

        let initial = list_user_presets(&temp_dir).unwrap();
        let names: Vec<&str> = initial.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Clock Circle", "Cosmic Clarity", "Minimal Wave"]);

        delete_user_preset(&temp_dir, "Minimal Wave").unwrap();
        let after_delete = list_user_presets(&temp_dir).unwrap();
        assert_eq!(after_delete.len(), 2);
        assert_eq!(after_delete[0].name, "Clock Circle");

        let restored = restore_default_presets(&temp_dir).unwrap();
        let restored_names: Vec<&str> = restored.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(restored_names, vec!["Clock Circle", "Cosmic Clarity", "Minimal Wave"]);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn favorite_presets_sort_first_and_persist_across_rename() {
        let temp_dir = std::env::temp_dir().join(format!(
            "musicrobo-fav-preset-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);

        let initial = list_user_presets(&temp_dir).unwrap();
        assert!(initial.iter().all(|p| !p.favorite));
        assert_eq!(initial[0].name, "Clock Circle");

        let after_fav = toggle_user_preset_favorite(&temp_dir, "Minimal Wave").unwrap();
        assert!(after_fav[0].favorite);
        assert_eq!(after_fav[0].name, "Minimal Wave");
        assert!(!after_fav[1].favorite);

        // Renaming preserves favorite flag and keeps it pinned above non-favorites.
        let renamed = rename_user_preset(&temp_dir, "Minimal Wave", "Zebra Wave").unwrap();
        assert!(renamed.favorite);
        let listed = list_user_presets(&temp_dir).unwrap();
        assert_eq!(listed[0].name, "Zebra Wave");
        assert!(listed[0].favorite);

        // Overwriting via save_user_preset preserves favorite status unless cleared explicitly.
        let resaved = save_user_preset(&temp_dir, "Zebra Wave", &WidgetProfile::default_cosmic_clarity()).unwrap();
        assert!(resaved.favorite);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn controls_theme_and_accent_roundtrip_with_legacy_defaults() {
        let mut prof = WidgetProfile::default_cosmic_clarity();
        let ctrl = prof
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::PlaybackControls)
            .unwrap();
        assert_eq!(ctrl.style.controls_theme, ControlsThemeMode::System);
        assert_eq!(ctrl.style.controls_accent_mode, ControlsAccentMode::Custom);
        assert!((ctrl.style.controls_accent_color[2] - (208.0 / 255.0)).abs() < 1e-5);
        assert!(!ctrl.style.controls_use_custom_bg);
        assert!((ctrl.style.controls_bg_rgba[3] - 0.55).abs() < 1e-5);

        ctrl.style.controls_theme = ControlsThemeMode::Dark;
        ctrl.style.controls_accent_mode = ControlsAccentMode::Wallpaper;
        ctrl.style.controls_accent_color = [0.95, 0.25, 0.40];
        ctrl.style.controls_use_custom_bg = true;
        ctrl.style.controls_bg_rgba = [0.12, 0.16, 0.28, 0.72];

        let json = serde_json::to_string(&prof).unwrap();
        let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
        let dec_ctrl = decoded
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::PlaybackControls)
            .unwrap();
        assert_eq!(dec_ctrl.style.controls_theme, ControlsThemeMode::Dark);
        assert_eq!(
            dec_ctrl.style.controls_accent_mode,
            ControlsAccentMode::Wallpaper
        );
        assert!((dec_ctrl.style.controls_accent_color[0] - 0.95).abs() < 1e-5);
        assert!(dec_ctrl.style.controls_use_custom_bg);
        assert!((dec_ctrl.style.controls_bg_rgba[3] - 0.72).abs() < 1e-5);
    }

    #[test]
    fn clock_style_script_and_font_size_roundtrip_with_defaults() {
        let default_style = WidgetStyle::default();
        assert!((default_style.clock_font_size - 36.0).abs() < 1e-5);
        assert!(default_style.clock_style_script.is_empty());

        let mut prof = WidgetProfile::default_cosmic_clarity();
        let clock = prof
            .widgets
            .iter_mut()
            .find(|w| w.kind == WidgetKind::ClockInfo)
            .unwrap();
        assert!((clock.style.clock_font_size - 36.0).abs() < 1e-5);

        let expected_script = "color = rainbow(char_t)\nborder = 1.5";
        clock.style.clock_font_size = 54.0;
        clock.style.clock_style_script = expected_script.to_string();

        let json = serde_json::to_string(&prof).unwrap();
        let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
        let dec_clock = decoded
            .widgets
            .iter()
            .find(|w| w.kind == WidgetKind::ClockInfo)
            .unwrap();
        assert!((dec_clock.style.clock_font_size - 54.0).abs() < 1e-5);
        assert_eq!(dec_clock.style.clock_style_script, expected_script);
    }

    #[test]
    fn curated_presets_have_valid_style_scripts_and_explicit_directions() {
        for &name in WidgetProfile::preset_names() {
            let preset = WidgetProfile::preset_by_name(name).expect("preset should exist");

            let vis = preset
                .widgets
                .iter()
                .find(|w| w.kind == WidgetKind::Visualizer)
                .expect("visualizer widget missing");
            let clock = preset
                .widgets
                .iter()
                .find(|w| w.kind == WidgetKind::ClockInfo)
                .expect("clock widget missing");
            let lyrics = preset
                .widgets
                .iter()
                .find(|w| w.kind == WidgetKind::KineticLyrics)
                .expect("lyrics widget missing");

            assert!(
                !vis.style.bar_style_script.trim().is_empty(),
                "{name} bar_style_script should not be empty"
            );
            assert!(
                !clock.style.clock_style_script.trim().is_empty(),
                "{name} clock_style_script should not be empty"
            );
            assert!(
                !lyrics.style.lyrics_style_script.trim().is_empty(),
                "{name} lyrics_style_script should not be empty"
            );

            for (label, script) in [
                ("bar", vis.style.bar_style_script.as_str()),
                ("clock", clock.style.clock_style_script.as_str()),
                ("lyrics", lyrics.style.lyrics_style_script.as_str()),
            ] {
                let diags = crate::style_script::validate_style_script(script);
                assert!(
                    diags.is_empty(),
                    "{name} {label} script returned diagnostics: {diags:?}"
                );
            }

            assert_eq!(vis.style.shape_mode, ShapeMode::CustomSvg);
            assert!(
                vis.style.custom_shape.svg_path_or_doc.trim_start().starts_with("<svg"),
                "{name} should use an <svg> template in custom_shape"
            );

            if name == "Minimal Wave" {
                assert_eq!(vis.style.bar_direction, BarDirection::Mirror);
                assert_eq!(vis.style.custom_shape.aspect_mode, ShapeAspectMode::Stretch);
            }
        }
    }

    #[test]
    fn legacy_v1_unscripted_defaults_auto_upgrade_once_preserving_deletions_and_edits() {
        let temp_dir = std::env::temp_dir().join(format!(
            "musicrobo-v2-upgrade-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        // Simulate untouched v1 Cosmic Clarity with favorite=true.
        let mut legacy_cc = WidgetProfile::default_cosmic_clarity();
        legacy_cc.favorite = true;
        legacy_cc.widgets[0].style.shape_mode = ShapeMode::RadialCircle;
        legacy_cc.widgets[0].style.bar_style_script.clear();
        legacy_cc.widgets[2].style.clock_style_script.clear();
        legacy_cc.widgets[3].style.lyrics_style_script.clear();
        save_user_preset(&temp_dir, "Cosmic Clarity", &legacy_cc).unwrap();

        // Simulate user-edited v1 Minimal Wave (has a custom script, so must NOT be overwritten).
        let mut edited_mw = WidgetProfile::preset_by_name("Minimal Wave").unwrap();
        edited_mw.widgets[0].style.shape_mode = ShapeMode::LinearWave;
        edited_mw.widgets[0].style.bar_style_script = "color = #ff0088".to_string();
        edited_mw.widgets[2].style.clock_style_script.clear();
        edited_mw.widgets[3].style.lyrics_style_script.clear();
        save_user_preset(&temp_dir, "Minimal Wave", &edited_mw).unwrap();

        // Clock Circle omitted (deleted by user), must NOT be re-created on upgrade.
        fs::write(temp_dir.join(DEFAULTS_SEEDED_MARKER), "1").unwrap();

        let listed = list_user_presets(&temp_dir).unwrap();
        let names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Cosmic Clarity", "Minimal Wave"]);
        assert!(listed[0].favorite);

        let upgraded_cc = load_user_preset(&temp_dir, "Cosmic Clarity").unwrap();
        assert_eq!(upgraded_cc.widgets[0].style.shape_mode, ShapeMode::CustomSvg);
        assert!(upgraded_cc.favorite);
        assert!(!upgraded_cc.widgets[0].style.bar_style_script.is_empty());

        let kept_mw = load_user_preset(&temp_dir, "Minimal Wave").unwrap();
        assert_eq!(kept_mw.widgets[0].style.bar_style_script, "color = #ff0088");
        assert_eq!(kept_mw.widgets[0].style.shape_mode, ShapeMode::LinearWave);

        assert_eq!(
            fs::read_to_string(temp_dir.join(DEFAULTS_SEEDED_MARKER))
                .unwrap()
                .trim(),
            DEFAULTS_SEED_VERSION
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn lyrics_provider_mode_roundtrips_and_defaults_to_auto() {
        let mut prof = WidgetProfile::default_cosmic_clarity();
        assert_eq!(prof.lyrics_provider, LyricsProviderMode::Auto);

        for (mode, expected) in [
            (LyricsProviderMode::Auto, "\"auto\""),
            (LyricsProviderMode::LrcMux, "\"lrcmux\""),
            (LyricsProviderMode::LrcLib, "\"lrclib\""),
        ] {
            prof.lyrics_provider = mode;
            let json = serde_json::to_string(&prof).unwrap();
            assert!(
                json.contains(&format!("\"lyrics_provider\":{expected}")),
                "expected lyrics_provider {expected} in {json}"
            );
            let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.lyrics_provider, mode);
        }

        let legacy_json = r#"{
            "version": 1,
            "profile_name": "Legacy",
            "widgets": []
        }"#;
        let legacy: WidgetProfile = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(legacy.lyrics_provider, LyricsProviderMode::Auto);
    }

    #[test]
    fn daemon_runtime_state_roundtrips() {
        let path = std::env::temp_dir().join(format!(
            "musicrobo-daemon-state-test-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        assert_eq!(load_daemon_state(&path), DaemonRuntimeState::default());

        let state = DaemonRuntimeState {
            edit_mode: true,
            daemon_pid: 4242,
        };
        save_daemon_state(&path, &state).unwrap();
        assert_eq!(load_daemon_state(&path), state);
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn bar_shape_curve_serializes_as_curve() {
        let json = serde_json::to_string(&BarShape::Curve).unwrap();
        assert_eq!(json, "\"curve\"");
        let parsed: BarShape = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, BarShape::Curve);
    }

    #[test]
    fn onboarding_completed_defaults_to_false_and_roundtrips() {
        let default_profile = WidgetProfile::default_cosmic_clarity();
        assert!(!default_profile.onboarding_completed);

        let legacy_json = r#"{
            "version": 1,
            "profile_name": "Legacy",
            "widgets": []
        }"#;
        let legacy: WidgetProfile = serde_json::from_str(legacy_json).unwrap();
        assert!(!legacy.onboarding_completed);

        let mut completed = default_profile;
        completed.onboarding_completed = true;
        let json = serde_json::to_string(&completed).unwrap();
        let decoded: WidgetProfile = serde_json::from_str(&json).unwrap();
        assert!(decoded.onboarding_completed);
    }

    #[test]
    fn portable_mode_resolves_into_exe_data_dir() {
        let temp_dir = std::env::temp_dir().join(format!(
            "musicrobo-portable-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();
        let fake_exe = temp_dir.join("musicrobo.exe");

        assert_eq!(portable_data_dir_for_exe(&fake_exe, false), None);
        assert_eq!(
            portable_data_dir_for_exe(&fake_exe, true),
            Some(temp_dir.join("data"))
        );

        let marker = temp_dir.join("portable");
        fs::write(&marker, "portable").unwrap();
        assert_eq!(
            portable_data_dir_for_exe(&fake_exe, false),
            Some(temp_dir.join("data"))
        );
        let _ = fs::remove_file(&marker);

        let dot_marker = temp_dir.join(".portable");
        fs::write(&dot_marker, "portable").unwrap();
        assert_eq!(
            portable_data_dir_for_exe(&fake_exe, false),
            Some(temp_dir.join("data"))
        );

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
