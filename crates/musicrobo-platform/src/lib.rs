#[cfg(target_os = "windows")]
mod tray;
#[cfg(target_os = "windows")]
mod windows_impl;

#[cfg(target_os = "windows")]
pub use tray::{TrayCommand, TrayHandle};
#[cfg(target_os = "windows")]
pub use windows_impl::*;
