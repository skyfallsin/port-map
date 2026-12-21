# Port Map

A small Mac app that draws every physical port, what is plugged into each, and whether each
device is gaining charge, holding level, or losing charge while plugged in.

    cd src-tauri
    cargo tauri dev                 # run it
    cargo tauri build --debug       # make "Port Map.app" under target/debug/bundle/macos
    cargo test                      # fixture checks for the port and battery logic
    target/debug/port-map --json    # print one scan without opening the window
    target/debug/port-map --demo    # open the window on sample data

Everything is read-only: `ioreg`, `system_profiler`, and `adb` when it is installed.
Battery readings exist only for the Mac itself and for Android devices (a Quest included) with
USB debugging turned on. Other devices show what the port offers, not what they draw.

How USB devices are tied to a physical port is a rule of thumb for Apple silicon laptops
(see `place` in `src-tauri/src/scan.rs`); devices it cannot place are listed separately.
