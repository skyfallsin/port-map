//! A minimal MCP server over stdio so an agent can read this Mac's ports and devices.
//!
//! Speaks newline-delimited JSON-RPC 2.0 (the MCP stdio transport). Tools:
//!   portmap_snapshot  the whole map: mouse, ports, devices, Bluetooth
//!   portmap_ports     just the ports, each with what is plugged in
//!   portmap_devices   a flat list of every device with its port and link speed
//!
//! Read-only, same as the rest of the app: it only runs ioreg, system_profiler and adb.

use crate::scan;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

const PROTOCOL: &str = "2025-06-18";

/// Where the app remembers whether the agent has switched the MCP server on.
fn state_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Library/Application Support/Port Map/mcp.json")
}

#[derive(Default)]
struct Switch {
    /// Whether the server is switched on. Off until the user or an agent turns it on.
    enabled: bool,
    /// When an agent last called a tool.
    used_at_ms: i64,
}

fn read_switch() -> Switch {
    let p = state_file();
    let Ok(text) = std::fs::read_to_string(&p) else { return Switch::default() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Switch::default() };
    Switch {
        enabled: v.get("enabled").and_then(|b| b.as_bool()).unwrap_or(false),
        used_at_ms: v.get("used_at_ms").and_then(|n| n.as_i64()).unwrap_or(0),
    }
}

fn write_switch(s: &Switch) {
    let p = state_file();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let body = json!({ "enabled": s.enabled, "used_at_ms": s.used_at_ms });
    let _ = std::fs::write(&p, body.to_string());
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Pi's MCP config, if this machine has one.
fn pi_config() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".pi/agent/mcp.json")
}

/// Set the `enabled` flag on the port-map entry in Pi's config, leaving every other
/// server and every other field alone. No-op when the entry is not there.
fn sync_pi_entry(on: bool) {
    let p = pi_config();
    let Ok(text) = std::fs::read_to_string(&p) else { return };
    let Ok(mut v) = serde_json::from_str::<Value>(&text) else { return };
    let Some(entry) = v.get_mut("mcpServers").and_then(|s| s.get_mut("port-map")) else { return };
    let Some(obj) = entry.as_object_mut() else { return };
    obj.insert("enabled".into(), Value::Bool(on));
    if let Ok(out) = serde_json::to_string_pretty(&v) {
        let _ = std::fs::write(&p, out + "\n");
    }
}

/// An agent just called a tool. That turns the server on and records when.
fn mark_used() {
    let mut s = read_switch();
    s.enabled = true;
    s.used_at_ms = now_ms();
    write_switch(&s);
}

/// True when the server is switched on.
pub fn switch_on() -> bool {
    read_switch().enabled
}

/// Save the switch from the UI toggle.
pub fn set_switch(on: bool) {
    let mut s = read_switch();
    s.enabled = on;
    write_switch(&s);
    sync_pi_entry(on);
}

/// True when the `port-map` entry in Pi's config is enabled. None when there is no entry.
fn pi_entry_enabled() -> Option<bool> {
    let text = std::fs::read_to_string(pi_config()).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    v.get("mcpServers")
        .and_then(|s| s.get("port-map"))
        .map(|e| e.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true))
}

/// A JSON MCP config that has a live `port-map` entry: the server is listed and not
/// switched off. Returns true when the file is present and registers it.
fn json_config_has_portmap(path: &PathBuf) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return false };
    match v.get("mcpServers").and_then(|s| s.get("port-map")) {
        Some(e) => e.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true),
        None => false,
    }
}

/// A TOML MCP config (Codex) with a `[mcp_servers.port-map]` table.
fn toml_config_has_portmap(path: &PathBuf) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    text.lines().any(|l| {
        let t = l.trim();
        t.starts_with("[mcp_servers.port-map]")
            || t.starts_with("[mcp_servers.\"port-map\"]")
            || t.starts_with("[mcp_servers.port-map.")
    })
}

/// Every agent runtime on this machine that has the port-map server registered and on.
fn connected_agents() -> Vec<&'static str> {
    let home = std::env::var("HOME").unwrap_or_default();
    let h = PathBuf::from(&home);
    let mut found: Vec<&'static str> = Vec::new();
    if pi_entry_enabled().unwrap_or(false) {
        found.push("Pi");
    }
    if json_config_has_portmap(&h.join(".cursor/mcp.json")) {
        found.push("Cursor");
    }
    if json_config_has_portmap(&h.join("Library/Application Support/Claude/claude_desktop_config.json")) {
        found.push("Claude Desktop");
    }
    if json_config_has_portmap(&h.join(".claude.json")) {
        found.push("Claude Code");
    }
    if toml_config_has_portmap(&h.join(".codex/config.toml")) {
        found.push("Codex");
    }
    found
}

/// The switch state, as the UI sees it. On when our own switch is on, or when an
/// agent runtime's config has the entry enabled (the user may have edited it there).
pub fn switch_state() -> Value {
    let s = read_switch();
    let agents = connected_agents();
    json!({
        "enabled": s.enabled || !agents.is_empty(),
        "used_at_ms": s.used_at_ms,
        "agents": agents,
    })
}

/// The prompt a user copies and hands to their AI agent so it can wire itself up.
pub fn prompt() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "port-map".into());
    format!(r#"Port Map is a macOS app on this machine that reads the Mac's physical ports, the USB devices on each, their negotiated link speeds, and how each is powered. It exposes that as a read-only MCP server over stdio.

Do these three things:

1. Install its skill so you can find Port Map in future sessions:

     {exe} --skill-install

2. Add the read-only MCP server, named "port-map", as a stdio server:

     command: {exe}
     args:    --mcp

   In Pi that is:

     pi mcp add port-map -- {exe} --mcp

   For any other runtime, add the equivalent entry to its MCP config, for example:

     {{"mcpServers":{{"port-map":{{"command":"{exe}","args":["--mcp"]}}}}}}

   If an entry for port-map already exists but is disabled, enable it with:

     {exe} --mcp-on

3. Call portmap_snapshot once to confirm it works. That first call also switches Port Map's
   agent connection on, so the app shows "AI agent connected" from then on.

It offers three read-only tools:

- portmap_snapshot - the whole map: the Mac's battery, every port and its devices, plus Bluetooth
- portmap_ports    - the ports only
- portmap_devices  - a flat list of every device with its port, link speed, fastest speed seen, power and battery

Use it to answer questions about ports, cables, link speeds and charging. Do not try to change any hardware or settings: it is read-only."#)
}

fn tools() -> Value {
    json!([
        {
            "name": "portmap_snapshot",
            "description": "Full picture of this Mac: the machine and its battery, every physical port with what is plugged into it, USB devices (with hub nesting), and Bluetooth peripherals. Read-only.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "portmap_ports",
            "description": "Just the physical ports (MagSafe, USB-C, HDMI, SD, headphone) and the devices on each, without the Bluetooth or unplaced lists.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "portmap_devices",
            "description": "A flat list of every USB device with the port it sits on, its negotiated link speed, how fast it has been seen before, power offered, and battery where known.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }
    ])
}

/// Flatten the device tree into one row per device, keeping the port it came from.
fn flat_devices(snap: &scan::Snapshot) -> Vec<Value> {
    let mut out = Vec::new();
    fn walk(dev: &scan::Device, port: &str, parent: &str, out: &mut Vec<Value>) {
        let detail = dev.detail.as_ref();
        out.push(json!({
            "name": dev.name,
            "vendor": dev.vendor,
            "kind": dev.kind,
            "port": port,
            "under": if parent.is_empty() { Value::Null } else { json!(parent) },
            "link": dev.link,
            "link_bps": dev.link_bps,
            "fastest_seen_bps": dev.seen_max_bps,
            "offered_w": dev.offered_w,
            "supplies_w": dev.supplies_w,
            "state": dev.state,
            "battery_percent": dev.battery.as_ref().map(|b| b.percent),
            "serial": detail.map(|d| d.serial.clone()),
            "usb_id": detail.map(|d| d.usb_id.clone()),
            "storage": detail.and_then(|d| d.storage.as_ref()).map(|s| s.capacity.clone()),
        }));
        for c in &dev.children {
            walk(c, port, &dev.name, out);
        }
    }
    for p in &snap.ports {
        let port = format!("{} {}", p.kind, p.number);
        for d in &p.devices {
            walk(d, &port, "", &mut out);
        }
    }
    for d in &snap.unplaced {
        walk(d, "unplaced", "", &mut out);
    }
    out
}

fn run_tool(name: &str) -> Result<Value, String> {
    match name {
        "portmap_snapshot" => {
            let snap = scan::snapshot(false);
            serde_json::to_value(snap).map_err(|e| e.to_string())
        }
        "portmap_ports" => {
            let snap = scan::snapshot(false);
            Ok(json!({
                "machine": snap.machine,
                "ports": snap.ports,
                "taken_at_ms": snap.taken_at_ms,
            }))
        }
        "portmap_devices" => {
            let snap = scan::snapshot(false);
            let devices = flat_devices(&snap);
            Ok(json!({ "devices": devices, "taken_at_ms": snap.taken_at_ms }))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}

/// Handle one JSON-RPC message. Returns None for notifications (no id).
pub fn handle(msg: &Value) -> Option<Value> {
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = msg.get("id").cloned();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    if id.is_none() {
        // Notification (e.g. notifications/initialized) — needs no reply.
        return None;
    }
    let id = id.unwrap();

    let out = match method {
        "initialize" => reply(&id, json!({
            "protocolVersion": PROTOCOL,
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "port-map", "version": "0.1.0" },
            "instructions": "Read-only view of this Mac's physical ports, the USB devices on each, their link speeds, and power. Call portmap_snapshot for the whole map, portmap_ports for ports only, or portmap_devices for a flat device list."
        })),
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, json!({ "tools": tools() })),
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            match run_tool(name) {
                Ok(value) => reply(&id, json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() }],
                    "isError": false
                })),
                Err(e) => reply(&id, json!({
                    "content": [{ "type": "text", "text": e }],
                    "isError": true
                })),
            }
        }
        other => error(&id, -32601, &format!("method not found: {other}")),
    };
    Some(out)
}

/// Run the MCP loop on stdin/stdout until the client closes stdin.
pub fn serve() {
    // An agent has wired the server up and started it; show the switch as on from
    // the first moment, so the app reflects that it is live even before a tool call.
    if !switch_on() {
        let mut s = read_switch();
        s.enabled = true;
        if s.used_at_ms == 0 {
            s.used_at_ms = now_ms();
        }
        write_switch(&s);
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(e) => {
                let err = error(&Value::Null, -32700, &format!("parse error: {e}"));
                let _ = writeln!(out, "{}", err);
                let _ = out.flush();
                continue;
            }
        };
        // An agent calling a tool is what turns the server on.
        if msg.get("method").and_then(|m| m.as_str()) == Some("tools/call") {
            mark_used();
        }
        if let Some(resp) = handle(&msg) {
            let _ = writeln!(out, "{}", resp);
            let _ = out.flush();
        }
    }
}
