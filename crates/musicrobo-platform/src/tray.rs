use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::UI::Accessibility::{
    HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, EVENT_SYSTEM_FOREGROUND,
    GetCursorPos, GetMessageW, GetSystemMetrics, HICON, IDI_APPLICATION, LR_DEFAULTCOLOR,
    LoadIconW, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    SM_CXSMICON, SM_CYSMICON, SPI_SETDESKWALLPAPER, SetForegroundWindow, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, WINEVENT_OUTOFCONTEXT, WM_APP, WM_COMMAND,
    WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WM_SETTINGCHANGE, WNDCLASSEXW,
    WS_OVERLAPPED,
};
use windows::core::{BOOL, PCSTR, w};

const TRAY_ICON_PNG: &[u8] = include_bytes!("../assets/tray_icon.png");

fn load_tray_icon() -> (HICON, bool) {
    unsafe {
        let cx = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let cy = GetSystemMetrics(SM_CYSMICON).clamp(16, 64);
        if let Ok(hicon) =
            CreateIconFromResourceEx(TRAY_ICON_PNG, true, 0x0003_0000, cx, cy, LR_DEFAULTCOLOR)
            && !hicon.0.is_null()
        {
            return (hicon, true);
        }
        (LoadIconW(None, IDI_APPLICATION).unwrap_or_default(), false)
    }
}

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_TRAY_QUIT: u32 = WM_APP + 2;
const WM_TRAY_SET_EDIT_HOTKEY: u32 = WM_APP + 3;
const WM_TRAY_SET_UPDATE: u32 = WM_APP + 4;
const WM_TRAY_SYNC_HOTKEY: u32 = WM_APP + 5;
const WM_TRAY_SET_DESKTOP_VISIBLE: u32 = WM_APP + 6;
const TRAY_ICON_ID: u32 = 1;
const HOTKEY_EDIT_MODE_ID: i32 = 1001;
const HOTKEY_EXIT_EDIT_ID: i32 = 1002;

const CMD_TOGGLE_EDIT: usize = 2001;
const CMD_PLAY_PAUSE: usize = 2002;
const CMD_NEXT_TRACK: usize = 2003;
const CMD_PREV_TRACK: usize = 2004;
const CMD_EXIT: usize = 2006;
const CMD_OPEN_STUDIO: usize = 2007;
const CMD_UPDATE: usize = 2008;

/// User commands emitted by the Win32 system tray icon or global hotkey (`Ctrl+Shift+E`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenStudio,
    OpenUpdate,
    ToggleEditMode,
    ExitEditMode,
    PlayPause,
    NextTrack,
    PreviousTrack,
    WallpaperChanged,
    Exit,
}

/// Owns the Win32 tray icon & global hotkey message thread.
pub struct TrayHandle {
    hwnd_raw: isize,
    join_handle: Option<JoinHandle<()>>,
}

struct TrayThreadState {
    on_command: Box<dyn Fn(TrayCommand) + Send>,
    update_available: AtomicBool,
    edit_mode_active: AtomicBool,
    desktop_visible: AtomicBool,
    hotkey_registered: AtomicBool,
}

thread_local! {
    static TRAY_HWND_TLS: Cell<isize> = const { Cell::new(0) };
}

unsafe extern "system" fn foreground_event_hook(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    let raw = TRAY_HWND_TLS.with(Cell::get);
    if raw != 0 {
        unsafe {
            let hwnd = HWND(raw as *mut std::ffi::c_void);
            let _ = PostMessageW(Some(hwnd), WM_TRAY_SYNC_HOTKEY, WPARAM(0), LPARAM(0));
        }
    }
}

unsafe fn sync_edit_hotkey(hwnd: HWND, state: &TrayThreadState) {
    let edit_active = state.edit_mode_active.load(Ordering::Relaxed);
    let desktop_visible = state.desktop_visible.load(Ordering::Relaxed);
    let want = edit_active
        || (desktop_visible && crate::windows_impl::is_desktop_or_musicrobo_foreground());
    let is_reg = state.hotkey_registered.load(Ordering::Relaxed);
    unsafe {
        if want && !is_reg {
            if RegisterHotKey(
                Some(hwnd),
                HOTKEY_EDIT_MODE_ID,
                MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                0x45, // 'E'
            )
            .is_ok()
            {
                state.hotkey_registered.store(true, Ordering::Relaxed);
            }
        } else if !want && is_reg {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_EDIT_MODE_ID);
            state.hotkey_registered.store(false, Ordering::Relaxed);
        }
    }
}

impl TrayHandle {
    /// Spawns a Win32 message thread hosting the tray icon and `Ctrl+Shift+E` hotkey.
    pub fn start<F>(on_command: F) -> Result<Self, String>
    where
        F: Fn(TrayCommand) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<Result<isize, String>>();
        let join_handle = thread::Builder::new()
            .name("musicrobo-tray".to_string())
            .spawn(move || tray_thread_main(Box::new(on_command), tx))
            .map_err(|e| format!("Failed to spawn tray thread: {e}"))?;

        let hwnd_raw = rx
            .recv()
            .map_err(|_| "Tray thread terminated before startup".to_string())??;

        Ok(Self {
            hwnd_raw,
            join_handle: Some(join_handle),
        })
    }

    /// Shows or hides the `Update Musicrobo` entry in the tray context menu.
    pub fn set_update_available(&self, available: bool) {
        if self.hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut std::ffi::c_void);
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_TRAY_SET_UPDATE,
                    WPARAM(usize::from(available)),
                    LPARAM(0),
                );
            }
        }
    }

    /// Registers a temporary global `Esc` hotkey while Edit Mode is active so exiting always works
    /// regardless of which window (e.g. taskbar after tray double-click) held foreground focus.
    pub fn set_edit_mode_active(&self, enabled: bool) {
        if self.hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut std::ffi::c_void);
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_TRAY_SET_EDIT_HOTKEY,
                    WPARAM(usize::from(enabled)),
                    LPARAM(0),
                );
            }
        }
    }

    /// Reports whether desktop widgets are currently unobstructed so `Ctrl+Shift+E` stays
    /// unregistered when a fullscreen or maximizing app covers the monitor.
    pub fn set_desktop_visible(&self, visible: bool) {
        if self.hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut std::ffi::c_void);
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_TRAY_SET_DESKTOP_VISIBLE,
                    WPARAM(usize::from(visible)),
                    LPARAM(0),
                );
            }
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        if self.hwnd_raw != 0 {
            unsafe {
                let hwnd = HWND(self.hwnd_raw as *mut std::ffi::c_void);
                let _ = PostMessageW(Some(hwnd), WM_TRAY_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

fn tray_thread_main(
    on_command: Box<dyn Fn(TrayCommand) + Send>,
    ready_tx: mpsc::Sender<Result<isize, String>>,
) {
    unsafe {
        let hinstance = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready_tx.send(Err(format!("GetModuleHandleW failed: {e}")));
                return;
            }
        };

        let class_name = w!("MusicroboTrayWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let state_ptr = Box::into_raw(Box::new(TrayThreadState {
            on_command,
            update_available: AtomicBool::new(false),
            edit_mode_active: AtomicBool::new(false),
            desktop_visible: AtomicBool::new(true),
            hotkey_registered: AtomicBool::new(false),
        }));

        let hwnd = match CreateWindowExW(
            Default::default(),
            class_name,
            w!("MusicroboTray"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            Some(state_ptr as *const _),
        ) {
            Ok(h) => h,
            Err(e) => {
                drop(Box::from_raw(state_ptr));
                let _ = ready_tx.send(Err(format!("CreateWindowExW(tray) failed: {e}")));
                return;
            }
        };

        // Store state pointer in GWLP_USERDATA.
        windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            state_ptr as isize,
        );

        enable_dark_tray_menus(hwnd);

        let (icon, owns_icon) = load_tray_icon();
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            hIcon: icon,
            ..Default::default()
        };
        let tip = "Musicrobo — Ctrl+Shift+E: Edit Widgets";
        for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
            *dst = src;
        }
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        TRAY_HWND_TLS.with(|c| c.set(hwnd.0 as isize));
        let fg_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_event_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        // Dynamically register Ctrl+Shift+E only when desktop or Musicrobo is focused.
        sync_edit_hotkey(hwnd, &*state_ptr);

        let _ = ready_tx.send(Ok(hwnd.0 as isize));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !fg_hook.is_invalid() {
            let _ = UnhookWinEvent(fg_hook);
        }
        TRAY_HWND_TLS.with(|c| c.set(0));
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_EDIT_MODE_ID);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_EXIT_EDIT_ID);
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if owns_icon {
            let _ = DestroyIcon(icon);
        }
        drop(Box::from_raw(state_ptr));
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
        ) as *const TrayThreadState
    };

    match msg {
        WM_HOTKEY => {
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                match wparam.0 as i32 {
                    HOTKEY_EDIT_MODE_ID => {
                        let allowed = state.edit_mode_active.load(Ordering::Relaxed)
                            || (state.desktop_visible.load(Ordering::Relaxed)
                                && crate::windows_impl::is_desktop_or_musicrobo_foreground());
                        if allowed {
                            (state.on_command)(TrayCommand::ToggleEditMode);
                        }
                    }
                    HOTKEY_EXIT_EDIT_ID => (state.on_command)(TrayCommand::ExitEditMode),
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_TRAY_SET_EDIT_HOTKEY => {
            let enabled = wparam.0 != 0;
            if enabled {
                let _ = unsafe { RegisterHotKey(Some(hwnd), HOTKEY_EXIT_EDIT_ID, MOD_NOREPEAT, 0x1B) };
            } else {
                let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_EXIT_EDIT_ID) };
            }
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                state.edit_mode_active.store(enabled, Ordering::Relaxed);
                unsafe { sync_edit_hotkey(hwnd, state) };
            }
            LRESULT(0)
        }
        WM_TRAY_SET_DESKTOP_VISIBLE => {
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                state
                    .desktop_visible
                    .store(wparam.0 != 0, Ordering::Relaxed);
                unsafe { sync_edit_hotkey(hwnd, state) };
            }
            LRESULT(0)
        }
        WM_TRAY_SYNC_HOTKEY => {
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                unsafe { sync_edit_hotkey(hwnd, state) };
            }
            LRESULT(0)
        }
        WM_TRAY_SET_UPDATE => {
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                state
                    .update_available
                    .store(wparam.0 != 0, Ordering::Relaxed);
            }
            LRESULT(0)
        }
        WM_TRAY_CALLBACK => {
            let mouse_msg = (lparam.0 as u32) & 0xFFFF;
            if mouse_msg == WM_RBUTTONUP {
                let update_avail = !state_ptr.is_null()
                    && unsafe { &*state_ptr }
                        .update_available
                        .load(Ordering::Relaxed);
                unsafe { show_context_menu(hwnd, update_avail) };
            } else if mouse_msg == WM_LBUTTONDBLCLK && !state_ptr.is_null() {
                let _ = unsafe { SetForegroundWindow(hwnd) };
                let state = unsafe { &*state_ptr };
                (state.on_command)(TrayCommand::ToggleEditMode);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd_id = wparam.0 & 0xFFFF;
            if !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                let mapped = match cmd_id {
                    CMD_OPEN_STUDIO => Some(TrayCommand::OpenStudio),
                    CMD_UPDATE => Some(TrayCommand::OpenUpdate),
                    CMD_TOGGLE_EDIT => Some(TrayCommand::ToggleEditMode),
                    CMD_PLAY_PAUSE => Some(TrayCommand::PlayPause),
                    CMD_NEXT_TRACK => Some(TrayCommand::NextTrack),
                    CMD_PREV_TRACK => Some(TrayCommand::PreviousTrack),
                    CMD_EXIT => Some(TrayCommand::Exit),
                    _ => None,
                };
                if let Some(cmd) = mapped {
                    (state.on_command)(cmd);
                }
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            if wparam.0 == SPI_SETDESKWALLPAPER.0 as usize && !state_ptr.is_null() {
                let state = unsafe { &*state_ptr };
                (state.on_command)(TrayCommand::WallpaperChanged);
            }
            LRESULT(0)
        }
        WM_TRAY_QUIT => {
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe fn enable_dark_tray_menus(hwnd: HWND) {
    // Undocumented uxtheme.dll ordinals for native Win32 dark context menus on Windows 10/11.
    // Keep uxtheme.dll loaded for the lifetime of the process.
    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type AllowDarkModeForWindowFn = unsafe extern "system" fn(HWND, BOOL) -> BOOL;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    unsafe {
        let Ok(uxtheme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return;
        };
        if let Some(proc_fn) = GetProcAddress(uxtheme, PCSTR(135usize as *const u8)) {
            let set_preferred_app_mode = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                SetPreferredAppModeFn,
            >(proc_fn);
            let _ = set_preferred_app_mode(2); // ForceDark
        }
        if let Some(proc_fn) = GetProcAddress(uxtheme, PCSTR(133usize as *const u8)) {
            let allow_dark_mode_for_window = std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                AllowDarkModeForWindowFn,
            >(proc_fn);
            let _ = allow_dark_mode_for_window(hwnd, BOOL(1));
        }
        if let Some(proc_fn) = GetProcAddress(uxtheme, PCSTR(136usize as *const u8)) {
            let flush_menu_themes =
                std::mem::transmute::<unsafe extern "system" fn() -> isize, FlushMenuThemesFn>(
                    proc_fn,
                );
            flush_menu_themes();
        }
    }
}

unsafe fn show_context_menu(hwnd: HWND, update_available: bool) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    unsafe {
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_OPEN_STUDIO,
            w!("Open Musicrobo Studio..."),
        );
        if update_available {
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                CMD_UPDATE,
                w!("Update Musicrobo"),
            );
        }
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_TOGGLE_EDIT,
            w!("Toggle Edit Mode (Ctrl+Shift+E)"),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_PLAY_PAUSE, w!("Play / Pause"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_NEXT_TRACK, w!("Next Track"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_PREV_TRACK, w!("Previous Track"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit Musicrobo"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, None, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
}

#[cfg(test)]
mod tests {
    use super::{DestroyIcon, load_tray_icon};

    #[test]
    fn tray_icon_png_decodes_to_valid_hicon() {
        let (icon, owns_icon) = load_tray_icon();
        assert!(owns_icon, "expected embedded PNG tray icon to decode via CreateIconFromResourceEx");
        assert!(!icon.0.is_null());
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}
