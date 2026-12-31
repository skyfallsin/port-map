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

/// Network interfaces, read separately from the port tree. It costs several seconds
/// (macOS's airport profiler is slow), so the window asks for it on its own and far
/// less often than it refreshes the ports.
#[tauri::command]
async fn network() -> Result<serde_json::Value, String> {
    let demo = DEMO.load(Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let mut snap = scan::snapshot(demo);
        let mut net = if demo {
            snap.network.take().unwrap_or_default()
        } else {
            port_map::network::snapshot()
        };
        port_map::network::annotate(&mut net, &mut snap);
        serde_json::to_value(net).unwrap_or(serde_json::Value::Null)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Real physical disks. Like the network read, one `diskutil info` per disk is too
/// slow for the fast port refresh, so the window asks for it on its own slow tick.
#[tauri::command]
async fn disks() -> Result<serde_json::Value, String> {
    let demo = DEMO.load(Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        serde_json::to_value(scan::read_disks(demo)).unwrap_or(serde_json::Value::Null)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Every device that has findings recorded, joined with its remembered name, vendor and
/// kind so the UI can list them grouped by type even when nothing is plugged in. A key
/// with no remembered identity still appears, named from its own findings where it can.
#[tauri::command]
fn saved_devices() -> serde_json::Value {
    let store = port_map::findings::Findings::load(&port_map::findings::path());
    let mem = scan::Memory::load(&scan::memory_path());
    let mut out: Vec<serde_json::Value> = Vec::new();
    for (key, df) in &store.by_key {
        let known = mem.devices.get(key);
        let cur = df.current();
        // Name: the remembered name, else a corrected `name` finding, else `maker`, else the key.
        let name = known
            .map(|k| k.name.clone())
            .or_else(|| cur.get("name").map(|e| e.value.clone()))
            .or_else(|| cur.get("maker").map(|e| e.value.clone()))
            .unwrap_or_else(|| key.clone());
        let vendor = known.map(|k| k.vendor.clone()).unwrap_or_default();
        let kind = known.map(|k| k.kind.clone()).unwrap_or_else(|| "other".into());
        out.push(serde_json::json!({
            "key": key,
            "name": name,
            "vendor": vendor,
            "kind": kind,
            "findings": port_map::findings::view(Some(df)),
        }));
    }
    serde_json::Value::Array(out)
}

/// A device's findings for the drawer, keyed the same way the MCP tools key them.
#[tauri::command]
fn device_findings(usb_id: Option<String>, serial: Option<String>, ecid: Option<String>) -> serde_json::Value {
    let key = port_map::findings::key_from_parts(usb_id.as_deref(), serial.as_deref(), ecid.as_deref());
    let store = port_map::findings::Findings::load(&port_map::findings::path());
    match key.as_deref() {
        Some(k) => serde_json::json!({ "key": k, "findings": port_map::findings::view(store.get(k)) }),
        None => serde_json::json!({ "key": serde_json::Value::Null, "findings": port_map::findings::view(None) }),
    }
}

/// Record a finding from the drawer. Same store and shape as the MCP write tool.
#[tauri::command]
fn record_device_finding(
    usb_id: Option<String>,
    serial: Option<String>,
    ecid: Option<String>,
    field: Option<String>,
    value: String,
    source: Option<String>,
) -> Result<serde_json::Value, String> {
    if value.trim().is_empty() {
        return Err("A finding needs a non-empty value.".to_string());
    }
    let key = port_map::findings::key_from_parts(usb_id.as_deref(), serial.as_deref(), ecid.as_deref())
        .ok_or_else(|| "This device has no stable identity to record a finding against.".to_string())?;
    let fpath = port_map::findings::path();
    let mut store = port_map::findings::Findings::load(&fpath);
    store.record(&key, field.as_deref().unwrap_or("note"), &value, source.as_deref().unwrap_or("you"));
    store.save(&fpath);
    Ok(serde_json::json!({ "key": key, "findings": port_map::findings::view(store.get(&key)) }))
}

/// Drop every finding recorded against one device.
#[tauri::command]
fn clear_device_findings(usb_id: Option<String>, serial: Option<String>, ecid: Option<String>) -> Result<serde_json::Value, String> {
    let key = port_map::findings::key_from_parts(usb_id.as_deref(), serial.as_deref(), ecid.as_deref())
        .ok_or_else(|| "This device has no stable identity.".to_string())?;
    let fpath = port_map::findings::path();
    let mut store = port_map::findings::Findings::load(&fpath);
    store.clear(&key);
    store.save(&fpath);
    Ok(serde_json::json!({ "key": key, "findings": port_map::findings::view(store.get(&key)) }))
}

/// The MCP server switch as the UI shows it: on/off plus when an agent last used it.
#[tauri::command]
fn mcp_state() -> serde_json::Value {    port_map::mcp::switch_state()
}

/// Turn the MCP server on or off from the top-right control.
#[tauri::command]
fn mcp_set(on: bool) -> serde_json::Value {
    port_map::mcp::set_switch(on);
    port_map::mcp::switch_state()
}

/// The prompt to hand an AI agent so it can add Port Map's MCP server itself.
#[tauri::command]
fn mcp_prompt() -> String {
    port_map::mcp::prompt()
}

/// Whether the skill stub is installed for any agent on this machine.
#[tauri::command]
fn skill_state() -> serde_json::Value {
    port_map::skill::status()
}

/// Install the skill stub into each installed agent's skills directory.
#[tauri::command]
fn skill_install() -> serde_json::Value {
    port_map::skill::install()
}

/// Remove the skill stub this app installed.
#[tauri::command]
fn skill_remove() -> serde_json::Value {
    port_map::skill::remove()
}

/// Opens an http(s) URL in the default browser. Restricted to web links so a finding's
/// Amazon link can be clicked, and nothing else can be launched.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("only http(s) links can be opened".into());
    }
    std::process::Command::new("open")
        .arg(&url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens a mounted volume in Finder. Restricted to real mount points so the UI
/// can only ask to reveal a drive, nothing else on disk.
#[tauri::command]
fn reveal(path: String) -> Result<(), String> {    let ok = path.starts_with("/Volumes/") && !path.contains("..") && path.len() > 9;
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
        println!("{}", serde_json::to_string_pretty(&scan::snapshot_full(demo)).unwrap());
        return;
    }
    // `port-map --mcp` runs as an MCP server on stdio, so an agent can read the map as a tool.
    if args.iter().any(|a| a == "--mcp") {
        port_map::mcp::serve();
        return;
    }
    // `port-map --mcp-on` / `--mcp-off` flip the switch from outside the window.
    if args.iter().any(|a| a == "--mcp-on") {
        port_map::mcp::set_switch(true);
        println!("MCP server on");
        return;
    }
    if args.iter().any(|a| a == "--mcp-off") {
        port_map::mcp::set_switch(false);
        println!("MCP server off");
        return;
    }
    // `port-map --mcp-status` prints the switch as the window shows it.
    if args.iter().any(|a| a == "--mcp-status") {
        port_map::mcp::sync_pi_timeout();
        println!("{}", port_map::mcp::switch_state());
        return;
    }
    // `port-map --mcp-prompt` prints the prompt to give an agent.
    if args.iter().any(|a| a == "--mcp-prompt") {
        println!("{}", port_map::mcp::prompt());
        return;
    }
    // `port-map --skill` prints the live guide the installed stub points at.
    if args.iter().any(|a| a == "--skill") {
        println!("{}", port_map::skill::guide());
        return;
    }
    // `port-map --skill-install` / `--skill-remove` / `--skill-status` manage the stub
    // an agent discovers Port Map through, the way `rex skill setup` does.
    if args.iter().any(|a| a == "--skill-install") {
        println!("{}", port_map::skill::install());
        return;
    }
    if args.iter().any(|a| a == "--skill-remove") {
        println!("{}", port_map::skill::remove());
        return;
    }
    if args.iter().any(|a| a == "--skill-status") {
        println!("{}", port_map::skill::status());
        return;
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            snapshot,
            network,
            disks,
            device_findings,
            saved_devices,
            record_device_finding,
            clear_device_findings,
            open_url,
            reveal,
            mcp_state,
            mcp_set,
            mcp_prompt,
            skill_state,
            skill_install,
            skill_remove
        ])
        .setup(|app| {
            // Full dock presence + normal focus while a window is open; drops to
            // no-dock Accessory only when everything is hidden.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Regular);

            if let Some(win) = app.get_webview_window("main") {
                // Open at the size the window was last left at, if one was stored. The
                // size is in logical points, so it comes back the same on a display of
                // another scale. The window is still centered.
                if let Some(size) = port_map::window::load() {
                    let _ = win.set_size(tauri::LogicalSize::new(size.width, size.height));
                }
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
            // Remember where the resize left the window. Logical points, so the size
            // survives a move to a display of another scale.
            if let tauri::WindowEvent::Resized(size) = event {
                if size.width > 0 && size.height > 0 {
                    let scale = win.scale_factor().unwrap_or(1.0);
                    port_map::window::remember(
                        size.width as f64 / scale,
                        size.height as f64 / scale,
                    );
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Port Map failed to start");
}
