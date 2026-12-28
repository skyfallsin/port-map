#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use port_map::scan;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

static DEMO: AtomicBool = AtomicBool::new(false);

#[tauri::command]
async fn snapshot() -> Result<scan::Snapshot, String> {
    let demo = DEMO.load(Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || scan::snapshot(demo))
        .await
        .map_err(|e| e.to_string())
}

/// Opens a mounted volume in Finder. Restricted to real mount points so the UI
/// can only ask to reveal a drive, nothing else on disk.
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {
    let ok = path.starts_with("/Volumes/") && !path.contains("..") && path.len() > 9;
    if !ok {
        return Err("not a mount point".into());
    }
    std::process::Command::new("open")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn toggle_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) && win.is_focused().unwrap_or(false) {
            let _ = win.hide();
            #[cfg(target_os = "macos")]
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
        } else {
            #[cfg(target_os = "macos")]
            let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let demo = args.iter().any(|a| a == "--demo") || std::env::var("PORT_MAP_DEMO").is_ok();
    DEMO.store(demo, Ordering::Relaxed);

    // `port-map --json` prints one scan and exits, for checking readings without the window.
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string_pretty(&scan::snapshot(demo)).unwrap());
        return;
    }
    // `port-map --mcp` runs as an MCP server on stdio, so an agent can read the map as a tool.
    if args.iter().any(|a| a == "--mcp") {
        port_map::mcp::serve();
        return;
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![snapshot, reveal])
        .setup(|app| {
            // Full dock presence + normal focus while a window is open; drops to
            // no-dock Accessory only when everything is hidden.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Regular);

            if let Some(win) = app.get_webview_window("main") {
                let _ = win.center();
                let _ = win.show();
                let _ = win.set_focus();
            }

            let quit = MenuItem::with_id(app, "quit", "Quit Port Map", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&quit])?;

            TrayIconBuilder::with_id("main")
                .icon_templated(
                    tauri::image::Image::from_bytes(include_bytes!("../icons/tray@2x.png"))
                        .expect("tray icon"),
                )
                .tooltip("Port Map")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    if event.id.as_ref() == "quit" {
                        app.exit(0);
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_window(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .on_window_event(|win, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = win.hide();
                #[cfg(target_os = "macos")]
                let _ = win
                    .app_handle()
                    .set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
        })
        .run(tauri::generate_context!())
        .expect("Port Map failed to start");
}
