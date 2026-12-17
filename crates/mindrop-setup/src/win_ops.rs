//! Windows installation, elevation, de-elevated launch, shortcut, startup, registry & clean self-uninstall operations for MinDrop MinSetup.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::sfx::extract_sfx_payload;

pub const PRODUCT_NAME: &str = "MinDrop";
pub const PRODUCT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ESTIMATED_SIZE_MB: u64 = 24;

#[cfg(windows)]
const UNINSTALL_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MinDrop";
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_VALUE: &str = "MinDrop";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallScope {
    CurrentUser,
    AllUsers,
}

#[derive(Debug, Clone)]
pub struct ExistingInstall {
    pub version: String,
    pub location: PathBuf,
    pub scope: InstallScope,
}

#[derive(Debug, Clone)]
pub struct InstallOptions {
    pub setup_exe: PathBuf,
    pub install_dir: PathBuf,
    pub scope: InstallScope,
    pub create_desktop_shortcut: bool,
    pub create_start_menu_shortcut: bool,
    pub start_with_windows: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SetupCliArgs {
    pub silent: bool,
    pub uninstall: bool,
    pub uninstall_from_temp: bool,
    pub elevated: bool,
    pub smoke_test: bool,
    pub scope: Option<InstallScope>,
    pub install_dir: Option<PathBuf>,
    pub create_desktop: Option<bool>,
    pub no_shortcuts: bool,
    pub start_with_windows: Option<bool>,
    pub remove_data: bool,
}

impl SetupCliArgs {
    pub fn parse(args: &[String]) -> Self {
        let mut out = Self::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--silent" | "/S" => out.silent = true,
                "--uninstall" => out.uninstall = true,
                "--uninstall-from-temp" => {
                    out.uninstall = true;
                    out.uninstall_from_temp = true;
                }
                "--elevated" => out.elevated = true,
                "--smoke-test" => out.smoke_test = true,
                "--no-shortcuts" => out.no_shortcuts = true,
                "--remove-data" => out.remove_data = true,
                "--startup" => out.start_with_windows = Some(true),
                "--scope" if i + 1 < args.len() => {
                    out.scope = Some(if args[i + 1].eq_ignore_ascii_case("machine") {
                        InstallScope::AllUsers
                    } else {
                        InstallScope::CurrentUser
                    });
                    i += 1;
                }
                "--install-dir" if i + 1 < args.len() => {
                    out.install_dir = Some(PathBuf::from(&args[i + 1]));
                    i += 1;
                }
                "--desktop" if i + 1 < args.len() => {
                    out.create_desktop = Some(args[i + 1].eq_ignore_ascii_case("true"));
                    i += 1;
                }
                "--start-with-windows" if i + 1 < args.len() => {
                    out.start_with_windows = Some(args[i + 1].eq_ignore_ascii_case("true"));
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        out
    }
}

pub fn default_install_dir(scope: InstallScope) -> PathBuf {
    match scope {
        InstallScope::AllUsers => {
            let pf = env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
            PathBuf::from(pf).join("MinDrop")
        }
        InstallScope::CurrentUser => {
            let local = env::var("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|_| dirs::data_local_dir().ok_or(()))
                .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"));
            local.join("Programs").join("MinDrop")
        }
    }
}

pub fn infer_scope_from_path(path: &Path) -> InstallScope {
    let s = path.to_string_lossy().to_ascii_lowercase();
    let pf = env::var("ProgramFiles")
        .unwrap_or_else(|_| r"C:\Program Files".to_string())
        .to_ascii_lowercase();
    let pf86 = env::var("ProgramFiles(x86)")
        .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string())
        .to_ascii_lowercase();
    if s.starts_with(&pf) || s.starts_with(&pf86) {
        InstallScope::AllUsers
    } else {
        InstallScope::CurrentUser
    }
}

pub fn resolve_self_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn sanitize_cli_dir_arg(dir: &Path) -> String {
    dir.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string()
}

#[cfg(windows)]
pub fn detect_existing_install() -> Option<ExistingInstall> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    for (root, scope) in [
        (HKEY_CURRENT_USER, InstallScope::CurrentUser),
        (HKEY_LOCAL_MACHINE, InstallScope::AllUsers),
    ] {
        let hk = RegKey::predef(root);
        if let Ok(sub) = hk.open_subkey(UNINSTALL_SUBKEY) {
            let loc: String = sub
                .get_value("InstallLocation")
                .or_else(|_| {
                    hk.open_subkey(r"Software\MinDrop")
                        .and_then(|k| k.get_value("InstallDir"))
                })
                .unwrap_or_default();
            let ver: String = sub
                .get_value("DisplayVersion")
                .unwrap_or_else(|_| "2.0.0".into());
            let p = PathBuf::from(&loc);
            if !loc.is_empty() && p.join("MinDrop.exe").is_file() {
                return Some(ExistingInstall {
                    version: ver,
                    location: p,
                    scope,
                });
            }
        }
    }
    None
}

#[cfg(not(windows))]
pub fn detect_existing_install() -> Option<ExistingInstall> {
    None
}

#[cfg(windows)]
pub fn is_running_as_admin() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
pub fn is_running_as_admin() -> bool {
    false
}

pub fn requires_elevation(scope: InstallScope, target: &Path) -> bool {
    if is_running_as_admin() {
        return false;
    }
    if scope == InstallScope::AllUsers || infer_scope_from_path(target) == InstallScope::AllUsers {
        return true;
    }
    let mut cur = target;
    while !cur.exists() {
        if let Some(p) = cur.parent() {
            if p == cur {
                break;
            }
            cur = p;
        } else {
            break;
        }
    }
    if cur.exists() {
        let probe = cur.join(".mindrop_write_probe");
        if fs::write(&probe, b"ok").is_ok() {
            let _ = fs::remove_file(&probe);
            return false;
        }
        return true;
    }
    false
}

#[cfg(windows)]
pub fn query_drive_free_text(target: &Path, vi: bool) -> String {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let mut probe = target;
    while !probe.exists() {
        if let Some(p) = probe.parent() {
            if p == probe {
                break;
            }
            probe = p;
        } else {
            break;
        }
    }
    let root = if probe.exists() {
        probe.to_string_lossy().to_string()
    } else {
        target
            .ancestors()
            .last()
            .map(|p| p.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| r"C:\".to_string())
    };

    let wide: Vec<u16> = OsStr::new(&root).encode_wide().chain(Some(0)).collect();
    let mut free_avail: u64 = 0;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    let free_str = if ok != 0 {
        if free_avail >= 1024 * 1024 * 1024 {
            format!("{:.1} GB", free_avail as f64 / (1024.0 * 1024.0 * 1024.0))
        } else {
            format!("{} MB", free_avail / (1024 * 1024))
        }
    } else {
        "—".to_string()
    };

    if vi {
        format!("Cần ~{ESTIMATED_SIZE_MB} MB  •  Còn trống {free_str}")
    } else {
        format!("Requires ~{ESTIMATED_SIZE_MB} MB  •  {free_str} free")
    }
}

#[cfg(not(windows))]
pub fn query_drive_free_text(_target: &Path, _vi: bool) -> String {
    format!("~{ESTIMATED_SIZE_MB} MB")
}

#[cfg(windows)]
fn shell_execute_runas(exe: &Path, args: &str) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let verb: Vec<u16> = OsStr::new("runas").encode_wide().chain(Some(0)).collect();
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let params: Vec<u16> = OsStr::new(args).encode_wide().chain(Some(0)).collect();

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    (res as isize) > 32
}

#[cfg(windows)]
pub fn relaunch_elevated(opts: &InstallOptions) -> bool {
    let dir_clean = sanitize_cli_dir_arg(&opts.install_dir);
    let mut args = format!(
        "--elevated --install-dir \"{}\" --scope {} --desktop {} --start-with-windows {}",
        dir_clean,
        if opts.scope == InstallScope::AllUsers {
            "machine"
        } else {
            "user"
        },
        opts.create_desktop_shortcut,
        opts.start_with_windows
    );
    if !opts.create_start_menu_shortcut {
        args.push_str(" --no-shortcuts");
    }
    shell_execute_runas(&opts.setup_exe, &args)
}

#[cfg(not(windows))]
pub fn relaunch_elevated(_opts: &InstallOptions) -> bool {
    false
}

#[cfg(windows)]
pub fn relaunch_elevated_uninstall(
    target_dir: &Path,
    scope: InstallScope,
    remove_data: bool,
    silent: bool,
) -> bool {
    let Ok(self_exe) = env::current_exe() else {
        return false;
    };
    let dir_clean = sanitize_cli_dir_arg(target_dir);
    let mut args = format!(
        "--uninstall --elevated --install-dir \"{}\" --scope {}",
        dir_clean,
        if scope == InstallScope::AllUsers {
            "machine"
        } else {
            "user"
        }
    );
    if remove_data {
        args.push_str(" --remove-data");
    }
    if silent {
        args.push_str(" --silent");
    }
    shell_execute_runas(&self_exe, &args)
}

#[cfg(not(windows))]
pub fn relaunch_elevated_uninstall(
    _target_dir: &Path,
    _scope: InstallScope,
    _remove_data: bool,
    _silent: bool,
) -> bool {
    false
}

/// Launches `exe` at Medium Integrity (non-elevated) when setup is running as Administrator
/// so Windows UIPI never blocks Explorer Drag-and-Drop into MinDrop after an All-Users install!
#[cfg(windows)]
pub fn launch_unelevated(exe: &Path, work_dir: &Path) {
    if !is_running_as_admin() {
        let _ = Command::new(exe).current_dir(work_dir).spawn();
        return;
    }

    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ASSIGN_PRIMARY,
        TOKEN_DUPLICATE, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessWithTokenW, OpenProcess, OpenProcessToken, LOGON_WITH_PROFILE,
        PROCESS_INFORMATION, PROCESS_QUERY_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

    let launched = unsafe {
        let shell_hwnd = GetShellWindow();
        if shell_hwnd.is_null() {
            false
        } else {
            let mut shell_pid = 0u32;
            GetWindowThreadProcessId(shell_hwnd, &mut shell_pid);
            let shell_proc = OpenProcess(PROCESS_QUERY_INFORMATION, 0, shell_pid);
            if shell_proc.is_null() {
                false
            } else {
                let mut shell_token: HANDLE = null_mut();
                let mut primary_token: HANDLE = null_mut();
                let ok_tok = OpenProcessToken(shell_proc, TOKEN_DUPLICATE, &mut shell_token) != 0;
                let ok_dup = ok_tok
                    && DuplicateTokenEx(
                        shell_token,
                        TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_QUERY,
                        null(),
                        SecurityImpersonation,
                        TokenPrimary,
                        &mut primary_token,
                    ) != 0;
                let ok_spawn = if ok_dup {
                    let app_w: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
                    let mut cmd_w: Vec<u16> = OsStr::new(&format!("\"{}\"", exe.display()))
                        .encode_wide()
                        .chain(Some(0))
                        .collect();
                    let dir_w: Vec<u16> =
                        work_dir.as_os_str().encode_wide().chain(Some(0)).collect();
                    let mut si: STARTUPINFOW = std::mem::zeroed();
                    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
                    let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
                    let created = CreateProcessWithTokenW(
                        primary_token,
                        LOGON_WITH_PROFILE,
                        app_w.as_ptr(),
                        cmd_w.as_mut_ptr(),
                        0,
                        null(),
                        dir_w.as_ptr(),
                        &si,
                        &mut pi,
                    ) != 0;
                    if created {
                        if !pi.hThread.is_null() {
                            CloseHandle(pi.hThread);
                        }
                        if !pi.hProcess.is_null() {
                            CloseHandle(pi.hProcess);
                        }
                    }
                    created
                } else {
                    false
                };
                if !primary_token.is_null() {
                    CloseHandle(primary_token);
                }
                if !shell_token.is_null() {
                    CloseHandle(shell_token);
                }
                CloseHandle(shell_proc);
                ok_spawn
            }
        }
    };

    if !launched {
        let _ = Command::new(exe).current_dir(work_dir).spawn();
    }
}

#[cfg(not(windows))]
pub fn launch_unelevated(exe: &Path, work_dir: &Path) {
    let _ = Command::new(exe).current_dir(work_dir).spawn();
}

pub fn try_spawn_temp_uninstaller(
    target_dir: &Path,
    scope: InstallScope,
    remove_data: bool,
    silent: bool,
) -> Result<bool, String> {
    let self_dir = resolve_self_dir();
    let same = fs::canonicalize(&self_dir)
        .ok()
        .zip(fs::canonicalize(target_dir).ok())
        .map(|(a, b)| a == b)
        .unwrap_or_else(|| {
            self_dir
                .to_string_lossy()
                .eq_ignore_ascii_case(&target_dir.to_string_lossy())
        });
    if !same {
        return Ok(false);
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(1);
    let temp_dir = env::temp_dir().join(format!("MinDrop-Uninstall-{stamp}"));
    fs::create_dir_all(&temp_dir).map_err(|e| format!("Failed creating temp dir: {e}"))?;

    let self_exe = env::current_exe().map_err(|e| e.to_string())?;
    let temp_exe = temp_dir.join("MinDrop-Uninstall.exe");
    fs::copy(&self_exe, &temp_exe)
        .map_err(|e| format!("Failed copying uninstaller to temp: {e}"))?;

    let mut args = vec![
        "--uninstall-from-temp".to_string(),
        "--install-dir".to_string(),
        sanitize_cli_dir_arg(target_dir),
        "--scope".to_string(),
        if scope == InstallScope::AllUsers {
            "machine".to_string()
        } else {
            "user".to_string()
        },
    ];
    if remove_data {
        args.push("--remove-data".to_string());
    }
    if silent {
        args.push("--silent".to_string());
    }

    Command::new(&temp_exe)
        .args(&args)
        .spawn()
        .map_err(|e| format!("Failed spawning temp uninstaller: {e}"))?;
    Ok(true)
}

pub fn schedule_temp_self_cleanup() {
    let self_dir = resolve_self_dir();
    let name = self_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if !name.starts_with("MinDrop-Uninstall-") {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd.exe")
            .args([
                "/c",
                &format!(
                    "ping 127.0.0.1 -n 3 > nul & rmdir /s /q \"{}\"",
                    self_dir.display()
                ),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
}

pub fn run_install_blocking(opts: &InstallOptions) -> Result<u64, String> {
    run_install_blocking_with_progress(opts, |_, _| {})
}

pub fn run_install_blocking_with_progress<F>(
    opts: &InstallOptions,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(f32, String),
{
    on_progress(0.03, "stop_running".into());
    close_running_mindrop();

    let report = extract_sfx_payload(&opts.setup_exe, &opts.install_dir, |p, stage| {
        on_progress(p, stage);
    })?;

    let main_exe = opts.install_dir.join("MinDrop.exe");
    if !main_exe.is_file() {
        return Err(format!("Xác thực thất bại: thiếu {}", main_exe.display()));
    }

    on_progress(0.94, "register".into());
    #[cfg(windows)]
    register_windows_integrations(opts, report.total_uncompressed_bytes)?;

    on_progress(1.0, "done".into());
    Ok(report.total_uncompressed_bytes)
}

pub fn run_uninstall_blocking(
    install_dir: &Path,
    scope: InstallScope,
    remove_user_data: bool,
) -> Result<(), String> {
    close_running_mindrop();

    #[cfg(windows)]
    unregister_windows_integrations(scope)?;

    if install_dir.exists() {
        let mut last_err: Option<std::io::Error> = None;
        for _ in 0..8 {
            match fs::remove_dir_all(install_dir) {
                Ok(()) => {
                    last_err = None;
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
        if install_dir.exists() {
            let detail = last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "Directory still present".into());
            return Err(format!(
                "Không thể xóa hoàn toàn thư mục {}: {detail}",
                install_dir.display()
            ));
        }
    }

    if remove_user_data {
        if let Some(data_dir) = dirs::data_dir() {
            let app_data = data_dir.join("MinDrop");
            if app_data.exists() {
                let _ = fs::remove_dir_all(app_data);
            }
        }
    }

    Ok(())
}

fn close_running_mindrop() {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        for name in ["MinDrop.exe", "mindrop.exe"] {
            let _ = Command::new("taskkill")
                .args(["/IM", name, "/F", "/T"])
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
        thread::sleep(Duration::from_millis(300));
    }
}

#[cfg(windows)]
fn create_lnk(shortcut_path: &Path, target_exe: &Path, work_dir: &Path) -> Result<(), String> {
    if let Some(parent) = shortcut_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut sl =
        mslnk::ShellLink::new(target_exe).map_err(|e| format!("Failed creating ShellLink: {e}"))?;
    sl.set_working_dir(Some(work_dir.to_string_lossy().to_string()));
    sl.set_icon_location(Some(target_exe.to_string_lossy().to_string()));
    sl.set_name(Some(
        "MinDrop — Pure Rust P2P File Drop & Edge Glass Shelf".to_string(),
    ));
    sl.create_lnk(shortcut_path)
        .map_err(|e| format!("Failed saving shortcut {}: {e}", shortcut_path.display()))
}

#[cfg(windows)]
fn register_windows_integrations(opts: &InstallOptions, total_bytes: u64) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let exe = opts.install_dir.join("MinDrop.exe");
    let uninst = opts.install_dir.join("Uninstall.exe");
    let exe_str = exe.to_string_lossy().to_string();
    let uninst_str = uninst.to_string_lossy().to_string();

    let root = RegKey::predef(if opts.scope == InstallScope::AllUsers {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    });

    // 1. Start Menu shortcuts
    if opts.create_start_menu_shortcut {
        let start_root = if opts.scope == InstallScope::AllUsers {
            PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()))
                .join(r"Microsoft\Windows\Start Menu\Programs")
        } else {
            PathBuf::from(env::var("APPDATA").unwrap_or_default())
                .join(r"Microsoft\Windows\Start Menu\Programs")
        };
        let menu_dir = start_root.join(PRODUCT_NAME);
        let _ = create_lnk(&menu_dir.join("MinDrop.lnk"), &exe, &opts.install_dir);
    }

    // 2. Desktop shortcut
    if opts.create_desktop_shortcut {
        let desktop = if opts.scope == InstallScope::AllUsers {
            PathBuf::from(env::var("PUBLIC").unwrap_or_else(|_| r"C:\Users\Public".into()))
                .join("Desktop")
        } else {
            dirs::desktop_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\Desktop"))
        };
        let _ = create_lnk(&desktop.join("MinDrop.lnk"), &exe, &opts.install_dir);
    }

    // 3. Apps & Features Uninstall entry
    if let Ok((key, _)) = root.create_subkey(UNINSTALL_SUBKEY) {
        let _ = key.set_value("DisplayName", &format!("{PRODUCT_NAME} {PRODUCT_VERSION}"));
        let _ = key.set_value("DisplayVersion", &PRODUCT_VERSION);
        let _ = key.set_value("Publisher", &"MinStudio · Quốc Minh");
        let _ = key.set_value("DisplayIcon", &format!("\"{exe_str}\",0"));
        let _ = key.set_value(
            "InstallLocation",
            &opts.install_dir.to_string_lossy().to_string(),
        );
        let _ = key.set_value("EstimatedSize", &((total_bytes / 1024).max(1024) as u32));
        let _ = key.set_value("NoModify", &1u32);
        let _ = key.set_value("NoRepair", &1u32);
        let _ = key.set_value("UninstallString", &format!("\"{uninst_str}\" --uninstall"));
        let _ = key.set_value(
            "QuietUninstallString",
            &format!("\"{uninst_str}\" --uninstall --silent"),
        );
    }
    if let Ok((key, _)) = root.create_subkey(r"Software\MinDrop") {
        let _ = key.set_value(
            "InstallDir",
            &opts.install_dir.to_string_lossy().to_string(),
        );
    }

    // 4. Optional Start with Windows (HKCU Run)
    if opts.start_with_windows {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok((run_key, _)) = hkcu.create_subkey(RUN_SUBKEY) {
            let _ = run_key.set_value(RUN_VALUE, &format!("\"{exe_str}\" --minimized"));
        }
    }

    Ok(())
}

#[cfg(windows)]
fn unregister_windows_integrations(scope: InstallScope) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE};
    use winreg::RegKey;

    let desktop = if scope == InstallScope::AllUsers {
        PathBuf::from(env::var("PUBLIC").unwrap_or_else(|_| r"C:\Users\Public".into()))
            .join("Desktop")
    } else {
        dirs::desktop_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Public\Desktop"))
    };
    let _ = fs::remove_file(desktop.join("MinDrop.lnk"));

    let start_root = if scope == InstallScope::AllUsers {
        PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()))
            .join(r"Microsoft\Windows\Start Menu\Programs")
    } else {
        PathBuf::from(env::var("APPDATA").unwrap_or_default())
            .join(r"Microsoft\Windows\Start Menu\Programs")
    };
    let _ = fs::remove_dir_all(start_root.join(PRODUCT_NAME));

    let root = RegKey::predef(if scope == InstallScope::AllUsers {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    });
    if let Err(e) = root.delete_subkey_all(UNINSTALL_SUBKEY) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Err(format!(
                "Không thể xóa mục đăng ký Windows (cần quyền Administrator): {e}"
            ));
        }
    }
    let _ = root.delete_subkey_all(r"Software\MinDrop");

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run_key) = hkcu.open_subkey_with_flags(RUN_SUBKEY, KEY_WRITE) {
        let _ = run_key.delete_value(RUN_VALUE);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_arguments_for_silent_upgrade_and_uninstall() {
        let args: Vec<String> = [
            "--silent",
            "--install-dir",
            r"D:\Apps\MinDrop",
            "--scope",
            "machine",
            "--desktop",
            "false",
            "--startup",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let parsed = SetupCliArgs::parse(&args);
        assert!(parsed.silent);
        assert_eq!(parsed.scope, Some(InstallScope::AllUsers));
        assert_eq!(parsed.install_dir, Some(PathBuf::from(r"D:\Apps\MinDrop")));
        assert_eq!(parsed.create_desktop, Some(false));
        assert_eq!(parsed.start_with_windows, Some(true));
        assert_eq!(
            sanitize_cli_dir_arg(Path::new(r"C:\Program Files\MinDrop\")),
            r"C:\Program Files\MinDrop"
        );
    }
}
