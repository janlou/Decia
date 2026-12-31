use std::fs;
use axum::Json;

use std::sync::OnceLock;

pub const BIND_ADDR: &str = "127.0.0.1:8787";

static WSL_STATUS_CACHE: OnceLock<(bool, Option<String>)> = OnceLock::new();

#[inline]
#[allow(unused_mut)]
pub fn create_hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd
}

pub fn linux_distro() -> Option<String> {
    fs::read_to_string("/etc/os-release").ok().and_then(|t| {
        t.lines()
            .find(|l| l.starts_with("NAME="))
            .map(|l| l.trim_start_matches("NAME=").trim_matches('"').to_string())
    })
}

pub fn utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .filter(|c| c.len() == 2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units).replace('\u{0}', "").replace('\r', "")
}

pub fn is_inside_wsl() -> bool {
    let os = std::env::consts::OS;
    if os == "linux" {
        fs::read_to_string("/proc/version")
            .map(|s| s.to_lowercase().contains("microsoft"))
            .unwrap_or(false)
    } else {
        false
    }
}

pub fn rewrite_windows_path_to_wsl(win_path: &str) -> String {
    let p = win_path.trim().trim_matches('"').trim_matches('\'').trim();
    let chars: Vec<char> = p.chars().collect();
    if chars.len() >= 2 && chars[0].is_ascii_alphabetic() && chars[1] == ':' {
        let drive = chars[0].to_ascii_lowercase();
        let rest: String = chars[2..].iter().collect();
        let norm = rest.replace('\\', "/");
        let clean = norm.trim_start_matches('/');
        format!("/mnt/{}/{}", drive, clean)
    } else {
        p.to_string()
    }
}

pub fn rewrite_windows_paths_to_wsl(text: &str) -> String {
    if !is_inside_wsl() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_alphabetic()
            && i + 2 < chars.len()
            && chars[i + 1] == ':'
            && (chars[i + 2] == '\\' || chars[i + 2] == '/')
            && (i == 0 || chars[i - 1].is_whitespace() || "\"'`([{<«".contains(chars[i - 1]))
        {
            let drive = chars[i].to_ascii_lowercase();
            i += 2; // skip drive and ':'
            let mut path_buf = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c.is_whitespace() || "\"'`)]}>»;,?".contains(c) {
                    break;
                }
                path_buf.push(c);
                i += 1;
            }
            let norm = path_buf.replace('\\', "/");
            let clean = norm.trim_start_matches('/');
            out.push_str(&format!("/mnt/{}/{}", drive, clean));
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

pub fn wsl_status() -> (bool, Option<String>) {
    WSL_STATUS_CACHE.get_or_init(|| {
        #[cfg(windows)]
        {
            let mut cmd = create_hidden_command("wsl");
            cmd.args(["-l", "-q"]);
            match cmd.output() {
                Ok(out) => {
                    let distro = if out.status.success() {
                        utf16le(&out.stdout)
                            .lines()
                            .map(|l| l.trim())
                            .find(|l| !l.is_empty())
                            .map(String::from)
                    } else {
                        None
                    };
                    (true, distro)
                }
                Err(_) => (false, None),
            }
        }
        #[cfg(not(windows))]
        {
            (false, None)
        }
    }).clone()
}

pub async fn get_platform() -> Json<serde_json::Value> {
    let os = std::env::consts::OS;
    let os_label = match os {
        "windows" => "Windows",
        "linux" => "Linux",
        "macos" => "macOS",
        _ => "Other",
    };
    // Resolve data_dir and projects_dir to absolute clean paths
    let raw_data = crate::storage::data_dir();
    let abs_data = if raw_data == std::path::Path::new(".") || raw_data.is_relative() {
        std::env::current_dir().map(|c| c.join(&raw_data)).unwrap_or(raw_data)
    } else {
        raw_data
    };
    let mut data_dir_str = std::fs::canonicalize(&abs_data)
        .unwrap_or(abs_data)
        .to_string_lossy()
        .into_owned();
    if let Some(stripped) = data_dir_str.strip_prefix(r"\\?\") {
        data_dir_str = stripped.to_string();
    }

    let raw_proj = crate::projects::projects_dir();
    let abs_proj = if raw_proj.is_relative() {
        std::env::current_dir().map(|c| c.join(&raw_proj)).unwrap_or(raw_proj)
    } else {
        raw_proj
    };
    let mut proj_dir_str = std::fs::canonicalize(&abs_proj)
        .unwrap_or(abs_proj)
        .to_string_lossy()
        .into_owned();
    if let Some(stripped) = proj_dir_str.strip_prefix(r"\\?\") {
        proj_dir_str = stripped.to_string();
    }

    // This agent serves its UI over HTTP (axum) — runtime = web
    let mut v = serde_json::json!({
        "os": os,
        "os_label": os_label,
        "runtime": "web",
        "host": "127.0.0.1",
        "port": 8787,
        "url": format!("http://{}", BIND_ADDR),
        "data_dir": data_dir_str,
        "projects_dir": proj_dir_str,
        "can_open_dir": false
    });
    if os == "windows" || os == "macos" {
        v["can_open_dir"] = serde_json::json!(true);
    }
    if os == "windows" {
        let (installed, distro) = wsl_status();
        v["wsl"] = serde_json::json!({ "installed": installed, "distro": distro });
    } else if os == "linux" {
        let in_wsl = is_inside_wsl();
        let has_gui = in_wsl || std::env::var("DISPLAY").is_ok() || std::env::var("WAYLAND_DISPLAY").is_ok();
        v["in_wsl"] = serde_json::json!(in_wsl);
        v["distro"] = serde_json::json!(linux_distro());
        v["can_open_dir"] = serde_json::json!(has_gui);
    }
    Json(v)
}

pub fn open_directory_in_explorer(dir: &std::path::Path) -> Json<serde_json::Value> {
    let os = std::env::consts::OS;
    let _ = fs::create_dir_all(dir);
    let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());

    if os == "windows" {
        match std::process::Command::new("explorer.exe").arg(&canonical).spawn() {
            Ok(_) => Json(serde_json::json!({ "ok": true, "path": canonical.to_string_lossy() })),
            Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
        }
    } else if os == "linux" {
        let in_wsl = is_inside_wsl();

        if in_wsl {
            let win_path = match std::process::Command::new("wslpath")
                .args(["-w", &canonical.to_string_lossy()])
                .output()
            {
                Ok(out) if out.status.success() => {
                    String::from_utf8_lossy(&out.stdout).trim().to_string()
                }
                _ => canonical.to_string_lossy().to_string(),
            };

            let spawned = std::process::Command::new("explorer.exe")
                .arg(&win_path)
                .spawn()
                .or_else(|_| {
                    std::process::Command::new("/mnt/c/Windows/explorer.exe")
                        .arg(&win_path)
                        .spawn()
                });

            match spawned {
                Ok(_) => Json(serde_json::json!({ "ok": true, "path": win_path, "wsl": true })),
                Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            }
        } else {
            let has_gui = std::env::var("DISPLAY").is_ok() || std::env::var("WAYLAND_DISPLAY").is_ok();
            if !has_gui {
                return Json(serde_json::json!({
                    "ok": false,
                    "error": "Opening directory is not supported in a headless terminal environment (no GUI display)."
                }));
            }
            match std::process::Command::new("xdg-open").arg(&canonical).spawn() {
                Ok(_) => Json(serde_json::json!({ "ok": true, "path": canonical.to_string_lossy() })),
                Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            }
        }
    } else if os == "macos" {
        match std::process::Command::new("open").arg(&canonical).spawn() {
            Ok(_) => Json(serde_json::json!({ "ok": true, "path": canonical.to_string_lossy() })),
            Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
        }
    } else {
        Json(serde_json::json!({ "ok": false, "error": "Unsupported platform" }))
    }
}

pub fn open_file_in_explorer(path: &std::path::Path) -> Json<serde_json::Value> {
    let os = std::env::consts::OS;
    let target_path = if path.exists() {
        path.to_path_buf()
    } else {
        let mut found = None;
        for ancestor in path.ancestors() {
            if ancestor != path && ancestor.exists() {
                found = Some(ancestor.to_path_buf());
                break;
            }
        }
        found.unwrap_or_else(|| path.to_path_buf())
    };
    let canonical = fs::canonicalize(&target_path).unwrap_or_else(|_| target_path.clone());
    let is_dir = canonical.is_dir();

    if os == "windows" {
        let mut path_str = canonical.to_string_lossy().to_string();
        if path_str.starts_with(r"\\?\") {
            path_str = path_str[4..].to_string();
        }
        path_str = path_str.replace('/', "\\");
        let mut cmd = std::process::Command::new("explorer.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            if is_dir {
                cmd.arg(&path_str);
            } else {
                cmd.raw_arg(format!("/select,\"{}\"", path_str));
            }
        }
        #[cfg(not(windows))]
        {
            if is_dir {
                cmd.arg(&path_str);
            } else {
                cmd.arg(format!("/select,{}", path_str));
            }
        }
        match cmd.spawn() {
            Ok(_) => Json(serde_json::json!({ "ok": true, "path": path_str })),
            Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
        }
    } else if os == "linux" {
        let in_wsl = is_inside_wsl();
        if in_wsl {
            let win_path = match std::process::Command::new("wslpath")
                .args(["-w", &canonical.to_string_lossy()])
                .output()
            {
                Ok(out) if out.status.success() => {
                    let mut s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if s.starts_with(r"\\?\") {
                        s = s[4..].to_string();
                    }
                    s
                }
                _ => {
                    let mut s = canonical.to_string_lossy().to_string();
                    if s.starts_with(r"\\?\") {
                        s = s[4..].to_string();
                    }
                    s
                }
            };

            let mut cmd = std::process::Command::new("explorer.exe");
            if is_dir {
                cmd.arg(&win_path);
            } else {
                cmd.arg(format!("/select,{}", win_path));
            }
            let spawned = cmd.spawn().or_else(|_| {
                let mut fallback = std::process::Command::new("/mnt/c/Windows/explorer.exe");
                if is_dir {
                    fallback.arg(&win_path);
                } else {
                    fallback.arg(format!("/select,{}", win_path));
                }
                fallback.spawn()
            });

            match spawned {
                Ok(_) => Json(serde_json::json!({ "ok": true, "path": win_path, "wsl": true })),
                Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            }
        } else {
            let target = if is_dir { &canonical } else { canonical.parent().unwrap_or(&canonical) };
            match std::process::Command::new("xdg-open").arg(target).spawn() {
                Ok(_) => Json(serde_json::json!({ "ok": true, "path": canonical.to_string_lossy() })),
                Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            }
        }
    } else if os == "macos" {
        let mut cmd = std::process::Command::new("open");
        if !is_dir {
            cmd.arg("-R");
        }
        cmd.arg(&canonical);
        match cmd.spawn() {
            Ok(_) => Json(serde_json::json!({ "ok": true, "path": canonical.to_string_lossy() })),
            Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
        }
    } else {
        Json(serde_json::json!({ "ok": false, "error": "Unsupported platform" }))
    }
}

#[derive(serde::Deserialize)]
pub struct OpenFileReq {
    pub path: String,
    pub session_id: Option<String>,
}

pub async fn open_file_in_explorer_handler(
    Json(payload): Json<OpenFileReq>,
) -> Json<serde_json::Value> {
    let raw = payload.path.trim();
    if raw.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Path cannot be empty" }));
    }

    let normalized_raw = if cfg!(windows) && raw.starts_with("/mnt/") && raw.len() >= 7 {
        let b = raw.as_bytes();
        if b[5].is_ascii_alphabetic() && b[6] == b'/' {
            let drive = (b[5] as char).to_ascii_uppercase();
            format!("{}:\\{}", drive, raw[7..].replace('/', "\\"))
        } else {
            raw.to_string()
        }
    } else if cfg!(windows) {
        raw.replace('/', "\\")
    } else {
        raw.to_string()
    };

    let p = std::path::PathBuf::from(&normalized_raw);
    let resolved = if p.is_absolute() {
        p
    } else if let Some(sid) = &payload.session_id {
        let sp = crate::projects::session_project_path(sid);
        if sp.exists() && sp.join(&p).exists() {
            sp.join(&p)
        } else if p.exists() {
            p
        } else {
            let proj_dir = crate::projects::projects_dir();
            if proj_dir.join(&p).exists() {
                proj_dir.join(&p)
            } else {
                sp.join(&p)
            }
        }
    } else {
        p
    };

    open_file_in_explorer(&resolved)
}

#[derive(serde::Deserialize)]
pub struct OpenUrlReq {
    pub url: String,
}

pub async fn open_url_handler(
    Json(payload): Json<OpenUrlReq>,
) -> Json<serde_json::Value> {
    let raw = payload.url.trim();
    if raw.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "URL cannot be empty" }));
    }
    let mut clean = raw.to_string();
    if clean.starts_with("www.") {
        clean = format!("https://{}", clean);
    }
    if !clean.starts_with("http://") && !clean.starts_with("https://") {
        return Json(serde_json::json!({ "ok": false, "error": "Invalid URL scheme" }));
    }
    let raw = clean.as_str();

    let os = std::env::consts::OS;
    let res = if os == "windows" {
        #[cfg(windows)]
        {
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn ShellExecuteW(
                    hwnd: isize,
                    lpOperation: *const u16,
                    lpFile: *const u16,
                    lpParameters: *const u16,
                    lpDirectory: *const u16,
                    nShowCmd: i32,
                ) -> isize;
            }
            let op: Vec<u16> = "open\0".encode_utf16().collect();
            let wide_url: Vec<u16> = raw.encode_utf16().chain(std::iter::once(0)).collect();
            let ret = unsafe {
                ShellExecuteW(
                    0,
                    op.as_ptr(),
                    wide_url.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1, // SW_SHOWNORMAL
                )
            };
            if ret > 32 {
                Ok(())
            } else {
                create_hidden_command("cmd")
                    .args(["/c", "start", "", raw])
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e)
            }
        }
        #[cfg(not(windows))]
        {
            Ok(())
        }
    } else if os == "linux" {
        if is_inside_wsl() {
            create_hidden_command("cmd.exe")
                .args(["/c", "start", "", raw])
                .spawn()
                .or_else(|_| {
                    create_hidden_command("/mnt/c/Windows/System32/cmd.exe")
                        .args(["/c", "start", "", raw])
                        .spawn()
                })
                .or_else(|_| {
                    create_hidden_command("powershell.exe")
                        .args(["-NoProfile", "-Command", &format!("Start-Process '{}'", raw.replace('\'', "''"))])
                        .spawn()
                })
                .map(|_| ())
        } else {
            std::process::Command::new("xdg-open").arg(raw).spawn().map(|_| ())
        }
    } else if os == "macos" {
        std::process::Command::new("open").arg(raw).spawn().map(|_| ())
    } else {
        return Json(serde_json::json!({ "ok": false, "error": "Unsupported platform" }));
    };

    match res {
        Ok(_) => Json(serde_json::json!({ "ok": true })),
        Err(e) => Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
    }
}

pub async fn open_data_dir() -> Json<serde_json::Value> {
    let raw = crate::storage::data_dir();
    let abs = if raw == std::path::Path::new(".") || raw.is_relative() {
        std::env::current_dir().map(|c| c.join(&raw)).unwrap_or(raw)
    } else {
        raw
    };
    open_directory_in_explorer(&abs)
}

pub async fn open_projects_dir() -> Json<serde_json::Value> {
    let raw = crate::projects::projects_dir();
    let abs = if raw.is_relative() {
        std::env::current_dir().map(|c| c.join(&raw)).unwrap_or(raw)
    } else {
        raw
    };
    open_directory_in_explorer(&abs)
}

pub async fn set_projects_dir(Json(payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    let raw = payload.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
    if raw.is_empty() {
        return Json(serde_json::json!({ "ok": false, "error": "Path cannot be empty" }));
    }
    let p = std::path::PathBuf::from(raw);
    if let Err(e) = fs::create_dir_all(&p) {
        return Json(serde_json::json!({ "ok": false, "error": format!("Cannot create or access directory: {}", e) }));
    }
    let canonical = fs::canonicalize(&p).unwrap_or(p);
    let mut canonical_str = canonical.to_string_lossy().into_owned();
    if let Some(stripped) = canonical_str.strip_prefix(r"\\?\") {
        canonical_str = stripped.to_string();
    }

    let mut s = crate::storage::read_settings();
    s.custom_projects_dir = Some(canonical_str.clone());
    crate::storage::write_settings(&s);

    let _ = crate::projects::ensure_project_dir("global project");

    Json(serde_json::json!({
        "ok": true,
        "path": canonical_str
    }))
}

pub async fn browse_projects_dir() -> Json<serde_json::Value> {
    let os = std::env::consts::OS;
    if os == "windows" {
        let res = tokio::task::spawn_blocking(|| {
            #[cfg(windows)]
            let owner_hwnd = {
                unsafe extern "system" {
                    fn EnableWindow(hWnd: isize, bEnable: i32) -> i32;
                }
                let h = get_app_hwnd();
                if h != 0 {
                    unsafe { EnableWindow(h, 0); }
                }
                h
            };
            #[cfg(windows)]
            struct EnableGuard(isize);
            #[cfg(windows)]
            impl Drop for EnableGuard {
                fn drop(&mut self) {
                    if self.0 != 0 {
                        unsafe extern "system" {
                            fn EnableWindow(hWnd: isize, bEnable: i32) -> i32;
                        }
                        unsafe { EnableWindow(self.0, 1); }
                        focus_app_window_hwnd(self.0);
                    }
                }
            }
            #[cfg(windows)]
            let _guard = EnableGuard(owner_hwnd);

            #[cfg(windows)]
            let owner_arg = owner_hwnd;
            #[cfg(not(windows))]
            let owner_arg = 0isize;

            let ps_code = format!(
                "Add-Type -AssemblyName System.Windows.Forms; \
                 $f = New-Object System.Windows.Forms.FolderBrowserDialog; \
                 $f.Description = 'Select Project Folder'; \
                 $f.ShowNewFolderButton = $true; \
                 $hwnd = {hwnd}; \
                 if ($hwnd -ne 0) {{ \
                   Add-Type -TypeDefinition 'using System; using System.Windows.Forms; public class DeciaWin32Owner : IWin32Window {{ public IntPtr Handle {{ get; private set; }} public DeciaWin32Owner(long h) {{ Handle = new IntPtr(h); }} }}' -ReferencedAssemblies System.Windows.Forms; \
                   $owner = New-Object DeciaWin32Owner $hwnd; \
                 }} else {{ \
                   $owner = New-Object System.Windows.Forms.Form; $owner.TopMost = $true; \
                 }}; \
                 if ($f.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $f.SelectedPath }} else {{ Write-Output '__CANCEL__' }}",
                hwnd = owner_arg
            );
            let mut cmd = create_hidden_command("powershell");
            cmd.args(["-Sta", "-NoProfile", "-Command", &ps_code]);
            cmd.output()
        })
        .await;

        if let Ok(Ok(out)) = res {
            if out.status.success() {
                let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if chosen == "__CANCEL__" {
                    return Json(serde_json::json!({ "ok": false, "cancelled": true }));
                }
                if !chosen.is_empty() {
                    let mut clean_chosen = chosen;
                    if let Some(stripped) = clean_chosen.strip_prefix(r"\\?\") {
                        clean_chosen = stripped.to_string();
                    }
                    return Json(serde_json::json!({ "ok": true, "path": clean_chosen }));
                }
            }
        }
    }
    Json(serde_json::json!({ "ok": false, "error": "Folder picker cancelled or unsupported" }))
}

#[cfg(windows)]
#[repr(C)]
#[allow(non_snake_case, dead_code)]
struct NOTIFYICONDATAW {
    cbSize: u32,
    hWnd: isize,
    uID: u32,
    uFlags: u32,
    uCallbackMessage: u32,
    hIcon: isize,
    szTip: [u16; 128],
    dwState: u32,
    dwStateMask: u32,
    szInfo: [u16; 256],
    uTimeoutOrVersion: u32,
    szInfoTitle: [u16; 64],
    dwInfoFlags: u32,
    guidItem: [u8; 16],
    hBalloonIcon: isize,
}

#[cfg(windows)]
#[allow(non_snake_case)]
#[cfg(windows)]
static SINGLE_INSTANCE_MUTEX: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

#[cfg(windows)]
pub fn acquire_single_instance_lock(name: &str) -> bool {
    unsafe extern "system" {
        fn CreateMutexW(lpMutexAttributes: *mut std::ffi::c_void, bInitialOwner: i32, lpName: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null_mut(), 1, wide_name.as_ptr());
        if handle == 0 || GetLastError() == ERROR_ALREADY_EXISTS {
            return false;
        }
        let _ = SINGLE_INSTANCE_MUTEX.set(handle);
    }
    true
}

#[cfg(not(windows))]
pub fn acquire_single_instance_lock(_name: &str) -> bool {
    true
}

#[cfg(windows)]
pub fn delete_notification_tray_icon(fallback_hwnd: isize) {
    unsafe {
        type ShellNotifyIconFn = unsafe extern "system" fn(u32, *const NOTIFYICONDATAW) -> i32;
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn LoadLibraryA(lpLibFileName: *const u8) -> isize;
            fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> *const std::ffi::c_void;
        }
        let shell32 = LoadLibraryA(b"shell32.dll\0".as_ptr());
        if shell32 == 0 {
            return;
        }
        let notify_ptr = GetProcAddress(shell32, b"Shell_NotifyIconW\0".as_ptr());
        if notify_ptr.is_null() {
            return;
        }
        let shell_notify: ShellNotifyIconFn = std::mem::transmute(notify_ptr);

        let app_hwnd = get_app_hwnd();
        const NIM_DELETE: u32 = 0x00000002;

        if app_hwnd != 0 {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = app_hwnd;
            nid.uID = 1001;
            let _ = shell_notify(NIM_DELETE, &nid);
        }
        if fallback_hwnd != 0 && fallback_hwnd != app_hwnd {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = fallback_hwnd;
            nid.uID = 1001;
            let _ = shell_notify(NIM_DELETE, &nid);
        }
    }
}

#[cfg(windows)]
pub fn focus_app_window_hwnd(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    trigger_show_window_callback();
    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsWindow(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
        fn IsZoomed(hwnd: isize) -> i32;
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
        fn SetForegroundWindow(hWnd: isize) -> i32;
        fn BringWindowToTop(hWnd: isize) -> i32;
        fn SetFocus(hWnd: isize) -> isize;
        fn SwitchToThisWindow(hWnd: isize, fUnknown: i32) -> ();
        fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
        fn AttachThreadInput(idAttach: u32, idAttachTo: u32, fAttach: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    unsafe {
        if IsWindow(hwnd) == 0 {
            return;
        }
        const SW_MAXIMIZE: i32 = 3;
        const SW_SHOW: i32 = 5;
        const SW_RESTORE: i32 = 9;

        let is_max = crate::storage::is_window_maximized() || (IsZoomed(hwnd) != 0);
        if is_max {
            ShowWindow(hwnd, SW_MAXIMIZE);
        } else if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }

        let foreground_thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        let current_thread = GetCurrentThreadId();
        if foreground_thread != 0 && foreground_thread != current_thread {
            AttachThreadInput(current_thread, foreground_thread, 1);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            AttachThreadInput(current_thread, foreground_thread, 0);
        } else {
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
        }
        SwitchToThisWindow(hwnd, 1);
    }
}

type ShowWindowCallback = Box<dyn Fn() + Send + Sync + 'static>;
static SHOW_WINDOW_CALLBACK: std::sync::RwLock<Option<ShowWindowCallback>> = std::sync::RwLock::new(None);

pub fn set_show_window_callback<F: Fn() + Send + Sync + 'static>(f: F) {
    if let Ok(mut lock) = SHOW_WINDOW_CALLBACK.write() {
        *lock = Some(Box::new(f));
    }
}

pub fn trigger_show_window_callback() {
    if let Ok(lock) = SHOW_WINDOW_CALLBACK.read() {
        if let Some(cb) = lock.as_ref() {
            cb();
        }
    }
}

type WorkingStateCallback = std::sync::Arc<dyn Fn(bool) + Send + Sync + 'static>;
static WORKING_STATE_CALLBACK: std::sync::RwLock<Option<WorkingStateCallback>> = std::sync::RwLock::new(None);

/// Registers a callback fired whenever the app-wide "any session is working"
/// state flips: `true` when the first run starts, `false` when the last
/// working session finishes (or is cancelled). The desktop shell uses this to
/// drive the OS taskbar / dock progress indicator.
pub fn set_working_state_callback<F: Fn(bool) + Send + Sync + 'static>(f: F) {
    if let Ok(mut lock) = WORKING_STATE_CALLBACK.write() {
        *lock = Some(std::sync::Arc::new(f));
    }
}

pub fn trigger_working_state_callback(working: bool) {
    let cb = WORKING_STATE_CALLBACK.read().ok().and_then(|lock| lock.clone());
    if let Some(cb) = cb {
        cb(working);
    }
}

#[cfg(windows)]
pub fn focus_existing_app_window() {
    trigger_show_window_callback();

    let app_hwnd = get_app_hwnd();
    if app_hwnd != 0 {
        focus_app_window_hwnd(app_hwnd);
        return;
    }

    type EnumWindowsProc = unsafe extern "system" fn(hwnd: isize, lparam: isize) -> i32;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumWindows(lpEnumFunc: EnumWindowsProc, lParam: isize) -> i32;
        fn GetWindowTextW(hWnd: isize, lpString: *mut u16, nMaxCount: i32) -> i32;
        fn GetPropW(hWnd: isize, lpString: *const u16) -> isize;
        fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
        let my_pid = lparam as u32;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if my_pid != 0 && pid == my_pid {
            return 1;
        }

        let prop_name: Vec<u16> = "DeciaAppProp\0".encode_utf16().collect();
        let has_prop = GetPropW(hwnd, prop_name.as_ptr()) == 1;

        let mut title = [0u16; 256];
        let len = GetWindowTextW(hwnd, title.as_mut_ptr(), 256);
        let s = if len > 0 { String::from_utf16_lossy(&title[..len as usize]) } else { String::new() };

        if has_prop || s == "Decia" {
            focus_app_window_hwnd(hwnd);
            return 0;
        }
        1
    }
    unsafe {
        let my_pid = GetCurrentProcessId();
        EnumWindows(enum_proc, my_pid as isize);
    }
}

#[cfg(target_os = "macos")]
pub fn focus_existing_app_window() {
    let _ = std::process::Command::new("osascript")
        .args(&["-e", "tell application \"Decia\" to activate"])
        .status();
}

#[cfg(target_os = "linux")]
pub fn focus_existing_app_window() {
    let _ = std::process::Command::new("wmctrl")
        .args(&["-x", "-a", "decia"])
        .status();
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn focus_existing_app_window() {}

#[cfg(windows)]
pub static APP_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
pub fn get_app_hwnd() -> isize {
    let saved = APP_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if saved != 0 {
        return saved;
    }
    type EnumWindowsProc = unsafe extern "system" fn(hwnd: isize, lparam: isize) -> i32;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
        fn EnumWindows(lpEnumFunc: EnumWindowsProc, lParam: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }
    unsafe {
        let my_pid = GetCurrentProcessId();
        unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
            let (target_pid, found) = &mut *(lparam as *mut (u32, isize));
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == *target_pid {
                *found = hwnd;
                return 0;
            }
            1
        }
        let mut data = (my_pid, 0isize);
        EnumWindows(enum_proc, &mut data as *mut _ as isize);
        data.1
    }
}

#[cfg(not(windows))]
pub fn get_app_hwnd() -> isize { 0 }

#[cfg(windows)]
pub fn ensure_aumid_registered() {
    unsafe {
        type RegCreateKeyExWFn = unsafe extern "system" fn(
            isize, *const u16, u32, *const u16, u32, u32, *const std::ffi::c_void, *mut isize, *mut u32
        ) -> i32;
        type RegSetValueExWFn = unsafe extern "system" fn(
            isize, *const u16, u32, u32, *const u8, u32
        ) -> i32;
        type RegCloseKeyFn = unsafe extern "system" fn(isize) -> i32;
        type SetCurrentProcessExplicitAppUserModelIDFn = unsafe extern "system" fn(*const u16) -> i32;

        unsafe extern "system" {
            fn LoadLibraryA(lpLibFileName: *const u8) -> isize;
            fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> *const std::ffi::c_void;
        }

        let shell32 = LoadLibraryA(b"shell32.dll\0".as_ptr());
        if shell32 != 0 {
            let set_aumid_ptr = GetProcAddress(shell32, b"SetCurrentProcessExplicitAppUserModelID\0".as_ptr());
            if !set_aumid_ptr.is_null() {
                let set_aumid: SetCurrentProcessExplicitAppUserModelIDFn = std::mem::transmute(set_aumid_ptr);
                let aumid: Vec<u16> = "com.decia.desktop\0".encode_utf16().collect();
                let _ = set_aumid(aumid.as_ptr());
            }
        }

        const HEADER_PNG_BYTES: &[u8] = include_bytes!("../assets/decia_header_48.png");

        let mut logo_path_buf = None;
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(parent) = exe_path.parent() {
                let p = parent.join("decia_logo.png");
                let _ = std::fs::write(&p, HEADER_PNG_BYTES);
                logo_path_buf = Some(p);
            }
        }
        if logo_path_buf.is_none() {
            if let Ok(appdata) = std::env::var("LOCALAPPDATA") {
                let dir = std::path::PathBuf::from(appdata).join("Decia");
                let _ = std::fs::create_dir_all(&dir);
                let p = dir.join("decia_logo.png");
                let _ = std::fs::write(&p, HEADER_PNG_BYTES);
                logo_path_buf = Some(p);
            }
        }

        if let Ok(temp_dir) = std::env::var("TEMP") {
            let stale_png = std::path::PathBuf::from(temp_dir).join("NotifyIconGeneratedAumid_11736845283121280022.png");
            let _ = std::fs::write(stale_png, HEADER_PNG_BYTES);
        }

        if let Some(logo_path) = logo_path_buf {
            let logo_u16: Vec<u16> = logo_path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
            let advapi32 = LoadLibraryA(b"advapi32.dll\0".as_ptr());
            if advapi32 != 0 {
                let create_key_ptr = GetProcAddress(advapi32, b"RegCreateKeyExW\0".as_ptr());
                let set_val_ptr = GetProcAddress(advapi32, b"RegSetValueExW\0".as_ptr());
                let close_key_ptr = GetProcAddress(advapi32, b"RegCloseKey\0".as_ptr());

                if !create_key_ptr.is_null() && !set_val_ptr.is_null() && !close_key_ptr.is_null() {
                    let reg_create: RegCreateKeyExWFn = std::mem::transmute(create_key_ptr);
                    let reg_set: RegSetValueExWFn = std::mem::transmute(set_val_ptr);
                    let reg_close: RegCloseKeyFn = std::mem::transmute(close_key_ptr);

                    const HKEY_CURRENT_USER: isize = 0x80000001u32 as i32 as isize;
                    const KEY_SET_VALUE: u32 = 0x0002;

                    let keys_to_update = [
                        "Software\\Classes\\AppUserModelId\\com.decia.desktop\0",
                        "Software\\Classes\\AppUserModelId\\Decia.App.Desktop\0",
                        "Software\\Classes\\AppUserModelId\\NotifyIconGeneratedAumid_11736845283121280022\0",
                    ];

                    let disp_name_u16: Vec<u16> = "Decia\0".encode_utf16().collect();
                    let val_disp: Vec<u16> = "DisplayName\0".encode_utf16().collect();
                    let val_icon: Vec<u16> = "IconUri\0".encode_utf16().collect();
                    let val_show: Vec<u16> = "ShowInSettings\0".encode_utf16().collect();
                    let one_dword: u32 = 1;

                    for subkey_str in keys_to_update {
                        let subkey_u16: Vec<u16> = subkey_str.encode_utf16().collect();
                        let mut hkey = 0isize;
                        let mut disp = 0u32;
                        if reg_create(
                            HKEY_CURRENT_USER,
                            subkey_u16.as_ptr(),
                            0,
                            std::ptr::null(),
                            0,
                            KEY_SET_VALUE,
                            std::ptr::null(),
                            &mut hkey,
                            &mut disp,
                        ) == 0 {
                            const REG_SZ: u32 = 1;
                            const REG_DWORD: u32 = 4;
                            let _ = reg_set(
                                hkey,
                                val_disp.as_ptr(),
                                0,
                                REG_SZ,
                                disp_name_u16.as_ptr() as *const u8,
                                (disp_name_u16.len() * 2) as u32,
                            );
                            let _ = reg_set(
                                hkey,
                                val_icon.as_ptr(),
                                0,
                                REG_SZ,
                                logo_u16.as_ptr() as *const u8,
                                (logo_u16.len() * 2) as u32,
                            );
                            let _ = reg_set(
                                hkey,
                                val_show.as_ptr(),
                                0,
                                REG_DWORD,
                                &one_dword as *const _ as *const u8,
                                4,
                            );
                            let _ = reg_close(hkey);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
pub fn init_app_identity() {
    ensure_aumid_registered();
}

#[cfg(not(windows))]
pub fn init_app_identity() {}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn show_native_notification(title: &str, body: &str, sound: bool) {
    let title_owned = title.to_string();
    let body_owned = body.to_string();

    std::thread::spawn(move || {
        ensure_aumid_registered();
        unsafe {
            type ShellNotifyIconFn = unsafe extern "system" fn(u32, *const NOTIFYICONDATAW) -> i32;
            type GetModuleHandleWFn = unsafe extern "system" fn(*const u16) -> isize;
            type LoadIconWFn = unsafe extern "system" fn(isize, *const u16) -> isize;
            type LoadImageWFn = unsafe extern "system" fn(isize, *const u16, u32, i32, i32, u32) -> isize;
            type ExtractIconWFn = unsafe extern "system" fn(isize, *const u16, u32) -> isize;
            type CreateIconFromResourceExFn = unsafe extern "system" fn(*const u8, u32, i32, u32, i32, i32, u32) -> isize;
            type DestroyIconFn = unsafe extern "system" fn(isize) -> i32;

            #[link(name = "shell32")]
            unsafe extern "system" {
                fn LoadLibraryA(lpLibFileName: *const u8) -> isize;
                fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> *const std::ffi::c_void;
            }

            let shell32 = LoadLibraryA(b"shell32.dll\0".as_ptr());
            let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
            let kernel32 = LoadLibraryA(b"kernel32.dll\0".as_ptr());

            if shell32 == 0 || user32 == 0 {
                return;
            }

            let notify_ptr = GetProcAddress(shell32, b"Shell_NotifyIconW\0".as_ptr());
            if notify_ptr.is_null() {
                return;
            }
            let shell_notify: ShellNotifyIconFn = std::mem::transmute(notify_ptr);

            let hwnd = get_app_hwnd();

            // 1. Load Application Icon (icon.ico) for notification header & system tray
            let mut h_icon = 0isize;
            const IDI_APPLICATION: usize = 32512;

            if kernel32 != 0 {
                let gmh_ptr = GetProcAddress(kernel32, b"GetModuleHandleW\0".as_ptr());
                let load_icon_ptr = GetProcAddress(user32, b"LoadIconW\0".as_ptr());
                if !gmh_ptr.is_null() && !load_icon_ptr.is_null() {
                    let gmh: GetModuleHandleWFn = std::mem::transmute(gmh_ptr);
                    let load_icon: LoadIconWFn = std::mem::transmute(load_icon_ptr);
                    let hmod = gmh(std::ptr::null());
                    h_icon = load_icon(hmod, IDI_APPLICATION as *const u16);
                    if h_icon == 0 {
                        h_icon = load_icon(hmod, 1 as *const u16);
                    }
                }
            }

            if h_icon == 0 {
                let load_image_ptr = GetProcAddress(user32, b"LoadImageW\0".as_ptr());
                if !load_image_ptr.is_null() {
                    let load_image: LoadImageWFn = std::mem::transmute(load_image_ptr);
                    const IMAGE_ICON: u32 = 1;
                    const LR_LOADFROMFILE: u32 = 0x00000010;
                    const LR_DEFAULTSIZE: u32 = 0x00000040;

                    if let Ok(exe_path) = std::env::current_exe() {
                        if let Some(parent) = exe_path.parent() {
                            let ico_path = parent.join("icon.ico");
                            if ico_path.exists() {
                                let path_u16: Vec<u16> = ico_path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
                                h_icon = load_image(0, path_u16.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE);
                            }
                        }
                    }
                    if h_icon == 0 && std::path::Path::new("icon.ico").exists() {
                        let path_u16: Vec<u16> = "icon.ico".encode_utf16().chain(std::iter::once(0)).collect();
                        h_icon = load_image(0, path_u16.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE);
                    }
                }
            }

            if h_icon == 0 {
                let extract_icon_ptr = GetProcAddress(shell32, b"ExtractIconW\0".as_ptr());
                if !extract_icon_ptr.is_null() {
                    let extract_icon: ExtractIconWFn = std::mem::transmute(extract_icon_ptr);
                    if let Ok(exe_path) = std::env::current_exe() {
                        let exe_u16: Vec<u16> = exe_path.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
                        let res = extract_icon(0, exe_u16.as_ptr(), 0);
                        if res > 1 {
                            h_icon = res;
                        }
                    }
                }
            }

            // 2. Load decia_vector.png as HICON for notification body
            const VECTOR_PNG: &[u8] = include_bytes!("../assets/decia_vector.png");
            const HEADER_PNG: &[u8] = include_bytes!("../assets/decia_header_48.png");
            let mut h_balloon_icon = 0isize;
            let create_icon_res_ptr = GetProcAddress(user32, b"CreateIconFromResourceEx\0".as_ptr());
            let destroy_icon_ptr = GetProcAddress(user32, b"DestroyIcon\0".as_ptr());

            if !create_icon_res_ptr.is_null() {
                let create_icon_from_res: CreateIconFromResourceExFn = std::mem::transmute(create_icon_res_ptr);
                h_balloon_icon = create_icon_from_res(
                    VECTOR_PNG.as_ptr(),
                    VECTOR_PNG.len() as u32,
                    1, // fIcon = TRUE
                    0x00030000,
                    64,
                    64,
                    0,
                );
                if h_icon == 0 {
                    h_icon = create_icon_from_res(
                        HEADER_PNG.as_ptr(),
                        HEADER_PNG.len() as u32,
                        1,
                        0x00030000,
                        32,
                        32,
                        0,
                    );
                }
            }

            const NIM_ADD: u32 = 0x00000000;
            const NIM_MODIFY: u32 = 0x00000001;
            const NIM_DELETE: u32 = 0x00000002;
            const NIM_SETVERSION: u32 = 0x00000004;
            const NOTIFYICON_VERSION_4: u32 = 4;
            const NIF_MESSAGE: u32 = 0x00000001;
            const NIF_ICON: u32 = 0x00000002;
            const NIF_TIP: u32 = 0x00000004;
            const NIF_INFO: u32 = 0x00000010;
            const NIIF_INFO: u32 = 0x00000001;
            const NIIF_USER: u32 = 0x00000004;
            const NIIF_LARGE_ICON: u32 = 0x00000020;
            const WM_TRAY_CALLBACK: u32 = 0x8000 + 101;

            static NOTIF_UID_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1001);
            let uid = {
                let n = NOTIF_UID_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                1001 + (n % 500)
            };

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = uid;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_CALLBACK;
            nid.hIcon = h_icon;
            nid.hBalloonIcon = if h_balloon_icon != 0 { h_balloon_icon } else { h_icon };

            let tip_utf16: Vec<u16> = "Decia AI Agent".encode_utf16().chain(std::iter::once(0)).collect();
            for (i, &c) in tip_utf16.iter().take(127).enumerate() {
                nid.szTip[i] = c;
            }

            let title_utf16: Vec<u16> = title_owned.encode_utf16().chain(std::iter::once(0)).collect();
            for (i, &c) in title_utf16.iter().take(63).enumerate() {
                nid.szInfoTitle[i] = c;
            }

            let body_utf16: Vec<u16> = body_owned.encode_utf16().chain(std::iter::once(0)).collect();
            for (i, &c) in body_utf16.iter().take(255).enumerate() {
                nid.szInfo[i] = c;
            }

            let mut dw_flags = if nid.hBalloonIcon != 0 { NIIF_USER | NIIF_LARGE_ICON } else { NIIF_INFO };
            if !sound {
                const NIIF_NOSOUND: u32 = 0x00000010;
                dw_flags |= NIIF_NOSOUND;
            }
            nid.dwInfoFlags = dw_flags;

            // Add tray icon WITHOUT NIF_INFO first, set VERSION_4 so click events arrive properly,
            // then trigger exactly ONE balloon via NIM_MODIFY (fixes duplicate toast + dead first click on Win10/11).
            shell_notify(NIM_ADD, &nid);
            nid.uTimeoutOrVersion = NOTIFYICON_VERSION_4;
            shell_notify(NIM_SETVERSION, &nid);
            nid.uFlags = NIF_INFO;
            shell_notify(NIM_MODIFY, &nid);

            std::thread::sleep(std::time::Duration::from_secs(6));
            shell_notify(NIM_DELETE, &nid);

            if h_balloon_icon != 0 && !destroy_icon_ptr.is_null() {
                let destroy_icon: DestroyIconFn = std::mem::transmute(destroy_icon_ptr);
                let _ = destroy_icon(h_balloon_icon);
            }
        }
    });
}

#[cfg(target_os = "linux")]
pub fn show_native_notification(title: &str, body: &str, _sound: bool) {
    let title_owned = title.to_string();
    let body_owned = body.to_string();
    std::thread::spawn(move || {
        let icon_path = std::path::Path::new("/tmp/decia_vector.png");
        if !icon_path.exists() {
            let _ = std::fs::write(icon_path, include_bytes!("../assets/decia_vector.png"));
        }
        let _ = std::process::Command::new("notify-send")
            .args(&["-a", "Decia", "-i", "/tmp/decia_vector.png", &title_owned, &body_owned])
            .status();
    });
}

#[cfg(target_os = "macos")]
pub fn show_native_notification(title: &str, body: &str, sound: bool) {
    let title_owned = title.to_string();
    let body_owned = body.to_string();
    std::thread::spawn(move || {
        let sound_clause = if sound { " sound name \"default\"" } else { "" };
        let script = format!(
            "display notification \"{}\" with title \"{}\"{}",
            body_owned.replace('"', "\\\""),
            title_owned.replace('"', "\\\""),
            sound_clause
        );
        let _ = std::process::Command::new("osascript")
            .args(&["-e", &script])
            .status();
    });
}

static PENDING_FOCUS_SESSION: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();

pub fn set_pending_focus_session(sid: Option<String>) {
    let lock = PENDING_FOCUS_SESSION.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(mut g) = lock.lock() {
        *g = sid;
    }
}

pub fn take_pending_focus_session() -> Option<String> {
    let lock = PENDING_FOCUS_SESSION.get_or_init(|| std::sync::Mutex::new(None));
    lock.lock().ok().and_then(|mut g| g.take())
}

pub fn is_app_window_focused() -> bool {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetForegroundWindow() -> isize;
            fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
            fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
            fn IsIconic(hwnd: isize) -> i32;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if fg == 0 || IsIconic(fg) != 0 {
                return false;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            if pid != std::process::id() {
                return false;
            }
            let mut buf = [0u16; 128];
            let len = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if title.starts_with("Decia DAP") || title == "Decia Voice" {
                    return false;
                }
            }
            return true;
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn show_native_notification(_title: &str, _body: &str, _sound: bool) {}

pub async fn send_notification(Json(payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or("Decia");
    let body = payload.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let sound = payload.get("sound").and_then(|v| v.as_bool()).unwrap_or(false);
    show_native_notification(title, body, sound);
    Json(serde_json::json!({ "ok": true }))
}

#[cfg(windows)]
pub fn read_clipboard_native() -> Option<String> {
    unsafe {
        type OpenClipboardFn = unsafe extern "system" fn(isize) -> i32;
        type CloseClipboardFn = unsafe extern "system" fn() -> i32;
        type GetClipboardDataFn = unsafe extern "system" fn(u32) -> isize;
        type GlobalLockFn = unsafe extern "system" fn(isize) -> *const u16;
        type GlobalUnlockFn = unsafe extern "system" fn(isize) -> i32;

        unsafe extern "system" {
            fn LoadLibraryA(lpLibFileName: *const u8) -> isize;
            fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> *const std::ffi::c_void;
        }

        let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
        let kernel32 = LoadLibraryA(b"kernel32.dll\0".as_ptr());
        if user32 == 0 || kernel32 == 0 {
            return None;
        }

        let open_clip_ptr = GetProcAddress(user32, b"OpenClipboard\0".as_ptr());
        let close_clip_ptr = GetProcAddress(user32, b"CloseClipboard\0".as_ptr());
        let get_clip_ptr = GetProcAddress(user32, b"GetClipboardData\0".as_ptr());
        let lock_ptr = GetProcAddress(kernel32, b"GlobalLock\0".as_ptr());
        let unlock_ptr = GetProcAddress(kernel32, b"GlobalUnlock\0".as_ptr());

        if open_clip_ptr.is_null() || close_clip_ptr.is_null() || get_clip_ptr.is_null() || lock_ptr.is_null() || unlock_ptr.is_null() {
            return None;
        }

        let open_clip: OpenClipboardFn = std::mem::transmute(open_clip_ptr);
        let close_clip: CloseClipboardFn = std::mem::transmute(close_clip_ptr);
        let get_clip: GetClipboardDataFn = std::mem::transmute(get_clip_ptr);
        let global_lock: GlobalLockFn = std::mem::transmute(lock_ptr);
        let global_unlock: GlobalUnlockFn = std::mem::transmute(unlock_ptr);

        if open_clip(0) == 0 {
            return None;
        }
        const CF_UNICODETEXT: u32 = 13;
        let h_data = get_clip(CF_UNICODETEXT);
        if h_data == 0 {
            close_clip();
            return None;
        }
        let ptr = global_lock(h_data);
        if ptr.is_null() {
            close_clip();
            return None;
        }
        let mut len = 0;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        let s = String::from_utf16_lossy(slice);
        global_unlock(h_data);
        close_clip();
        Some(s)
    }
}

#[cfg(not(windows))]
pub fn read_clipboard_native() -> Option<String> { None }

pub async fn get_clipboard() -> Json<serde_json::Value> {
    if let Some(text) = read_clipboard_native() {
        return Json(serde_json::json!({ "ok": true, "text": text }));
    }
    Json(serde_json::json!({ "ok": false, "text": "" }))
}

#[cfg(windows)]
pub fn get_transparent_icon() -> isize {
    static TRANSPARENT_ICON: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    *TRANSPARENT_ICON.get_or_init(|| {
        #[link(name = "gdi32")]
        unsafe extern "system" {
            fn CreateBitmap(nWidth: i32, nHeight: i32, nPlanes: u32, nBitCount: u32, lpBits: *const std::ffi::c_void) -> isize;
            fn CreateIconIndirect(piconinfo: *const ICONINFO) -> isize;
            fn DeleteObject(hObject: isize) -> i32;
        }
        #[repr(C)]
        #[allow(non_snake_case)]
        struct ICONINFO {
            fIcon: i32,
            xHotspot: u32,
            yHotspot: u32,
            hbmMask: isize,
            hbmColor: isize,
        }
        unsafe {
            // 1x1 monochrome mask with height 2 (row 0: AND mask, row 1: XOR mask).
            // Scanlines in Windows bitmaps are WORD-aligned (2 bytes per row).
            // Row 0 (AND): 0x80, 0x00 -> top-left bit is 1 (screen pixel retained -> 100% transparent)
            // Row 1 (XOR): 0x00, 0x00 -> top-left bit is 0 (no color added)
            let mask_bits: [u8; 4] = [0x80, 0x00, 0x00, 0x00];
            let hbm_mask = CreateBitmap(1, 2, 1, 1, mask_bits.as_ptr() as _);

            let icon_info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: hbm_mask,
                hbmColor: 0, // No color bitmap -> absolutely zero black pixels!
            };

            let hicon = CreateIconIndirect(&icon_info as *const _);
            let _ = DeleteObject(hbm_mask);
            hicon
        }
    })
}

#[cfg(windows)]
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        hWnd: isize,
        pfnSubclass: unsafe extern "system" fn(isize, u32, usize, isize, usize, usize) -> isize,
        uIdSubclass: usize,
        dwRefData: usize,
    ) -> i32;
    fn DefSubclassProc(hWnd: isize, uMsg: u32, wParam: usize, lParam: isize) -> isize;
}

#[cfg(windows)]
static APP_ICON_HANDLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

#[cfg(windows)]
unsafe extern "system" fn decia_subclass_proc(
    hwnd: isize,
    msg: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _ref_data: usize,
) -> isize {
    const WM_GETICON: u32 = 0x007F;
    const WM_NCHITTEST: u32 = 0x0084;
    const WM_NCLBUTTONDOWN: u32 = 0x00A1;
    const WM_NCLBUTTONUP: u32 = 0x00A2;
    const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
    const WM_NCRBUTTONDOWN: u32 = 0x00A4;
    const WM_NCRBUTTONUP: u32 = 0x00A5;
    const WM_SYSCOMMAND: u32 = 0x0112;
    const WM_INITMENUPOPUP: u32 = 0x0117;
    const HTSYSMENU: isize = 3;
    const HTCAPTION: isize = 2;
    const WM_TRAY_CALLBACK: u32 = 0x8000 + 101;
    const NIN_BALLOONUSERCLICK: isize = 0x0405;

    // Handle native toast click: focus the Decia window immediately and remove notification tray icon
    if msg == WM_TRAY_CALLBACK {
        let event = (lparam & 0xFFFF) as isize;
        if event == NIN_BALLOONUSERCLICK || event == 0x0202 || event == 0x0203 {
            trigger_show_window_callback();
            focus_existing_app_window();
            // Leave pending_focus_session intact so the main window reads it via
            // GET /api/window/pending_focus immediately on window.focus!
            delete_notification_tray_icon(hwnd);
            return 0;
        }
        if event == 0x0404 || event == 0x0403 {
            delete_notification_tray_icon(hwnd);
            return 0;
        }
    }

    if msg == WM_GETICON {
        if wparam == 0 {
            return get_transparent_icon();
        }
        let app_icon = APP_ICON_HANDLE.load(std::sync::atomic::Ordering::Relaxed);
        if app_icon != 0 && (wparam == 1 || wparam == 2) {
            return app_icon;
        }
        return DefSubclassProc(hwnd, msg, wparam, lparam);
    }

    // 1. Intercept WM_NCHITTEST: convert HTSYSMENU into HTCAPTION
    if msg == WM_NCHITTEST {
        let hit = DefSubclassProc(hwnd, msg, wparam, lparam);
        if hit == HTSYSMENU {
            return HTCAPTION;
        }
        return hit;
    }

    // 2. Suppress any non-client click events specifically on HTSYSMENU
    if (msg == WM_NCLBUTTONDOWN || msg == WM_NCLBUTTONUP || msg == WM_NCLBUTTONDBLCLK
        || msg == WM_NCRBUTTONDOWN || msg == WM_NCRBUTTONUP)
        && wparam == HTSYSMENU as usize
    {
        return 0;
    }

    // 3. Suppress mouse-invoked system menu popup command (0xF090, 0xF093)
    if msg == WM_SYSCOMMAND {
        let cmd = wparam & 0xFFF0;
        if cmd == 0xF090 || cmd == 0xF093 {
            return 0;
        }
    }

    // 4. Suppress system menu popup initialization if triggered by mouse
    if msg == WM_INITMENUPOPUP {
        let is_sys_menu = (lparam >> 16) & 0xFFFF != 0;
        if is_sys_menu {
            return 0;
        }
    }

    // 5. Track window maximize / restore state
    if msg == 0x0005 { // WM_SIZE
        const SIZE_RESTORED: usize = 0;
        const SIZE_MAXIMIZED: usize = 2;
        if wparam == SIZE_MAXIMIZED {
            crate::storage::set_window_maximized(true);
        } else if wparam == SIZE_RESTORED {
            crate::storage::set_window_maximized(false);
        }
    }

    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn apply_native_window_decorations(hwnd: isize, theme: &str) {
    if hwnd == 0 {
        return;
    }

    unsafe extern "system" {
        fn GetAncestor(hWnd: isize, gaFlags: u32) -> isize;
        fn GetWindowLongW(hWnd: isize, nIndex: i32) -> i32;
        fn SetWindowLongW(hWnd: isize, nIndex: i32, dwNewLong: i32) -> i32;
    }

    const GA_ROOT: u32 = 2;
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let target_hwnd = if root != 0 { root } else { hwnd };

    APP_HWND.store(target_hwnd, std::sync::atomic::Ordering::Relaxed);

    const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_TEXT_COLOR: u32 = 36;

    const WM_SETICON: u32 = 0x0080;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_FRAMECHANGED: u32 = 0x0020;
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_DLGMODALFRAME: u32 = 0x00000001;

    type DwmSetWindowAttributeFn = unsafe extern "system" fn(
        hwnd: isize,
        dwAttribute: u32,
        pvAttribute: *const std::ffi::c_void,
        cbAttribute: u32,
    ) -> i32;

    unsafe extern "system" {
        fn LoadLibraryA(lpLibFileName: *const u8) -> isize;
        fn GetProcAddress(hModule: isize, lpProcName: *const u8) -> *const std::ffi::c_void;
        fn SetWindowTextW(hWnd: isize, lpString: *const u16) -> i32;
        fn SendMessageW(hWnd: isize, Msg: u32, wParam: usize, lParam: isize) -> isize;
        fn SetWindowPos(hWnd: isize, hWndInsertAfter: isize, X: i32, Y: i32, cx: i32, cy: i32, uFlags: u32) -> i32;
        fn SetPropW(hWnd: isize, lpString: *const u16, hData: isize) -> i32;
    }

    unsafe {
        let prop_name: Vec<u16> = "DeciaAppProp\0".encode_utf16().collect();
        let _ = SetPropW(target_hwnd, prop_name.as_ptr(), 1);

        // 1. Clear title text completely
        let empty_title: [u16; 1] = [0];
        let _ = SetWindowTextW(target_hwnd, empty_title.as_ptr());

        // 2. Add WS_EX_APPWINDOW to ensure taskbar icon displays properly while WS_EX_DLGMODALFRAME drops standard titlebar icon
        const WS_EX_APPWINDOW: u32 = 0x00040000;
        let ex_style = GetWindowLongW(target_hwnd, GWL_EXSTYLE) as u32;
        let _ = SetWindowLongW(target_hwnd, GWL_EXSTYLE, (ex_style | WS_EX_APPWINDOW | WS_EX_DLGMODALFRAME) as i32);

        // 3. Set real application icon for both big and small icon handles
        const IDI_APPLICATION: usize = 32512;
        let mut app_icon = 0isize;
        let kernel32 = LoadLibraryA(b"kernel32.dll\0".as_ptr());
        let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
        if kernel32 != 0 && user32 != 0 {
            let gmh_ptr = GetProcAddress(kernel32, b"GetModuleHandleW\0".as_ptr());
            let load_icon_ptr = GetProcAddress(user32, b"LoadIconW\0".as_ptr());
            if !gmh_ptr.is_null() && !load_icon_ptr.is_null() {
                let gmh: unsafe extern "system" fn(*const u16) -> isize = std::mem::transmute(gmh_ptr);
                let load_icon: unsafe extern "system" fn(isize, *const u16) -> isize = std::mem::transmute(load_icon_ptr);
                let hmod = gmh(std::ptr::null());
                app_icon = load_icon(hmod, IDI_APPLICATION as *const u16);
                if app_icon == 0 {
                    app_icon = load_icon(hmod, 1 as *const u16);
                }
            }
        }
        if app_icon == 0 && user32 != 0 {
            let create_icon_res_ptr = GetProcAddress(user32, b"CreateIconFromResourceEx\0".as_ptr());
            if !create_icon_res_ptr.is_null() {
                type CreateIconFromResourceExFn = unsafe extern "system" fn(*const u8, u32, i32, u32, i32, i32, u32) -> isize;
                let create_icon_from_res: CreateIconFromResourceExFn = std::mem::transmute(create_icon_res_ptr);
                const HEADER_PNG: &[u8] = include_bytes!("../assets/decia_header_48.png");
                app_icon = create_icon_from_res(
                    HEADER_PNG.as_ptr(),
                    HEADER_PNG.len() as u32,
                    1,
                    0x00030000,
                    32,
                    32,
                    0,
                );
            }
        }

        if app_icon != 0 {
            APP_ICON_HANDLE.store(app_icon, std::sync::atomic::Ordering::Relaxed);
            let _ = SendMessageW(target_hwnd, WM_SETICON, 1, app_icon); // 1 = ICON_BIG (Taskbar & Alt-Tab)
            let trans_icon = get_transparent_icon();
            let _ = SendMessageW(target_hwnd, WM_SETICON, 0, trans_icon); // 0 = ICON_SMALL (Hidden from titlebar)
        }

        // 4. Subclass the target window (and child hwnd if distinct)
        let _ = SetWindowSubclass(target_hwnd, decia_subclass_proc, 1001, 0);
        if target_hwnd != hwnd && hwnd != 0 {
            let _ = SetWindowSubclass(hwnd, decia_subclass_proc, 1002, 0);
        }

        let _ = SetWindowPos(target_hwnd, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);

        // 5. Set DWM colors (dark / light)
        let is_dark = theme != "light";
        let dark_val: i32 = if is_dark { 1 } else { 0 };

        let (caption_color, border_color, text_color): (u32, u32, u32) = if is_dark {
            (0x00140c0b, 0x003b291e, 0x00fcfaf8)
        } else {
            (0x00faf6f4, 0x00e1d5cb, 0x002a170f)
        };

        let dwm = LoadLibraryA(b"dwmapi.dll\0".as_ptr());
        if dwm != 0 {
            let set_attr_ptr = GetProcAddress(dwm, b"DwmSetWindowAttribute\0".as_ptr());
            if !set_attr_ptr.is_null() {
                let set_attr: DwmSetWindowAttributeFn = std::mem::transmute(set_attr_ptr);
                let _ = set_attr(
                    target_hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &dark_val as *const _ as _,
                    std::mem::size_of::<i32>() as u32,
                );
                let _ = set_attr(
                    target_hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1,
                    &dark_val as *const _ as _,
                    std::mem::size_of::<i32>() as u32,
                );
                let _ = set_attr(
                    target_hwnd,
                    DWMWA_CAPTION_COLOR,
                    &caption_color as *const _ as _,
                    std::mem::size_of::<u32>() as u32,
                );
                let _ = set_attr(
                    target_hwnd,
                    DWMWA_BORDER_COLOR,
                    &border_color as *const _ as _,
                    std::mem::size_of::<u32>() as u32,
                );
                let _ = set_attr(
                    target_hwnd,
                    DWMWA_TEXT_COLOR,
                    &text_color as *const _ as _,
                    std::mem::size_of::<u32>() as u32,
                );
            }
        }
    }
}

#[cfg(not(windows))]
pub fn apply_native_window_decorations(_hwnd: isize, _theme: &str) {}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn apply_transparent_overlay_style(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    type HMODULE = isize;
    type HWND = isize;
    type HRESULT = i32;
    type DwmSetWindowAttributeFn = unsafe extern "system" fn(
        hwnd: HWND,
        dw_attribute: u32,
        pv_attribute: *const std::ffi::c_void,
        cb_attribute: u32,
    ) -> HRESULT;
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> HMODULE;
        fn GetProcAddress(h_module: HMODULE, lp_proc_name: *const u8) -> *const std::ffi::c_void;
        fn GetWindowLongPtrW(hWnd: HWND, nIndex: i32) -> isize;
        fn SetWindowLongPtrW(hWnd: HWND, nIndex: i32, dwNewLong: isize) -> isize;
    }
    unsafe {
        // GWL_EXSTYLE = -20; WS_EX_TOOLWINDOW = 0x80, WS_EX_NOACTIVATE = 0x08000000, WS_EX_APPWINDOW = 0x00040000
        let ex = GetWindowLongPtrW(hwnd, -20);
        let new_ex = (ex & !(0x0004_0000isize)) | 0x0000_0080isize | 0x0800_0000isize;
        SetWindowLongPtrW(hwnd, -20, new_ex);

        let dwm = LoadLibraryA(b"dwmapi.dll\0".as_ptr());
        if dwm != 0 {
            let ptr = GetProcAddress(dwm, b"DwmSetWindowAttribute\0".as_ptr());
            if !ptr.is_null() {
                let set_attr: DwmSetWindowAttributeFn = std::mem::transmute(ptr);
                // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_DONOTROUND = 1
                let no_round: u32 = 1;
                let _ = set_attr(hwnd, 33, &no_round as *const _ as _, std::mem::size_of::<u32>() as u32);
                // DWMWA_BORDER_COLOR = 34, DWMWA_COLOR_NONE = 0xFFFFFFFE
                let no_border: u32 = 0xFFFFFFFE;
                let _ = set_attr(hwnd, 34, &no_border as *const _ as _, std::mem::size_of::<u32>() as u32);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn apply_transparent_overlay_style(_hwnd: isize) {}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn show_overlay_no_activate(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    extern "system" {
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
        fn SetWindowPos(
            hWnd: isize,
            hWndInsertAfter: isize,
            X: i32,
            Y: i32,
            cx: i32,
            cy: i32,
            uFlags: u32,
        ) -> i32;
    }
    unsafe {
        // SW_SHOWNOACTIVATE = 4; HWND_TOPMOST = -1; SWP_NOSIZE|SWP_NOMOVE|SWP_NOACTIVATE|SWP_SHOWWINDOW
        let _ = ShowWindow(hwnd, 4);
        let _ = SetWindowPos(hwnd, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0040);
    }
}

#[cfg(not(windows))]
pub fn show_overlay_no_activate(_hwnd: isize) {}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn hide_overlay(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    extern "system" {
        fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
    }
    unsafe {
        // SW_HIDE = 0
        let _ = ShowWindow(hwnd, 0);
    }
}

#[cfg(not(windows))]
pub fn hide_overlay(_hwnd: isize) {}

#[cfg(windows)]
#[allow(non_snake_case)]
pub fn set_native_window_theme(theme: &str) {
    let saved_hwnd = APP_HWND.load(std::sync::atomic::Ordering::Relaxed);
    if saved_hwnd != 0 {
        apply_native_window_decorations(saved_hwnd, theme);
        return;
    }

    type EnumWindowsProc = unsafe extern "system" fn(hwnd: isize, lparam: isize) -> i32;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowThreadProcessId(hwnd: isize, lpdwProcessId: *mut u32) -> u32;
        fn EnumWindows(lpEnumFunc: EnumWindowsProc, lParam: isize) -> i32;
        fn GetWindowLongW(hWnd: isize, nIndex: i32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessId() -> u32;
    }

    unsafe {
        let my_pid = GetCurrentProcessId();

        unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
            const GWL_STYLE: i32 = -16;
            const WS_CAPTION: u32 = 0x00C00000;
            let (target_pid, list) = &mut *(lparam as *mut (u32, Vec<isize>));
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == *target_pid {
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                if (style & WS_CAPTION) == WS_CAPTION {
                    list.push(hwnd);
                }
            }
            1
        }

        let mut data = (my_pid, Vec::new());
        EnumWindows(enum_proc, &mut data as *mut _ as isize);

        for hwnd in data.1 {
            apply_native_window_decorations(hwnd, theme);
        }
    }
}

#[cfg(not(windows))]
pub fn set_native_window_theme(_theme: &str) {}

pub async fn window_theme_handler(Json(payload): Json<serde_json::Value>) -> Json<serde_json::Value> {
    let theme = payload.get("theme").and_then(|v| v.as_str()).unwrap_or("dark");
    set_native_window_theme(theme);
    Json(serde_json::json!({ "ok": true, "theme": theme }))
}

pub const COMMAND_VERBS: &[&str] = &[
    // Python
    "python", "python2", "python3", "py", "pip", "pip2", "pip3", "pipx", "pytest", "uv",
    "poetry", "pdm", "conda", "mamba", "micromamba", "venv", "virtualenv", "pipenv", "mypy",
    "pyright", "flake8", "black", "isort", "ruff", "autopep8", "pylint", "tox", "nox",
    "invoke", "fabric", "fastapi", "uvicorn", "gunicorn", "flask", "django-admin", "celery",
    "streamlit", "gradio", "jupyter", "ipython", "wheel", "twine",
    // JavaScript / TypeScript / Node / Web
    "node", "nodejs", "npm", "npx", "yarn", "pnpm", "bun", "bunx", "deno", "vite", "next",
    "nuxt", "astro", "svelte", "vue", "angular", "ng", "tsc", "ts-node", "tsx", "eslint",
    "prettier", "webpack", "rollup", "turbopack", "esbuild", "swc", "babel", "jest", "vitest",
    "mocha", "chai", "cypress", "playwright", "puppeteer", "electron", "tauri", "parcel",
    "grunt", "gulp", "lerna", "nx", "turbo", "nodemon", "pm2", "serve", "http-server",
    // Rust
    "cargo", "rustc", "rustup", "rustfmt", "clippy", "cargo-clippy", "cargo-fmt", "cargo-check",
    "cargo-build", "cargo-run", "cargo-test", "wasm-pack", "trunk", "diesel", "sqlx",
    // Go
    "go", "gofmt", "godoc", "golangci-lint", "air", "cobra", "hugo",
    // C / C++
    "gcc", "g++", "clang", "clang++", "clang-format", "clang-tidy", "make", "cmake", "ctest",
    "cpack", "ninja", "meson", "conan", "vcpkg", "gdb", "lldb", "valgrind",
    // Java / Kotlin / Scala / Clojure
    "java", "javac", "javap", "jar", "gradle", "./gradlew", "gradlew", "gradlew.bat", "mvn",
    "./mvnw", "mvnw", "mvnw.cmd", "kotlinc", "kotlin", "scala", "scalac", "sbt", "lein",
    "clojure", "clj", "ant",
    // C# / .NET / F#
    "dotnet", "nuget", "msbuild", "csc", "fsc", "fsi",
    // PHP
    "php", "composer", "artisan", "phpunit", "pecl",
    // Ruby
    "ruby", "gem", "bundle", "bundler", "rails", "rake", "rspec", "irb",
    // Other Languages
    "swift", "swiftc", "xcodebuild", "dart", "flutter", "r", "rscript", "julia", "lua",
    "luajit", "perl", "cpan", "elixir", "mix", "erl", "erlc", "ghc", "ghci", "cabal", "stack", "zig",
    // Databases
    "psql", "mysql", "sqlite3", "mongosh", "mongo", "redis-cli", "prisma", "drizzle-kit", "alembic",
    // VCS & Git
    "git", "gh", "glab", "svn", "hg",
    // Containers & Cloud
    "docker", "docker-compose", "podman", "podman-compose", "kubectl", "helm", "minikube",
    "k9s", "terraform", "vagrant", "ansible", "aws", "az", "gcloud", "firebase", "vercel",
    "netlify", "flyctl", "railway", "heroku",
    // Package Managers
    "apt", "apt-get", "dpkg", "yum", "dnf", "pacman", "zypper", "apk", "brew", "choco",
    "winget", "scoop",
    // Shell & Terminal utilities
    "bash", "sh", "zsh", "fish", "powershell", "pwsh", "cmd", "wsl", "source", "sudo",
    "su", "chmod", "chown", "chgrp", "echo", "cat", "less", "more", "head", "tail", "grep",
    "egrep", "fgrep", "rg", "sed", "awk", "find", "fd", "ls", "dir", "tree", "pwd", "cd",
    "mkdir", "rmdir", "cp", "copy", "mv", "move", "rm", "del", "touch", "clear", "cls",
    "tar", "zip", "unzip", "gzip", "gunzip", "curl", "wget", "ssh", "scp", "sftp", "rsync",
    "ping", "traceroute", "tracert", "netstat", "ss", "ipconfig", "ifconfig", "nslookup",
    "dig", "ps", "top", "htop", "kill", "pkill", "killall", "taskkill", "systemctl",
    "service", "journalctl", "env", "export", "set", "alias", "which", "where", "history",
    "whoami", "id", "uname", "df", "du", "free", "mount", "umount", "crontab",
    // Editors / Decia
    "code", "decia", "vim", "vi", "nano", "emacs", "subl",
];

pub fn is_command_token(raw: &str) -> bool {
    let s = raw.trim();
    if s.is_empty() || s.len() > 300 || s.contains('\n') || s.contains('\r') {
        return false;
    }

    // Direct script execution e.g. ./run.sh, .\build.bat
    if (s.starts_with("./") || s.starts_with(".\\"))
        && (s.ends_with(".sh") || s.ends_with(".bat") || s.ends_with(".cmd") || s.ends_with(".ps1") || s.ends_with(".py") || s.ends_with(".js") || s.contains(' '))
    {
        return true;
    }

    let first = s.split_whitespace().next().unwrap_or("").to_lowercase();
    let cleaned_first = first.strip_prefix("./").or_else(|| first.strip_prefix(".\\")).unwrap_or(&first);

    if COMMAND_VERBS.contains(&cleaned_first) {
        return true;
    }

    // Flags check: tool-name -flag (e.g. "mytool --help")
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() >= 2 && parts[1].starts_with('-') && !is_standard_drive_or_root_path(s) {
        return true;
    }

    false
}

pub fn is_standard_drive_or_root_path(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 2 {
        return false;
    }
    // Windows drive: C:\ or C:/
    let bytes = s.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && (bytes[2] == b'\\' || bytes[2] == b'/') {
        return true;
    }
    // Windows UNC path: \\server\share
    if s.starts_with(r"\\") || s.starts_with("//") {
        return true;
    }
    // Unix standard roots or home
    if s.starts_with("~/") || s.starts_with("/mnt/") {
        return true;
    }
    let unix_roots = [
        "/home/", "/etc/", "/usr/", "/var/", "/tmp/", "/opt/",
        "/root/", "/srv/", "/bin/", "/sbin/", "/dev/", "/proc/", "/sys/"
    ];
    for r in &unix_roots {
        if s.starts_with(r) {
            return true;
        }
    }
    // Generic Unix path starting with '/' with at least two slash segments e.g. "/foo/bar" without whitespace
    if s.starts_with('/') && !s.contains(' ') && s.chars().filter(|&c| c == '/').count() >= 2 {
        return true;
    }
    false
}

pub fn check_path_existence(raw_path: &str, session_id: Option<&str>) -> (bool, bool) {
    let s = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
    if s.is_empty() || s.len() > 300 || s.contains('\n') || s.contains('\r') {
        return (false, false);
    }

    // 1. Direct / native path check
    let direct_path = std::path::Path::new(s);
    if direct_path.exists() {
        return (true, direct_path.is_dir());
    }

    // 2. Windows translation of /mnt/<drive>/... -> <Drive>:\...
    #[cfg(windows)]
    {
        if s.starts_with("/mnt/") && s.len() >= 7 {
            let drive_char = s.chars().nth(5).unwrap_or('c');
            let rest = &s[6..].replace('/', "\\");
            let win_str = format!("{}:{}", drive_char.to_ascii_uppercase(), rest);
            let win_p = std::path::Path::new(&win_str);
            if win_p.exists() {
                return (true, win_p.is_dir());
            }
        }

        // 3. WSL paths accessible from Windows via \\wsl.localhost\<distro>\<path>
        if s.starts_with('/') || s.starts_with("~/") {
            let (installed, distro_opt) = wsl_status();
            if installed {
                let distro = distro_opt.as_deref().unwrap_or("Ubuntu");
                let clean_linux = if let Some(stripped) = s.strip_prefix("~/") {
                    format!("/home/{}/{}", "dev", stripped)
                } else {
                    s.to_string()
                };
                let wsl_share = format!(r"\\wsl.localhost\{}{}", distro, clean_linux.replace('/', "\\"));
                let p = std::path::Path::new(&wsl_share);
                if p.exists() {
                    return (true, p.is_dir());
                }
                let wsl_dollar = format!(r"\\wsl$\{}{}", distro, clean_linux.replace('/', "\\"));
                let p2 = std::path::Path::new(&wsl_dollar);
                if p2.exists() {
                    return (true, p2.is_dir());
                }
            }
        }
    }

    // 4. Session project directory check (SQLite-backed project path)
    if let Some(sid) = session_id {
        if !sid.is_empty() {
            let proj_path = crate::projects::session_project_path(sid);
            if proj_path.exists() && proj_path.is_dir() {
                let candidate = proj_path.join(s);
                if candidate.exists() {
                    return (true, candidate.is_dir());
                }
            }
        }
    }

    // 5. Global projects directory check
    let proj_dir = crate::projects::projects_dir();
    let candidate = proj_dir.join(s);
    if candidate.exists() {
        return (true, candidate.is_dir());
    }

    // 6. Current working directory
    if let Ok(cwd) = std::env::current_dir() {
        let candidate = cwd.join(s);
        if candidate.exists() {
            return (true, candidate.is_dir());
        }
    }

    (false, false)
}

#[derive(serde::Deserialize)]
pub struct InspectTokenReq {
    pub token: String,
    pub session_id: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct InspectTokensBatchReq {
    pub tokens: Vec<String>,
    pub session_id: Option<String>,
}

fn find_exact_file_in_project_dir(root: &std::path::Path, file_name: &str) -> Option<std::path::PathBuf> {
    if file_name.is_empty() || file_name.contains('/') || file_name.contains('\\') || !root.is_dir() {
        return None;
    }
    let direct = root.join(file_name);
    if direct.is_file() && !crate::sandbox::is_protected_decia_path(&direct.to_string_lossy()) {
        return Some(direct);
    }
    let mut queue: std::collections::VecDeque<(std::path::PathBuf, usize)> = std::collections::VecDeque::new();
    queue.push_back((root.to_path_buf(), 0));
    let mut visited = 0usize;
    while let Some((dir, depth)) = queue.pop_front() {
        if depth > 8 || visited > 8000 {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 8000 {
                break;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if matches!(
                    name.as_str(),
                    ".git" | "node_modules" | "target" | ".venv" | "venv" | "__pycache__" | "dist" | "build"
                ) {
                    continue;
                }
                queue.push_back((p, depth + 1));
            } else if p.is_file() && name == file_name && !crate::sandbox::is_protected_decia_path(&p.to_string_lossy()) {
                return Some(p);
            }
        }
    }
    None
}

pub fn classify_project_preview_kind(path: &std::path::Path, size: u64) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" | "bmp" | "ico" | "avif" | "tif" | "tiff"
    ) {
        if size <= 25 * 1024 * 1024 {
            return Some("image");
        }
        return None;
    }
    if matches!(ext.as_str(), "glb" | "gltf" | "obj" | "stl" | "ply") {
        if size <= 30 * 1024 * 1024 {
            return Some("model3d");
        }
        return None;
    }
    const MAX_TEXT_PREVIEW_BYTES: u64 = 512 * 1024;
    if size <= MAX_TEXT_PREVIEW_BYTES {
        let known_text = matches!(
            ext.as_str(),
            "txt" | "md" | "markdown" | "rs" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx"
                | "json" | "jsonc" | "toml" | "yaml" | "yml" | "xml" | "html" | "htm" | "css"
                | "scss" | "less" | "py" | "go" | "java" | "kt" | "c" | "h" | "cpp" | "hpp"
                | "cs" | "rb" | "php" | "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "sql"
                | "csv" | "tsv" | "ini" | "cfg" | "conf" | "env" | "log" | "lock" | "gitignore"
                | "dockerfile" | "makefile" | "vue" | "svelte" | "astro" | "prisma" | "graphql"
                | "proto" | "glsl" | "wgsl" | "hlsl"
        );
        if let Ok(mut f) = fs::File::open(path) {
            use std::io::Read;
            let mut buf = [0u8; 4096];
            if let Ok(n) = f.read(&mut buf) {
                let slice = &buf[..n];
                let has_nul = slice.contains(&0);
                if !has_nul && (known_text || std::str::from_utf8(slice).is_ok()) {
                    return Some("text");
                }
            }
        }
    }
    None
}

pub fn resolve_file_in_session_project(
    session_id: Option<&str>,
    name: &str,
    raw_path: &str,
) -> Option<std::path::PathBuf> {
    let sid = session_id.unwrap_or("").trim();
    let proj_dir = if !sid.is_empty() {
        crate::projects::session_project_path(sid)
    } else {
        std::path::PathBuf::new()
    };

    let clean_path = raw_path.trim().trim_matches('"').trim_matches('\'').trim();
    if !clean_path.is_empty() && (clean_path.contains('/') || clean_path.contains('\\')) {
        let direct = crate::tools::resolve_target_path(clean_path);
        if direct.is_file() && !crate::sandbox::is_protected_decia_path(&direct.to_string_lossy()) {
            return Some(direct);
        }
        if proj_dir.is_dir() {
            let joined = proj_dir.join(clean_path.trim_start_matches(['/', '\\']));
            if joined.is_file() && !crate::sandbox::is_protected_decia_path(&joined.to_string_lossy()) {
                return Some(joined);
            }
        }
    }

    let clean_name = name.trim().trim_matches('"').trim_matches('\'').trim();
    let target_name = if !clean_name.is_empty() && !clean_name.contains('/') && !clean_name.contains('\\') {
        clean_name
    } else if !clean_path.is_empty() && !clean_path.contains('/') && !clean_path.contains('\\') {
        clean_path
    } else {
        ""
    };

    if !target_name.is_empty() && proj_dir.is_dir() {
        if let Some(found) = find_exact_file_in_project_dir(&proj_dir, target_name) {
            return Some(found);
        }
    }
    None
}

pub async fn resolve_project_file_handler(
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    let sid = q.get("session_id").map(|s| s.as_str());
    let name = q.get("name").map(|s| s.as_str()).unwrap_or("");
    let path_arg = q.get("path").map(|s| s.as_str()).unwrap_or("");

    if let Some(found) = resolve_file_in_session_project(sid, name, path_arg) {
        let size = fs::metadata(&found).map(|m| m.len()).unwrap_or(0);
        let preview_kind = classify_project_preview_kind(&found, size);
        let ext = found
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let file_name = found
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        return Json(serde_json::json!({
            "ok": true,
            "found": true,
            "path": found.to_string_lossy().to_string(),
            "name": file_name,
            "ext": ext,
            "size": size,
            "preview_kind": preview_kind
        }));
    }
    Json(serde_json::json!({ "ok": true, "found": false }))
}

pub fn inspect_single_token(token: &str, session_id: Option<&str>) -> serde_json::Value {
    let clean = token.trim();
    if is_command_token(clean) {
        return serde_json::json!({
            "token": clean,
            "kind": "command",
            "is_command": true,
            "exists": false,
            "is_dir": false,
            "is_standard_drive": false,
            "can_open": false,
        });
    }

    let (mut exists, is_dir) = check_path_existence(clean, session_id);
    let is_std_drive = is_standard_drive_or_root_path(clean);
    let mut resolved_path: Option<String> = None;
    let mut preview_kind: Option<&'static str> = None;

    if exists && !is_dir {
        let p = crate::tools::resolve_target_path(clean);
        if p.is_file() && !crate::sandbox::is_protected_decia_path(&p.to_string_lossy()) {
            let sz = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            preview_kind = classify_project_preview_kind(&p, sz);
            resolved_path = Some(p.to_string_lossy().to_string());
        } else if let Some(sid) = session_id.filter(|s| !s.is_empty()) {
            let candidate = crate::projects::session_project_path(sid).join(clean);
            if candidate.is_file() && !crate::sandbox::is_protected_decia_path(&candidate.to_string_lossy()) {
                let sz = fs::metadata(&candidate).map(|m| m.len()).unwrap_or(0);
                preview_kind = classify_project_preview_kind(&candidate, sz);
                resolved_path = Some(candidate.to_string_lossy().to_string());
            }
        }
    } else if !exists && !is_std_drive && !clean.contains('/') && !clean.contains('\\') && clean.contains('.') {
        if let Some(found) = resolve_file_in_session_project(session_id, clean, "") {
            exists = true;
            let sz = fs::metadata(&found).map(|m| m.len()).unwrap_or(0);
            preview_kind = classify_project_preview_kind(&found, sz);
            resolved_path = Some(found.to_string_lossy().to_string());
        }
    }

    let kind = if exists {
        if is_dir { "folder" } else { "file" }
    } else if is_std_drive {
        if clean.ends_with('/') || clean.ends_with('\\') || !clean.contains('.') {
            "folder"
        } else {
            "file"
        }
    } else {
        "text"
    };

    let can_open = exists || is_std_drive;

    serde_json::json!({
        "token": clean,
        "kind": kind,
        "is_command": false,
        "exists": exists,
        "is_dir": is_dir,
        "is_standard_drive": is_std_drive,
        "can_open": can_open,
        "resolved_path": resolved_path,
        "preview_kind": preview_kind,
    })
}

pub async fn inspect_token_handler(Json(req): Json<InspectTokenReq>) -> Json<serde_json::Value> {
    let result = inspect_single_token(&req.token, req.session_id.as_deref());
    Json(serde_json::json!({ "ok": true, "result": result }))
}

pub async fn inspect_tokens_batch_handler(Json(req): Json<InspectTokensBatchReq>) -> Json<serde_json::Value> {
    let mut map = serde_json::Map::new();
    for t in req.tokens {
        let res = inspect_single_token(&t, req.session_id.as_deref());
        map.insert(t, res);
    }
    Json(serde_json::json!({ "ok": true, "results": map }))
}

#[cfg(windows)]
mod win_sleep {
    #[link(name = "kernel32")]
    extern "system" {
        pub fn SetThreadExecutionState(esFlags: u32) -> u32;
    }
    pub const ES_CONTINUOUS: u32 = 0x80000000;
    pub const ES_SYSTEM_REQUIRED: u32 = 0x00000001;
    pub const ES_DISPLAY_REQUIRED: u32 = 0x00000002;
}

pub fn apply_prevent_sleep(enabled: bool) {
    #[cfg(windows)]
    unsafe {
        if enabled {
            win_sleep::SetThreadExecutionState(
                win_sleep::ES_CONTINUOUS | win_sleep::ES_SYSTEM_REQUIRED | win_sleep::ES_DISPLAY_REQUIRED,
            );
        } else {
            win_sleep::SetThreadExecutionState(win_sleep::ES_CONTINUOUS);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
    }
}

// ========================================================
// Cross-platform Native Child WebView Browser Bridge
// (Windows WebView2 / macOS WKWebView / Linux WebKitGTK)
// ========================================================
#[derive(Debug, Clone)]
pub enum ChildBrowserCmd {
    Open { url: String, x: f64, y: f64, w: f64, h: f64 },
    SetBounds { x: f64, y: f64, w: f64, h: f64, visible: bool },
    Navigate { url: String },
    History { delta: i32 },
    Reload,
    Eval { id: u64, js: String },
    Close,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ChildBrowserState {
    pub supported: bool,
    pub active: bool,
    pub url: String,
    pub loading: bool,
}

type ChildBrowserCallback = std::sync::Arc<dyn Fn(ChildBrowserCmd) + Send + Sync + 'static>;
static CHILD_BROWSER_CB: std::sync::RwLock<Option<ChildBrowserCallback>> = std::sync::RwLock::new(None);
static CHILD_BROWSER_STATE: std::sync::RwLock<ChildBrowserState> = std::sync::RwLock::new(ChildBrowserState {
    supported: false,
    active: false,
    url: String::new(),
    loading: false,
});

pub fn set_child_browser_callback<F: Fn(ChildBrowserCmd) + Send + Sync + 'static>(f: F) {
    if let Ok(mut lock) = CHILD_BROWSER_CB.write() {
        *lock = Some(std::sync::Arc::new(f));
    }
    if let Ok(mut st) = CHILD_BROWSER_STATE.write() {
        st.supported = true;
    }
}

pub fn send_child_browser_cmd(cmd: ChildBrowserCmd) -> bool {
    let cb = CHILD_BROWSER_CB.read().ok().and_then(|l| l.clone());
    if let Some(cb) = cb {
        cb(cmd);
        true
    } else {
        false
    }
}

pub fn update_child_browser_state<F: FnOnce(&mut ChildBrowserState)>(f: F) {
    if let Ok(mut st) = CHILD_BROWSER_STATE.write() {
        f(&mut st);
    }
}

pub fn get_child_browser_state() -> ChildBrowserState {
    CHILD_BROWSER_STATE
        .read()
        .map(|s| s.clone())
        .unwrap_or_default()
}

type EvalPendingMap = std::sync::Mutex<std::collections::HashMap<u64, tokio::sync::oneshot::Sender<serde_json::Value>>>;
type EvalChunkMap = std::sync::Mutex<std::collections::HashMap<u64, (usize, Vec<Option<String>>)>>;
static CHILD_EVAL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn child_eval_pending() -> &'static EvalPendingMap {
    static MAP: std::sync::OnceLock<EvalPendingMap> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn child_eval_chunks() -> &'static EvalChunkMap {
    static MAP: std::sync::OnceLock<EvalChunkMap> = std::sync::OnceLock::new();
    MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

pub fn resolve_child_browser_eval(id: u64, value: serde_json::Value) {
    if let Ok(mut c) = child_eval_chunks().lock() {
        c.remove(&id);
    }
    let tx = child_eval_pending().lock().ok().and_then(|mut m| m.remove(&id));
    if let Some(tx) = tx {
        let _ = tx.send(value);
    }
}

pub fn resolve_child_browser_eval_err(id: u64, msg: &str) {
    resolve_child_browser_eval(id, serde_json::json!({ "__err": msg }));
}

pub fn resolve_child_browser_eval_json(id: u64, json_str: &str) {
    match serde_json::from_str::<serde_json::Value>(json_str) {
        Ok(val) => resolve_child_browser_eval(id, val),
        Err(e) => resolve_child_browser_eval_err(id, &format!("eval json parse error: {}", e)),
    }
}

pub fn resolve_child_browser_eval_chunk(id: u64, idx: usize, total: usize, chunk: &str) {
    if total == 0 || idx >= total || total > 128 {
        return;
    }
    let full = {
        let Ok(mut map) = child_eval_chunks().lock() else {
            return;
        };
        let entry = map.entry(id).or_insert_with(|| (total, vec![None; total]));
        if entry.0 != total || idx >= entry.1.len() {
            return;
        }
        entry.1[idx] = Some(chunk.to_string());
        if entry.1.iter().all(|p| p.is_some()) {
            let parts = map.remove(&id).map(|(_, v)| v).unwrap_or_default();
            Some(parts.into_iter().flatten().collect::<String>())
        } else {
            None
        }
    };
    if let Some(joined) = full {
        resolve_child_browser_eval_json(id, &joined);
    }
}

pub async fn eval_child_browser_js(js: String, timeout_ms: u64) -> Result<serde_json::Value, String> {
    let id = CHILD_EVAL_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, rx) = tokio::sync::oneshot::channel();
    if let Ok(mut m) = child_eval_pending().lock() {
        m.insert(id, tx);
    }
    if !send_child_browser_cmd(ChildBrowserCmd::Eval { id, js }) {
        if let Ok(mut m) = child_eval_pending().lock() {
            m.remove(&id);
        }
        return Err("Child browser not supported".to_string());
    }
    match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), rx).await {
        Ok(Ok(val)) => Ok(val),
        _ => {
            if let Ok(mut m) = child_eval_pending().lock() {
                m.remove(&id);
            }
            if let Ok(mut c) = child_eval_chunks().lock() {
                c.remove(&id);
            }
            Err("Child browser eval timed out".to_string())
        }
    }
}
