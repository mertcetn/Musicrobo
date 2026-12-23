use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, HWND, LPARAM, POINT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetColorizationColor, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW,
    GetSysColor, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW,
    MonitorFromWindow, ReleaseDC, SelectObject, COLOR_DESKTOP,
};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, SetFocus, VIRTUAL_KEY, VK_LBUTTON, VK_MEDIA_NEXT_TRACK,
    VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowExW, FindWindowW, GA_PARENT, GA_ROOT, GW_HWNDNEXT,
    GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOP, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SMTO_NORMAL,
    SPI_GETDESKWALLPAPER, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSENDCHANGING,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetForegroundWindow, SetParent,
    SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    WM_CLOSE, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_APPWINDOW,
    WS_EX_CLIENTEDGE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WindowFromPoint,
};
use windows::core::{PCWSTR, PWSTR, w};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// Snapshot of Windows desktop window handles relevant to behind-icons layering.
#[derive(Debug, Clone)]
pub struct DesktopHierarchy {
    pub progman: isize,
    pub progman_ex_style: u32,
    pub shelldll_defview: Option<isize>,
    pub shelldll_parent: Option<isize>,
    pub shelldll_ex_style: Option<u32>,
    pub child_workerw: Option<isize>,
    pub legacy_sibling_workerw: Option<isize>,
    pub is_raised_desktop: bool,
}

/// Active desktop attachment state for toggling edit mode, repositioning monitors, or detaching cleanly.
#[derive(Debug, Clone)]
pub struct DesktopAttachment {
    pub overlay_hwnd: isize,
    pub parent_hwnd: isize,
    pub progman_hwnd: isize,
    pub shelldll_defview: Option<isize>,
    pub is_raised_desktop: bool,
    pub monitor_id: String,
    pub monitor_rect: (i32, i32, u32, u32),
}

/// Physical display monitor metadata from `EnumDisplayMonitors` + `GetMonitorInfoW`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayMonitorInfo {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub is_primary: bool,
}

fn hwnd_to_isize(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

fn isize_to_hwnd(val: isize) -> HWND {
    HWND(val as *mut std::ffi::c_void)
}

fn get_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    OsString::from_wide(&buf[..len as usize])
        .to_string_lossy()
        .into_owned()
}

fn get_ex_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 }
}

/// Inspects the Windows desktop hierarchy after waking `Progman` with `0x052C`.
pub fn inspect_desktop_hierarchy() -> Result<DesktopHierarchy, String> {
    unsafe {
        let progman = FindWindowW(w!("Progman"), PCWSTR::null())
            .map_err(|e| format!("FindWindowW(Progman) failed: {e}"))?;
        if progman.0.is_null() {
            return Err("Progman window not found".to_string());
        }

        // Ask Explorer to spawn/activate the desktop wallpaper hierarchy.
        let mut _result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0x0000_000D),
            LPARAM(0x0000_0001),
            SMTO_NORMAL,
            200,
            Some(&mut _result),
        );

        let progman_ex_style = get_ex_style(progman);

        // Check Win11 24H2+ Raised Desktop: SHELLDLL_DefView directly under Progman.
        let direct_defview =
            FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                .ok()
                .filter(|h| !h.0.is_null());

        if let Some(defview) = direct_defview {
            let defview_ex = get_ex_style(defview);
            let child_workerw = find_child_workerw(progman);
            return Ok(DesktopHierarchy {
                progman: hwnd_to_isize(progman),
                progman_ex_style,
                shelldll_defview: Some(hwnd_to_isize(defview)),
                shelldll_parent: Some(hwnd_to_isize(progman)),
                shelldll_ex_style: Some(defview_ex),
                child_workerw: child_workerw.map(hwnd_to_isize),
                legacy_sibling_workerw: None,
                is_raised_desktop: true,
            });
        }

        // Legacy Win10 / Win11 <= 23H2: SHELLDLL_DefView inside a top-level WorkerW.
        struct LegacySearch {
            defview: Option<HWND>,
            defview_parent: Option<HWND>,
            sibling_workerw: Option<HWND>,
        }

        unsafe extern "system" fn enum_top_level(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = unsafe { &mut *(lparam.0 as *mut LegacySearch) };
            let defview =
                unsafe { FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null()) }
                    .ok()
                    .filter(|h| !h.0.is_null());
            if let Some(dv) = defview {
                state.defview = Some(dv);
                state.defview_parent = Some(hwnd);
                let sibling =
                    unsafe { FindWindowExW(None, Some(hwnd), w!("WorkerW"), PCWSTR::null()) }
                        .ok()
                        .filter(|h| !h.0.is_null());
                state.sibling_workerw = sibling;
                return BOOL(0);
            }
            BOOL(1)
        }

        let mut search = LegacySearch {
            defview: None,
            defview_parent: None,
            sibling_workerw: None,
        };
        let _ = EnumWindows(
            Some(enum_top_level),
            LPARAM(&mut search as *mut LegacySearch as isize),
        );

        Ok(DesktopHierarchy {
            progman: hwnd_to_isize(progman),
            progman_ex_style,
            shelldll_defview: search.defview.map(hwnd_to_isize),
            shelldll_parent: search.defview_parent.map(hwnd_to_isize),
            shelldll_ex_style: search.defview.map(get_ex_style),
            child_workerw: None,
            legacy_sibling_workerw: search.sibling_workerw.map(hwnd_to_isize),
            is_raised_desktop: false,
        })
    }
}

unsafe fn find_child_workerw(progman: HWND) -> Option<HWND> {
    struct ChildSearch {
        workerw: Option<HWND>,
    }

    unsafe extern "system" fn enum_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if get_class_name(hwnd) == "WorkerW" {
            let state = unsafe { &mut *(lparam.0 as *mut ChildSearch) };
            state.workerw = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut search = ChildSearch { workerw: None };
    let _ = unsafe {
        EnumChildWindows(
            Some(progman),
            Some(enum_child),
            LPARAM(&mut search as *mut ChildSearch as isize),
        )
    };
    search.workerw
}

/// Extracts the Win32 `HWND` from a `winit` window.
pub fn window_hwnd(window: &Window) -> Result<isize, String> {
    let handle = window
        .window_handle()
        .map_err(|e| format!("Failed to read window handle: {e}"))?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Ok(win32.hwnd.get()),
        other => Err(format!("Expected Win32 window handle, got {other:?}")),
    }
}

/// Enumerates connected Windows display monitors sorted with primary first, then left-to-right.
pub fn enumerate_display_monitors() -> Result<Vec<DisplayMonitorInfo>, String> {
    const MONITORINFOF_PRIMARY_FLAG: u32 = 1;

    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(lparam.0 as *mut Vec<DisplayMonitorInfo>) };
        let mut mi = MONITORINFOEXW {
            monitorInfo: MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmon, (&mut mi as *mut MONITORINFOEXW).cast::<MONITORINFO>()) }
            .as_bool()
        {
            let nul = mi
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(mi.szDevice.len());
            let device = OsString::from_wide(&mi.szDevice[..nul])
                .to_string_lossy()
                .into_owned();
            let rc = mi.monitorInfo.rcMonitor;
            let width = (rc.right - rc.left).max(1) as u32;
            let height = (rc.bottom - rc.top).max(1) as u32;
            let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY_FLAG) != 0;
            list.push(DisplayMonitorInfo {
                id: device,
                name: String::new(),
                x: rc.left,
                y: rc.top,
                width,
                height,
                is_primary,
            });
        }
        BOOL(1)
    }

    let mut monitors: Vec<DisplayMonitorInfo> = Vec::new();
    let ok = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut monitors as *mut Vec<DisplayMonitorInfo> as isize),
        )
    };
    if !ok.as_bool() {
        return Err("EnumDisplayMonitors failed".to_string());
    }

    monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.y.cmp(&b.y))
    });

    for (idx, m) in monitors.iter_mut().enumerate() {
        let role = if m.is_primary { "Primary" } else { "Secondary" };
        m.name = format!("Display {} ({role}) · {}x{}", idx + 1, m.width, m.height);
    }
    Ok(monitors)
}

fn resolve_target_monitor(target_monitor: Option<&str>) -> Result<DisplayMonitorInfo, String> {
    let monitors = enumerate_display_monitors()?;
    if let Some(target_id) = target_monitor
        && let Some(found) = monitors.iter().find(|m| m.id == target_id)
    {
        return Ok(found.clone());
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .cloned()
        .or_else(|| monitors.into_iter().next())
        .ok_or_else(|| "No active display monitors found".to_string())
}

fn apply_monitor_bounds_on_parent(
    overlay: HWND,
    parent: HWND,
    insert_after: Option<HWND>,
    use_zorder: bool,
    monitor: &DisplayMonitorInfo,
    sub_rect: Option<(i32, i32, u32, u32)>,
) -> Result<(u32, u32), String> {
    let (rx, ry, rw, rh) = sub_rect.unwrap_or((0, 0, monitor.width, monitor.height));
    let w = rw.max(1);
    let h = rh.max(1);
    unsafe {
        let mut parent_rect = RECT::default();
        let _ = GetWindowRect(parent, &mut parent_rect);
        let mut origin = POINT { x: 0, y: 0 };
        let parent_origin = if ClientToScreen(parent, &mut origin).as_bool() {
            (origin.x, origin.y)
        } else {
            (parent_rect.left, parent_rect.top)
        };

        let local_x = (monitor.x + rx) - parent_origin.0;
        let local_y = (monitor.y + ry) - parent_origin.1;
        let mut flags = SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED;
        if !use_zorder {
            flags |= SWP_NOZORDER;
        }
        SetWindowPos(
            overlay,
            insert_after,
            local_x,
            local_y,
            w as i32,
            h as i32,
            flags,
        )
        .map_err(|e| format!("SetWindowPos on target monitor '{}' failed: {e}", monitor.id))?;
    }
    Ok((w, h))
}

/// Attaches a transparent overlay window behind desktop icons (`SHELLDLL_DefView`)
/// and above the user's existing desktop wallpaper (`WorkerW`) on the primary monitor.
pub fn attach_behind_desktop_icons(
    window: &Window,
    use_layered_style: bool,
) -> Result<DesktopAttachment, String> {
    attach_behind_desktop_icons_on_monitor(window, use_layered_style, None)
}

/// Attaches the desktop overlay to `target_monitor` (or primary monitor when `None` or missing).
pub fn attach_behind_desktop_icons_on_monitor(
    window: &Window,
    use_layered_style: bool,
    target_monitor: Option<&str>,
) -> Result<DesktopAttachment, String> {
    let overlay_val = window_hwnd(window)?;
    let overlay = isize_to_hwnd(overlay_val);
    let hierarchy = inspect_desktop_hierarchy()?;
    let progman = isize_to_hwnd(hierarchy.progman);
    let monitor = resolve_target_monitor(target_monitor)?;

    let parent_hwnd_val = unsafe {
        let mut style = GetWindowLongPtrW(overlay, GWL_STYLE) as u32;
        style &= !(WS_POPUP.0
            | WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0
            | WS_SYSMENU.0);
        style |= WS_CHILD.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0;
        SetWindowLongPtrW(overlay, GWL_STYLE, style as isize);

        let mut ex_style = get_ex_style(overlay);
        ex_style &= !(WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0);
        ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;
        if use_layered_style {
            ex_style |= WS_EX_LAYERED.0;
        }
        SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style as isize);

        if hierarchy.is_raised_desktop {
            SetParent(overlay, Some(progman))
                .map_err(|e| format!("SetParent(overlay, Progman) failed: {e}"))?;
            if let Some(dv_val) = hierarchy.shelldll_defview {
                let dv = isize_to_hwnd(dv_val);
                if GetWindow(dv, GW_HWNDPREV)
                    .ok()
                    .is_some_and(|h| !h.0.is_null())
                {
                    let _ = SetWindowPos(
                        dv,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
                    );
                }
            }
            let insert_after = hierarchy.shelldll_defview.map(isize_to_hwnd);
            apply_monitor_bounds_on_parent(overlay, progman, insert_after, true, &monitor, None)?;
            hierarchy.progman
        } else if let Some(workerw_val) = hierarchy.legacy_sibling_workerw {
            let workerw = isize_to_hwnd(workerw_val);
            SetParent(overlay, Some(workerw))
                .map_err(|e| format!("SetParent(overlay, WorkerW) failed: {e}"))?;
            apply_monitor_bounds_on_parent(overlay, workerw, Some(HWND_TOP), true, &monitor, None)?;
            workerw_val
        } else {
            return Err("Could not find SHELLDLL_DefView or WorkerW target".to_string());
        }
    };

    Ok(DesktopAttachment {
        overlay_hwnd: overlay_val,
        parent_hwnd: parent_hwnd_val,
        progman_hwnd: hierarchy.progman,
        shelldll_defview: hierarchy.shelldll_defview,
        is_raised_desktop: hierarchy.is_raised_desktop,
        monitor_id: monitor.id,
        monitor_rect: (monitor.x, monitor.y, monitor.width, monitor.height),
    })
}

/// Moves and resizes an existing desktop overlay attachment to `target_monitor` without restarting.
pub fn reposition_desktop_overlay(
    attachment: &mut DesktopAttachment,
    target_monitor: Option<&str>,
    edit_mode: bool,
) -> Result<(u32, u32), String> {
    reposition_desktop_overlay_rect(attachment, target_monitor, None, edit_mode)
}

/// Moves and resizes an existing desktop overlay attachment to a sub-rectangle `(x, y, w, h)`
/// inside `target_monitor` (or the full monitor when `sub_rect` is `None`).
pub fn reposition_desktop_overlay_rect(
    attachment: &mut DesktopAttachment,
    target_monitor: Option<&str>,
    sub_rect: Option<(i32, i32, u32, u32)>,
    edit_mode: bool,
) -> Result<(u32, u32), String> {
    let monitor = resolve_target_monitor(target_monitor)?;
    let overlay = isize_to_hwnd(attachment.overlay_hwnd);
    if edit_mode {
        let (rx, ry, rw, rh) = sub_rect.unwrap_or((0, 0, monitor.width, monitor.height));
        let w = rw.max(1);
        let h = rh.max(1);
        unsafe {
            SetWindowPos(
                overlay,
                Some(HWND_TOP),
                monitor.x + rx,
                monitor.y + ry,
                w as i32,
                h as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos(edit overlay) failed: {e}"))?;
        }
        attachment.monitor_id = monitor.id;
        attachment.monitor_rect = (monitor.x, monitor.y, monitor.width, monitor.height);
        return Ok((w, h));
    }

    let parent = isize_to_hwnd(attachment.parent_hwnd);
    let insert_after = if attachment.is_raised_desktop {
        attachment.shelldll_defview.map(isize_to_hwnd)
    } else {
        None
    };

    let (w, h) = apply_monitor_bounds_on_parent(
        overlay,
        parent,
        insert_after,
        attachment.is_raised_desktop,
        &monitor,
        sub_rect,
    )?;

    attachment.monitor_id = monitor.id;
    attachment.monitor_rect = (monitor.x, monitor.y, monitor.width, monitor.height);
    Ok((w, h))
}

/// Ensures the locked overlay remains positioned immediately behind desktop icons (`SHELLDLL_DefView`)
/// and above third-party wallpaper windows (e.g. Wallpaper Engine, Lively, `frame-rust`).
///
/// Returns `true` if Win32 Z-order or parent attachment had to be repaired; `false` when already optimal.
pub fn ensure_z_order_above_wallpaper(attachment: &mut DesktopAttachment, edit_mode: bool) -> bool {
    if edit_mode {
        return false;
    }

    let overlay = isize_to_hwnd(attachment.overlay_hwnd);
    let parent = isize_to_hwnd(attachment.parent_hwnd);
    unsafe {
        if !IsWindow(Some(overlay)).as_bool() {
            return false;
        }

        let parent_ok = IsWindow(Some(parent)).as_bool() && GetAncestor(overlay, GA_PARENT) == parent;
        if !parent_ok {
            if let Ok(hierarchy) = inspect_desktop_hierarchy()
                && let Ok(monitor) = resolve_target_monitor(Some(&attachment.monitor_id))
            {
                if hierarchy.is_raised_desktop {
                    let progman = isize_to_hwnd(hierarchy.progman);
                    if SetParent(overlay, Some(progman)).is_ok() {
                        let insert_after = hierarchy.shelldll_defview.map(isize_to_hwnd);
                        let _ = apply_monitor_bounds_on_parent(
                            overlay,
                            progman,
                            insert_after,
                            true,
                            &monitor,
                            None,
                        );
                        attachment.parent_hwnd = hierarchy.progman;
                        attachment.progman_hwnd = hierarchy.progman;
                        attachment.shelldll_defview = hierarchy.shelldll_defview;
                        attachment.is_raised_desktop = true;
                        attachment.monitor_id = monitor.id;
                        attachment.monitor_rect =
                            (monitor.x, monitor.y, monitor.width, monitor.height);
                        return true;
                    }
                } else if let Some(workerw_val) = hierarchy.legacy_sibling_workerw {
                    let workerw = isize_to_hwnd(workerw_val);
                    if SetParent(overlay, Some(workerw)).is_ok() {
                        let _ = apply_monitor_bounds_on_parent(
                            overlay,
                            workerw,
                            Some(HWND_TOP),
                            true,
                            &monitor,
                            None,
                        );
                        attachment.parent_hwnd = workerw_val;
                        attachment.progman_hwnd = hierarchy.progman;
                        attachment.shelldll_defview = hierarchy.shelldll_defview;
                        attachment.is_raised_desktop = false;
                        attachment.monitor_id = monitor.id;
                        attachment.monitor_rect =
                            (monitor.x, monitor.y, monitor.width, monitor.height);
                        return true;
                    }
                }
            }
            return false;
        }

        if attachment.is_raised_desktop {
            let progman = isize_to_hwnd(attachment.progman_hwnd);
            let live_defview = FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null())
                .ok()
                .filter(|h| !h.0.is_null())
                .or_else(|| attachment.shelldll_defview.map(isize_to_hwnd));

            if let Some(dv) = live_defview {
                attachment.shelldll_defview = Some(hwnd_to_isize(dv));
                let dv_prev = GetWindow(dv, GW_HWNDPREV).ok().filter(|h| !h.0.is_null());
                if dv_prev.is_some() {
                    // A wallpaper app (e.g. frame-rust / Wallpaper Engine) inserted itself above
                    // SHELLDLL_DefView at index [0]; restore desktop icons to [0] first.
                    let _ = SetWindowPos(
                        dv,
                        Some(HWND_TOP),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
                    );
                    let dv_still_covered =
                        GetWindow(dv, GW_HWNDPREV).ok().is_some_and(|h| !h.0.is_null());
                    if !dv_still_covered {
                        let _ = SetWindowPos(
                            overlay,
                            Some(dv),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOACTIVATE
                                | SWP_SHOWWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                        return true;
                    } else if GetWindow(overlay, GW_HWNDPREV)
                        .ok()
                        .is_some_and(|h| !h.0.is_null())
                    {
                        // Explorer blocked raising SHELLDLL_DefView; keep Musicrobo at top so it
                        // remains visible above the wallpaper window.
                        let _ = SetWindowPos(
                            overlay,
                            Some(HWND_TOP),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOACTIVATE
                                | SWP_SHOWWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                        return true;
                    }
                } else {
                    let prev = GetWindow(overlay, GW_HWNDPREV).ok();
                    if prev != Some(dv) || !IsWindowVisible(overlay).as_bool() {
                        let _ = SetWindowPos(
                            overlay,
                            Some(dv),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOACTIVATE
                                | SWP_SHOWWINDOW
                                | SWP_NOSENDCHANGING,
                        );
                        return true;
                    }
                }
            }
        } else {
            let prev = GetWindow(overlay, GW_HWNDPREV)
                .ok()
                .filter(|h| !h.0.is_null());
            if prev.is_some() {
                let _ = SetWindowPos(
                    overlay,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOSENDCHANGING,
                );
                return true;
            }
        }
    }
    false
}

/// Applies non-intrusive click-through flags without parenting (useful for side-by-side comparison).
pub fn apply_click_through_topmost_test(window: &Window) -> Result<(), String> {
    let hwnd = isize_to_hwnd(window_hwnd(window)?);
    unsafe {
        let mut ex_style = get_ex_style(hwnd);
        ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex_style as isize);
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
        .map_err(|e| format!("SetWindowPos failed: {e}"))?;
    }
    Ok(())
}

fn is_desktop_foreground_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "MusicroboTrayWindowClass"
    )
}

fn is_musicrobo_exe_name(exe_name: &str) -> bool {
    let base = exe_name.rsplit(['\\', '/']).next().unwrap_or(exe_name);
    matches!(
        base.to_ascii_lowercase().as_str(),
        "musicrobo.exe" | "musicrobo-studio.exe"
    )
}

fn process_exe_name_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        let base = full.rsplit(['\\', '/']).next().unwrap_or(&full);
        Some(base.to_ascii_lowercase())
    }
}

/// Returns `true` when foreground focus is on the Windows desktop/taskbar or on Musicrobo itself.
pub fn is_desktop_or_musicrobo_foreground() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return true;
        }
        if is_desktop_foreground_class(&get_class_name(fg)) {
            return true;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == std::process::id() {
            return true;
        }
        process_exe_name_for_pid(pid).is_some_and(|exe| is_musicrobo_exe_name(&exe))
    }
}

/// Returns `true` if a non-desktop foreground window covers the entire target monitor area
/// (detects both exclusive fullscreen and borderless windowed games/apps).
pub fn is_foreground_fullscreen(self_pid: u32, target_overlay_hwnd: Option<isize>) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() {
            return false;
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == self_pid {
            return false;
        }

        let class_name = get_class_name(fg);
        if matches!(
            class_name.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }

        let mut win_rect = RECT::default();
        if GetWindowRect(fg, &mut win_rect).is_err() {
            return false;
        }

        let fg_monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if let Some(overlay_val) = target_overlay_hwnd {
            let overlay_monitor =
                MonitorFromWindow(isize_to_hwnd(overlay_val), MONITOR_DEFAULTTONEAREST);
            if fg_monitor != overlay_monitor {
                return false;
            }
        }

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(fg_monitor, &mut mi).as_bool() {
            return false;
        }

        let mon = mi.rcMonitor;
        win_rect.left <= mon.left + 1
            && win_rect.top <= mon.top + 1
            && win_rect.right >= mon.right - 1
            && win_rect.bottom >= mon.bottom - 1
    }
}

/// Returns `true` if any visible, uncloaked, non-overlay window covers the entire work area
/// (`rcWork`) of the target monitor (catches both maximized apps and fullscreen windows).
pub fn is_desktop_monitor_occluded(self_pid: u32, target_overlay_hwnd: Option<isize>) -> bool {
    struct OcclusionSearch {
        self_pid: u32,
        work: RECT,
        occluded: bool,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut OcclusionSearch) };
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsIconic(hwnd) }.as_bool() {
            return BOOL(1);
        }

        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == state.self_pid {
            return BOOL(1);
        }

        let mut cloaked = 0u32;
        if unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<core::ffi::c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        }
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }

        let ex_style = get_ex_style(hwnd);
        if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0)) != 0 {
            return BOOL(1);
        }

        let class_name = get_class_name(hwnd);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "DummyDWMListenerWindow"
                | "EdgeUiInputTopWndClass"
                | "MultitaskingViewFrame"
        ) {
            return BOOL(1);
        }

        let mut rect = RECT::default();
        let got_bounds = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rect as *mut RECT).cast::<core::ffi::c_void>(),
                std::mem::size_of::<RECT>() as u32,
            )
        }
        .is_ok()
            || unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok();

        if !got_bounds {
            return BOOL(1);
        }

        let work = state.work;
        if rect.left <= work.left + 8
            && rect.top <= work.top + 8
            && rect.right >= work.right - 8
            && rect.bottom >= work.bottom - 8
        {
            state.occluded = true;
            return BOOL(0);
        }

        BOOL(1)
    }

    unsafe {
        let target_monitor = if let Some(overlay_val) = target_overlay_hwnd {
            MonitorFromWindow(isize_to_hwnd(overlay_val), MONITOR_DEFAULTTONEAREST)
        } else {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST)
        };

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(target_monitor, &mut mi).as_bool() {
            return false;
        }
        if mi.rcWork.right <= mi.rcWork.left || mi.rcWork.bottom <= mi.rcWork.top {
            return false;
        }

        let mut search = OcclusionSearch {
            self_pid,
            work: mi.rcWork,
            occluded: false,
        };
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut search as *mut OcclusionSearch as isize),
        );
        search.occluded
    }
}

/// Resolves running process IDs matching `query` (e.g. `"Spotify.exe"` or `"MSEdge"`),
/// preferring exact executable stem matches and ordering root processes (with most descendants) first.
pub fn find_pids_by_name(query: &str) -> Result<Vec<(u32, String)>, String> {
    let needle = normalize_app_id(query);
    if needle.is_empty() {
        return Ok(Vec::new());
    }

    let all_procs = snapshot_all_processes()?;
    Ok(rank_matching_processes(&all_procs, &needle))
}

/// Lists deduplicated, case-insensitive sorted executable names currently running on the system.
pub fn list_running_process_names() -> Result<Vec<String>, String> {
    use std::collections::BTreeMap;

    let all_procs = snapshot_all_processes()?;
    let mut by_lower = BTreeMap::<String, String>::new();
    for (_, _, exe) in all_procs {
        let trimmed = exe.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("System")
            || trimmed.eq_ignore_ascii_case("[System Process]")
            || trimmed.eq_ignore_ascii_case("svchost.exe")
            || trimmed.eq_ignore_ascii_case("Registry")
        {
            continue;
        }
        by_lower
            .entry(trimmed.to_ascii_lowercase())
            .or_insert_with(|| trimmed.to_string());
    }
    Ok(by_lower.into_values().collect())
}

fn snapshot_all_processes() -> Result<Vec<(u32, u32, String)>, String> {
    let mut all_procs: Vec<(u32, u32, String)> = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .map_err(|e| format!("CreateToolhelp32Snapshot failed: {e}"))?;

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let nul = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = OsString::from_wide(&entry.szExeFile[..nul])
                    .to_string_lossy()
                    .into_owned();
                all_procs.push((entry.th32ProcessID, entry.th32ParentProcessID, exe));
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snapshot);
    }
    Ok(all_procs)
}

fn rank_matching_processes(all_procs: &[(u32, u32, String)], needle: &str) -> Vec<(u32, String)> {
    use std::collections::{HashMap, HashSet};

    let exact: Vec<(u32, u32, String)> = all_procs
        .iter()
        .filter(|(_, _, exe)| normalize_app_id(exe) == needle)
        .cloned()
        .collect();

    let candidates = if !exact.is_empty() {
        exact
    } else {
        all_procs
            .iter()
            .filter(|(_, _, exe)| normalize_app_id(exe).contains(needle))
            .cloned()
            .collect()
    };

    let pid_set: HashSet<u32> = candidates.iter().map(|(pid, _, _)| *pid).collect();
    let mut child_counts: HashMap<u32, usize> = HashMap::new();
    for &(_, parent_pid, _) in &candidates {
        if pid_set.contains(&parent_pid) {
            *child_counts.entry(parent_pid).or_insert(0) += 1;
        }
    }

    let mut ranked: Vec<(bool, usize, u32, String)> = candidates
        .into_iter()
        .map(|(pid, parent_pid, exe)| {
            let is_root = !pid_set.contains(&parent_pid);
            let children = child_counts.get(&pid).copied().unwrap_or(0);
            (is_root, children, pid, exe)
        })
        .collect();

    // Roots first, then largest process tree (main browser instance), then lowest PID.
    ranked.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
    });

    ranked
        .into_iter()
        .map(|(_, _, pid, exe)| (pid, exe))
        .collect()
}

fn normalize_app_id(app_id: &str) -> String {
    let trimmed = app_id.trim();
    // Handle UWP / AUMID formats such as "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
    let base = trimmed.rsplit('!').next().unwrap_or(trimmed);
    let base = base.rsplit(['\\', '/']).next().unwrap_or(base);
    base.strip_suffix(".exe")
        .unwrap_or(base)
        .to_ascii_lowercase()
}

/// Transfers keyboard focus to the desktop edit overlay using `AttachThreadInput` so `Esc`
/// and `Ctrl+Z` reach the overlay even when activated from the system tray icon.
pub fn focus_edit_overlay(attachment: &DesktopAttachment) {
    let overlay = isize_to_hwnd(attachment.overlay_hwnd);
    unsafe {
        let cur_tid = GetCurrentThreadId();
        let fg_hwnd = GetForegroundWindow();
        let fg_tid = if !fg_hwnd.0.is_null() {
            GetWindowThreadProcessId(fg_hwnd, None)
        } else {
            0
        };
        let attached_fg =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

        let is_top_level = GetAncestor(overlay, GA_PARENT)
            != isize_to_hwnd(attachment.parent_hwnd);
        if is_top_level {
            let _ = SetForegroundWindow(overlay);
            let _ = SetFocus(Some(overlay));
        } else {
            let progman = isize_to_hwnd(attachment.progman_hwnd);
            let progman_tid = GetWindowThreadProcessId(progman, None);
            let attached_progman = progman_tid != 0
                && progman_tid != cur_tid
                && progman_tid != fg_tid
                && AttachThreadInput(cur_tid, progman_tid, true).as_bool();

            let _ = SetForegroundWindow(progman);
            let _ = SetFocus(Some(overlay));

            if attached_progman {
                let _ = AttachThreadInput(cur_tid, progman_tid, false);
            }
        }

        if attached_fg {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
}

/// Toggles Edit Mode on an attached desktop overlay.
///
/// When enabled, detaches the overlay from `Progman`/`WorkerW` into a top-level `WS_POPUP`
/// DirectComposition window so third-party live wallpapers remain visible and undisturbed
/// behind desktop icons while mouse/keyboard input reaches the overlay.
/// When disabled, restores child styles, click-through flags, and re-attaches behind
/// desktop icons.
pub fn set_edit_mode(attachment: &DesktopAttachment, enabled: bool) -> Result<(), String> {
    let overlay = isize_to_hwnd(attachment.overlay_hwnd);
    let (mx, my, mw, mh) = attachment.monitor_rect;
    unsafe {
        if enabled {
            // Detach to top-level WS_POPUP so Progman / SHELLDLL_DefView / live wallpapers
            // keep their existing composition untouched during Edit Mode.
            let _ = SetParent(overlay, None);

            let mut style = GetWindowLongPtrW(overlay, GWL_STYLE) as u32;
            style &= !(WS_CHILD.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0);
            style |= WS_POPUP.0;
            SetWindowLongPtrW(overlay, GWL_STYLE, style as isize);

            let mut ex_style = get_ex_style(overlay);
            ex_style |= WS_EX_TOOLWINDOW.0;
            ex_style &= !(WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0);
            SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style as isize);

            SetWindowPos(
                overlay,
                Some(HWND_TOP),
                mx,
                my,
                mw.max(1) as i32,
                mh.max(1) as i32,
                SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos(edit_mode=true) failed: {e}"))?;

            focus_edit_overlay(attachment);
        } else {
            let mut style = GetWindowLongPtrW(overlay, GWL_STYLE) as u32;
            style &= !WS_POPUP.0;
            style |= WS_CHILD.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0;
            SetWindowLongPtrW(overlay, GWL_STYLE, style as isize);

            let mut ex_style = get_ex_style(overlay);
            ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;
            SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style as isize);

            let parent = isize_to_hwnd(attachment.parent_hwnd);
            SetParent(overlay, Some(parent))
                .map_err(|e| format!("SetParent(overlay, desktop parent) failed: {e}"))?;

            let mut parent_rect = RECT::default();
            let _ = GetWindowRect(parent, &mut parent_rect);
            let mut origin = POINT { x: 0, y: 0 };
            let parent_origin = if ClientToScreen(parent, &mut origin).as_bool() {
                (origin.x, origin.y)
            } else {
                (parent_rect.left, parent_rect.top)
            };
            let local_x = mx - parent_origin.0;
            let local_y = my - parent_origin.1;
            let insert_after = if attachment.is_raised_desktop {
                attachment.shelldll_defview.map(isize_to_hwnd)
            } else {
                Some(HWND_TOP)
            };
            SetWindowPos(
                overlay,
                insert_after,
                local_x,
                local_y,
                mw.max(1) as i32,
                mh.max(1) as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos(edit_mode=false) failed: {e}"))?;
        }
    }
    Ok(())
}

/// Returns current local wall-clock time formatted as `HH:MM`.
pub fn local_clock_hhmm() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

/// Checks whether a window's extended style includes `WS_EX_NOREDIRECTIONBITMAP`.
pub fn has_no_redirection_bitmap(ex_style: u32) -> bool {
    (ex_style & WS_EX_NOREDIRECTIONBITMAP.0) != 0
}

fn exact_matching_pids(all_procs: &[(u32, u32, String)], process_name: &str) -> Vec<u32> {
    let target = normalize_app_id(process_name);
    if target.is_empty() {
        return Vec::new();
    }
    all_procs
        .iter()
        .filter(|(_, _, exe)| normalize_app_id(exe) == target)
        .map(|(pid, _, _)| *pid)
        .collect()
}

/// Returns `true` if a process with `pid` is currently alive.
pub fn is_process_running(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }) else {
        return false;
    };
    let alive = unsafe { WaitForSingleObject(handle, 0) } != WAIT_OBJECT_0;
    let _ = unsafe { CloseHandle(handle) };
    alive
}

/// Closes visible top-level windows belonging to `process_name` (exact stem match, e.g.
/// `"musicrobo-studio.exe"`) and terminates any remaining processes (including headless zombies)
/// if they do not exit gracefully within 500 ms.
pub fn close_windows_for_process_name(process_name: &str) -> u32 {
    use std::collections::HashSet;
    use std::time::{Duration, Instant};

    let Ok(all_procs) = snapshot_all_processes() else {
        return 0;
    };
    let mut matching_pids = exact_matching_pids(&all_procs, process_name);
    let self_pid = std::process::id();
    matching_pids.retain(|&pid| pid != self_pid);
    if matching_pids.is_empty() {
        return 0;
    }

    struct CloseSearch {
        pids: HashSet<u32>,
        posted_pids: HashSet<u32>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut CloseSearch) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if state.pids.contains(&pid)
            && unsafe { IsWindowVisible(hwnd) }.as_bool()
            && unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
        {
            state.posted_pids.insert(pid);
        }
        BOOL(1)
    }

    let pid_set: HashSet<u32> = matching_pids.iter().copied().collect();
    let mut handles = Vec::new();
    for pid in matching_pids {
        if let Ok(handle) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) } {
            handles.push((pid, handle));
        }
    }

    let mut search = CloseSearch {
        pids: pid_set,
        posted_pids: HashSet::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut search as *mut CloseSearch as isize),
        );
    }

    let deadline = Instant::now() + Duration::from_millis(500);
    let mut finished_count = 0u32;
    for (pid, handle) in handles {
        let remaining_ms = if search.posted_pids.contains(&pid) {
            deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32
        } else {
            0
        };
        let wait_res = unsafe { WaitForSingleObject(handle, remaining_ms) };
        if wait_res == WAIT_OBJECT_0 || unsafe { TerminateProcess(handle, 0) }.is_ok() {
            finished_count += 1;
        }
        let _ = unsafe { CloseHandle(handle) };
    }
    finished_count.max(search.posted_pids.len() as u32)
}

/// Returns current screen-space mouse cursor coordinates.
pub fn cursor_screen_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt) }.ok()?;
    Some((pt.x, pt.y))
}

/// Returns `true` while the primary left mouse button is physically pressed.
pub fn is_left_mouse_down() -> bool {
    let state = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16;
    (state & 0x8000) != 0
}

/// Returns `true` when `(screen_x, screen_y)` points to an unobstructed desktop surface
/// (the overlay window itself, `SysListView32`, `SHELLDLL_DefView`, `WorkerW`, or `Progman`)
/// rather than a foreground application window or taskbar.
pub fn is_desktop_clickable_at(screen_x: i32, screen_y: i32, overlay_hwnd: isize) -> bool {
    unsafe {
        let pt = POINT {
            x: screen_x,
            y: screen_y,
        };
        let hwnd = WindowFromPoint(pt);
        if hwnd.0.is_null() {
            return false;
        }
        if hwnd == isize_to_hwnd(overlay_hwnd) {
            return true;
        }
        let class = get_class_name(hwnd);
        if matches!(
            class.as_str(),
            "SysListView32" | "SHELLDLL_DefView" | "WorkerW" | "Progman"
        ) {
            return true;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if !root.0.is_null() {
            if root == isize_to_hwnd(overlay_hwnd) {
                return true;
            }
            let root_class = get_class_name(root);
            return matches!(root_class.as_str(), "WorkerW" | "Progman");
        }
        false
    }
}

/// Downsampled RGBA8 snapshot of a wallpaper window region behind the overlay.
#[derive(Debug, Clone)]
pub struct WallpaperBackdropCapture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub is_live: bool,
}

/// Result of probing wallpaper/sibling windows behind the desktop overlay.
#[derive(Debug, Clone)]
pub enum BackdropCaptureResult {
    Captured(WallpaperBackdropCapture),
    LiveWallpaperUnreadable,
    NoLiveWallpaper,
}

fn rect_covers_half(cand: &RECT, target: (i32, i32, u32, u32)) -> bool {
    let (rx, ry, rw, rh) = target;
    let cw = cand.right - cand.left;
    let ch = cand.bottom - cand.top;
    if cw <= 0 || ch <= 0 || rw == 0 || rh == 0 {
        return false;
    }
    let ov_l = rx.max(cand.left);
    let ov_t = ry.max(cand.top);
    let ov_r = (rx + rw as i32).min(cand.right);
    let ov_b = (ry + rh as i32).min(cand.bottom);
    let ov_area = ((ov_r - ov_l).max(0) as i64) * ((ov_b - ov_t).max(0) as i64);
    let target_area = (rw as i64) * (rh as i64);
    ov_area * 2 >= target_area
}

struct WallpaperCandidates {
    live: Vec<(HWND, RECT)>,
    workerw: Vec<(HWND, RECT)>,
}

/// Enumerates visible wallpaper windows strictly behind `overlay_hwnd` covering at least
/// 50% of `screen_rect`. Returns live and `WorkerW` candidates without calling
/// `PrintWindow` or touching any GDI device context.
unsafe fn find_wallpaper_candidates(
    overlay_hwnd: isize,
    screen_rect: (i32, i32, u32, u32),
) -> WallpaperCandidates {
    let mut live_candidates: Vec<(HWND, RECT)> = Vec::new();
    let mut workerw_candidates: Vec<(HWND, RECT)> = Vec::new();

    if overlay_hwnd == 0 {
        return WallpaperCandidates {
            live: live_candidates,
            workerw: workerw_candidates,
        };
    }

    unsafe {
        let overlay = isize_to_hwnd(overlay_hwnd);
        if !IsWindow(Some(overlay)).as_bool() {
            return WallpaperCandidates {
                live: live_candidates,
                workerw: workerw_candidates,
            };
        }

        let mut candidate = GetWindow(overlay, GW_HWNDNEXT).ok();
        for _ in 0..16 {
            let Some(sib) = candidate.filter(|h| !h.0.is_null()) else {
                break;
            };
            let next = GetWindow(sib, GW_HWNDNEXT).ok();

            if !IsWindowVisible(sib).as_bool() {
                candidate = next;
                continue;
            }
            let cls = get_class_name(sib);
            if matches!(cls.as_str(), "SHELLDLL_DefView" | "SysListView32") {
                candidate = next;
                continue;
            }

            let mut sib_rc = RECT::default();
            if GetWindowRect(sib, &mut sib_rc).is_err() || !rect_covers_half(&sib_rc, screen_rect) {
                candidate = next;
                continue;
            }

            if cls != "WorkerW" && cls != "Progman" {
                live_candidates.push((sib, sib_rc));
            } else {
                workerw_candidates.push((sib, sib_rc));
            }

            // Inspect visible overlapping child windows inside `WorkerW` / sibling containers
            // (e.g. Wallpaper Engine / Lively / frame-rust surfaces parented inside WorkerW).
            struct ChildCollector {
                target: (i32, i32, u32, u32),
                found: Vec<(HWND, RECT)>,
            }
            unsafe extern "system" fn collect_child(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let state = unsafe { &mut *(lparam.0 as *mut ChildCollector) };
                if state.found.len() >= 16 {
                    return BOOL(0);
                }
                if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                    return BOOL(1);
                }
                let cls = get_class_name(hwnd);
                if matches!(cls.as_str(), "SHELLDLL_DefView" | "SysListView32") {
                    return BOOL(1);
                }
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() && rect_covers_half(&rc, state.target)
                {
                    state.found.push((hwnd, rc));
                }
                BOOL(1)
            }

            let mut collector = ChildCollector {
                target: screen_rect,
                found: Vec::new(),
            };
            let _ = EnumChildWindows(
                Some(sib),
                Some(collect_child),
                LPARAM(&mut collector as *mut ChildCollector as isize),
            );
            for (ch, ch_rc) in collector.found {
                live_candidates.push((ch, ch_rc));
            }

            candidate = next;
        }
    }

    WallpaperCandidates {
        live: live_candidates,
        workerw: workerw_candidates,
    }
}

/// Cheap window-tree probe returning whether a live wallpaper surface (e.g. Wallpaper Engine,
/// Lively, or `frame-rust`) is currently covering `screen_rect` behind `overlay_hwnd`.
/// Performs zero `PrintWindow` or GDI calls.
pub fn has_live_wallpaper_behind(
    overlay_hwnd: isize,
    screen_rect: (i32, i32, u32, u32),
) -> bool {
    let (_rx, _ry, rw, rh) = screen_rect;
    if overlay_hwnd == 0 || rw == 0 || rh == 0 {
        return false;
    }
    let candidates = unsafe { find_wallpaper_candidates(overlay_hwnd, screen_rect) };
    !candidates.live.is_empty()
}

/// Captures pixels from the first visible wallpaper window strictly behind `overlay_hwnd`
/// (including nested child windows inside `WorkerW` such as Wallpaper Engine / `frame-rust`)
/// covering at least 50% of `screen_rect`, downsampled cleanly to `downsample`.
pub fn capture_wallpaper_backdrop_for_rect(
    overlay_hwnd: isize,
    screen_rect: (i32, i32, u32, u32),
    downsample: u32,
) -> BackdropCaptureResult {
    let (_rx, _ry, rw, rh) = screen_rect;
    if overlay_hwnd == 0 || rw == 0 || rh == 0 {
        return BackdropCaptureResult::NoLiveWallpaper;
    }
    let scale = downsample.max(1);
    let out_w = rw.div_ceil(scale).max(1);
    let out_h = rh.div_ceil(scale).max(1);

    unsafe {
        let candidates = find_wallpaper_candidates(overlay_hwnd, screen_rect);
        let saw_live_wallpaper = !candidates.live.is_empty();
        for (hwnd, rc) in candidates.live.into_iter().chain(candidates.workerw) {
            if let Some(rgba) =
                capture_hwnd_cropped_rgba(hwnd, &rc, screen_rect, (out_w, out_h), scale)
            {
                return BackdropCaptureResult::Captured(WallpaperBackdropCapture {
                    width: out_w,
                    height: out_h,
                    rgba,
                    is_live: saw_live_wallpaper,
                });
            }
        }

        if saw_live_wallpaper {
            BackdropCaptureResult::LiveWallpaperUnreadable
        } else {
            BackdropCaptureResult::NoLiveWallpaper
        }
    }
}

unsafe fn capture_hwnd_cropped_rgba(
    hwnd: HWND,
    sib_rc: &RECT,
    screen_rect: (i32, i32, u32, u32),
    out_size: (u32, u32),
    scale: u32,
) -> Option<Vec<u8>> {
    let (rx, ry, rw, rh) = screen_rect;
    let (out_w, out_h) = out_size;
    let win_w = (sib_rc.right - sib_rc.left).max(1);
    let win_h = (sib_rc.bottom - sib_rc.top).max(1);

    // Guard against huge virtual buffers on pathological windows.
    if win_w > 8192 || win_h > 8192 {
        return None;
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.0.is_null() {
            ReleaseDC(None, screen_dc);
            return None;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: win_w,
                biHeight: -win_h, // Top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default(); 1],
        };

        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(dib) = CreateDIBSection(
            Some(screen_dc),
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) else {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        };
        if dib.0.is_null() || bits_ptr.is_null() {
            if !dib.0.is_null() {
                let _ = DeleteObject(dib.into());
            }
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        }

        let old_obj = SelectObject(mem_dc, dib.into());
        // PW_CLIENTONLY (0x1) | PW_RENDERFULLCONTENT (0x2)
        let ok = PrintWindow(hwnd, mem_dc, PRINT_WINDOW_FLAGS(0x0000_0003)).as_bool();

        let result = if ok {
            let bgra = std::slice::from_raw_parts(
                bits_ptr as *const u8,
                (win_w as usize) * (win_h as usize) * 4,
            );
            let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
            let mut non_black = false;

            for oy in 0..out_h {
                let sy0 = (ry + (oy * scale) as i32 - sib_rc.top).clamp(0, win_h - 1);
                let sy1 = (sy0 + scale as i32).min(win_h);
                for ox in 0..out_w {
                    let sx0 = (rx + (ox * scale) as i32 - sib_rc.left).clamp(0, win_w - 1);
                    let sx1 = (sx0 + scale as i32).min(win_w);

                    let mut r_acc = 0u32;
                    let mut g_acc = 0u32;
                    let mut b_acc = 0u32;
                    let mut cnt = 0u32;

                    for py in sy0..sy1 {
                        let row_off = (py as usize) * (win_w as usize) * 4;
                        for px in sx0..sx1 {
                            let idx = row_off + (px as usize) * 4;
                            b_acc += bgra[idx] as u32;
                            g_acc += bgra[idx + 1] as u32;
                            r_acc += bgra[idx + 2] as u32;
                            cnt += 1;
                        }
                    }

                    let c = cnt.max(1);
                    let r = (r_acc / c).min(255) as u8;
                    let g = (g_acc / c).min(255) as u8;
                    let b = (b_acc / c).min(255) as u8;
                    if r != 0 || g != 0 || b != 0 {
                        non_black = true;
                    }
                    let dst = ((oy as usize) * (out_w as usize) + (ox as usize)) * 4;
                    out[dst] = r;
                    out[dst + 1] = g;
                    out[dst + 2] = b;
                    out[dst + 3] = 255;
                }
            }

            if non_black && rw > 0 && rh > 0 {
                Some(out)
            } else {
                None
            }
        } else {
            None
        };

        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        result
    }
}

/// Returns the active Windows desktop static wallpaper image path if configured and readable.
pub fn current_desktop_wallpaper_path() -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 1024];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() {
        let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let path_str = OsString::from_wide(&buf[..nul])
            .to_string_lossy()
            .into_owned();
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            let p = std::path::PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        let transcoded = std::path::PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Themes")
            .join("TranscodedWallpaper");
        if transcoded.is_file() {
            return Some(transcoded);
        }
    }
    None
}

/// Returns the Windows desktop solid background color (`COLOR_DESKTOP`) as sRGB `[r, g, b]`.
pub fn desktop_background_color_rgb() -> [u8; 3] {
    let c = unsafe { GetSysColor(COLOR_DESKTOP) };
    [
        (c & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
    ]
}

/// Returns `true` when Windows is configured to use Dark app/system theme (`AppsUseLightTheme == 0`).
pub fn system_uses_dark_theme() -> bool {
    unsafe {
        for value_name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            let mut data: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let status = RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                value_name,
                RRF_RT_REG_DWORD,
                None,
                Some((&mut data as *mut u32).cast()),
                Some(&mut size),
            );
            if status.is_ok() {
                return data == 0;
            }
        }
    }
    true
}

/// Reads the active Windows DWM accent/colorization color as normalized sRGB `[r, g, b]`.
pub fn windows_dwm_accent_color_rgb() -> Option<[f32; 3]> {
    let mut color: u32 = 0;
    let mut opaque = BOOL(0);
    unsafe { DwmGetColorizationColor(&mut color, &mut opaque) }.ok()?;
    let r = ((color >> 16) & 0xFF) as f32 / 255.0;
    let g = ((color >> 8) & 0xFF) as f32 / 255.0;
    let b = (color & 0xFF) as f32 / 255.0;
    Some([r, g, b])
}

/// Returns `true` when the `"Musicrobo"` value exists under
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn is_run_on_startup_enabled() -> bool {
    let mut size: u32 = 0;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            w!("Musicrobo"),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    status.is_ok() && size > 2
}

/// Adds or removes the `"Musicrobo"` autorun entry under
/// `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn set_run_on_startup(enabled: bool, daemon_exe: Option<&std::path::Path>) -> Result<(), String> {
    let mut hkey = HKEY::default();
    let open_status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if open_status.is_err() {
        return Err(format!(
            "Failed to open Windows Run registry key (WIN32_ERROR {})",
            open_status.0
        ));
    }

    let result = if enabled {
        match daemon_exe {
            Some(exe) => {
                let quoted = format!("\"{}\"", exe.display());
                let bytes: Vec<u8> = quoted
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(|u| u.to_le_bytes())
                    .collect();
                let status = unsafe {
                    RegSetValueExW(hkey, w!("Musicrobo"), Some(0), REG_SZ, Some(&bytes))
                };
                if status.is_ok() {
                    Ok(())
                } else {
                    Err(format!(
                        "Failed to write Musicrobo startup registry value (WIN32_ERROR {})",
                        status.0
                    ))
                }
            }
            None => Err("Cannot enable Run on startup: musicrobo-daemon.exe path not provided".to_string()),
        }
    } else {
        let status = unsafe { RegDeleteValueW(hkey, w!("Musicrobo")) };
        if status.is_ok() || status == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "Failed to remove Musicrobo startup registry value (WIN32_ERROR {})",
                status.0
            ))
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}

/// Opens an `http://` or `https://` URL in the user's default browser without spawning a console.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("Refusing to open non-HTTP(S) URL".to_string());
    }
    let wide: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
    let res = unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            w!("open"),
            windows::core::PCWSTR(wide.as_ptr()),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed (code {})", res.0 as isize))
    }
}

/// Hardware media key fallback when SMTC `Try*Async` rejects a browser or desktop player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKeyFallback {
    PlayPause,
    Next,
    Previous,
}

/// Sends a global extended media key press + release via `SendInput`.
pub fn send_media_key_fallback(key: MediaKeyFallback) {
    let vk: VIRTUAL_KEY = match key {
        MediaKeyFallback::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKeyFallback::Next => VK_MEDIA_NEXT_TRACK,
        MediaKeyFallback::Previous => VK_MEDIA_PREV_TRACK,
    };
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_EXTENDEDKEY,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        exact_matching_pids, is_desktop_foreground_class, is_musicrobo_exe_name, normalize_app_id,
        rank_matching_processes,
    };

    #[test]
    fn detects_desktop_and_musicrobo_foreground_targets() {
        for cls in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "MusicroboTrayWindowClass",
        ] {
            assert!(is_desktop_foreground_class(cls), "expected desktop class {cls}");
        }
        assert!(!is_desktop_foreground_class("Chrome_WidgetWin_1"));
        assert!(!is_desktop_foreground_class("Notepad"));

        assert!(is_musicrobo_exe_name("musicrobo.exe"));
        assert!(is_musicrobo_exe_name(r"C:\Apps\Musicrobo\Musicrobo.exe"));
        assert!(is_musicrobo_exe_name("musicrobo-studio.exe"));
        assert!(!is_musicrobo_exe_name("code.exe"));
        assert!(!is_musicrobo_exe_name("musicrobo-helper.exe"));
    }

    #[test]
    fn normalizes_win32_and_aumid_names() {
        assert_eq!(normalize_app_id("Spotify.exe"), "spotify");
        assert_eq!(
            normalize_app_id("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "spotify"
        );
        assert_eq!(normalize_app_id(r"C:\Program Files\Google\chrome.exe"), "chrome");
    }

    #[test]
    fn exact_matching_pids_ignores_substring_matches() {
        let procs = vec![
            (101, 1, "musicrobo-studio.exe".to_string()),
            (102, 1, "musicrobo-studio-helper.exe".to_string()),
            (103, 1, "musicrobo-daemon.exe".to_string()),
        ];
        assert_eq!(exact_matching_pids(&procs, "musicrobo-studio.exe"), vec![101]);
    }

    #[test]
    fn prefers_exact_stem_root_with_most_children() {
        let procs = vec![
            (14784, 1000, "msedgewebview2.exe".to_string()),
            (20000, 19840, "msedge.exe".to_string()),
            (20001, 19840, "msedge.exe".to_string()),
            (19840, 12844, "msedge.exe".to_string()),
            (5000, 12844, "msedge.exe".to_string()),
        ];
        let ranked = rank_matching_processes(&procs, "msedge");
        assert_eq!(ranked[0], (19840, "msedge.exe".to_string()));
        assert!(ranked.iter().all(|(_, exe)| exe == "msedge.exe"));
    }
}
