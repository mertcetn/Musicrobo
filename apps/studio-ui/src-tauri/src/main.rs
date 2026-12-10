#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use musicrobo_core::{
    WidgetProfile, default_profile_path, load_or_create_profile, save_profile,
};
use musicrobo_media::query_smtc_sessions;
use musicrobo_platform::list_running_process_names;
use serde::Serialize;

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
    }
    save_profile(&path, &preset)?;
    Ok(preset)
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

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_profile,
            save_profile_cmd,
            apply_preset,
            list_audio_sources,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Musicrobo Studio");
}
