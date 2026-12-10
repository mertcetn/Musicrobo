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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetProfile {
    pub version: u32,
    pub profile_name: String,
    pub widgets: Vec<WidgetConfig>,
}

impl WidgetProfile {
    /// Default layout inspired by the Cosmic Clarity desktop aesthetic:
    /// center radial visualizer with album art, bottom glass controls, top-left clock.
    pub fn default_cosmic_clarity() -> Self {
        Self {
            version: 1,
            profile_name: "Cosmic Clarity".to_string(),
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
}
