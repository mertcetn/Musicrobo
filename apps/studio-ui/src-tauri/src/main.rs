#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use musicrobo_core::{
    StyleDiagnostic, SvgComplexityReport, UserPresetMeta, WidgetProfile, analyze_svg_complexity,
    default_presets_dir, default_profile_path, delete_user_preset, list_user_presets,
    load_or_create_profile, load_user_preset, rename_user_preset, restore_default_presets,
    save_profile, save_user_preset, validate_style_script,
};
use musicrobo_lyrics::default_lyrics_cache_dir;
use musicrobo_media::query_smtc_sessions;
use musicrobo_platform::{enumerate_display_monitors, list_running_process_names};
use serde::Serialize;
use tauri::Manager;

#[derive(Serialize)]
struct DisplayMonitorItem {
    id: String,
    name: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    is_primary: bool,
}

#[derive(Serialize)]
struct SmtcSessionItem {
    app_id: String,
    title: String,
    artist: String,
    is_playing: bool,
}

#[derive(Serialize)]
struct AudioSourcesPayload {
    smtc_sessions: Vec<SmtcSessionItem>,
    running_processes: Vec<String>,
}

#[tauri::command]
fn get_profile() -> Result<WidgetProfile, String> {
    let path = default_profile_path();
    load_or_create_profile(&path)
}

#[tauri::command]
fn save_profile_cmd(profile: WidgetProfile) -> Result<(), String> {
    let path = default_profile_path();
    save_profile(&path, &profile)
}

#[tauri::command]
fn apply_preset(name: String) -> Result<WidgetProfile, String> {
    let path = default_profile_path();
    let existing = load_or_create_profile(&path).ok();
    let mut preset = WidgetProfile::preset_by_name(&name)
        .ok_or_else(|| format!("Unknown preset: {name}"))?;
    if let Some(prev) = existing {
        preset.audio_source = prev.audio_source;
        preset.target_monitor = prev.target_monitor;
    }
    save_profile(&path, &preset)?;
    Ok(preset)
}

#[tauri::command]
fn list_monitors() -> Result<Vec<DisplayMonitorItem>, String> {
    let monitors = enumerate_display_monitors()?;
    Ok(monitors
        .into_iter()
        .map(|m| DisplayMonitorItem {
            id: m.id,
            name: m.name,
            x: m.x,
            y: m.y,
            width: m.width,
            height: m.height,
            is_primary: m.is_primary,
        })
        .collect())
}

#[tauri::command]
fn is_monitor_picker_launch() -> bool {
    std::env::args().any(|a| a == "--select-monitor")
}

#[tauri::command]
fn clear_lyrics_cache() -> Result<u32, String> {
    let dir = default_lyrics_cache_dir();
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0u32;
    let entries = std::fs::read_dir(&dir)
        .map_err(|e| format!("Failed to read lyrics cache '{}': {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

#[tauri::command]
fn list_audio_sources() -> Result<AudioSourcesPayload, String> {
    let smtc_sessions = query_smtc_sessions()
        .unwrap_or_default()
        .into_iter()
        .map(|s| SmtcSessionItem {
            app_id: s.app_id,
            title: s.title,
            artist: s.artist,
            is_playing: s.is_playing,
        })
        .collect();
    let running_processes = list_running_process_names().unwrap_or_default();
    Ok(AudioSourcesPayload {
        smtc_sessions,
        running_processes,
    })
}

#[tauri::command]
fn validate_style_script_cmd(script: String) -> Vec<StyleDiagnostic> {
    validate_style_script(&script)
}

#[tauri::command]
fn analyze_svg_gpu_impact(
    svg_path_or_doc: String,
    bar_count: u32,
    max_contours: u32,
) -> SvgComplexityReport {
    analyze_svg_complexity(&svg_path_or_doc, bar_count, max_contours)
}

#[tauri::command]
fn list_user_presets_cmd() -> Result<Vec<UserPresetMeta>, String> {
    let dir = default_presets_dir();
    list_user_presets(&dir)
}

#[tauri::command]
fn load_user_preset_cmd(name: String) -> Result<WidgetProfile, String> {
    let profile_path = default_profile_path();
    let existing = load_or_create_profile(&profile_path).ok();
    let dir = default_presets_dir();
    let mut loaded = load_user_preset(&dir, &name)?;
    if let Some(prev) = existing {
        loaded.audio_source = prev.audio_source;
        loaded.target_monitor = prev.target_monitor;
    }
    save_profile(&profile_path, &loaded)?;
    Ok(loaded)
}

#[tauri::command]
fn save_user_preset_cmd(name: String, profile: WidgetProfile) -> Result<UserPresetMeta, String> {
    let dir = default_presets_dir();
    save_user_preset(&dir, &name, &profile)
}

#[tauri::command]
fn rename_user_preset_cmd(old_name: String, new_name: String) -> Result<UserPresetMeta, String> {
    let dir = default_presets_dir();
    rename_user_preset(&dir, &old_name, &new_name)
}

#[tauri::command]
fn delete_user_preset_cmd(name: String) -> Result<(), String> {
    let dir = default_presets_dir();
    delete_user_preset(&dir, &name)
}

#[tauri::command]
fn restore_default_presets_cmd() -> Result<Vec<UserPresetMeta>, String> {
    let dir = default_presets_dir();
    restore_default_presets(&dir)
}

fn main() {
    tauri::Builder::default()
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_profile,
            save_profile_cmd,
            apply_preset,
            list_audio_sources,
            list_monitors,
            is_monitor_picker_launch,
            clear_lyrics_cache,
            validate_style_script_cmd,
            analyze_svg_gpu_impact,
            list_user_presets_cmd,
            load_user_preset_cmd,
            save_user_preset_cmd,
            rename_user_preset_cmd,
            delete_user_preset_cmd,
            restore_default_presets_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Musicrobo Studio")
        .run(|_app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                std::process::exit(0);
            }
        });
}
