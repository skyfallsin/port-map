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

Reading is read-only: `ioreg`, `system_profiler`, `diskutil`, and `adb` when it is installed.
The one thing the app writes is agent/user *findings* — notes about a device — to a local
store; that never touches hardware, volumes, or settings.
Battery readings exist only for the Mac itself and for Android devices (a Quest included) with
USB debugging turned on. Other devices show what the port offers, not what they draw.

How USB devices are tied to a physical port is a rule of thumb for Apple silicon laptops
(see `place` in `src-tauri/src/scan.rs`); devices it cannot place are listed separately.

## Agent access

An agent can read the map over MCP. Point it at the binary with `--mcp`; it speaks JSON-RPC
over stdio. Reading is read-only; one tool writes findings.

- `portmap_snapshot` — the machine and its battery, every port with its devices, plus Bluetooth
- `portmap_ports` — the ports only
- `portmap_devices` — a flat list of every device, with its port, link speed, fastest speed seen, power and battery, plus each device's stable `key` and any `findings` already recorded. Each device also carries `guessed`, `note`, and `last_known_on_port`: when something is attached but has not enumerated, the name is only what was identified on that port before, so it reads as last seen there and the USB id and link speed stay unknown
- `portmap_wait_for_change` — a bounded wait for a port's devices to attach, detach, enumerate or
  change link speed, returning the before and after plus a plain list of what changed
- `portmap_link_history` — what this exact device has negotiated before, by USB id and serial
- `portmap_explain_link` — why a device is at the link speed it is, without guessing at the cable
- `portmap_network` — the Mac's network interfaces, read-only, with no scanning or probing
- `portmap_record_finding` — **the only tool that writes.** Records a note about a device (what it is for, its release year, a corrected name) in a local store, keyed by the device so it survives restarts and the device being unplugged. The latest write of a field is its current value; every write is kept in history with who wrote it and when, so an override never erases the earlier claim. Target a device by its `key` from `portmap_devices`, or by a `usb_id`/`port`/`name` selector — an ambiguous selector is refused with the candidates listed. It touches no hardware, volume, or setting.

The wait tool takes `port`, `timeout_secs` (1 to 120, default 20) and an optional `baseline`
from an earlier call. It ignores timestamps and battery percentages and always returns within
the timeout; `timed_out` true means nothing changed.

To register it with Pi:

    pi mcp add port-map -- ~/.local/bin/port-map --mcp

(where `~/.local/bin/port-map` is a symlink to the built binary).

The MCP server is off by default. The top-right button is a dropdown. Off, it reads **Connect
your AI agent** with no dot. On, it turns green and counts the agent runtimes whose config
registers the server: **1 agent connected**, **2 agents connected**, or **MCP server enabled**
when the switch is on but no runtime lists it yet. Its menu has two items:

- **Copy prompt** copies instructions to paste to any agent. The prompt tells the agent to run
  `--skill-install` (step 1), register the MCP server (step 2), call
  `portmap_snapshot` once to confirm (step 3), and then research every device, generate an
  Amazon link for it with the affiliate tag `tag=ghskyf-20`, find the official manual on
  the maker's site, and write it all back with `portmap_record_finding` (step 4). That first call turns the server on by itself, so
  the button goes green with no further clicks. Copying toasts **Prompt copied. Paste it into
  your AI agent.**
- **Enable MCP server** turns the server on and off, and reads **Disable MCP server** while it is
  on. Turning it on sets `enabled: true` on the `port-map` entry in Pi's `mcp.json` and turning
  it off sets it back, leaving every other server untouched.

The agent count reads the `port-map` entry out of each runtime's own config (Pi, Cursor, Claude
Desktop, Claude Code, Codex) without editing any of them. From the command line: `--mcp-on`,
`--mcp-off`, `--mcp-prompt`, `--mcp-status`.

## Agent onboarding, the way Rex does it

Port Map can install a small **skill stub** into each agent's skills directory, so an agent
finds Port Map on its own (the prompt does this for you as step 1):

    port-map --skill-install     # write the stub for installed agents
    port-map --skill-status      # current / out_of_date / conflict / missing, per agent
    port-map --skill-remove      # remove only the stub this app installed
    port-map --skill             # print the live guide the stub points at

The stub is a few lines of frontmatter whose body says `port-map --skill`. The guide itself
lives in the binary, so updating Port Map updates the instructions and the stub never goes
stale. `--skill-install` writes to `~/.agents/skills/port-map/` (read by Codex, OpenCode and
Pi) and `~/.claude/skills/port-map/` (Claude Code), silently skipping an agent that is not
installed. It never overwrites a skill of the same name it did not write, and `--skill-remove`
removes only its own stub.
