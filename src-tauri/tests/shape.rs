//! Fixture-based checks. The USB tree below is the arrangement recorded on 2026-12-20:
//! Studio Display on a Thunderbolt port with a card reader, a camera and an Anker hub behind
//! it, and a Quest plugged straight into the third USB-C port.

use plist::Value;
use port_map::scan::*;
use std::collections::HashMap;
use std::io::Cursor;

fn node(name: &str, vendor: &str, class: i64, loc: i64, bps: i64, limit: Option<i64>, serial: &str, kids: &str) -> String {
    let limit = limit
        .map(|l| format!("<key>kUSBWakePortCurrentLimit</key><integer>{l}</integer>"))
        .unwrap_or_default();
    format!(
        "<dict><key>IORegistryEntryName</key><string>{name}</string>\
         <key>USB Product Name</key><string>{name}</string>\
         <key>USB Vendor Name</key><string>{vendor}</string>\
         <key>USB Serial Number</key><string>{serial}</string>\
         <key>bDeviceClass</key><integer>{class}</integer>\
         <key>idVendor</key><integer>{}</integer><key>idProduct</key><integer>{}</integer>\
         <key>locationID</key><integer>{loc}</integer>\
         <key>UsbLinkSpeed</key><integer>{bps}</integer>{limit}\
         <key>IORegistryEntryChildren</key><array>{kids}</array></dict>",
        1000 + vendor.len(),
        2000 + name.len()
    )
}

fn controller(class: &str, loc: i64, kids: &str) -> String {
    format!(
        "<dict><key>IORegistryEntryName</key><string>{class}</string>\
         <key>IOObjectClass</key><string>{class}</string>\
         <key>locationID</key><integer>{loc}</integer>\
         <key>kUSBWakePortCurrentLimit</key><integer>3000</integer>\
         <key>IORegistryEntryChildren</key><array>{kids}</array></dict>"
    )
}

fn plist(body: &str) -> Value {
    let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\">{body}</plist>");
    Value::from_reader(Cursor::new(xml.into_bytes())).unwrap()
}

fn usb_fixture() -> Value {
    let reader = node("USB3.0 Card Reader", "Generic", 0, 0x20313000, 5_000_000_000, None, "", "");
    let via3 = node("USB3.0 Hub", "VIA Labs, Inc.", 9, 0x20310000, 5_000_000_000, None, "", &reader);
    let apple3 = node("USB3 Gen2 Hub", "Apple", 9, 0x20300000, 10_000_000_000, Some(1500), "", &via3);

    let billboard = node("Anker USB-C Hub Device", "Anker Innovations Limit", 17, 0x20115000, 480_000_000, None, "1", "");
    let video = node("usb video", "", 239, 0x20114000, 480_000_000, None, "", "");
    let via2 = node("USB2.0 Hub", "VIA Labs, Inc.", 9, 0x20110000, 480_000_000, None, "", &format!("{billboard}{video}"));
    let display = node("Studio Display", "Apple Inc.", 0, 0x20140000, 480_000_000, None, "", "");
    let apple2 = node("USB2 Hub", "Apple", 9, 0x20100000, 480_000_000, Some(1500), "", &format!("{display}{via2}"));

    let quest = node("Quest 3", "Oculus", 0, 0x02200000, 5_000_000_000, None, "2G0YC1ZF9M0GJM", "");

    plist(&format!(
        "<dict><key>IORegistryEntryChildren</key><array>{}{}{}{}</array></dict>",
        controller("AppleT8122USBXHCI", 0x02000000, &quest),
        controller("AppleT8122USBXHCI", 0x01000000, ""),
        controller("AppleT8122USBXHCI", 0x00000000, ""),
        controller("AppleUSBXHCITR", 0x20000000, &format!("{apple3}{apple2}")),
    ))
}

fn ports_fixture() -> Value {
    let port = |kind: &str, n: i64, active: bool, transports: &[&str], extra: &str| {
        let t: String = transports.iter().map(|t| format!("<string>{t}</string>")).collect();
        format!(
            "<dict><key>PortTypeDescription</key><string>{kind}</string>\
             <key>PortNumber</key><integer>{n}</integer>\
             <key>ConnectionActive</key><{}/>\
             <key>TransportsActive</key><array>{t}</array>\
             <key>IORegistryEntryChildren</key><array>{extra}</array></dict>",
            if active { "true" } else { "false" }
        )
    };
    let power_in = "<dict><key>IORegistryEntryName</key><string>Power In</string><key>Active</key><true/>\
        <key>WinningPowerSourceOption</key><dict>\
        <key>Max Power (mW)</key><integer>94000</integer>\
        <key>Voltage (mV)</key><integer>20000</integer>\
        <key>Max Current (mA)</key><integer>4700</integer></dict></dict>";
    plist(&format!(
        "<array>{}{}{}{}{}{}</array>",
        port("SD Card", 1, false, &[], ""),
        port("HDMI", 1, false, &[], ""),
        port("USB-C", 1, true, &["CC", "CIO"], power_in),
        port("USB-C", 2, false, &[], ""),
        port("MagSafe 3", 1, false, &[], ""),
        port("USB-C", 3, true, &["CC", "USB3"], ""),
    ))
}

fn names(devs: &[Device]) -> Vec<&str> {
    devs.iter().map(|d| d.name.as_str()).collect()
}

#[test]
fn devices_land_on_the_port_they_are_plugged_into() {
    let mut ports = parse_ports(&ports_fixture());
    let controllers = parse_usb(&usb_fixture());
    let tb: HashMap<i64, (String, String)> = [(1, ("Studio Display".to_string(), "Apple Inc.".to_string()))].into();
    let unplaced = place(&mut ports, controllers, &tb);
    assert!(unplaced.is_empty());

    let order: Vec<String> = ports.iter().map(|p| format!("{} {}", p.kind, p.number)).collect();
    assert_eq!(order, ["MagSafe 3 1", "USB-C 1", "USB-C 2", "USB-C 3", "HDMI 1", "SD Card 1"]);

    // Port 1: the display, sending 94 W to the Mac, with its guests directly beneath it.
    let p1 = &ports[1];
    assert_eq!(p1.power_in, Some(PowerIn { watts: 94.0, volts: 20.0, amps: 4.7 }));
    assert_eq!(names(&p1.devices), ["Studio Display"]);
    let display = &p1.devices[0];
    assert_eq!(display.kind, "display");
    assert_eq!(display.state, "supplying");
    assert_eq!(display.supplies_w, Some(94.0));

    // Its internal hubs and its own USB function are not shown; the Anker's two halves and
    // its name tag are one hub.
    assert_eq!(names(&display.children), ["Anker USB-C Hub Device"]);
    let anker = &display.children[0];
    assert_eq!(anker.kind, "hub");
    assert_eq!(anker.vendor, "Anker Innovations Limit");
    assert_eq!(anker.link.as_deref(), Some("5 Gb/s"));
    assert_eq!(anker.offered_w, Some(7.5));
    assert_eq!(names(&anker.children), ["USB3.0 Card Reader", "usb video"]);
    assert_eq!(anker.children[0].kind, "card");
    assert_eq!(anker.children[1].kind, "camera");
    assert_eq!(anker.children[0].offered_w, None, "the Anker does not say what its ports offer");

    // Port 2: empty, but still knows what it would offer.
    assert!(ports[2].devices.is_empty());
    assert_eq!(ports[2].offers_w, Some(15.0));

    // Port 3: the Quest, direct, offered 15 W.
    assert_eq!(names(&ports[3].devices), ["Quest 3"]);
    let quest = &ports[3].devices[0];
    assert_eq!(quest.kind, "headset");
    assert_eq!(quest.link.as_deref(), Some("5 Gb/s"));
    assert_eq!(quest.offered_w, Some(15.0));
}

#[test]
fn two_thunderbolt_ports_leave_tunnelled_devices_unplaced() {
    let ports_plist = plist(
        "<array>\
         <dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>1</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CIO</string></array></dict>\
         <dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>2</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CIO</string></array></dict>\
         </array>",
    );
    let mut ports = parse_ports(&ports_plist);
    let unplaced = place(&mut ports, parse_usb(&usb_fixture()), &HashMap::new());
    assert_eq!(ports[0].devices[0].name, "Thunderbolt device");
    assert!(ports[0].devices[0].children.is_empty());
    assert!(!unplaced.is_empty());
}

#[test]
fn a_lone_charger_shows_as_the_supplier() {
    let ports_plist = plist(
        "<array><dict><key>PortTypeDescription</key><string>MagSafe 3</string><key>PortNumber</key><integer>1</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array/>\
         <key>IORegistryEntryChildren</key><array><dict><key>Active</key><true/>\
         <key>WinningPowerSourceOption</key><dict><key>Max Power (mW)</key><integer>140000</integer>\
         <key>Voltage (mV)</key><integer>28000</integer><key>Max Current (mA)</key><integer>5000</integer></dict>\
         </dict></array></dict></array>",
    );
    let mut ports = parse_ports(&ports_plist);
    place(&mut ports, vec![], &HashMap::new());
    assert_eq!(ports[0].devices[0].name, "140 W charger");
    assert_eq!(ports[0].devices[0].state, "supplying");
}

#[test]
fn stale_power_in_is_ignored_when_the_port_is_not_taking_power() {
    let ports_plist = plist(
        "<array><dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>1</integer>\
         <key>IORegistryEntryChildren</key><array><dict><key>Active</key><false/>\
         <key>WinningPowerSourceOption</key><dict><key>Max Power (mW)</key><integer>94000</integer></dict>\
         </dict></array></dict></array>",
    );
    assert_eq!(parse_ports(&ports_plist)[0].power_in, None);
}

// Readings captured from the Quest on 2026-12-20.
const WEAK: &str = "Current Battery Service state:\n  AC powered: true\n  USB powered: false\n  Max charging current: 1500000\n  Max charging voltage: 5000000\n  Weak Charger: true\n  Charge counter: 1285737\n  status: 3\n  health: 2\n  level: 23\n  scale: 100\n  voltage: 3764\n  temperature: 390\n";
const GOOD: &str = "  AC powered: true\n  Max charging current: 3000000\n  Max charging voltage: 5000000\n  Weak Charger: false\n  Charge counter: 1597064\n  status: 2\n  level: 32\n  temperature: 420\n";

#[test]
fn reads_android_battery_report() {
    let weak = parse_dumpsys_battery(WEAK).unwrap();
    assert_eq!((weak.level, weak.status, weak.weak), (23, 3, true));
    assert_eq!(weak.max_current_ua, 1_500_000);
    assert_eq!(weak.counter_uah, Some(1_285_737));
    assert_eq!(weak.temp_tenths, Some(390));

    let good = parse_dumpsys_battery(GOOD).unwrap();
    assert_eq!((good.level, good.status, good.weak), (32, 2, false));
    assert!(parse_dumpsys_battery("error: closed").is_none());
}

#[test]
fn trend_matches_the_rates_measured_by_hand() {
    // Asleep: 1,208,411 -> 1,458,079 uAh in 301 s was read as "nearly 3 A".
    let asleep = trend_ma(1_208_411, 1_458_079, 301).unwrap();
    assert!((2900.0..3050.0).contains(&asleep), "{asleep}");
    // In the home menu: 1,611,215 -> 1,899,798 uAh in 1026 s was read as "about 1 A".
    let awake = trend_ma(1_611_215, 1_899_798, 1026).unwrap();
    assert!((950.0..1050.0).contains(&awake), "{awake}");
    // Too short a window to trust a stepped counter.
    assert_eq!(trend_ma(1_000_000, 1_035_000, 60), None);
}

#[test]
fn battery_state_follows_the_trend_when_there_is_one() {
    assert_eq!(battery_state(2, 50, Some(950.0)), "charging");
    assert_eq!(battery_state(2, 50, Some(10.0)), "holding");
    // Plugged in and reporting "charging", but losing ground.
    assert_eq!(battery_state(2, 50, Some(-400.0)), "draining");
    assert_eq!(battery_state(5, 50, Some(0.0)), "full");
    // No trend yet: fall back to what the device reports.
    assert_eq!(battery_state(2, 50, None), "charging");
    assert_eq!(battery_state(3, 50, None), "draining");
    // Recorded 2026-12-21: the Quest at 100% still reports "charging".
    assert_eq!(battery_state(2, 100, None), "full");
    assert_eq!(battery_state(2, 100, Some(-300.0)), "draining");
}

#[test]
fn mac_battery_states() {
    let bat = |ext: bool, ma: i64, pct: i64, full: bool| {
        plist(&format!(
            "<array><dict><key>CurrentCapacity</key><integer>{pct}</integer>\
             <key>Amperage</key><integer>{ma}</integer><key>Voltage</key><integer>12000</integer>\
             <key>ExternalConnected</key><{}/><key>FullyCharged</key><{}/>\
             <key>TimeRemaining</key><integer>184</integer></dict></array>",
            if ext { "true" } else { "false" },
            if full { "true" } else { "false" }
        ))
    };
    let on_battery = parse_mac_battery(&bat(false, -1640, 76, false)).unwrap();
    assert_eq!(on_battery.state, "on_battery");
    assert!((on_battery.net_w + 19.68).abs() < 0.01);
    assert_eq!(parse_mac_battery(&bat(true, 3400, 79, false)).unwrap().state, "charging");
    // Plugged in, but the charger cannot keep up.
    assert_eq!(parse_mac_battery(&bat(true, -600, 50, false)).unwrap().state, "draining");
    assert_eq!(parse_mac_battery(&bat(true, 0, 100, true)).unwrap().state, "full");
    assert_eq!(parse_mac_battery(&bat(true, 10, 80, false)).unwrap().state, "holding");
}

#[test]
fn link_labels_and_icons() {
    assert_eq!(link_label(480_000_000).as_deref(), Some("480 Mb/s"));
    assert_eq!(link_label(10_000_000_000).as_deref(), Some("10 Gb/s"));
    assert_eq!(link_label(0), None);
    assert_eq!(guess_kind("Quest 3", "Oculus", false), "headset");
    assert_eq!(guess_kind("Magic Keyboard", "Apple", false), "keyboard");
    assert_eq!(guess_kind("Widget", "Acme", false), "device");
}

#[test]
fn an_attached_device_with_no_data_link_says_so() {
    // Recorded 2026-12-21: Quest cable in USB-C 1, power wires active, no USB device.
    let ports_plist = plist(
        "<array><dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>1</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CC</string></array></dict></array>",
    );
    let mut ports = parse_ports(&ports_plist);
    place(&mut ports, vec![], &HashMap::new());
    let d = &ports[0].devices[0];
    assert_eq!(d.name, "Unidentified device");
    assert!(d.note.as_deref().unwrap().contains("has not started a data link"));
}

fn port3_with_quest() -> Vec<Port> {
    let mut ports = parse_ports(&ports_fixture());
    let tb: HashMap<i64, (String, String)> = [(1, ("Studio Display".to_string(), "Apple Inc.".to_string()))].into();
    place(&mut ports, parse_usb(&usb_fixture()), &tb);
    ports
}

#[test]
fn a_better_name_is_remembered_and_shown_next_time() {
    let mut memory = Memory::default();

    // First sight, with adb supplying the model name.
    let mut ports = port3_with_quest();
    ports[3].devices[0].name = "Quest 3S".into();
    ports[3].devices[0].name_rank = 2;
    assert!(memory.apply(&mut ports, &mut []));
    assert!(!memory.apply(&mut ports, &mut []), "nothing new the second time");

    // Later, without adb, the USB name alone is "Quest 3".
    let mut later = port3_with_quest();
    assert_eq!(later[3].devices[0].name, "Quest 3");
    assert!(!memory.apply(&mut later, &mut []));
    assert_eq!(later[3].devices[0].name, "Quest 3S");
    assert!(!later[3].devices[0].guessed);

    // The remembered name survives a save and load.
    let path = std::env::temp_dir().join(format!("port-map-test-{}.json", std::process::id()));
    memory.save(&path);
    assert_eq!(Memory::load(&path), memory);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_device_without_a_data_link_is_named_after_the_last_one_on_that_port() {
    let mut memory = Memory::default();
    let mut ports = port3_with_quest();
    memory.apply(&mut ports, &mut []);

    let silent = plist(
        "<array><dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>3</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CC</string></array></dict>\
         <dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>2</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CC</string></array></dict></array>",
    );
    let mut now = parse_ports(&silent);
    place(&mut now, vec![], &HashMap::new());
    assert!(!memory.apply(&mut now, &mut []));

    // Port 3 was identified before; port 2 never was.
    let p3 = now.iter().find(|p| p.number == 3).unwrap();
    assert_eq!(p3.devices[0].name, "Quest 3");
    assert_eq!(p3.devices[0].kind, "headset");
    assert!(p3.devices[0].guessed);
    let p2 = now.iter().find(|p| p.number == 2).unwrap();
    assert_eq!(p2.devices[0].name, "Unidentified device");
    assert!(!p2.devices[0].guessed);
}

#[test]
fn measured_power_out_lands_on_the_port_that_is_giving_it() {
    // Recorded 2026-12-21 with the Quest attached to USB-C 1 and sending no data.
    let battery = plist(
        "<array><dict><key>PowerOutDetails</key><array><dict>\
         <key>PortIndex</key><integer>1</integer><key>Watts</key><integer>2264</integer>\
         <key>Current</key><integer>432</integer><key>PDPowermW</key><integer>15000</integer>\
         </dict></array></dict></array>",
    );
    let out = parse_power_out(&battery);
    assert_eq!(out.get(&1), Some(&2.264));

    let mut ports = port3_with_quest();
    apply_power_out(&mut ports, &out);
    let p1 = ports.iter().find(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    assert_eq!(p1.draw_w, Some(2.264));
    let p3 = ports.iter().find(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    assert_eq!(p3.draw_w, None);
}

#[test]
fn one_odd_reading_does_not_turn_a_full_plugged_in_mac_red() {
    // Recorded 2026-12-21: at 100% on the display's 94 W, one reading showed about 44 W
    // leaving the battery; readings before and after were zero.
    let reading = |ma: i64, pct: i64, full: bool| {
        parse_mac_battery(&plist(&format!(
            "<array><dict><key>CurrentCapacity</key><integer>{pct}</integer>\
             <key>Amperage</key><integer>{ma}</integer><key>Voltage</key><integer>12600</integer>\
             <key>ExternalConnected</key><true/><key>FullyCharged</key><{}/></dict></array>",
            if full { "true" } else { "false" }
        )))
        .unwrap()
    };

    // No minute of readings yet: never "draining" from a single sample.
    let mut spike = reading(-3500, 100, true);
    settle_mac_battery(&mut spike, None);
    assert_eq!((spike.state.as_str(), spike.net_w), ("full", 0.0));
    let mut low = reading(-3500, 60, false);
    settle_mac_battery(&mut low, None);
    assert_eq!(low.state, "holding");

    // A spike inside a quiet minute averages out.
    let mut spike = reading(-3500, 100, true);
    settle_mac_battery(&mut spike, Some(-30.0));
    assert_eq!(spike.state, "full");

    // A minute of real loss while plugged in is still reported.
    let mut losing = reading(-1200, 97, false);
    settle_mac_battery(&mut losing, Some(-1100.0));
    assert_eq!(losing.state, "draining");
    assert!((losing.net_w + 13.86).abs() < 0.01);

    let mut gaining = reading(10, 80, false);
    settle_mac_battery(&mut gaining, Some(2400.0));
    assert_eq!(gaining.state, "charging");

    // Unplugged: left alone.
    let mut unplugged = parse_mac_battery(&plist(
        "<array><dict><key>CurrentCapacity</key><integer>70</integer><key>Amperage</key><integer>-1600</integer>\
         <key>Voltage</key><integer>12000</integer><key>ExternalConnected</key><false/></dict></array>",
    ))
    .unwrap();
    settle_mac_battery(&mut unplugged, Some(-1600.0));
    assert_eq!(unplugged.state, "on_battery");
}

// ---------- MCP server ----------

fn rpc(msg: &str) -> Option<serde_json::Value> {
    port_map::mcp::handle(&serde_json::from_str(msg).unwrap())
}

#[test]
fn mcp_handshakes_and_lists_tools() {
    let init = rpc(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#).unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "port-map");
    assert!(init["result"]["capabilities"]["tools"].is_object());

    // Notifications get no reply.
    assert!(rpc(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());

    let list = rpc(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"portmap_snapshot"));
    assert!(names.contains(&"portmap_ports"));
    assert!(names.contains(&"portmap_devices"));
}

#[test]
fn mcp_tool_calls_return_json_as_text() {
    // portmap_ports runs a real scan; only assert the shape, not the readings.
    let ports = rpc(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"portmap_ports"}}"#).unwrap();
    assert_eq!(ports["result"]["isError"], false);
    let text = ports["result"]["content"][0]["text"].as_str().unwrap();
    let body: serde_json::Value = serde_json::from_str(text).unwrap();
    assert!(body["ports"].is_array());
    assert!(body["machine"].is_object());

    // An unknown tool is an error, not a crash.
    let bad = rpc(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nope"}}"#).unwrap();
    assert_eq!(bad["result"]["isError"], true);

    // An unknown method is a JSON-RPC error.
    let unknown = rpc(r#"{"jsonrpc":"2.0","id":5,"method":"bogus/method"}"#).unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
}

// ---------- portmap_wait_for_change ----------

fn snap_of(ports: Vec<Port>) -> port_map::scan::Snapshot {
    port_map::scan::Snapshot { ports, ..Default::default() }
}

#[test]
fn wait_selector_picks_the_port_you_name_or_says_what_exists() {
    let snap = snap_of(port3_with_quest());
    let all = port_map::mcp::select_ports(&snap, "all").unwrap();
    assert_eq!(all.len(), 6);
    let kind = port_map::mcp::select_ports(&snap, "USB-C").unwrap();
    assert_eq!(kind.len(), 3, "every USB-C port");
    let one = port_map::mcp::select_ports(&snap, "USB-C 3").unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].number, 3);
    let by_num = port_map::mcp::select_ports(&snap, "3").unwrap();
    assert_eq!(by_num[0].number, 3);

    // An empty selector means all, and a selector that matches nothing names the choices.
    assert_eq!(port_map::mcp::select_ports(&snap, "").unwrap().len(), 6);
    let err = port_map::mcp::select_ports(&snap, "Thunderbolt 9").unwrap_err();
    assert!(err.contains("USB-C 3"), "error should list real ports: {err}");
}

#[test]
fn wait_compares_only_the_things_a_watcher_cares_about() {
    let a = port_map::mcp::watch_view(&snap_of(port3_with_quest()), "USB-C 3").unwrap();
    let mut b_snap = snap_of(port3_with_quest());

    // Timestamps, battery percent and trend drift are not changes.
    b_snap.taken_at_ms = 999_999;
    if let Some(d) = b_snap.ports[3].devices.get_mut(0) {
        d.battery = Some(DeviceBattery { percent: 41, ..Default::default() });
    }
    let b = port_map::mcp::watch_view(&b_snap, "USB-C 3").unwrap();
    assert!(port_map::mcp::describe_changes(&a, &b).is_empty(), "drift is not a change");

    // A link speed change is reported in plain words. The fixture has Quest at 5 Gb/s,
    // so drop it to 480 Mb/s to make a slow baseline, then compare back up to fast.
    let mut slow = b_snap.clone();
    slow.ports[3].devices[0].link_bps = 480_000_000;
    slow.ports[3].devices[0].link = Some("480 Mb/s".into());
    let slow_view = port_map::mcp::watch_view(&slow, "USB-C 3").unwrap();
    let diffs = port_map::mcp::describe_changes(&slow_view, &b);
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert!(diffs[0].contains("link speed"), "{diffs:?}");

    // A device appearing on an empty port is reported.
    let attached = port_map::mcp::watch_view(&snap_of(port3_with_quest()), "USB-C 1").unwrap();
    let mut empty = port3_with_quest();
    empty[1].connected = false;
    empty[1].devices.clear();
    let empty_view = port_map::mcp::watch_view(&snap_of(empty), "USB-C 1").unwrap();
    let diffs = port_map::mcp::describe_changes(&empty_view, &attached);
    assert!(diffs.iter().any(|d| d.contains("detached") || d.contains("attached")) || !diffs.is_empty(), "{diffs:?}");
}

#[test]
fn wait_tool_declares_a_bounded_timeout_and_returns_within_it() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").expect("wait tool listed");
    let props = &w["inputSchema"]["properties"];
    assert!(props["port"].is_object());
    assert_eq!(props["timeout_secs"]["maximum"], 120);
    assert_eq!(props["timeout_secs"]["minimum"], 1);

    // A 1 second wait on a real scan returns quickly, either changed or timed out.
    let started = std::time::Instant::now();
    let out = rpc(r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","timeout_secs":1}}}"#).unwrap();
    let elapsed = started.elapsed().as_secs_f64();
    assert_eq!(out["result"]["isError"], false, "{}", out["result"]["content"][0]["text"]);
    let body: serde_json::Value = serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(body["changed"].is_boolean());
    assert!(body["timed_out"].is_boolean());
    assert!(body["baseline"].is_object());
    assert!(elapsed < 15.0, "wait should be bounded, took {elapsed}s");
}

// ---------- baseline input handling ----------

#[test]
fn a_baseline_in_any_reasonable_shape_is_understood_and_a_bad_one_is_an_error() {
    let snap = snap_of(port3_with_quest());
    let view = port_map::mcp::watch_view(&snap, "USB-C 3").unwrap();

    // An object view is used as-is.
    assert_eq!(port_map::mcp::normalize_baseline(&view).unwrap(), view);
    // The same view as a JSON string.
    let as_string = serde_json::Value::String(serde_json::to_string(&view).unwrap());
    assert_eq!(port_map::mcp::normalize_baseline(&as_string).unwrap(), view);
    // A whole earlier wait result, carrying the view under baseline or after.
    let wrapped = serde_json::json!({ "changed": true, "timed_out": false, "baseline": view, "after": view });
    assert_eq!(port_map::mcp::normalize_baseline(&wrapped).unwrap(), view);
    let after_only = serde_json::json!({ "changed": true, "timed_out": false, "after": view });
    assert_eq!(port_map::mcp::normalize_baseline(&after_only).unwrap(), view);
    // One port object on its own.
    let one = serde_json::Value::Object(view["ports"][0].as_object().unwrap().clone());
    assert_eq!(port_map::mcp::normalize_baseline(&one).unwrap()["ports"][0], view["ports"][0]);

    // A baseline naming no ports is an error, not a silent "nothing changed".
    assert!(port_map::mcp::normalize_baseline(&serde_json::json!({"selector":"USB-C 3","ports":[]})).is_err());
    assert!(port_map::mcp::normalize_baseline(&serde_json::json!({"selector":"USB-C 3"})).is_err());
    assert!(port_map::mcp::normalize_baseline(&serde_json::Value::String("not json".into())).is_err());
}

#[test]
fn a_baseline_for_other_ports_does_not_quietly_compare_against_the_wrong_ones() {
    let snap = snap_of(port3_with_quest());
    let port3 = port_map::mcp::watch_view(&snap, "USB-C 3").unwrap();
    let port1 = port_map::mcp::watch_view(&snap, "USB-C 1").unwrap();
    // A baseline taken on port 1 is never compared against port 3.
    let id = |p: &serde_json::Value| format!("{} {}", p["kind"].as_str().unwrap_or("?"), p["number"]);
    let msg = port_map::mcp::mismatch_error("USB-C 3", &port1, &port3, &id).expect("a mismatch is reported");
    assert!(msg.contains("USB-C 1") && msg.contains("USB-C 3"), "{msg}");
    assert!(port_map::mcp::mismatch_error("USB-C 3", &port3, &port3, &id).is_none());
}

#[test]
fn changes_are_paired_by_port_identity_not_by_position() {
    // Two ports listed in the opposite order still compare correctly.
    let before = serde_json::json!({"ports":[
        {"kind":"USB-C","number":3,"connected":true,"devices":[{"name":"Quest 3","link":"480 Mb/s","link_bps":480000000i64}]},
        {"kind":"USB-C","number":1,"connected":true,"devices":[{"name":"Studio Display","link":null,"link_bps":0}]}
    ]});
    let after = serde_json::json!({"ports":[
        {"kind":"USB-C","number":1,"connected":true,"devices":[{"name":"Studio Display","link":null,"link_bps":0}]},
        {"kind":"USB-C","number":3,"connected":true,"devices":[{"name":"Quest 3","link":"5 Gb/s","link_bps":5000000000i64}]}
    ]});
    let diffs = port_map::mcp::describe_changes(&before, &after);
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert!(diffs[0].contains("USB-C 3") && diffs[0].contains("link speed"), "{diffs:?}");
}

// ---------- skill stub (the Rex-style onboarding) ----------

#[test]
fn skill_guide_covers_the_tools_and_flags() {
    let g = port_map::skill::guide();
    assert!(g.contains("--json"));
    assert!(g.contains("portmap_snapshot"));
    assert!(g.contains("portmap_devices"));
    assert!(g.contains("--mcp"));
    // The guide must not promise cable identity macOS does not expose.
    assert!(g.contains("seen_max_bps"));
}

#[test]
fn a_placeholder_giving_way_to_a_device_is_one_event() {
    let ph = serde_json::json!({"kind":"USB-C","number":3,"connected":true,"transports":["CC"],
        "devices":[{"name":"Unidentified device","usb_id":null,"link":null,"link_bps":0}]});
    let quest = serde_json::json!({"kind":"USB-C","number":3,"connected":true,"transports":["CC","USB2"],
        "devices":[{"name":"Quest 3","usb_id":"2833:5013","link":"480 Mb/s","link_bps":480000000}]});
    let d = port_map::mcp::describe_changes(
        &serde_json::json!({"ports":[ph.clone()]}),
        &serde_json::json!({"ports":[quest.clone()]}));
    assert_eq!(d, vec!["port USB-C 3: enumerated Quest 3"], "{d:?}");

    // The other way round: the device goes quiet, the port is still powered.
    let d = port_map::mcp::describe_changes(
        &serde_json::json!({"ports":[quest.clone()]}),
        &serde_json::json!({"ports":[ph.clone()]}));
    assert_eq!(d, vec!["port USB-C 3: Quest 3 no longer identifies itself"], "{d:?}");

    // Nothing but a placeholder both times: no change.
    assert!(port_map::mcp::describe_changes(
        &serde_json::json!({"ports":[ph.clone()]}),
        &serde_json::json!({"ports":[ph.clone()]})).is_empty());
}

// ---------- identity hints on a device that has not enumerated ----------

/// The four states the sibling asked about: an empty port, an unknown attachment with no
/// memory of the port, the same with memory, and a real enumeration superseding the hint.
fn cc_only_plist(port: i64) -> Value {
    plist(&format!(
        "<array><dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>{port}</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CC</string></array></dict></array>"
    ))
}

/// A Port as the whole app would see it: cheap to build without a USB tree.
fn cc_port(connected: bool, devices: Vec<Device>) -> Port {
    Port {
        kind: "USB-C".into(),
        number: 3,
        connected,
        transports: if connected { vec!["CC".into()] } else { vec![] },
        devices,
        ..Default::default()
    }
}

#[test]
fn an_empty_port_carries_no_identity_hint() {
    let ports = vec![cc_port(false, vec![])];
    let devs: Vec<serde_json::Value> = ports
        .iter()
        .flat_map(|p| port_map::mcp::port_core(p)["devices"].as_array().cloned().unwrap_or_default())
        .collect();
    assert!(devs.is_empty(), "an empty port has nothing to describe: {devs:?}");
}

#[test]
fn an_unknown_attachment_with_no_memory_is_unidentified_and_claims_nothing() {
    let mut memory = Memory::default();
    let mut ports = parse_ports(&cc_only_plist(3));
    place(&mut ports, vec![], &HashMap::new());
    assert!(!memory.apply(&mut ports, &mut []), "nothing was learned from a silent port");

    let d = &ports[0].devices[0];
    assert_eq!(d.name, "Unidentified device");
    assert!(!d.guessed, "no memory of this port, so nothing is guessed");
    assert!(d.last_known_on_port.is_none(), "nothing was ever identified here");
    assert!(d.note.as_deref().unwrap().contains("has not started a data link"));

    let v = port_map::mcp::port_core(&ports[0]);
    let dev = &v["devices"][0];
    assert_eq!(dev["guessed"], false);
    assert!(dev["last_known_on_port"].is_null());
    assert!(dev["usb_id"].is_null(), "no enumeration yet, so the USB id is unknown");
    assert_eq!(dev["link_bps"], 0, "no enumeration yet, so the link speed is unknown");
    assert!(dev["note"].as_str().unwrap().contains("data link"));
}

#[test]
fn a_remembered_device_reads_as_last_seen_here_not_currently_connected() {
    // Identify the Quest on this port once, so memory learns it.
    let mut memory = Memory::default();
    let mut seen = port3_with_quest();
    memory.apply(&mut seen, &mut []);

    // Now the same port shows a powered cable with no data link.
    let mut now = parse_ports(&cc_only_plist(3));
    place(&mut now, vec![], &HashMap::new());
    assert!(!memory.apply(&mut now, &mut []), "a silent port teaches nothing new");

    let d = &now[0].devices[0];
    assert!(d.guessed, "the name comes from memory of this port");
    let hint = d.last_known_on_port.as_ref().expect("the hint is carried separately");
    assert_eq!(hint.name, "Quest 3");
    assert_eq!(hint.kind, "headset");

    // The wording must never present the memory as the thing that is here now.
    let note = d.note.as_deref().unwrap();
    assert!(note.contains("has not started a data link"), "{note}");
    assert!(note.contains("hint, not a reading"), "{note}");
    assert!(!note.contains("Quest 3 is connected"), "{note}");
    assert!(!note.contains("currently"), "{note}");

    let v = port_map::mcp::port_core(&now[0]);
    let dev = &v["devices"][0];
    assert_eq!(dev["guessed"], true);
    assert_eq!(dev["last_known_on_port"]["name"], "Quest 3");
    assert_eq!(dev["last_known_on_port"]["kind"], "headset");
    // Identity, link speed and USB id stay unknown without enumeration.
    assert!(dev["usb_id"].is_null(), "the USB id is not known: {dev}");
    assert_eq!(dev["link_bps"], 0, "the link speed is not known: {dev}");
    assert!(dev["serial"].is_null(), "the serial is not known: {dev}");
}

#[test]
fn a_fresh_enumeration_supersedes_the_hint_as_one_event() {
    let mut memory = Memory::default();
    let mut seen = port3_with_quest();
    memory.apply(&mut seen, &mut []);

    let mut silent = parse_ports(&cc_only_plist(3));
    place(&mut silent, vec![], &HashMap::new());
    memory.apply(&mut silent, &mut []);

    let before = port_map::mcp::watch_view(&snap_of(silent), "USB-C 3").unwrap();
    let after = port_map::mcp::watch_view(&snap_of(port3_with_quest()), "USB-C 3").unwrap();
    // The hint is gone from the new reading, replaced by the real device.
    assert!(after["ports"][0]["devices"][0]["last_known_on_port"].is_null());
    assert!(!after["ports"][0]["devices"][0]["guessed"].as_bool().unwrap());
    // The fixture builds ids from string lengths, so this is the Quest's id here.
    assert_eq!(after["ports"][0]["devices"][0]["usb_id"], "03ee:07d7");

    let d = port_map::mcp::describe_changes(&before, &after);
    assert_eq!(d.len(), 1, "the hint giving way to the device is one event: {d:?}");
    assert!(d[0].contains("enumerated Quest 3"), "{d:?}");
    assert!(!d[0].contains("lost"), "the remembered name is not a device that was lost: {d:?}");
}

#[test]
fn an_attach_on_an_empty_remembered_port_names_the_hint_in_plain_words() {
    // Port 3 has a memory of the Quest, then something is plugged in with no data link.
    let mut memory = Memory::default();
    let mut seen = port3_with_quest();
    memory.apply(&mut seen, &mut []);

    let mut ghost = parse_ports(&cc_only_plist(3));
    place(&mut ghost, vec![], &HashMap::new());
    memory.apply(&mut ghost, &mut []);

    let mut empty = snap_of(vec![]);
    empty.ports.push(cc_port(false, vec![]));
    let before = port_map::mcp::watch_view(&empty, "USB-C").unwrap();
    let after = port_map::mcp::watch_view(&snap_of(ghost), "USB-C").unwrap();
    let d = port_map::mcp::describe_changes(&before, &after);
    assert!(d.iter().any(|l| l.contains("not identified yet")), "{d:?}");
    assert!(d.iter().any(|l| l.contains("last seen here: Quest 3")), "{d:?}");
    assert!(
        !d.iter().any(|l| l.contains("enumerated Quest")),
        "a hint is not an enumeration: {d:?}"
    );
}

// ---------- the same shape, captured from a real headset ----------

/// `fixtures/port3_attached_not_enumerated.json` is a whole `--json` snapshot taken while a
/// Quest 3 was powered and charging on USB-C 3 with no data link: the port is connected, the
/// name and vendor come from memory of this port, `guessed` is true, and the USB id, serial and
/// link speed are all absent. It was captured live during the headset's boot, before it
/// re-enumerated, and is the state the sibling could not reproduce on hardware.
///
/// The `.baseline.json` beside it is the same moment narrowed to one port, which is the shape
/// `portmap_wait_for_change` takes as its baseline.
fn captured_quiet_snapshot() -> serde_json::Value {
    let raw = include_str!("fixtures/port3_attached_not_enumerated.json");
    serde_json::from_str(raw).expect("the captured snapshot parses")
}

fn captured_quiet_baseline() -> serde_json::Value {
    let raw = include_str!("fixtures/port3_attached_not_enumerated.baseline.json");
    serde_json::from_str(raw).expect("the captured baseline parses")
}

#[test]
fn the_captured_silent_state_is_a_hint_and_claims_no_identity() {
    let snap = captured_quiet_snapshot();
    let p = snap["ports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["kind"] == "USB-C" && p["number"] == 3)
        .expect("USB-C 3 exists in the capture");
    assert_eq!(p["connected"], true, "the cable answers on the power wires");
    // The port still lists the lane it negotiated, but no device enumerated behind it.
    assert_eq!(p["devices"].as_array().unwrap().len(), 1, "one placeholder, no real device");
    let d = &p["devices"][0];
    assert_eq!(d["guessed"], true, "the name comes from memory, not from this attachment: {d}");
    assert_eq!(d["last_known_on_port"]["name"], "Quest 3");
    assert_eq!(d["last_known_on_port"]["kind"], "headset");
    assert!(d["usb_id"].is_null(), "no enumeration yet, so the USB id is unknown: {d}");
    assert!(d["serial"].is_null(), "no enumeration yet, so the serial is unknown: {d}");
    assert_eq!(d["link_bps"], 0, "no enumeration yet, so the link speed is unknown: {d}");
    let note = d["note"].as_str().unwrap();
    assert!(note.contains("hint, not a reading"), "{note}");
    assert!(!note.contains("currently"), "{note}");
}

#[test]
fn the_captured_hint_gives_way_to_the_live_headset_as_one_event() {
    // The baseline is the captured silent state, narrowed to the port the tool was asked about.
    let baseline = port_map::mcp::normalize_baseline(&captured_quiet_baseline()).unwrap();
    assert_eq!(baseline["selector"], "USB-C 3");
    assert_eq!(baseline["ports"].as_array().unwrap().len(), 1);

    // The same port once the headset enumerated: built here, since a fixture cannot
    // hold two moments of the same Mac.
    let after = port_map::mcp::watch_view(&snap_of(port3_with_quest()), "USB-C 3").unwrap();
    let d = port_map::mcp::describe_changes(&baseline, &after);
    assert_eq!(d.len(), 1, "a hint becoming the real device is one event, not two: {d:?}");
    assert!(d[0].contains("enumerated Quest 3"), "{d:?}");
}
