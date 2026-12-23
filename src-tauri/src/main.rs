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

/// Show the window just below the menu-bar icon, kept on screen.
fn position_under_tray(win: &tauri::WebviewWindow, icon_x: f64, icon_y: f64, icon_w: f64, icon_h: f64) {
    use tauri::{PhysicalPosition, Position};
    let win_w = win.outer_size().map(|s| s.width as f64).unwrap_or(940.0);
    let mut x = icon_x + icon_w / 2.0 - win_w / 2.0;
    if x < 8.0 {
        x = 8.0;
    }
    if let Ok(Some(mon)) = win.current_monitor() {
        let right = mon.size().width as f64 - win_w - 8.0;
        if x > right {
            x = right;
        }
    }
    let y = icon_y + icon_h + 2.0;
    let _ = win.set_position(Position::Physical(PhysicalPosition::new(x as i32, y as i32)));
}

fn toggle_window(app: &tauri::AppHandle, under: Option<(f64, f64, f64, f64)>) {
    if let Some(win) = app.get_webview_window("main") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            if let Some((x, y, w, h)) = under {
                position_under_tray(&win, x, y, w, h);
            }
            let _ = win.show();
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

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![snapshot])
        .setup(|app| {
            // No dock icon: Port Map lives in the menu bar.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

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
                        rect,
                        ..
                    } = event
                    {
                        let win = tray.app_handle().get_webview_window("main");
                        let scale = win.and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
                        let p = rect.position.to_physical::<f64>(scale);
                        let s = rect.size.to_physical::<f64>(scale);
                        toggle_window(
                            tray.app_handle(),
                            Some((p.x, p.y, s.width, s.height)),
                        );
                    }
                })
                .build(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Port Map failed to start");
}
