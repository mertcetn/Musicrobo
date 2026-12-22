pub mod logging;
pub mod profile;
pub mod scene;
pub mod style_script;
pub mod svg_analyze;
pub mod update;

pub use logging::{default_log_path, install_panic_hook, log_error, log_info, log_warn};
pub use profile::{
    AudioSourcePreference, BarDirection, BarShape, ControlsAccentMode, ControlsThemeMode,
    CustomShapeDef, DaemonRuntimeState, LyricsProviderMode, LyricsRevealMode, NormalizedRect,
    PaletteMode,
    ShapeAspectMode, ShapeMode, UserPresetMeta, WidgetConfig, WidgetKind, WidgetProfile,
    WidgetStyle, compute_locked_viewport_rect, compute_widget_surface_rect,
    default_daemon_state_path, default_data_dir, default_presets_dir, default_profile_path,
    default_webview_data_dir, delete_user_preset, ensure_default_presets, is_portable_mode,
    list_user_presets, load_daemon_state, load_or_create_profile, load_user_preset,
    portable_data_dir_for_exe, rename_user_preset, restore_default_presets, save_daemon_state,
    save_profile, save_user_preset, toggle_user_preset_favorite,
};
pub use scene::{
    DragHandle, EditHit, PixelRect, SnapGuides, apply_drag_and_snap, hit_test_widgets,
};
pub use style_script::{
    DiagnosticSeverity, EvalContext, EvaluatedStyle, ParsedStyleScript, StyleDiagnostic,
    StyleValue, evaluate_script, parse_style_script, validate_style_script,
};
pub use svg_analyze::{SvgComplexityReport, SvgComplexityTier, analyze_svg_complexity};
pub use update::{
    CURRENT_VERSION, RELEASES_PAGE_URL, UpdateInfo, check_for_update, is_newer_version,
};
