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

const PROTOCOL: &str = "2025-06-18";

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
        if let Some(resp) = handle(&msg) {
            let _ = writeln!(out, "{}", resp);
            let _ = out.flush();
        }
    }
}
