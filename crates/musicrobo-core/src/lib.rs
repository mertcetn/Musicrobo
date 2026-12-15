pub mod profile;
pub mod scene;

pub use profile::{
    AudioSourcePreference, CustomShapeDef, LyricsRevealMode, NormalizedRect, PaletteMode,
    ShapeMode, WidgetConfig, WidgetKind, WidgetProfile, WidgetStyle, compute_locked_viewport_rect,
    compute_widget_surface_rect, default_profile_path, load_or_create_profile, save_profile,
};
pub use scene::{
    DragHandle, EditHit, PixelRect, SnapGuides, apply_drag_and_snap, hit_test_widgets,
};
