#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use port_map::scan;
use std::sync::atomic::{AtomicBool, Ordering};

static DEMO: AtomicBool = AtomicBool::new(false);

#[tauri::command]
async fn snapshot() -> Result<scan::Snapshot, String> {
    let demo = DEMO.load(Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || scan::snapshot(demo))
        .await
        .map_err(|e| e.to_string())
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
        .run(tauri::generate_context!())
        .expect("Port Map failed to start");
}
