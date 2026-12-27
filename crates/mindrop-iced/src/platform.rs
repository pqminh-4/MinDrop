//! Native Windows platform integration for `mindrop-iced`:
//! - Single-Instance Named Mutex + IPC wake existing instance
//! - Native Win32 System Tray (`Shell_NotifyIconW`, `TaskbarCreated` recovery, Win11 dark popup menu)
//! - Launch with Windows (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\MinDrop`)
//! - 30 Hz Win32 Edge-Drag auto-wake + Global Hotkey `Alt + Shift + D` (zero hooks / zero AV false positives)
//! - Working-area DPI-aware EdgeShelf snap geometry calculation
//! - Explorer folder opener & embedded PNG/ICO icon loader

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use iced::{window, Point, Size};
use tokio::sync::mpsc;

pub const APP_ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/mindrop.png");

pub const SHELF_COLLAPSED_W: f32 = 46.0;
pub const SHELF_COLLAPSED_H: f32 = 148.0;
pub const SHELF_EXPANDED_W: f32 = 356.0;
pub const SHELF_EXPANDED_H: f32 = 516.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformCommand {
    ShowMain,
    ToggleEdgeShelf,
    WakeEdgeShelf,
    QuitApp,
}

/// Shared live configuration read by the tray and 30 Hz edge-watcher threads.
pub struct PlatformShared {
    pub shelf_enabled: AtomicBool,
    pub shelf_auto_wake: AtomicBool,
    /// `0` = right edge, `1` = left edge
    pub shelf_side_left: AtomicU8,
    pub is_vi: AtomicBool,
    pub tx: mpsc::UnboundedSender<PlatformCommand>,
}

impl PlatformShared {
    pub fn set_shelf_config(&self, enabled: bool, auto_wake: bool, side: &str) {
        self.shelf_enabled.store(enabled, Ordering::Relaxed);
        self.shelf_auto_wake.store(auto_wake, Ordering::Relaxed);
        self.shelf_side_left
            .store(if side == "left" { 1 } else { 0 }, Ordering::Relaxed);
    }

    pub fn set_language(&self, is_vi: bool) {
        self.is_vi.store(is_vi, Ordering::Relaxed);
    }

    pub fn emit(&self, cmd: PlatformCommand) {
        let _ = self.tx.send(cmd);
    }
}

static PLATFORM_RX: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<PlatformCommand>>>> =
    OnceLock::new();
static PLATFORM_SHARED: OnceLock<Arc<PlatformShared>> = OnceLock::new();
static PLATFORM_RUNTIME: OnceLock<Mutex<Option<PlatformRuntime>>> = OnceLock::new();

pub struct PlatformRuntime {
    _tray: SystemTrayRunner,
    _edge: EdgeWatcherRunner,
}

pub fn init_platform_runtime(is_vi: bool) -> Arc<PlatformShared> {
    if let Some(existing) = PLATFORM_SHARED.get() {
        return existing.clone();
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let shared = Arc::new(PlatformShared {
        shelf_enabled: AtomicBool::new(true),
        shelf_auto_wake: AtomicBool::new(true),
        shelf_side_left: AtomicU8::new(0),
        is_vi: AtomicBool::new(is_vi),
        tx,
    });
    let _ = PLATFORM_RX.set(Mutex::new(Some(rx)));
    let _ = PLATFORM_SHARED.set(shared.clone());

    let tray = SystemTrayRunner::start(shared.clone());
    let edge = EdgeWatcherRunner::start(shared.clone());
    let _ = PLATFORM_RUNTIME.set(Mutex::new(Some(PlatformRuntime {
        _tray: tray,
        _edge: edge,
    })));

    shared
}

pub fn shared_platform() -> Option<Arc<PlatformShared>> {
    PLATFORM_SHARED.get().cloned()
}

pub fn take_platform_receiver() -> Option<mpsc::UnboundedReceiver<PlatformCommand>> {
    PLATFORM_RX.get().and_then(|m| m.lock().ok()?.take())
}

/// Cleanly tears down the System Tray icon and Edge Watcher thread before process exit.
pub fn shutdown_platform_runtime() {
    if let Some(slot) = PLATFORM_RUNTIME.get() {
        if let Ok(mut guard) = slot.lock() {
            let _ = guard.take();
        }
    }
}

/// Decodes the embedded MinDrop PNG icon into an `iced::window::Icon` (64x64 RGBA8).
pub fn load_window_icon() -> Option<window::Icon> {
    let img = image::load_from_memory(APP_ICON_PNG_BYTES).ok()?;
    let resized = img.resize_exact(64, 64, image::imageops::FilterType::Lanczos3);
    let rgba = resized.to_rgba8();
    window::icon::from_rgba(rgba.into_raw(), 64, 64).ok()
}

/// Pure, DPI-aware geometry calculation for snapping `EdgeShelf` to the working area edge.
/// `work_area` is `(left, top, right, bottom)` in physical pixels; `scale` is DPI factor (`>= 1.0`).
pub fn calculate_edge_snap_rect(
    work_area: (i32, i32, i32, i32),
    scale: f32,
    side: &str,
    expanded: bool,
) -> (Point, Size) {
    let s = scale.max(1.0);
    let area_x = work_area.0 as f32 / s;
    let area_y = work_area.1 as f32 / s;
    let area_w = (work_area.2 - work_area.0).max(320) as f32 / s;
    let area_h = (work_area.3 - work_area.1).max(320) as f32 / s;

    let (w, h, gap) = if expanded {
        (SHELF_EXPANDED_W, SHELF_EXPANDED_H, 12.0)
    } else {
        (SHELF_COLLAPSED_W, SHELF_COLLAPSED_H, 6.0)
    };

    let x = if side == "left" {
        area_x + gap
    } else {
        area_x + area_w - w - gap
    };
    let y = area_y + ((area_h - h) * 0.5).max(20.0);

    (Point::new(x.round(), y.round()), Size::new(w, h))
}

/// Computes the exact logical `(Point, Size)` to snap `EdgeShelf` to the primary monitor's
/// Windows working area (above the taskbar, respecting system/window DPI scaling).
pub fn compute_shelf_snap_geometry(
    side: &str,
    expanded: bool,
    scale_override: Option<f32>,
) -> (Point, Size) {
    let (work_area, sys_scale) = query_primary_work_area_and_scale();
    let scale = scale_override.filter(|v| *v >= 0.5).unwrap_or(sys_scale);
    calculate_edge_snap_rect(work_area, scale, side, expanded)
}

/// Formats the quoted Windows Run registry command for launching MinDrop silently to tray.
pub fn format_startup_command(exe_path: &Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

/// Pure Win32 `GWL_STYLE` sanitizer for frameless windows: clears `WS_SYSMENU` (`0x0008_0000`)
/// so Windows 11 DWM never paints ghost native caption buttons (`_ [] x`) or a white caption
/// strip when `winit` refreshes window styles during Maximize / Restore / Aero Snap.
pub const fn sanitize_frameless_style(style: u32) -> u32 {
    const WS_SYSMENU_BIT: u32 = 0x0008_0000;
    style & !WS_SYSMENU_BIT
}

/// Win32 `COLORREF` (`0x00BBGGRR`) matching MinDrop's Sequoia Dark (`#101518`) or
/// Warm Porcelain Light (`#F5F7F8`) canvas for `DWMWA_CAPTION_COLOR`.
pub const fn dwm_caption_colorref(is_light: bool) -> u32 {
    if is_light {
        0x00F8_F7F5 // #F5F7F8
    } else {
        0x0018_1510 // #101518
    }
}

/// Installs the Win11 `WM_STYLECHANGING` borderless maximize guard and synchronizes DWM
/// dark/light polarity, rounded corners, and caption tint on the given Iced window.
pub fn install_win11_frameless_guard(id: window::Id, is_light: bool) -> iced::Task<()> {
    win::install_frameless_maximize_guard(id, is_light)
}

// ============================================================================
// Windows Implementation
// ============================================================================

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, BOOL, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE, HWND,
        LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };
    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleHandleW, GetProcAddress, LoadLibraryW,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
        REG_SZ,
    };
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MENU, VK_SHIFT,
    };
    use windows_sys::Win32::UI::Shell::{
        DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW, Shell_NotifyIconW,
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, AppendMenuW, ChangeWindowMessageFilterEx, CreateIconIndirect,
        CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
        DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, GetSystemMetrics,
        GetWindowLongPtrW, GetWindowThreadProcessId, KillTimer, LoadImageW, PostMessageW,
        PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, TrackPopupMenu, TranslateMessage,
        UnregisterClassW, GWL_STYLE, HICON, ICONINFO, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED,
        MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, SM_CXSMICON, SM_CYSMICON, SPI_GETWORKAREA,
        STYLESTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WM_APP, WM_CANCELMODE,
        WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NCDESTROY, WM_NULL, WM_RBUTTONUP,
        WM_SETTINGCHANGE, WM_STYLECHANGING, WM_TIMER, WNDCLASSW, WS_SYSMENU,
    };

    const MINDROP_FRAMELESS_SUBCLASS_ID: usize = 0x4D44_4647; // "MDFG"
    const DWMWA_CAPTION_COLOR_ATTR: u32 = 35;

    /// Win32 window subclass proc that permanently strips `WS_SYSMENU` from `GWL_STYLE`
    /// inside `WM_STYLECHANGING` before Windows applies style updates.
    ///
    /// `winit 0.30`'s `WindowFlags::apply_diff` reconstructs `GWL_STYLE` with `WS_SYSMENU`
    /// on maximize, restore, minimize, and Aero Snap; without this guard Windows 11 DWM
    /// flashes a white native caption strip or paints ghost native `_ [] x` buttons.
    unsafe extern "system" fn frameless_style_guard_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        uid_subclass: usize,
        _dw_ref_data: usize,
    ) -> LRESULT {
        if msg == WM_STYLECHANGING && (wparam as i32) == GWL_STYLE && lparam != 0 {
            let ss = &mut *(lparam as *mut STYLESTRUCT);
            ss.styleNew = sanitize_frameless_style(ss.styleNew);
        } else if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(frameless_style_guard_proc), uid_subclass);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    fn apply_frameless_maximize_guard_to_window(win: &dyn window::Window, is_light: bool) {
        use core::ffi::c_void;
        use window::raw_window_handle::RawWindowHandle;

        let hwnd: HWND = match win.window_handle() {
            Ok(handle) => match handle.as_raw() {
                RawWindowHandle::Win32(h) => h.hwnd.get() as *mut c_void,
                _ => return,
            },
            Err(_) => return,
        };

        unsafe {
            // 1. Idempotently attach Win32 WM_STYLECHANGING subclass guard and strip WS_SYSMENU now.
            let _ = SetWindowSubclass(
                hwnd,
                Some(frameless_style_guard_proc),
                MINDROP_FRAMELESS_SUBCLASS_ID,
                0,
            );
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            if (style & (WS_SYSMENU as isize)) != 0 {
                let sanitized = sanitize_frameless_style(style as u32) as isize;
                SetWindowLongPtrW(hwnd, GWL_STYLE, sanitized);
                let _ = SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }

            // 2. Sync Win11 DWM dark/light polarity, rounded corners, and caption color tint
            //    so maximize/snap transitions never flash a bright white native titlebar.
            let dark_val: BOOL = if is_light { 0 } else { 1 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark_val as *const BOOL as *const c_void,
                core::mem::size_of::<BOOL>() as u32,
            );
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &round as *const _ as *const c_void,
                core::mem::size_of_val(&round) as u32,
            );
            let caption_color = dwm_caption_colorref(is_light);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR_ATTR,
                &caption_color as *const u32 as *const c_void,
                core::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn install_frameless_maximize_guard(id: window::Id, is_light: bool) -> iced::Task<()> {
        window::run(id, move |win| {
            apply_frameless_maximize_guard_to_window(win, is_light);
        })
    }

    const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\MinDrop_Desktop_SingleInstance_v1";
    const TRAY_WND_CLASS: &str = "MinDropTrayHiddenWndClass";
    const RUN_REG_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE_NAME: &str = "MinDrop";

    const WM_TRAY_CALLBACK: u32 = WM_APP + 101;
    const WM_TRAY_SHUTDOWN: u32 = WM_APP + 103;
    const WM_MINDROP_SHOW_MAIN: u32 = WM_APP + 104;
    const WM_TRAY_REBUILD: u32 = WM_APP + 105;

    const TRAY_ICON_ID: u32 = 1;
    const TRAY_RETRY_TIMER_ID: usize = 11;
    const MAX_TRAY_RETRIES: u32 = 20;

    const CMD_OPEN_MAIN: usize = 1001;
    const CMD_TOGGLE_SHELF: usize = 1002;
    const CMD_QUIT: usize = 1099;

    const VK_D: i32 = 0x44;

    static GLOBAL_SHARED: Mutex<Option<Arc<PlatformShared>>> = Mutex::new(None);
    static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    static TRAY_HICON_RAW: AtomicIsize = AtomicIsize::new(0);
    static TRAY_HICON_OWNED: AtomicBool = AtomicBool::new(false);
    static TRAY_RETRY_COUNT: AtomicU32 = AtomicU32::new(0);

    fn wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    unsafe impl Send for SingleInstanceGuard {}
    unsafe impl Sync for SingleInstanceGuard {}

    impl SingleInstanceGuard {
        pub fn try_acquire(signal_existing: bool) -> Option<Self> {
            let name_w = wide_null(SINGLE_INSTANCE_MUTEX_NAME);
            unsafe {
                let handle = CreateMutexW(null(), 0, name_w.as_ptr());
                let err = GetLastError();
                if !handle.is_null() && err != ERROR_ALREADY_EXISTS {
                    return Some(Self { handle });
                }
                if !handle.is_null() {
                    CloseHandle(handle);
                }
                if err == ERROR_ALREADY_EXISTS || err == ERROR_ACCESS_DENIED {
                    if signal_existing {
                        signal_existing_instance_show_main();
                    }
                    return None;
                }
                None
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe {
                    CloseHandle(self.handle);
                }
            }
        }
    }

    fn signal_existing_instance_show_main() {
        let class_w = wide_null(TRAY_WND_CLASS);
        for attempt in 0..40 {
            unsafe {
                let hwnd = FindWindowW(class_w.as_ptr(), null());
                if !hwnd.is_null() {
                    let mut pid = 0u32;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    if PostMessageW(hwnd, WM_MINDROP_SHOW_MAIN, 0, 0) != 0 {
                        return;
                    }
                }
            }
            if attempt < 39 {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    pub fn is_startup_enabled() -> bool {
        let subkey = wide_null(RUN_REG_SUBKEY);
        let val_name = wide_null(RUN_VALUE_NAME);
        unsafe {
            let mut hkey: HKEY = null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
                return false;
            }
            let mut data_len: u32 = 0;
            let status = RegQueryValueExW(
                hkey,
                val_name.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut data_len,
            );
            RegCloseKey(hkey);
            status == 0 && data_len > 2
        }
    }

    pub fn set_startup_enabled(enabled: bool) -> Result<bool, String> {
        let subkey = wide_null(RUN_REG_SUBKEY);
        let val_name = wide_null(RUN_VALUE_NAME);
        unsafe {
            let mut hkey: HKEY = null_mut();
            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut hkey,
                null_mut(),
            );
            if status != 0 {
                return Err(format!("Cannot open Run registry key (code {status})"));
            }

            let res = if enabled {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("Cannot locate current executable: {e}"))?;
                let cmd = format_startup_command(&exe);
                let cmd_w = wide_null(&cmd);
                let byte_len = (cmd_w.len() * 2) as u32;
                let s = RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    cmd_w.as_ptr() as *const u8,
                    byte_len,
                );
                if s != 0 {
                    Err(format!("Failed writing startup registry entry (code {s})"))
                } else {
                    Ok(true)
                }
            } else {
                let s = RegDeleteValueW(hkey, val_name.as_ptr());
                // ERROR_FILE_NOT_FOUND (2) is fine when already disabled
                if s != 0 && s != 2 {
                    Err(format!("Failed deleting startup registry entry (code {s})"))
                } else {
                    Ok(false)
                }
            };

            RegCloseKey(hkey);
            res
        }
    }

    pub fn query_primary_work_area_and_scale() -> ((i32, i32, i32, i32), f32) {
        unsafe {
            let mut rc = RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            };
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut _ as *mut _, 0);
            let dpi = GetDpiForSystem();
            let scale = if dpi >= 96 { dpi as f32 / 96.0 } else { 1.0 };
            ((rc.left, rc.top, rc.right, rc.bottom), scale)
        }
    }

    pub fn open_in_explorer(path: &str) {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return;
        }
        let target = Path::new(trimmed);
        if target.is_dir() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(trimmed)
                .spawn();
        } else if target.is_file() {
            // Never execute downloaded binaries via ShellExecute("open"); safely select in Explorer instead!
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("/select,{trimmed}"))
                .spawn();
        } else if let Some(parent) = target.parent().filter(|p| p.is_dir()) {
            let _ = std::process::Command::new("explorer.exe")
                .arg(parent)
                .spawn();
        }
    }

    pub fn open_url_in_browser(url: &str) {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return;
        }
        let op = wide_null("open");
        let target = wide_null(trimmed);
        unsafe {
            ShellExecuteW(
                null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
    }

    unsafe fn enable_win32_dark_popup_menus() {
        let dll_w = wide_null("uxtheme.dll");
        let hmod = LoadLibraryW(dll_w.as_ptr());
        if hmod.is_null() {
            return;
        }
        if let Some(p_set) = GetProcAddress(hmod, 135usize as *const u8) {
            let set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32 =
                std::mem::transmute(p_set);
            let _ = set_preferred_app_mode(1); // AllowDark
        }
        if let Some(p_flush) = GetProcAddress(hmod, 136usize as *const u8) {
            let flush_menu_themes: unsafe extern "system" fn() = std::mem::transmute(p_flush);
            flush_menu_themes();
        }
    }

    unsafe fn create_hicon_from_embedded_png(size: i32) -> Option<HICON> {
        let sz = size.clamp(16, 64) as u32;
        let img = image::load_from_memory(APP_ICON_PNG_BYTES).ok()?;
        let resized = img
            .resize_exact(sz, sz, image::imageops::FilterType::Lanczos3)
            .to_rgba8();

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sz as i32,
                biHeight: -(sz as i32), // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            return None;
        }
        let mut bits: *mut core::ffi::c_void = null_mut();
        let hbm_color = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        DeleteDC(hdc);
        if hbm_color.is_null() || bits.is_null() {
            return None;
        }

        // Convert RGBA -> BGRA into DIB memory
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (sz * sz * 4) as usize);
        let src = resized.as_raw();
        let (dst_px, _) = dst.as_chunks_mut::<4>();
        let (src_px, _) = src.as_chunks::<4>();
        for (d, s) in dst_px.iter_mut().zip(src_px.iter()) {
            d[0] = s[2]; // B
            d[1] = s[1]; // G
            d[2] = s[0]; // R
            d[3] = s[3]; // A
        }

        let hbm_mask = CreateBitmap(sz as i32, sz as i32, 1, 1, null());
        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&icon_info);
        DeleteObject(hbm_color);
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }
        if hicon.is_null() {
            None
        } else {
            Some(hicon)
        }
    }

    unsafe fn load_tray_hicon() -> HICON {
        let existing = TRAY_HICON_RAW.load(Ordering::Relaxed);
        if existing != 0 {
            return existing as HICON;
        }

        let dpi = GetDpiForSystem().max(96);
        let cx = GetSystemMetricsForDpi(SM_CXSMICON, dpi).max(GetSystemMetrics(SM_CXSMICON)).clamp(16, 64);
        let cy = GetSystemMetricsForDpi(SM_CYSMICON, dpi).max(GetSystemMetrics(SM_CYSMICON)).clamp(16, 64);

        let hinstance = GetModuleHandleW(null());
        // Try embedded winresource icon ID 1 first (multi-res .ico via MAKEINTRESOURCEW(1))
        let h_res = LoadImageW(
            hinstance,
            std::ptr::without_provenance::<u16>(1),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR | LR_SHARED,
        );
        if !h_res.is_null() {
            TRAY_HICON_RAW.store(h_res as isize, Ordering::SeqCst);
            TRAY_HICON_OWNED.store(false, Ordering::SeqCst);
            return h_res as HICON;
        }

        if let Some(created) = create_hicon_from_embedded_png(cx) {
            TRAY_HICON_RAW.store(created as isize, Ordering::SeqCst);
            TRAY_HICON_OWNED.store(true, Ordering::SeqCst);
            return created;
        }

        null_mut()
    }

    unsafe fn add_tray_icon(hwnd: HWND, is_initial_add: bool) -> bool {
        let hicon = load_tray_hicon();
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        nid.uFlags = NIF_MESSAGE | NIF_TIP | if !hicon.is_null() { NIF_ICON } else { 0 };
        nid.uCallbackMessage = WM_TRAY_CALLBACK;
        nid.hIcon = hicon;

        let tip: Vec<u16> = "MinDrop — P2P File Drop & Edge Glass Shelf"
            .encode_utf16()
            .take(127)
            .collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);

        let primary =
            Shell_NotifyIconW(if is_initial_add { NIM_ADD } else { NIM_MODIFY }, &nid) != 0;
        if !primary && !is_initial_add {
            Shell_NotifyIconW(NIM_ADD, &nid) != 0
        } else {
            primary
        }
    }

    unsafe fn remove_tray_icon(hwnd: HWND) {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ICON_ID;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }

    unsafe fn show_tray_menu(hwnd: HWND, shared: &PlatformShared) {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return;
        }
        let is_vi = shared.is_vi.load(Ordering::Relaxed);
        let open_label = wide_null(if is_vi {
            "Mở MinDrop (Bảng điều khiển)"
        } else {
            "Open MinDrop Dashboard"
        });
        let shelf_label = wide_null(if is_vi {
            "Bật / Tắt Khay Kính nổi (Alt+Shift+D)"
        } else {
            "Toggle Edge Glass Shelf (Alt+Shift+D)"
        });
        let quit_label = wide_null(if is_vi {
            "Thoát MinDrop"
        } else {
            "Quit MinDrop"
        });

        AppendMenuW(hmenu, MF_STRING, CMD_OPEN_MAIN, open_label.as_ptr());
        AppendMenuW(hmenu, MF_STRING, CMD_TOGGLE_SHELF, shelf_label.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(hmenu, MF_STRING, CMD_QUIT, quit_label.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        ) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(hmenu);

        match selected {
            CMD_OPEN_MAIN => shared.emit(PlatformCommand::ShowMain),
            CMD_TOGGLE_SHELF => shared.emit(PlatformCommand::ToggleEdgeShelf),
            CMD_QUIT => shared.emit(PlatformCommand::QuitApp),
            _ => {}
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let taskbar_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
        if taskbar_msg != 0 && msg == taskbar_msg {
            PostMessageW(hwnd, WM_TRAY_REBUILD, 0, 0);
            return 0;
        }

        match msg {
            WM_TRAY_REBUILD => {
                if add_tray_icon(hwnd, true) {
                    KillTimer(hwnd, TRAY_RETRY_TIMER_ID);
                } else {
                    SetTimer(hwnd, TRAY_RETRY_TIMER_ID, 1500, None);
                }
                0
            }
            WM_TRAY_SHUTDOWN => {
                DestroyWindow(hwnd);
                0
            }
            WM_SETTINGCHANGE => {
                enable_win32_dark_popup_menus();
                0
            }
            WM_TIMER => {
                if wparam == TRAY_RETRY_TIMER_ID {
                    let count = TRAY_RETRY_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
                    if add_tray_icon(hwnd, true) || count >= MAX_TRAY_RETRIES {
                        KillTimer(hwnd, TRAY_RETRY_TIMER_ID);
                    }
                }
                0
            }
            WM_MINDROP_SHOW_MAIN => {
                if let Ok(g) = GLOBAL_SHARED.lock() {
                    if let Some(shared) = g.as_ref() {
                        shared.emit(PlatformCommand::ShowMain);
                    }
                }
                0
            }
            WM_TRAY_CALLBACK => {
                let mouse_msg = (lparam & 0xFFFF) as u32;
                let shared_opt = GLOBAL_SHARED.lock().ok().and_then(|g| g.clone());
                if let Some(shared) = shared_opt {
                    match mouse_msg {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                            shared.emit(PlatformCommand::ShowMain);
                        }
                        WM_RBUTTONUP => {
                            show_tray_menu(hwnd, &shared);
                        }
                        _ => {}
                    }
                }
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TRAY_RETRY_TIMER_ID);
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub struct SystemTrayRunner {
        hwnd_raw: Arc<AtomicIsize>,
        join_handle: Option<JoinHandle<()>>,
    }

    impl SystemTrayRunner {
        pub fn start(shared: Arc<PlatformShared>) -> Self {
            if let Ok(mut slot) = GLOBAL_SHARED.lock() {
                *slot = Some(shared);
            }

            let hwnd_raw = Arc::new(AtomicIsize::new(0));
            let hwnd_clone = hwnd_raw.clone();
            let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<()>(1);

            let join_handle = thread::Builder::new()
                .name("mindrop-system-tray".into())
                .spawn(move || unsafe {
                    let taskbar_w = wide_null("TaskbarCreated");
                    let taskbar_msg = RegisterWindowMessageW(taskbar_w.as_ptr());
                    WM_TASKBAR_CREATED.store(taskbar_msg, Ordering::SeqCst);

                    let hinstance = GetModuleHandleW(null());
                    let class_w = wide_null(TRAY_WND_CLASS);

                    let mut wc: WNDCLASSW = std::mem::zeroed();
                    wc.lpfnWndProc = Some(tray_wnd_proc);
                    wc.hInstance = hinstance;
                    wc.lpszClassName = class_w.as_ptr();
                    RegisterClassW(&wc);

                    let hwnd = CreateWindowExW(
                        0,
                        class_w.as_ptr(),
                        class_w.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        hinstance,
                        null(),
                    );
                    if hwnd.is_null() {
                        let _ = ready_tx.send(());
                        return;
                    }

                    hwnd_clone.store(hwnd as isize, Ordering::SeqCst);
                    ChangeWindowMessageFilterEx(hwnd, WM_MINDROP_SHOW_MAIN, MSGFLT_ALLOW, null_mut());
                    if taskbar_msg != 0 {
                        ChangeWindowMessageFilterEx(hwnd, taskbar_msg, MSGFLT_ALLOW, null_mut());
                    }

                    enable_win32_dark_popup_menus();
                    TRAY_RETRY_COUNT.store(0, Ordering::Relaxed);
                    if !add_tray_icon(hwnd, true) {
                        SetTimer(hwnd, TRAY_RETRY_TIMER_ID, 1500, None);
                    }
                    let _ = ready_tx.send(());

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    UnregisterClassW(class_w.as_ptr(), hinstance);
                    if TRAY_HICON_OWNED.swap(false, Ordering::SeqCst) {
                        let raw = TRAY_HICON_RAW.swap(0, Ordering::SeqCst);
                        if raw != 0 {
                            DestroyIcon(raw as HICON);
                        }
                    }
                })
                .ok();

            let _ = ready_rx.recv_timeout(Duration::from_secs(2));
            Self {
                hwnd_raw,
                join_handle,
            }
        }
    }

    impl Drop for SystemTrayRunner {
        fn drop(&mut self) {
            let raw = self.hwnd_raw.swap(0, Ordering::SeqCst);
            if raw != 0 {
                let hwnd = raw as HWND;
                unsafe {
                    PostMessageW(hwnd, WM_CANCELMODE, 0, 0);
                    PostMessageW(hwnd, WM_TRAY_SHUTDOWN, 0, 0);
                }
            }
            if let Some(h) = self.join_handle.take() {
                let _ = h.join();
            }
            if let Ok(mut slot) = GLOBAL_SHARED.lock() {
                *slot = None;
            }
        }
    }

    pub struct EdgeWatcherRunner {
        stopped: Arc<AtomicBool>,
        join_handle: Option<JoinHandle<()>>,
    }

    impl EdgeWatcherRunner {
        pub fn start(shared: Arc<PlatformShared>) -> Self {
            let stopped = Arc::new(AtomicBool::new(false));
            let stopped_clone = stopped.clone();
            let join_handle = thread::Builder::new()
                .name("mindrop-edge-watcher".into())
                .spawn(move || {
                    let mut hotkey_latch = false;
                    let mut edge_cooldown_ticks: u32 = 0;
                    let mut prev_lbutton = false;
                    let mut drag_started_outside_edge = false;

                    while !stopped_clone.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_millis(33)); // ~30 Hz

                        unsafe {
                            // 1. Poll Alt + Shift + D global hotkey (zero hooks!)
                            let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
                            let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
                            let key_d = (GetAsyncKeyState(VK_D) as u16 & 0x8000) != 0;

                            if alt && shift && key_d {
                                if !hotkey_latch {
                                    hotkey_latch = true;
                                    shared.emit(PlatformCommand::ToggleEdgeShelf);
                                }
                            } else {
                                hotkey_latch = false;
                            }

                            // 2. Poll Drag-to-Edge auto-wake (ignores scrollbar clicks originating inside the edge strip!)
                            let lbutton =
                                (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0;

                            if !lbutton {
                                prev_lbutton = false;
                                drag_started_outside_edge = false;
                                edge_cooldown_ticks = edge_cooldown_ticks.saturating_sub(1);
                                continue;
                            }

                            if edge_cooldown_ticks > 0 {
                                edge_cooldown_ticks -= 1;
                                prev_lbutton = true;
                                continue;
                            }
                            if !shared.shelf_enabled.load(Ordering::Relaxed)
                                || !shared.shelf_auto_wake.load(Ordering::Relaxed)
                            {
                                prev_lbutton = true;
                                continue;
                            }

                            let mut pt = POINT { x: 0, y: 0 };
                            if GetCursorPos(&mut pt) == 0 {
                                prev_lbutton = true;
                                continue;
                            }

                            let ((left, top, right, bottom), _) =
                                query_primary_work_area_and_scale();
                            let side_left = shared.shelf_side_left.load(Ordering::Relaxed) == 1;

                            if !prev_lbutton {
                                prev_lbutton = true;
                                // Only arm auto-wake if the drag STARTED outside the 40px scrollbar/edge margin!
                                let started_in_margin = if side_left {
                                    pt.x >= left && pt.x <= left + 40
                                } else {
                                    pt.x <= right && pt.x >= right - 40
                                };
                                drag_started_outside_edge = !started_in_margin;
                                continue;
                            }

                            if !drag_started_outside_edge {
                                continue;
                            }

                            let h = (bottom - top).max(1);
                            let top_bound = top + h / 8;
                            let bottom_bound = bottom - h / 8;
                            if pt.y < top_bound || pt.y > bottom_bound {
                                continue;
                            }

                            let near_edge = if side_left {
                                pt.x >= left && pt.x <= left + 12
                            } else {
                                pt.x <= right && pt.x >= right - 12
                            };

                            if near_edge {
                                edge_cooldown_ticks = 20; // ~660ms debounce
                                shared.emit(PlatformCommand::WakeEdgeShelf);
                            }
                        }
                    }
                })
                .ok();

            Self {
                stopped,
                join_handle,
            }
        }
    }

    impl Drop for EdgeWatcherRunner {
        fn drop(&mut self) {
            self.stopped.store(true, Ordering::SeqCst);
            if let Some(h) = self.join_handle.take() {
                let _ = h.join();
            }
        }
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;

    pub struct SingleInstanceGuard;
    impl SingleInstanceGuard {
        pub fn try_acquire(_signal_existing: bool) -> Option<Self> {
            Some(Self)
        }
    }

    pub fn is_startup_enabled() -> bool {
        false
    }

    pub fn set_startup_enabled(_enabled: bool) -> Result<bool, String> {
        Err("Windows startup registration is only available on Windows".into())
    }

    pub fn query_primary_work_area_and_scale() -> ((i32, i32, i32, i32), f32) {
        ((0, 0, 1920, 1040), 1.0)
    }

    pub fn open_in_explorer(path: &str) {
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(path).spawn();
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }

    pub fn open_url_in_browser(url: &str) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return;
        }
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(url).spawn();
        #[cfg(target_os = "linux")]
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }

    pub struct SystemTrayRunner;
    impl SystemTrayRunner {
        pub fn start(_shared: Arc<PlatformShared>) -> Self {
            Self
        }
    }

    pub struct EdgeWatcherRunner;
    impl EdgeWatcherRunner {
        pub fn start(_shared: Arc<PlatformShared>) -> Self {
            Self
        }
    }

    pub fn install_frameless_maximize_guard(_id: window::Id, _is_light: bool) -> iced::Task<()> {
        iced::Task::none()
    }
}

pub use win::{
    is_startup_enabled, open_in_explorer, open_url_in_browser, query_primary_work_area_and_scale,
    set_startup_enabled, EdgeWatcherRunner, SingleInstanceGuard, SystemTrayRunner,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_edge_snap_for_right_and_left_at_150_dpi() {
        // 2560x1400 work area at 1.5x DPI -> 1706.67 x 933.33 logical
        let (pos_r, sz_r) = calculate_edge_snap_rect((0, 0, 2560, 1400), 1.5, "right", false);
        assert_eq!(sz_r, Size::new(SHELF_COLLAPSED_W, SHELF_COLLAPSED_H));
        assert!((pos_r.x - (2560.0 / 1.5 - SHELF_COLLAPSED_W - 6.0).round()).abs() <= 1.0);

        let (pos_l, sz_l) = calculate_edge_snap_rect((0, 0, 2560, 1400), 1.5, "left", true);
        assert_eq!(sz_l, Size::new(SHELF_EXPANDED_W, SHELF_EXPANDED_H));
        assert_eq!(pos_l.x, 12.0);
        assert!(pos_l.y >= 20.0);
    }

    #[test]
    fn formats_windows_startup_command_with_minimized_flag() {
        let cmd = format_startup_command(Path::new(r"C:\Program Files\MinDrop\MinDrop.exe"));
        assert_eq!(cmd, "\"C:\\Program Files\\MinDrop\\MinDrop.exe\" --minimized");
    }

    #[test]
    fn loads_embedded_window_icon_successfully() {
        assert!(load_window_icon().is_some());
    }

    #[test]
    fn sanitizes_frameless_win32_style_and_caption_colors() {
        const WS_CAPTION: u32 = 0x00C0_0000;
        const WS_THICKFRAME: u32 = 0x0004_0000;
        const WS_SYSMENU: u32 = 0x0008_0000;
        const WS_MAXIMIZEBOX: u32 = 0x0001_0000;

        let raw = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MAXIMIZEBOX;
        let sanitized = sanitize_frameless_style(raw);
        assert_eq!(sanitized & WS_SYSMENU, 0, "WS_SYSMENU must be stripped");
        assert_ne!(sanitized & WS_CAPTION, 0, "WS_CAPTION preserved for Aero Snap");
        assert_ne!(sanitized & WS_THICKFRAME, 0, "WS_THICKFRAME preserved for resize");
        assert_ne!(sanitized & WS_MAXIMIZEBOX, 0, "WS_MAXIMIZEBOX preserved");

        assert_eq!(dwm_caption_colorref(false), 0x0018_1510);
        assert_eq!(dwm_caption_colorref(true), 0x00F8_F7F5);
    }
}
