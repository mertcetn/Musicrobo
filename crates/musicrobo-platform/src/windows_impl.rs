use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::core::BOOL;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowExW, FindWindowW, GWL_EXSTYLE, GetClassNameW,
    GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOP, IsWindowVisible, SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageTimeoutW, SetForegroundWindow, SetParent,
    SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::{PCWSTR, w};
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

/// Active desktop attachment state for toggling edit mode or detaching cleanly.
#[derive(Debug, Clone)]
pub struct DesktopAttachment {
    pub overlay_hwnd: isize,
    pub progman_hwnd: isize,
    pub shelldll_defview: Option<isize>,
    pub is_raised_desktop: bool,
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

/// Attaches a transparent overlay window behind desktop icons (`SHELLDLL_DefView`)
/// and above the user's existing desktop wallpaper (`WorkerW`).
pub fn attach_behind_desktop_icons(
    window: &Window,
    use_layered_style: bool,
) -> Result<DesktopAttachment, String> {
    let overlay_val = window_hwnd(window)?;
    let overlay = isize_to_hwnd(overlay_val);
    let hierarchy = inspect_desktop_hierarchy()?;
    let progman = isize_to_hwnd(hierarchy.progman);

    unsafe {
        let mut ex_style = get_ex_style(overlay);
        ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;
        if use_layered_style {
            ex_style |= WS_EX_LAYERED.0;
        }
        SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style as isize);

        if hierarchy.is_raised_desktop {
            SetParent(overlay, Some(progman))
                .map_err(|e| format!("SetParent(overlay, Progman) failed: {e}"))?;

            let mut client = RECT::default();
            GetClientRect(progman, &mut client)
                .map_err(|e| format!("GetClientRect(Progman) failed: {e}"))?;
            let width = (client.right - client.left).max(1);
            let height = (client.bottom - client.top).max(1);

            let insert_after = hierarchy.shelldll_defview.map(isize_to_hwnd);
            SetWindowPos(
                overlay,
                insert_after,
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos inside Progman failed: {e}"))?;
        } else if let Some(workerw_val) = hierarchy.legacy_sibling_workerw {
            let workerw = isize_to_hwnd(workerw_val);
            SetParent(overlay, Some(workerw))
                .map_err(|e| format!("SetParent(overlay, WorkerW) failed: {e}"))?;

            let mut client = RECT::default();
            GetClientRect(workerw, &mut client)
                .map_err(|e| format!("GetClientRect(WorkerW) failed: {e}"))?;
            let width = (client.right - client.left).max(1);
            let height = (client.bottom - client.top).max(1);

            SetWindowPos(
                overlay,
                None,
                0,
                0,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos inside WorkerW failed: {e}"))?;
        } else {
            return Err("Could not find SHELLDLL_DefView or WorkerW target".to_string());
        }
    }

    Ok(DesktopAttachment {
        overlay_hwnd: overlay_val,
        progman_hwnd: hierarchy.progman,
        shelldll_defview: hierarchy.shelldll_defview,
        is_raised_desktop: hierarchy.is_raised_desktop,
    })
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

/// Returns `true` if a non-desktop foreground window covers the entire monitor area
/// (detects both exclusive fullscreen and borderless windowed games/apps).
pub fn is_foreground_fullscreen(self_pid: u32) -> bool {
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

        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return false;
        }

        let mon = mi.rcMonitor;
        win_rect.left <= mon.left + 1
            && win_rect.top <= mon.top + 1
            && win_rect.right >= mon.right - 1
            && win_rect.bottom >= mon.bottom - 1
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

/// Toggles Edit Mode on an attached desktop overlay.
///
/// When enabled, removes `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` and temporarily lifts the
/// overlay above `SHELLDLL_DefView` so mouse drag/resize/button events reach the window.
/// When disabled, restores click-through flags and returns behind desktop icons.
pub fn set_edit_mode(attachment: &DesktopAttachment, enabled: bool) -> Result<(), String> {
    let overlay = isize_to_hwnd(attachment.overlay_hwnd);
    unsafe {
        let mut ex_style = get_ex_style(overlay);
        ex_style |= WS_EX_TOOLWINDOW.0;
        if enabled {
            ex_style &= !(WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0);
        } else {
            ex_style |= WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0;
        }
        SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style as isize);

        if attachment.is_raised_desktop {
            let insert_after = if enabled {
                Some(HWND_TOP)
            } else {
                attachment.shelldll_defview.map(isize_to_hwnd)
            };
            let flags = if enabled {
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_FRAMECHANGED
            } else {
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED
            };
            SetWindowPos(overlay, insert_after, 0, 0, 0, 0, flags)
                .map_err(|e| format!("SetWindowPos(edit_mode={enabled}) failed: {e}"))?;
            if enabled {
                let _ = SetForegroundWindow(overlay);
            }
        } else {
            SetWindowPos(
                overlay,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )
            .map_err(|e| format!("SetWindowPos(edit_mode={enabled}) failed: {e}"))?;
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

#[cfg(test)]
mod tests {
    use super::{normalize_app_id, rank_matching_processes};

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
