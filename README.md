# Port Map

A small Mac app that draws every physical port, what is plugged into each, and whether each
device is gaining charge, holding level, or losing charge while plugged in.

    cd src-tauri
    cargo tauri dev                 # run it
    cargo tauri build --debug       # make "Port Map.app" under target/debug/bundle/macos
    cargo test                      # fixture checks for the port and battery logic
    target/debug/port-map --json    # print one scan without opening the window
    target/debug/port-map --demo    # open the window on sample data
    target/debug/port-map --mcp     # run an MCP server on stdio for an agent

Everything is read-only: `ioreg`, `system_profiler`, and `adb` when it is installed.
Battery readings exist only for the Mac itself and for Android devices (a Quest included) with
USB debugging turned on. Other devices show what the port offers, not what they draw.

How USB devices are tied to a physical port is a rule of thumb for Apple silicon laptops
(see `place` in `src-tauri/src/scan.rs`); devices it cannot place are listed separately.

## Agent access

An agent can read the map over MCP. Point it at the binary with `--mcp`; it speaks JSON-RPC
over stdio and offers three read-only tools:

- `portmap_snapshot` — the machine and its battery, every port with its devices, plus Bluetooth
- `portmap_ports` — the ports only
- `portmap_devices` — a flat list of every device, with its port, link speed, fastest speed seen, power and battery

To register it with Pi:

    pi mcp add port-map -- ~/.local/bin/port-map --mcp

(where `~/.local/bin/port-map` is a symlink to the built binary).
