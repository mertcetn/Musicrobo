#[cfg(target_os = "windows")]
mod tray;
#[cfg(target_os = "windows")]
mod windows_impl;

#[cfg(target_os = "windows")]
pub use tray::{TrayCommand, TrayHandle};
#[cfg(target_os = "windows")]
pub use windows_impl::*;

#[cfg(not(target_os = "windows"))]
pub fn is_process_running(_pid: u32) -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn is_run_on_startup_enabled() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub fn set_run_on_startup(
    _enabled: bool,
    _daemon_exe: Option<&std::path::Path>,
) -> Result<(), String> {
    Err("Run on startup is only supported on Windows".to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn open_url_in_browser(_url: &str) -> Result<(), String> {
    Err("Opening browser URLs is only supported on Windows".to_string())
}
