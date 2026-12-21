//! Native Windows 11 DWM Acrylic / ClearGlass / Win10 Fallback Backdrop Engine for MinDesign v3.
//!
//! Enables real see-through frosted glass (`DWMSBT_TRANSIENTWINDOW`) or crystal-clear 0-blur glass
//! (`ClearGlass`) for `ThemeMode::VisionGlass` and `ThemeMode::VisionGlassLight`, gracefully
//! degrading when Windows Transparency Effects are disabled.

use crate::theme::StudioTheme;
use iced::{Color, Task, window};
use minstudio_tokens::ThemeMode;

/// Selectable OS backdrop blur behavior for translucent `VisionGlass` modes on Windows 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropBlurMode {
    /// Windows 11 hardware Acrylic (`DWMSBT_TRANSIENTWINDOW`) — smooth frosted see-through blur.
    #[default]
    Win11Acrylic,
    /// Crystal-clear 0-blur see-through glass (`DwmExtendFrameIntoClientArea(-1)` + `DWMSBT_NONE`):
    /// wallpaper and apps behind remain sharply visible through the adjustable translucent tint.
    ClearGlass,
}

impl BackdropBlurMode {
    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Win11Acrylic => "Win11 Acrylic (Mờ mịn)",
            Self::ClearGlass => "Xuyên rõ (0-Blur)",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Win11Acrylic => "Win11 Acrylic (Soft Blur)",
            Self::ClearGlass => "Clear Glass (0-Blur)",
        }
    }

    pub const fn toggle(self) -> Self {
        match self {
            Self::Win11Acrylic => Self::ClearGlass,
            Self::ClearGlass => Self::Win11Acrylic,
        }
    }
}

/// Runtime status of OS-level frosted glass compositing behind the Iced window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackdropStatus {
    /// Solid/opaque mode (`ObsidianAurora`, `LuminousPearl`, `OpticalLite`): DWM backdrop disabled.
    #[default]
    Disabled,
    /// True see-through frosted glass active (Win11 22H2+ `DWMSBT_TRANSIENTWINDOW` or Win10 Acrylic).
    AcrylicActive,
    /// Crystal-clear 0-blur transparent compositing active (`DwmExtendFrameIntoClientArea(-1)`).
    ClearGlassActive,
    /// Windows 11 21H2 Mica fallback active.
    MicaFallback,
    /// OS transparency disabled, unsupported platform, or DWM call declined -> safe high-opacity fallback.
    OpaqueFallback,
}

impl BackdropStatus {
    pub const fn is_translucent_active(self) -> bool {
        matches!(
            self,
            Self::AcrylicActive | Self::ClearGlassActive | Self::MicaFallback
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "Opaque Mode",
            Self::AcrylicActive => "Win11 Acrylic ON",
            Self::ClearGlassActive => "Clear Glass 0-Blur",
            Self::MicaFallback => "Win11 Mica Fallback",
            Self::OpaqueFallback => "Safe Opaque Fallback",
        }
    }
}

/// Computes the Iced application surface clear color for `.style(...)`.
/// Returns `Color::TRANSPARENT` only when the active theme is translucent AND OS compositing succeeded.
pub fn window_clear_color(theme: StudioTheme, status: BackdropStatus) -> Color {
    if theme.is_translucent && status.is_translucent_active() {
        Color::TRANSPARENT
    } else {
        theme.canvas
    }
}

/// Applies native OS window chrome with default [`BackdropBlurMode::Win11Acrylic`].
pub fn apply_window_backdrop<M: Send + 'static>(
    mode: ThemeMode,
    on_done: fn(BackdropStatus) -> M,
) -> Task<M> {
    apply_window_backdrop_with_blur(mode, BackdropBlurMode::Win11Acrylic, on_done)
}

/// Applies native OS window chrome matching `mode` and user-chosen `blur_mode`,
/// and delivers the verified [`BackdropStatus`] via `on_done`.
pub fn apply_window_backdrop_with_blur<M: Send + 'static>(
    mode: ThemeMode,
    blur_mode: BackdropBlurMode,
    on_done: fn(BackdropStatus) -> M,
) -> Task<M> {
    window::oldest().then(move |maybe_id| match maybe_id {
        Some(id) => window::run(id, move |win| {
            let status = apply_to_native_window(win, mode, blur_mode);
            on_done(status)
        }),
        None => Task::none(),
    })
}

#[cfg(target_os = "windows")]
const MINSTUDIO_FRAMELESS_SUBCLASS_ID: usize = 0x4D53_5549; // "MSUI"

/// Win32 window subclass proc that permanently strips `WS_SYSMENU` from `GWL_STYLE`
/// before Windows applies any style update (`WM_STYLECHANGING`).
///
/// `winit 0.30`'s `WindowFlags::apply_diff` unconditionally reconstructs `GWL_STYLE`
/// with `WS_CAPTION | WS_BORDER | WS_CLIPSIBLINGS | WS_SYSMENU` on maximize, restore,
/// minimize, Aero Snap, or flag changes. Without this guard, `WS_SYSMENU` comes back
/// the instant the user maximizes the window and Windows 11 DWM permanently paints
/// ghost native caption buttons (`_ [] x`) over our custom VisionOS titlebar.
#[cfg(target_os = "windows")]
unsafe extern "system" fn frameless_style_guard_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    uid_subclass: usize,
    _dw_ref_data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, STYLESTRUCT, WM_NCDESTROY, WM_STYLECHANGING, WS_SYSMENU,
    };

    if msg == WM_STYLECHANGING && (wparam as i32) == GWL_STYLE && lparam != 0 {
        let ss = unsafe { &mut *(lparam as *mut STYLESTRUCT) };
        ss.styleNew &= !WS_SYSMENU;
    } else if msg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(frameless_style_guard_proc), uid_subclass);
        }
    }

    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

#[cfg(target_os = "windows")]
fn apply_to_native_window(
    win: &dyn iced::window::Window,
    mode: ThemeMode,
    blur_mode: BackdropBlurMode,
) -> BackdropStatus {
    use core::ffi::c_void;
    use raw_window_handle::RawWindowHandle;
    use windows_sys::Win32::Foundation::{BOOL, HWND, S_OK};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::UI::Controls::MARGINS;
    use windows_sys::Win32::UI::Shell::SetWindowSubclass;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_SYSMENU,
    };

    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMWA_MICA_EFFECT_21H2: u32 = 1029;
    const DWMSBT_NONE: i32 = 1;
    const DWMSBT_TRANSIENTWINDOW: i32 = 3;

    let hwnd: HWND = match win.window_handle() {
        Ok(handle) => match handle.as_raw() {
            RawWindowHandle::Win32(h) => h.hwnd.get() as *mut c_void,
            _ => return fallback_status_for(mode),
        },
        Err(_) => return fallback_status_for(mode),
    };

    let build = windows_build_number();
    let is_dark = mode.is_dark();

    unsafe {
        // 0. Install idempotent Win32 subclass guard + strip WS_SYSMENU on frameless windows
        // so DwmExtendFrameIntoClientArea(-1) never draws ghost native caption buttons (`_ [] x`)
        // on initial paint OR after maximize / restore / Aero Snap / minimize.
        let _ = SetWindowSubclass(
            hwnd,
            Some(frameless_style_guard_proc),
            MINSTUDIO_FRAMELESS_SUBCLASS_ID,
            0,
        );
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if (style & (WS_SYSMENU as isize)) != 0 {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !(WS_SYSMENU as isize));
            let _ = SetWindowPos(
                hwnd,
                core::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }

        // 1. Immersive Dark Mode polarity (Win10 19041+ / Win11)
        if build >= 19041 {
            let dark_val: BOOL = if is_dark { 1 } else { 0 };
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark_val as *const BOOL as *const c_void,
                core::mem::size_of::<BOOL>() as u32,
            );
        }

        // 2. Crisp Windows 11 native rounded corners & shadow
        if build >= 22000 {
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &round as *const _ as *const c_void,
                core::mem::size_of_val(&round) as u32,
            );
        }

        // 3. Opaque modes disable OS backdrop cleanly
        if !mode.is_translucent() {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const c_void,
                    core::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let zero_margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return BackdropStatus::Disabled;
        }

        // 4. Respect Windows Settings -> Transparency Effects
        if !is_windows_transparency_enabled() {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const c_void,
                    core::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let zero_margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &zero_margins);
            return BackdropStatus::OpaqueFallback;
        }

        // 5b. Crystal Clear 0-Blur Glass mode: disable DWM acrylic blur while keeping per-pixel alpha compositing
        if blur_mode == BackdropBlurMode::ClearGlass {
            if build >= 22621 {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    &none as *const i32 as *const c_void,
                    core::mem::size_of::<i32>() as u32,
                );
            } else {
                let _ = apply_win10_accent(hwnd, false, is_dark);
            }
            let margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            return BackdropStatus::ClearGlassActive;
        }

        // 5. Extend DWM glass sheet across entire frameless client area for hardware Acrylic
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // 6. Windows 11 22H2+ Hardware Acrylic Backdrop
        if build >= 22621 {
            let acrylic = DWMSBT_TRANSIENTWINDOW;
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &acrylic as *const i32 as *const c_void,
                core::mem::size_of::<i32>() as u32,
            );
            if hr == S_OK {
                return BackdropStatus::AcrylicActive;
            }
        }

        // 7. Windows 10 / Win11 21H2 fallback
        if apply_win10_accent(hwnd, true, is_dark) {
            return BackdropStatus::AcrylicActive;
        }

        // 8. Windows 11 21H2 Mica fallback
        if build >= 22000 {
            let enable: BOOL = 1;
            let hr = DwmSetWindowAttribute(
                hwnd,
                DWMWA_MICA_EFFECT_21H2,
                &enable as *const BOOL as *const c_void,
                core::mem::size_of::<BOOL>() as u32,
            );
            if hr == S_OK {
                return BackdropStatus::MicaFallback;
            }
        }
    }

    BackdropStatus::OpaqueFallback
}

#[cfg(not(target_os = "windows"))]
fn apply_to_native_window(
    _win: &dyn iced::window::Window,
    mode: ThemeMode,
    _blur_mode: BackdropBlurMode,
) -> BackdropStatus {
    fallback_status_for(mode)
}

const fn fallback_status_for(mode: ThemeMode) -> BackdropStatus {
    if mode.is_translucent() {
        BackdropStatus::OpaqueFallback
    } else {
        BackdropStatus::Disabled
    }
}

#[cfg(target_os = "windows")]
unsafe fn apply_win10_accent(
    hwnd: windows_sys::Win32::Foundation::HWND,
    enable: bool,
    is_dark: bool,
) -> bool {
    use core::ffi::c_void;
    use windows_sys::Win32::Foundation::BOOL;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }

    type SetWcaFn = unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HWND,
        *mut WindowCompositionAttribData,
    ) -> BOOL;

    let user32_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let hmod = unsafe { GetModuleHandleW(user32_name.as_ptr()) };
    if hmod.is_null() {
        return false;
    }

    let proc = unsafe { GetProcAddress(hmod, c"SetWindowCompositionAttribute".as_ptr().cast()) };
    let Some(proc_fn) = proc else {
        return false;
    };
    let set_wca: SetWcaFn = unsafe { core::mem::transmute(proc_fn) };

    // Lighter 0xAABBGGRR tint so desktop/apps behind shine clearly
    let gradient_color = if is_dark { 0x36_1E_12_0E } else { 0x4E_FF_F8_F4 };
    let mut policy = AccentPolicy {
        accent_state: if enable { 4 } else { 0 },
        accent_flags: if enable { 2 } else { 0 },
        gradient_color: if enable { gradient_color } else { 0 },
        animation_id: 0,
    };

    let mut data = WindowCompositionAttribData {
        attrib: 19,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: core::mem::size_of::<AccentPolicy>(),
    };

    unsafe { set_wca(hwnd, &mut data) != 0 }
}

#[cfg(target_os = "windows")]
fn windows_build_number() -> u32 {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();

    unsafe {
        let mut hkey: HKEY = core::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return 0;
        }
        let mut buf = [0u16; 32];
        let mut byte_len = (buf.len() * 2) as u32;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            core::ptr::null(),
            core::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if status != 0 {
            return 0;
        }
        let chars = (byte_len as usize) / 2;
        let s = String::from_utf16_lossy(&buf[..chars]);
        s.trim_matches(char::from(0)).trim().parse::<u32>().unwrap_or(0)
    }
}

#[cfg(target_os = "windows")]
fn is_windows_transparency_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

    let subkey: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
    let value_name: Vec<u16> = "EnableTransparency\0".encode_utf16().collect();

    unsafe {
        let mut hkey: HKEY = core::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return true;
        }
        let mut val: u32 = 1;
        let mut byte_len = core::mem::size_of::<u32>() as u32;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            core::ptr::null(),
            core::ptr::null_mut(),
            (&mut val as *mut u32).cast(),
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if status != 0 { true } else { val != 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minstudio_tokens::AppId;

    #[test]
    fn clear_color_is_transparent_for_acrylic_and_clear_glass() {
        let t_vis = StudioTheme::with_backdrop(
            AppId::MinKey,
            ThemeMode::VisionGlass,
            None,
            BackdropStatus::AcrylicActive,
        );
        assert_eq!(
            window_clear_color(t_vis, BackdropStatus::AcrylicActive),
            Color::TRANSPARENT
        );
        assert_eq!(
            window_clear_color(t_vis, BackdropStatus::ClearGlassActive),
            Color::TRANSPARENT
        );
        assert_eq!(
            window_clear_color(t_vis, BackdropStatus::OpaqueFallback),
            t_vis.canvas
        );
    }
}
