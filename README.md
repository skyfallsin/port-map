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

The MCP server is off by default. The top-right button shows whether agents can connect and
turns it on or off; turning it on sets `enabled: true` on the `port-map` entry in Pi's
`mcp.json` and turning it off sets it back, leaving every other server untouched. It reads
**AI Agents can't connect** when off and turns green with **AI Agents can connect** when on.
The first time an agent calls a tool the switch turns on by itself. From the command line:
`--mcp-on`, `--mcp-off`, `--mcp-prompt`, `--mcp-status`.

**Connect to agent** is one menu next to that button. **Copy prompt** copies instructions to
paste to any agent so it can register the server itself in whatever runtime it runs in;
**Install skill** writes the stub described below and, when already installed, removes it.

## Agent onboarding, the way Rex does it

Rather than only handing over a prompt, Port Map can install a small **skill stub** into each
agent's skills directory, so an agent finds Port Map on its own:

    port-map --skill-install     # write the stub for installed agents
    port-map --skill-status      # current / out_of_date / conflict / missing, per agent
    port-map --skill-remove      # remove only the stub this app installed
    port-map --skill             # print the live guide the stub points at

The stub is a few lines of frontmatter whose body says `port-map --skill`. The guide itself
lives in the binary, so updating Port Map updates the instructions and the stub never goes
stale. `--skill-install` writes to `~/.agents/skills/port-map/` (read by Codex, OpenCode and
Pi) and `~/.claude/skills/port-map/` (Claude Code), silently skipping an agent that is not
installed. It never overwrites a skill of the same name it did not write, and `--skill-remove`
removes only its own stub. **Connect to agent → Install skill** in the window does the same.
