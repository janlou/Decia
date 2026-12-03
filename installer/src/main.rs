#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;
use tauri::Manager;

static PAYLOAD_GZ: &[u8] = include_bytes!("../../target/desktop/decia_payload.gz");
static ICON_BYTES: &[u8] = include_bytes!("../../assets/icon.ico");

#[tauri::command]
fn get_default_install_dir() -> String {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        return format!("{}\\Decia", local_app_data);
    }
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        return format!("{}\\AppData\\Local\\Decia", user_profile);
    }
    "C:\\Decia".to_string()
}

#[tauri::command]
fn perform_install(target_dir: String) -> Result<String, String> {
    let path = PathBuf::from(&target_dir);
    if !path.exists() {
        fs::create_dir_all(&path).map_err(|e| format!("Failed to create directory: {}", e))?;
    }

    // 1. Decompress and write Decia.exe
    let mut gz_decoder = flate2::read::GzDecoder::new(PAYLOAD_GZ);
    let mut exe_bytes = Vec::new();
    gz_decoder
        .read_to_end(&mut exe_bytes)
        .map_err(|e| format!("Decompression error: {}", e))?;

    let exe_path = path.join("Decia.exe");
    fs::write(&exe_path, &exe_bytes).map_err(|e| format!("Write Decia.exe failed: {}", e))?;

    // 2. Write icon.ico
    let icon_path = path.join("icon.ico");
    fs::write(&icon_path, ICON_BYTES).map_err(|e| format!("Write icon.ico failed: {}", e))?;

    // 3. Create Desktop shortcut
    let desktop_dir = std::env::var("USERPROFILE")
        .map(|p| format!("{}\\Desktop", p))
        .unwrap_or_default();

    if !desktop_dir.is_empty() {
        let lnk_path = format!("{}\\Decia.lnk", desktop_dir);
        let ps_cmd = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.IconLocation='{},0';$s.Save()",
            lnk_path, exe_path.display(), icon_path.display()
        );
        let _ = Command::new("powershell").arg("-NoProfile").arg("-Command").arg(&ps_cmd).output();
    }

    // 4. Create Start Menu shortcut
    if let Ok(app_data) = std::env::var("APPDATA") {
        let sm_dir = format!("{}\\Microsoft\\Windows\\Start Menu\\Programs\\Decia", app_data);
        let _ = fs::create_dir_all(&sm_dir);
        let sm_lnk = format!("{}\\Decia.lnk", sm_dir);
        let ps_cmd = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.IconLocation='{},0';$s.Save()",
            sm_lnk, exe_path.display(), icon_path.display()
        );
        let _ = Command::new("powershell").arg("-NoProfile").arg("-Command").arg(&ps_cmd).output();
    }

    // 5. Write uninstaller script and Registry
    let uninstall_cmd = format!(
        "@echo off\r\ntaskkill /F /IM Decia.exe >nul 2>&1\r\ndel /Q \"{}\" >nul 2>&1\r\ndel /Q \"{}\" >nul 2>&1\r\nrd /S /Q \"{}\" >nul 2>&1\r\nreg delete \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /f >nul 2>&1\r\necho Decia has been uninstalled.\r\n",
        format!("{}\\Decia.lnk", desktop_dir),
        icon_path.display(),
        path.display()
    );
    let _ = fs::write(path.join("uninstall.cmd"), uninstall_cmd);

    // Register in HKCU Uninstall
    let reg_cmd = format!(
        "reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /v \"DisplayName\" /d \"Decia AI Agent\" /f && \
         reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /v \"DisplayIcon\" /d \"{}\" /f && \
         reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /v \"DisplayVersion\" /d \"0.1.0\" /f && \
         reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /v \"Publisher\" /d \"Decia Project\" /f && \
         reg add \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Decia\" /v \"UninstallString\" /d \"cmd.exe /c {}\" /f",
        icon_path.display(),
        path.join("uninstall.cmd").display()
    );
    let _ = Command::new("cmd").arg("/c").arg(&reg_cmd).output();

    Ok("OK".to_string())
}

#[tauri::command]
fn launch_decia(target_dir: String, app_handle: tauri::AppHandle) -> Result<(), String> {
    let exe_path = PathBuf::from(&target_dir).join("Decia.exe");
    let _ = Command::new(&exe_path).spawn().map_err(|e| format!("Failed to launch Decia: {}", e))?;
    app_handle.exit(0);
    Ok(())
}

#[tauri::command]
fn close_installer(app_handle: tauri::AppHandle) {
    app_handle.exit(0);
}

#[tauri::command]
fn minimize_installer(window: tauri::Window) {
    let _ = window.minimize();
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_default_install_dir,
            perform_install,
            launch_decia,
            close_installer,
            minimize_installer
        ])
        .run(tauri::generate_context!())
        .expect("error while running decia setup");
}
