#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::SocketAddr;
use tauri::Manager;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

fn main() {
    decia::platform::init_app_identity();
    if !decia::platform::acquire_single_instance_lock("Decia_Application_Single_Instance_Mutex_v1") {
        if let Ok(addr) = "127.0.0.1:8787".parse::<SocketAddr>() {
            if let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(400)) {
                let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(400)));
                use std::io::Write;
                let _ = stream.write_all(b"POST /api/window/focus HTTP/1.1\r\nHost: 127.0.0.1:8787\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
        }
        decia::platform::focus_existing_app_window();
        return;
    }
    decia::browser::kill_orphaned_browser_processes();
    decia::browser::cleanup_all_profiles();

    std::thread::spawn(|| {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(_) => return,
        };
        rt.block_on(async {
            let addr: SocketAddr = "127.0.0.1:8787".parse().unwrap();
            decia::run_server(addr, None).await;
        });
    });

    let _ = tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();

            let handle_cb = app.handle().clone();
            decia::platform::set_show_window_callback(move || {
                if let Some(win) = handle_cb.webview_windows().values().next() {
                    if decia::storage::is_window_maximized() {
                        let _ = win.maximize();
                    }
                    let _ = win.show();
                    let _ = win.unminimize();
                    let _ = win.set_focus();
                }
            });

            // Set up System Tray
            if let Some(icon) = app.default_window_icon() {
                let open_item = MenuItemBuilder::with_id("open", "Open Decia").build(app)?;
                let exit_item = MenuItemBuilder::with_id("exit", "Exit").build(app)?;
                let tray_menu = MenuBuilder::new(app)
                    .items(&[&open_item, &exit_item])
                    .build()?;

                let _tray = TrayIconBuilder::new()
                    .icon(icon.clone())
                    .tooltip("Decia")
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| {
                        match event.id().as_ref() {
                            "open" => {
                                if let Some(win) = app.webview_windows().values().next() {
                                    if decia::storage::is_window_maximized() {
                                        let _ = win.maximize();
                                    }
                                    let _ = win.show();
                                    let _ = win.unminimize();
                                    let _ = win.set_focus();
                                }
                            }
                            "exit" => {
                                decia::platform::apply_prevent_sleep(false);
                                decia::browser::close_browser_sync();
                                app.exit(0);
                            }
                            _ => {}
                        }
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                            let app = tray.app_handle();
                            if let Some(win) = app.webview_windows().values().next() {
                                if decia::storage::is_window_maximized() {
                                    let _ = win.maximize();
                                }
                                let _ = win.show();
                                let _ = win.unminimize();
                                let _ = win.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }

            // Prepare native window decorations BEFORE showing window so there is ZERO startup flash
            if let Some(win) = handle.webview_windows().values().next() {
                if decia::storage::is_window_maximized() {
                    let _ = win.maximize();
                }
                #[cfg(windows)]
                {
                    if let Ok(hwnd) = win.hwnd() {
                        decia::platform::apply_native_window_decorations(hwnd.0 as isize, "dark");
                    }
                }
                let _ = win.show();
                decia::storage::enable_window_state_tracking();
            }

            std::thread::spawn(move || {
                // Ensure theme is applied and handle fallback redirect
                for _ in 0..10 {
                    decia::platform::set_native_window_theme("dark");
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }

                // Fallback watchdog: only redirect if STILL on local splash screen and not yet on 8787
                std::thread::sleep(std::time::Duration::from_millis(10000));
                if let Some(win) = handle.webview_windows().values().next() {
                    if let Ok(current_url) = win.url() {
                        if !current_url.as_str().contains("8787") {
                            let _ = win.eval("if (!window.redirected) { window.location.replace('http://127.0.0.1:8787?desktop=1'); }");
                        }
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::Focused(focused) => {
                    if *focused {
                        let _ = window.show();
                    }
                }
                tauri::WindowEvent::Resized(_) => {
                    if let Ok(is_min) = window.is_minimized() {
                        if !is_min {
                            if let Ok(is_max) = window.is_maximized() {
                                decia::storage::set_window_maximized(is_max);
                            }
                        }
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    if decia::storage::is_keep_in_tray_enabled() {
                        api.prevent_close();
                        let _ = window.hide();
                        #[cfg(windows)]
                        {
                            if let Ok(h) = window.hwnd() {
                                let hwnd_raw = h.0 as isize;
                                unsafe extern "system" {
                                    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
                                    fn GetAncestor(hWnd: isize, gaFlags: u32) -> isize;
                                }
                                unsafe {
                                    const GA_ROOT: u32 = 2;
                                    const SW_HIDE: i32 = 0;
                                    let root = GetAncestor(hwnd_raw, GA_ROOT);
                                    if root != 0 && root != hwnd_raw {
                                        ShowWindow(root, SW_HIDE);
                                    }
                                    ShowWindow(hwnd_raw, SW_HIDE);
                                }
                            }
                            let saved_hwnd = decia::platform::get_app_hwnd();
                            if saved_hwnd != 0 {
                                unsafe extern "system" {
                                    fn ShowWindow(hWnd: isize, nCmdShow: i32) -> i32;
                                }
                                unsafe {
                                    ShowWindow(saved_hwnd, 0);
                                }
                            }
                        }
                    } else {
                        decia::platform::apply_prevent_sleep(false);
                        decia::browser::close_browser_sync();
                        if let Ok(is_min) = window.is_minimized() {
                            if !is_min {
                                if let Ok(is_max) = window.is_maximized() {
                                    decia::storage::set_window_maximized(is_max);
                                }
                            }
                        }
                    }
                }
                tauri::WindowEvent::Destroyed => {
                    decia::platform::apply_prevent_sleep(false);
                    decia::browser::close_browser_sync();
                }
                _ => {}
            }
        })
        .run(tauri::generate_context!());
}
