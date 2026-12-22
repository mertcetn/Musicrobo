#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use musicrobo_core::{
    CURRENT_VERSION, StyleDiagnostic, SvgComplexityReport, UpdateInfo, UserPresetMeta,
    WidgetProfile, analyze_svg_complexity, check_for_update, default_daemon_state_path,
    default_presets_dir, default_profile_path, default_webview_data_dir, delete_user_preset,
    install_panic_hook, list_user_presets, load_daemon_state, load_or_create_profile,
    load_user_preset, log_error, rename_user_preset, restore_default_presets, save_profile,
    save_user_preset, toggle_user_preset_favorite, validate_style_script,
};
use musicrobo_lyrics::default_lyrics_cache_dir;
use musicrobo_media::query_smtc_sessions;
use musicrobo_platform::{
    enumerate_display_monitors, is_process_running, is_run_on_startup_enabled,
    list_running_process_names, open_url_in_browser, set_run_on_startup,
};
use serde::Serialize;
use std::path::Path;
use std::time::UNIX_EPOCH;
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

#[derive(Serialize)]
struct RuntimeSyncState {
    edit_mode: bool,
    profile_mtime_ms: u64,
}

fn profile_mtime_ms(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_daemon_edit_mode_active() -> bool {
    let state = load_daemon_state(&default_daemon_state_path());
    state.edit_mode && is_process_running(state.daemon_pid)
}

#[tauri::command]
fn get_runtime_sync_state() -> RuntimeSyncState {
    let path = default_profile_path();
    RuntimeSyncState {
        edit_mode: is_daemon_edit_mode_active(),
        profile_mtime_ms: profile_mtime_ms(&path),
    }
}

#[tauri::command]
fn get_profile() -> Result<WidgetProfile, String> {
    let path = default_profile_path();
    load_or_create_profile(&path)
}

#[tauri::command]
fn save_profile_cmd(mut profile: WidgetProfile) -> Result<u64, String> {
    if is_daemon_edit_mode_active() {
        return Err(
            "Desktop Edit Mode (Ctrl+Shift+E) is active. Lock the layout before editing styles."
                .to_string(),
        );
    }
    let path = default_profile_path();
    if let Ok(raw) = std::fs::read_to_string(&path)
        && let Ok(disk_profile) = serde_json::from_str::<WidgetProfile>(&raw)
    {
        for w in &mut profile.widgets {
            if let Some(disk_w) = disk_profile
                .widgets
                .iter()
                .find(|dw| dw.id == w.id)
                .or_else(|| disk_profile.widgets.iter().find(|dw| dw.kind == w.kind))
            {
                w.bounds = disk_w.bounds;
            }
        }
    }
    save_profile(&path, &profile)?;
    Ok(profile_mtime_ms(&path))
}

#[tauri::command]
fn apply_preset(name: String) -> Result<WidgetProfile, String> {
    if is_daemon_edit_mode_active() {
        return Err(
            "Desktop Edit Mode (Ctrl+Shift+E) is active. Lock the layout before applying a preset."
                .to_string(),
        );
    }
    let path = default_profile_path();
    let existing = load_or_create_profile(&path).ok();
    let mut preset = WidgetProfile::preset_by_name(&name)
        .ok_or_else(|| format!("Unknown preset: {name}"))?;
    if let Some(prev) = existing {
        preset.audio_source = prev.audio_source;
        preset.target_monitor = prev.target_monitor;
        preset.lyrics_provider = prev.lyrics_provider;
        preset.max_fps = prev.max_fps;
        preset.render_scale = prev.render_scale;
        preset.onboarding_completed = prev.onboarding_completed;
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
fn is_onboarding_launch() -> bool {
    std::env::args().any(|a| a == "--onboarding")
}

#[tauri::command]
fn get_run_on_startup() -> bool {
    is_run_on_startup_enabled()
}

#[tauri::command]
fn set_run_on_startup_cmd(enabled: bool) -> Result<bool, String> {
    let exe_path = std::env::current_exe().ok();
    if enabled && exe_path.is_none() {
        return Err("Cannot enable Run on startup: failed to locate musicrobo.exe.".to_string());
    }
    set_run_on_startup(enabled, exe_path.as_deref())?;
    Ok(is_run_on_startup_enabled())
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
    if is_daemon_edit_mode_active() {
        return Err(
            "Desktop Edit Mode (Ctrl+Shift+E) is active. Lock the layout before applying a preset."
                .to_string(),
        );
    }
    let profile_path = default_profile_path();
    let existing = load_or_create_profile(&profile_path).ok();
    let dir = default_presets_dir();
    let mut loaded = load_user_preset(&dir, &name)?;
    if let Some(prev) = existing {
        loaded.audio_source = prev.audio_source;
        loaded.target_monitor = prev.target_monitor;
        loaded.lyrics_provider = prev.lyrics_provider;
        loaded.max_fps = prev.max_fps;
        loaded.render_scale = prev.render_scale;
        loaded.onboarding_completed = prev.onboarding_completed;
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

#[tauri::command]
fn toggle_user_preset_favorite_cmd(name: String) -> Result<Vec<UserPresetMeta>, String> {
    let dir = default_presets_dir();
    toggle_user_preset_favorite(&dir, &name)
}

#[tauri::command]
fn get_app_version() -> String {
    CURRENT_VERSION.to_string()
}

#[tauri::command]
async fn check_for_update_cmd() -> Result<UpdateInfo, String> {
    tauri::async_runtime::spawn_blocking(check_for_update)
        .await
        .map_err(|e| format!("Update check task failed: {e}"))?
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    open_url_in_browser(&url)
}

fn should_launch_studio(args: &[String], daemon_running: bool) -> bool {
    let explicit_studio = args
        .iter()
        .any(|a| a == "--studio" || a == "--onboarding" || a == "--select-monitor");
    if explicit_studio {
        return true;
    }
    let explicit_daemon = args.iter().any(|a| a == "--daemon" || a == "--duration");
    if explicit_daemon {
        return false;
    }
    daemon_running
}

fn should_spawn_background_daemon(args: &[String], daemon_running: bool) -> bool {
    !daemon_running && should_launch_studio(args, daemon_running)
}

fn spawn_background_daemon(args: &[String]) {
    let _ = load_or_create_profile(&default_profile_path());
    let Ok(exe) = std::env::current_exe() else {
        log_error(
            "studio",
            "Failed to locate musicrobo.exe to start background daemon",
        );
        return;
    };
    let mut daemon_args = vec!["--daemon", "--no-auto-onboarding"];
    if args.iter().any(|a| a == "--portable") {
        daemon_args.push("--portable");
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&daemon_args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    if let Err(e) = cmd.spawn() {
        log_error("studio", &format!("Failed to spawn background daemon: {e}"));
    }
}

fn run_studio() {
    install_panic_hook("studio");
    tauri::Builder::default()
        .setup(|app| {
            let win_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("Missing main window configuration in tauri.conf.json")?;
            let mut builder = tauri::WebviewWindowBuilder::from_config(app, &win_config)?;
            if let Some(webview_dir) = default_webview_data_dir() {
                std::fs::create_dir_all(&webview_dir)?;
                builder = builder.data_directory(webview_dir);
            }
            builder.build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_runtime_sync_state,
            get_profile,
            save_profile_cmd,
            apply_preset,
            list_audio_sources,
            list_monitors,
            is_monitor_picker_launch,
            is_onboarding_launch,
            get_run_on_startup,
            set_run_on_startup_cmd,
            clear_lyrics_cache,
            validate_style_script_cmd,
            analyze_svg_gpu_impact,
            list_user_presets_cmd,
            load_user_preset_cmd,
            save_user_preset_cmd,
            rename_user_preset_cmd,
            delete_user_preset_cmd,
            restore_default_presets_cmd,
            toggle_user_preset_favorite_cmd,
            get_app_version,
            check_for_update_cmd,
            open_external_url,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Musicrobo Studio")
        .run(|_app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                std::process::exit(0);
            }
        });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = load_daemon_state(&default_daemon_state_path());
    let daemon_running = state.daemon_pid != 0 && is_process_running(state.daemon_pid);
    if should_launch_studio(&args, daemon_running) {
        if should_spawn_background_daemon(&args, daemon_running) {
            spawn_background_daemon(&args);
        }
        run_studio();
    } else {
        install_panic_hook("daemon");
        musicrobo_daemon::run_daemon();
    }
}

#[cfg(test)]
mod tests {
    use super::{should_launch_studio, should_spawn_background_daemon};

    #[test]
    fn launch_mode_dispatches_daemon_and_studio_cleanly() {
        assert!(!should_launch_studio(&[], false));
        assert!(!should_spawn_background_daemon(&[], false));

        assert!(should_launch_studio(&[], true));
        assert!(!should_spawn_background_daemon(&[], true));

        assert!(should_launch_studio(&["--studio".to_string()], false));
        assert!(should_spawn_background_daemon(
            &["--studio".to_string()],
            false
        ));
        assert!(!should_spawn_background_daemon(
            &["--studio".to_string()],
            true
        ));

        assert!(should_launch_studio(&["--onboarding".to_string()], false));
        assert!(should_spawn_background_daemon(
            &["--onboarding".to_string()],
            false
        ));

        assert!(should_launch_studio(
            &["--studio".to_string(), "--onboarding".to_string()],
            false
        ));
        assert!(should_spawn_background_daemon(
            &["--studio".to_string(), "--onboarding".to_string()],
            false
        ));

        assert!(!should_launch_studio(
            &["--daemon".to_string(), "--no-auto-onboarding".to_string()],
            false
        ));
        assert!(!should_spawn_background_daemon(
            &["--daemon".to_string(), "--no-auto-onboarding".to_string()],
            false
        ));

        assert!(!should_launch_studio(
            &["--duration".to_string(), "3".to_string()],
            true
        ));
        assert!(!should_spawn_background_daemon(
            &["--duration".to_string(), "3".to_string()],
            true
        ));
    }
}
