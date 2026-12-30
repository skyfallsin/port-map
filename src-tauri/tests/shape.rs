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

fn flat(devs: &[Device]) -> Vec<&str> {
    let mut out = Vec::new();
    fn go<'a>(ds: &'a [Device], out: &mut Vec<&'a str>) {
        for d in ds {
            out.push(d.name.as_str());
            go(&d.children, out);
        }
    }
    go(devs, &mut out);
    out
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
fn a_display_describing_itself_over_usb_keeps_that_reading_on_its_thunderbolt_row() {
    // A display is one physical device seen twice: a Thunderbolt stub from the port
    // tree, and a USB node that carries its own identity. The reading belongs on the row
    // already drawn, and the node is not drawn again as a second display.
    let with_ecid = |name: &str, vendor: &str, class: i64, loc: i64, bps: i64, kids: &str| {
        format!(
            "<dict><key>IORegistryEntryName</key><string>{name}</string>\
             <key>USB Product Name</key><string>{name}</string>\
             <key>USB Vendor Name</key><string>{vendor}</string>\
             <key>bDeviceClass</key><integer>{class}</integer>\
             <key>idVendor</key><integer>1452</integer><key>idProduct</key><integer>4372</integer>\
             <key>locationID</key><integer>{loc}</integer>\
             <key>UsbLinkSpeed</key><integer>{bps}</integer>\
             <key>UsbAppleDeviceECID</key><integer>2379712776798254</integer>\
             <key>bcdDevice</key><integer>513</integer><key>bcdUSB</key><integer>528</integer>\
             <key>IORegistryEntryChildren</key><array>{kids}</array></dict>"
        )
    };
    let guest = node("USB3.0 Card Reader", "Generic", 0, 0x20313000, 5_000_000_000, None, "", "");
    let via3 = node("USB3.0 Hub", "VIA Labs, Inc.", 9, 0x20310000, 5_000_000_000, None, "", &guest);
    let apple3 = node("USB3 Gen2 Hub", "Apple", 9, 0x20300000, 10_000_000_000, Some(1500), "", &via3);
    let via2 = node("USB2.0 Hub", "VIA Labs, Inc.", 9, 0x20110000, 480_000_000, None, "", "");
    // The display sits inside the Apple USB 2 hub and calls itself what the port tree calls it.
    let display = with_ecid("Studio Display", "Apple Inc.", 0, 0x20140000, 480_000_000, "");
    let apple2 = node("USB2 Hub", "Apple", 9, 0x20100000, 480_000_000, Some(1500), "", &format!("{display}{via2}"));
    let usb = plist(&format!(
        "<dict><key>IORegistryEntryChildren</key><array>{}</array></dict>",
        controller("AppleUSBXHCITR", 0x20000000, &format!("{apple3}{apple2}")),
    ));

    let ports_plist = plist(
        "<array><dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>1</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CIO</string></array>\
         <key>IORegistryEntryChildren</key><array><dict><key>Active</key><true/>\
         <key>WinningPowerSourceOption</key><dict><key>Max Power (mW)</key><integer>94000</integer>\
         <key>Voltage (mV)</key><integer>20000</integer><key>Max Current (mA)</key><integer>4700</integer></dict>\
         </dict></array></dict></array>",
    );
    let mut ports = parse_ports(&ports_plist);
    let tb: HashMap<i64, (String, String)> = [(1, ("Studio Display".to_string(), "Apple Inc.".to_string()))].into();
    place(&mut ports, parse_usb(&usb), &tb);

    // One row for the display, not two.
    assert_eq!(names(&ports[0].devices), ["Studio Display"]);
    let d = &ports[0].devices[0];
    // The row is still the Thunderbolt connection it was: the USB wire inside it is not
    // what the device negotiated with this Mac.
    assert_eq!(d.link.as_deref(), Some("Thunderbolt"));
    assert_eq!(d.link_bps, 0);
    // The identity it described is on the row, read from its own ECID.
    let a = d.detail.as_ref().and_then(|x| x.apple.as_ref()).expect("the reading survives");
    assert_eq!(a.ecid.as_deref(), Some("000874560EBA802E"));
    assert_eq!(a.usb_release.as_deref(), Some("2.01"));
    // No record matches this ECID, so nothing is borrowed from one.
    assert!(a.product_type.is_none());
    assert!(a.serial_number.is_none());
    // What the display carries on its rear port is still under it, not lost with the node.
    assert_eq!(names(&d.children), ["USB3.0 Hub"]);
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
fn two_thunderbolt_docks_each_nest_under_the_port_their_device_names() {
    // Two active Thunderbolt ports, each with a named dock. A tunnelled controller is
    // tied to the port whose device name turns up in its own tree, so nothing falls into
    // a flat "port unknown" list.
    let ports_plist = plist(
        "<array>\
         <dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>1</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CIO</string></array></dict>\
         <dict><key>PortTypeDescription</key><string>USB-C</string><key>PortNumber</key><integer>3</integer>\
         <key>ConnectionActive</key><true/><key>TransportsActive</key><array><string>CIO</string></array></dict>\
         </array>",
    );
    // Behind port 1: the Studio Display and a card reader inside an Apple hub.
    let reader = node("USB3.0 Card Reader", "Generic", 0, 0x21313000, 5_000_000_000, None, "", "");
    let hub1 = node("USB2 Hub", "Apple", 9, 0x21100000, 480_000_000, Some(1500), "",
        &format!("{}{reader}", node("Studio Display", "Apple Inc.", 0, 0x21140000, 480_000_000, None, "", "")));
    // Behind port 3: the OWC dock's own device and a card reader inside its hub.
    let owc_card = node("OWC Card Reader", "Other World Computing", 0, 0x20320000, 5_000_000_000, None, "", "");
    let owc_dev = node("OWC GEMINI IND", "Other World Computing", 0, 0x20310000, 10_000_000_000, None, "", "");
    let hub3 = node("USB3.1 Hub", "Other World Computing", 9, 0x20300000, 10_000_000_000, Some(1500), "",
        &format!("{owc_dev}{owc_card}"));
    let usb = plist(&format!(
        "<dict><key>IORegistryEntryChildren</key><array>{}{}</array></dict>",
        controller("AppleUSBXHCITR", 0x21000000, &hub1),
        controller("AppleUSBXHCITR", 0x20000000, &hub3),
    ));

    let mut ports = parse_ports(&ports_plist);
    let tb: HashMap<i64, (String, String)> = [
        (1, ("Studio Display".to_string(), "Apple Inc.".to_string())),
        (3, ("GEMINI".to_string(), "Other World Computing".to_string())),
    ]
    .into();
    let unplaced = place(&mut ports, parse_usb(&usb), &tb);
    assert!(unplaced.is_empty(), "everything is placed: {unplaced:?}");

    // Port 1 carries the display; the card reader hangs under it.
    let p1 = ports.iter().find(|p| p.number == 1 && p.kind == "USB-C").unwrap();
    assert_eq!(names(&p1.devices), ["Studio Display"]);
    let under1 = flat(&p1.devices);
    assert!(under1.contains(&"USB3.0 Card Reader"), "{under1:?}");
    assert!(!under1.contains(&"OWC Card Reader"), "the OWC dock is not under the display: {under1:?}");

    // Port 3 carries the OWC dock; its card reader hangs under it, not the Anker's.
    let p3 = ports.iter().find(|p| p.number == 3 && p.kind == "USB-C").unwrap();
    assert_eq!(names(&p3.devices), ["GEMINI"]);
    let under3 = flat(&p3.devices);
    assert!(under3.contains(&"OWC Card Reader"), "{under3:?}");
    assert!(!under3.contains(&"USB3.0 Card Reader"), "the Apple reader is not under the OWC dock: {under3:?}");

    // The placement is tied to the device the bus names, not to there being one port.
    let reader_row = p1.devices[0].children.iter().flat_map(|h| h.children.iter())
        .find(|d| d.name == "USB3.0 Card Reader")
        .or_else(|| p1.devices[0].children.iter().find(|d| d.name == "USB3.0 Card Reader"))
        .expect("the reader is somewhere under the display");
    assert_eq!(reader_row.placement.as_deref(), Some("matched_thunderbolt_device"));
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

// ---------- link-speed history ----------

/// The Quest as the fixture builds it: usb_id "03ee:07d7", serial 2G0YC1ZF9M0GJM,
/// at 5 Gb/s on USB-C 3.
fn quest_usb_id_and_serial() -> (String, String) {
    let d = &port3_with_quest()[3].devices[0];
    let det = d.detail.as_ref().expect("the fixture's Quest has a detail record");
    (det.usb_id.clone(), det.serial.clone())
}

#[test]
fn link_history_records_a_port_and_speed_with_the_time_it_was_seen() {
    let mut memory = Memory::default();
    let mut ports = port3_with_quest();
    assert!(memory.apply_at(&mut ports, &mut [], 1_000_000));

    let (id, serial) = quest_usb_id_and_serial();
    let h = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    let obs = h["observations"].as_array().unwrap();
    assert_eq!(obs.len(), 1, "{h}");
    assert_eq!(obs[0]["port"], "USB-C 3");
    assert_eq!(obs[0]["link_bps"], 5_000_000_000i64);
    assert_eq!(obs[0]["first_seen_ms"], 1_000_000);
    assert_eq!(obs[0]["last_seen_ms"], 1_000_000);
    assert_eq!(h["has_prior_observation"], true);
    assert_eq!(h["fastest_bps"], 5_000_000_000i64);
}

#[test]
fn seeing_the_same_port_and_speed_again_moves_only_the_last_seen_time() {
    let mut memory = Memory::default();
    let mut ports = port3_with_quest();
    memory.apply_at(&mut ports, &mut [], 1_000_000);
    // Same pair much later: one entry, first_seen stays, last_seen moves.
    let mut again = port3_with_quest();
    memory.apply_at(&mut again, &mut [], 2_000_000);

    let (id, serial) = quest_usb_id_and_serial();
    let h = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    let obs = h["observations"].as_array().unwrap();
    assert_eq!(obs.len(), 1, "the same port and speed is one observation: {h}");
    assert_eq!(obs[0]["first_seen_ms"], 1_000_000);
    assert_eq!(obs[0]["last_seen_ms"], 2_000_000);
}

#[test]
fn a_different_port_or_speed_is_its_own_observation() {
    let mut memory = Memory::default();
    let mut on3 = port3_with_quest();
    memory.apply_at(&mut on3, &mut [], 1_000_000);

    // The same Quest, now on USB-C 1 at a slower link.
    let mut moved = port3_with_quest();
    let q = moved[3].devices[0].clone();
    let p1 = moved.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    let p3 = moved.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    moved[p1].devices.insert(0, q);
    moved[p1].devices[0].link_bps = 480_000_000;
    moved[p3].devices.clear();
    memory.apply_at(&mut moved, &mut [], 2_000_000);

    let (id, serial) = quest_usb_id_and_serial();
    let h = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    let obs = h["observations"].as_array().unwrap();
    assert_eq!(obs.len(), 2, "two port and speed pairs: {h}");
    assert_eq!(obs[0]["port"], "USB-C 3");
    assert_eq!(obs[0]["link_bps"], 5_000_000_000i64);
    assert_eq!(obs[1]["port"], "USB-C 1");
    assert_eq!(obs[1]["link_bps"], 480_000_000);
    assert_eq!(h["fastest_bps"], 5_000_000_000i64);
    // The earlier, slower reading is still there: this is history, not just a max.
    assert_eq!(obs[0]["first_seen_ms"], 1_000_000);
}

#[test]
fn a_device_never_seen_before_reports_no_prior_observation_not_a_limit() {
    let memory = Memory::default();
    let h = port_map::mcp::link_history_in(&memory, "2833:5013", Some("2G0YC1ZF9M0GJM"));
    assert_eq!(h["observations"].as_array().unwrap().len(), 0);
    assert_eq!(h["has_prior_observation"], false);
    assert_eq!(h["fastest_bps"], 0);
    let note = h["note"].as_str().unwrap();
    assert!(note.contains("no prior observation"), "{note}");
    assert!(note.contains("not evidence of this device's limit"), "{note}");
}

#[test]
fn a_remembered_name_never_goes_into_the_history() {
    // A silent port is named after what was last here. That name must not create a
    // history entry: the silent device has no USB id, so nothing is recorded for it.
    let mut memory = Memory::default();
    let mut seen = port3_with_quest();
    memory.apply_at(&mut seen, &mut [], 1_000_000);

    let mut silent = parse_ports(&cc_only_plist(3));
    place(&mut silent, vec![], &HashMap::new());
    assert!(!memory.apply_at(&mut silent, &mut [], 1_500_000), "a silent port records nothing");

    // The silent attachment added no record of its own: the Quest has exactly one, from the
    // real enumeration, and no entry exists for a device with no USB id.
    let (id, serial) = quest_usb_id_and_serial();
    let h = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    assert_eq!(h["observations"].as_array().unwrap().len(), 1);
    assert_eq!(h["observations"][0]["link_bps"], 5_000_000_000i64);
    assert_eq!(h["observations"][0]["port"], "USB-C 3");
    // Nothing in memory claims a history for a device that never enumerated.
    let hint_entries: Vec<&String> = memory
        .devices
        .iter()
        .filter(|(k, _)| !k.starts_with("usb:"))
        .map(|(k, _)| k)
        .collect();
    assert!(hint_entries.is_empty(), "no non-USB records exist: {hint_entries:?}");
}

#[test]
fn a_usb_id_without_a_serial_lists_every_match_and_says_it_is_not_one_device() {
    let mut memory = Memory::default();
    // The real Quest, at 5 Gb/s on USB-C 3.
    let mut ports = port3_with_quest();
    memory.apply_at(&mut ports, &mut [], 1_000_000);

    // A second physical device carrying the same USB id, on its own port, at a slower link.
    let mut other = port3_with_quest();
    let p1 = other.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    let p3 = other.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    let mut twin = other[p3].devices[0].clone();
    twin.link_bps = 480_000_000;
    twin.serial = "OTHERDEVICE".to_string();
    other[p1].devices.insert(0, twin);
    other[p3].devices.clear();
    memory.apply_at(&mut other, &mut [], 2_000_000);

    let (id, serial) = quest_usb_id_and_serial();
    // With the serial: exactly the headset, not the twin.
    let exact = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    assert_eq!(exact["devices_matched"], 1, "{exact}");
    assert_eq!(exact["exact"], true, "{exact}");
    assert_eq!(exact["observations"].as_array().unwrap().len(), 1);
    assert_eq!(exact["observations"][0]["link_bps"], 5_000_000_000i64);

    // Without a serial: both devices are returned, and the answer says it is not one device.
    let loose = port_map::mcp::link_history_in(&memory, &id, None);
    assert_eq!(loose["devices_matched"], 2, "{loose}");
    assert_eq!(loose["exact"], false, "{loose}");
    assert_eq!(loose["observations"].as_array().unwrap().len(), 2, "{loose}");
    let note = loose["note"].as_str().unwrap();
    assert!(note.contains("2 different devices carry this USB id"), "{note}");
    assert!(note.contains("pass the device's serial"), "{note}");
}

#[test]
fn matched_devices_and_devices_with_history_are_distinguished() {
    let mut memory = Memory::default();
    let mut ports = port3_with_quest();
    memory.apply_at(&mut ports, &mut [], 1_000_000);

    // A second device with the same USB id, known from a port name but never enumerated:
    // no serial, no link, so no history.
    let (id, serial) = quest_usb_id_and_serial();
    let (vid, pid) = (id.split(':').next().unwrap().to_string(), id.split(':').nth(1).unwrap().to_string());
    memory.devices.insert(
        format!("usb:{}:{}:", vid, pid),
        Known { name: "Something else".into(), vendor: "Sony".into(), kind: "device".into(), rank: 1, max_bps: 0, links: vec![] },
    );

    let exact = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    assert_eq!(exact["devices_matched"], 1, "{exact}");
    assert_eq!(exact["devices_with_history"], 1, "{exact}");

    let loose = port_map::mcp::link_history_in(&memory, &id, None);
    assert_eq!(loose["devices_matched"], 2, "{loose}");
    assert_eq!(loose["devices_with_history"], 1, "only one has a recorded link: {loose}");
    let note = loose["note"].as_str().unwrap();
    assert!(note.contains("devices carry this USB id"), "{note}");
    assert!(note.contains("has a recorded link speed"), "{note}");
}

#[test]
fn a_single_observation_reads_as_one_port_and_speed_not_one_visit() {
    let mut memory = Memory::default();
    let mut ports = port3_with_quest();
    memory.apply_at(&mut ports, &mut [], 1_000_000);
    // Seen again later: one pair, two visits. The note must not say "seen once".
    let mut again = port3_with_quest();
    memory.apply_at(&mut again, &mut [], 2_000_000);

    let (id, serial) = quest_usb_id_and_serial();
    let h = port_map::mcp::link_history_in(&memory, &id, Some(&serial));
    let note = h["note"].as_str().unwrap();
    assert_eq!(h["observations"].as_array().unwrap().len(), 1);
    assert!(note.contains("Only one port and speed recorded"), "{note}");
    assert!(!note.contains("Seen once"), "{note}");
}

// ---------- explain_link ----------

fn explain_quest(seen_max: i64) -> (serde_json::Value, String) {
    let memory = Memory::default();
    let mut ports = port3_with_quest();
    let p3 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    ports[p3].devices[0].seen_max_bps = seen_max;
    // What a USB-C port reports it supports, the same shape the live scan sets.
    ports[p3].transports_supported = vec![
        "CC".into(), "USB2".into(), "USB3".into(), "CIO".into(), "DisplayPort".into(),
    ];
    ports[p3].devices[0].link_bps = 480_000_000;
    ports[p3].devices[0].link = Some("480 Mb/s".into());
    let snap = snap_of(ports);
    let out = port_map::mcp::explain_link_in(&snap, &memory, "USB-C 3").unwrap();
    let p = out["ports"][0].clone();
    (p.clone(), p["explanation"].as_str().unwrap().to_string())
}

#[test]
fn explain_link_reports_each_protocol_the_port_supports_separately() {
    let (p, _) = explain_quest(0);
    let caps = p["port_capabilities"].as_array().unwrap();
    let tb = caps.iter().find(|c| c["transport"] == "CIO").unwrap();
    assert_eq!(tb["capability"], "Thunderbolt", "{tb}");
    // Thunderbolt must not be given a USB bit rate: it is a different protocol.
    assert!(tb["bps"].is_null(), "Thunderbolt is not a USB speed: {tb}");
    let usb2 = caps.iter().find(|c| c["transport"] == "USB2").unwrap();
    assert_eq!(usb2["bps"], 480_000_000i64, "{usb2}");
    let usb3 = caps.iter().find(|c| c["transport"] == "USB3").unwrap();
    assert!(usb3["bps"].is_null(), "USB 3 is a range, not a number: {usb3}");
    // No single combined maximum that could be read as a USB 3 promise.
    assert!(p.get("port_supports_bps").is_none(), "{p}");
}

#[test]
fn explain_link_stops_at_the_port_maximum_only_when_the_protocol_is_certain() {
    let memory = Memory::default();
    let mut ports = port3_with_quest();
    let p3 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    ports[p3].transports_supported = vec!["CC".into(), "USB2".into()];
    ports[p3].devices[0].link_bps = 480_000_000;
    ports[p3].devices[0].seen_max_bps = 480_000_000;
    let snap = snap_of(ports);

    let out = port_map::mcp::explain_link_in(&snap, &memory, "USB-C 3").unwrap();
    let p = &out["ports"][0];
    assert_eq!(p["verdict"], "at_port_max", "{p}");
    let text = p["explanation"].as_str().unwrap();
    assert!(text.contains("fastest USB data rate this port offers"), "{text}");
}

#[test]
fn explain_link_with_a_usb3_capable_port_never_claims_a_usb_ceiling() {
    // This is the overclaim case: a Thunderbolt/USB 3 port is rated well above 480 Mb/s,
    // and that says nothing about whether this physical port or its USB 3 path limited it.
    let (p, text) = explain_quest(0);
    assert_eq!(p["verdict"], "unknown", "{p}");
    assert!(!text.contains("not the limit"), "{text}");
    assert!(!text.contains("40 Gb/s"), "no combined Thunderbolt number in the text: {text}");
    assert!(text.contains("cannot isolate the cable, the device, or the port and path"), "{text}");
}

#[test]
fn explain_link_calls_a_faster_past_link_faster_seen_not_a_verdict_on_what_changed() {
    let (p, text) = explain_quest(5_000_000_000);
    assert_eq!(p["verdict"], "faster_seen", "{p}");
    assert!(text.contains("negotiated 5 Gb/s on this Mac before"), "{text}");
    assert!(text.contains("does not say what differed"), "{text}");
    // It must not attribute the difference to the cable, or to anything specific.
    assert!(!text.contains("points at the cable"), "{text}");
    assert!(text.contains("do not name one"), "{text}");
}

#[test]
fn explain_link_reports_an_empty_port_and_a_device_with_no_link() {
    let memory = Memory::default();
    let mut ports = port3_with_quest();
    let empty = ports.iter().position(|p| p.kind == "USB-C" && p.number == 2).unwrap();
    ports[empty].devices.clear();
    let p3 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    ports[p3].devices[0].guessed = true;
    ports[p3].devices[0].link_bps = 0;
    let snap = snap_of(ports);

    let out = port_map::mcp::explain_link_in(&snap, &memory, "USB-C").unwrap();
    let ports_out = out["ports"].as_array().unwrap();
    let empty_v = ports_out.iter().find(|p| p["port"] == "USB-C 2").unwrap();
    assert_eq!(empty_v["verdict"], "empty", "{empty_v}");
    assert!(empty_v["explanation"].as_str().unwrap().contains("nothing attached"));

    let quiet = ports_out.iter().find(|p| p["port"] == "USB-C 3").unwrap();
    assert_eq!(quiet["verdict"], "no_link", "{quiet}");
    let text = quiet["explanation"].as_str().unwrap();
    assert!(text.contains("no data link"), "{text}");
    assert_eq!(quiet["negotiated_bps"], 0, "{quiet}");
}

// ---------- settle_secs ----------

#[test]
fn wait_tool_offers_an_optional_bounded_settle_secs() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":20,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").unwrap();
    let p = &w["inputSchema"]["properties"]["settle_secs"];
    assert!(p.is_object(), "settle_secs is offered: {p}");
    assert_eq!(p["maximum"], 30);
    assert_eq!(p["minimum"], 1);
    assert!(w["inputSchema"]["required"].is_null(), "settle_secs stays optional");
}

#[test]
fn settle_omitted_keeps_the_first_change_behavior() {
    // No settle: the same call shape as before must behave the same, and time out
    // cleanly when nothing changes rather than waiting for a quiet spell.
    let started = std::time::Instant::now();
    let out = rpc(r#"{"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(body["changed"], false, "{body}");
    assert_eq!(body["timed_out"], true, "{body}");
    // No "settled" marker in the pre-existing shape.
    assert!(body.get("settled").is_none(), "{body}");
    assert!(started.elapsed().as_secs_f64() < 15.0);
}

// ---------- power watch ----------

fn power_view_with(draw: Option<f64>, offers: Option<f64>) -> serde_json::Value {
    serde_json::json!({
        "selector": "USB-C 3",
        "ports": [{
            "kind": "USB-C", "number": 3, "connected": true,
            "measured_draw_w": draw, "offers_w": offers,
        }]
    })
}

#[test]
fn a_power_watch_reports_a_measured_change_of_a_watt_or_more() {
    let before = power_view_with(Some(0.2), Some(15.0));
    let after = power_view_with(Some(3.6), Some(15.0));
    let d = port_map::mcp::describe_power_changes(&before, &after);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("0.2 W -> 3.6 W"), "{d:?}");

    // Below a watt is noise, not a change.
    let tiny = power_view_with(Some(0.9), Some(15.0));
    assert!(port_map::mcp::describe_power_changes(&before, &tiny).is_empty());
}

#[test]
fn a_power_watch_keeps_measured_zero_and_no_reading_apart() {
    let zero = power_view_with(Some(0.0), Some(15.0));
    let none = power_view_with(None, Some(15.0));

    // A reading appearing says "now reported", never "0 -> X".
    let up = port_map::mcp::describe_power_changes(&none, &zero);
    assert_eq!(up.len(), 1, "{up:?}");
    assert!(up[0].contains("now reported as 0.0 W"), "{up:?}");
    assert!(up[0].contains("was not reported"), "{up:?}");
    assert!(!up[0].contains("0.0 W ->"), "must not imply a reading existed: {up:?}");

    // A reading disappearing says so, rather than dropping to zero.
    let down = port_map::mcp::describe_power_changes(&zero, &none);
    assert_eq!(down.len(), 1, "{down:?}");
    assert!(down[0].contains("no longer reported"), "{down:?}");
    assert!(down[0].contains("was 0.0 W"), "{down:?}");
}

#[test]
fn a_power_watch_never_treats_offered_wattage_as_draw() {
    // Offered changes from 15 W to 5 W while the measured draw stays put: no power change.
    let before = power_view_with(Some(2.5), Some(15.0));
    let after = power_view_with(Some(2.5), Some(5.0));
    assert!(
        port_map::mcp::describe_power_changes(&before, &after).is_empty(),
        "offered wattage is a different number and must not be reported as draw"
    );
}

#[test]
fn a_power_watch_does_not_call_anything_charging() {
    let before = power_view_with(Some(0.2), Some(15.0));
    let after = power_view_with(Some(3.6), Some(15.0));
    for line in port_map::mcp::describe_power_changes(&before, &after) {
        assert!(!line.to_lowercase().contains("charging"), "{line}");
    }
}

#[test]
fn the_wait_tool_offers_a_power_watch() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":30,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").unwrap();
    let watch = &w["inputSchema"]["properties"]["watch"];
    assert_eq!(watch["enum"][0], "device");
    assert_eq!(watch["enum"][1], "power");
    assert!(w["inputSchema"]["required"].is_null(), "watch stays optional");
}

#[test]
fn a_bad_watch_mode_is_an_error_not_a_silent_default() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","timeout_secs":1,"watch":"wattage"}}}"#).unwrap();
    let text = out["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("watch must be"), "{text}");
}

#[test]
fn a_power_watch_timeout_still_returns_the_last_reading() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":32,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"power","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    if body["timed_out"] == true && body["changed"] == false {
        // Where the port ended up is still readable, even with no change to report.
        let last = body["last"].as_object().expect("last view present");
        let ports = last["ports"].as_array().expect("last carries ports");
        let p3 = ports.iter().find(|p| p["number"] == 3).expect("USB-C 3 in last");
        assert!(p3.get("measured_draw_w").is_some(), "measured draw is reported or null, not missing");
        assert!(p3.get("offers_w").is_some(), "offered wattage stays a separate field");
        assert!(body["after"].is_null(), "after stays null when nothing changed");
    }
    assert!(body["timed_out"].is_boolean(), "{body}");
}

// ---------- explain link through a hub ----------

/// A port with a display, and behind it a hub that carries two devices.
fn hub_on_usbc1() -> Vec<Port> {
    use port_map::scan::{Device, DeviceDetail};
    let mut ports = port3_with_quest();
    let p1 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    ports[p1].transports_supported = vec!["CC".into(), "CIO".into(), "USB2".into(), "USB3".into()];
    let detail = |usb_id: &str, serial: &str| DeviceDetail {
        serial: serial.into(),
        usb_id: usb_id.into(),
        firmware: String::new(),
        speed: String::new(),
        storage: None,
        apple: None,
    };
    let mk = |name: &str, vendor: &str, kind: &str, bps: i64,
              usb_id: &str, serial: &str, children: Vec<Device>| Device {
        name: name.into(),
        vendor: vendor.into(),
        kind: kind.into(),
        link: None,
        offered_w: None,
        supplies_w: None,
        battery: None,
        note: None,
        guessed: false,
        last_known_on_port: None,
        state: "powered".into(),
        children,
        detail: Some(detail(usb_id, serial)),
        vid: 0,
        pid: 0,
        name_rank: 1,
        serial: serial.into(),
        location: 0,
        is_hub: kind == "hub",
        raw_vendor: vendor.into(),
        child_limit_ma: None,
        link_bps: bps,
        seen_max_bps: bps,
        placement: None,
        interfaces: None,
    };
    let hub = mk(
        "Anker USB-C Hub Device", "Anker", "hub", 5_000_000_000,
        "2109:0817", "", vec![
            mk("USB3.0 Card Reader", "Generic", "card", 5_000_000_000,
               "05e3:0749", "000000001539", vec![]),
            mk("Kindle", "Amazon", "reader", 480_000_000,
               "1949:0324", "G001", vec![]),
        ],
    );
    let display = mk("Studio Display", "Apple Inc.", "display", 0,
                     "0000:0000", "", vec![hub]);
    ports[p1].devices = vec![display];
    ports
}

#[test]
fn explain_link_reaches_a_device_behind_a_hub_and_reports_its_path() {
    let memory = Memory::default();
    let snap = snap_of(hub_on_usbc1());

    let out = port_map::mcp::explain_link_for(&snap, &memory, "USB-C 1", Some("05e3:0749")).unwrap();
    let rows = out["ports"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "only the filtered device: {out}");
    let r = &rows[0];
    assert_eq!(r["device"], "USB3.0 Card Reader");
    // Its own speed, not the display's (which has none) or the hub's.
    assert_eq!(r["negotiated_bps"], 5_000_000_000i64, "{r}");
    assert_eq!(r["negotiated"], "5 Gb/s");
    // The path names the display and the hub it sits behind.
    let path: Vec<&str> = r["path"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(path, vec!["Studio Display", "Anker USB-C Hub Device"], "{r}");
    assert_eq!(r["usb_id"], "05e3:0749");
    assert_eq!(r["serial"], "000000001539");
}

#[test]
fn explain_link_does_not_lend_the_hubs_link_to_a_slower_device_behind_it() {
    let memory = Memory::default();
    let snap = snap_of(hub_on_usbc1());

    let out = port_map::mcp::explain_link_for(&snap, &memory, "USB-C 1", Some("1949:0324")).unwrap();
    let r = &out["ports"][0];
    assert_eq!(r["device"], "Kindle");
    // The hub runs at 5 Gb/s and the Kindle at 480 Mb/s: the Kindle's row must be its own.
    assert_eq!(r["negotiated_bps"], 480_000_000i64, "{r}");
    assert_eq!(r["negotiated"], "480 Mb/s");
}

#[test]
fn explain_link_returns_every_candidate_when_a_usb_id_matches_more_than_one() {
    let memory = Memory::default();
    let mut ports = hub_on_usbc1();
    // A second device with the same USB id, on a different port.
    let p3 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 3).unwrap();
    ports[p3].devices[0].detail.as_mut().unwrap().usb_id = "05e3:0749".into();
    ports[p3].devices[0].detail.as_mut().unwrap().serial = "OTHER".into();
    let snap = snap_of(ports);

    let out = port_map::mcp::explain_link_for(&snap, &memory, "all", Some("05e3:0749")).unwrap();
    let rows = out["ports"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "both candidates, not one picked silently: {out}");
    assert!(out["note"].as_str().unwrap().contains("2 devices carry usb_id 05e3:0749"));
    assert!(out["note"].as_str().unwrap().contains("pass `serial`"));

    // A serial narrows it to one.
    let one = port_map::mcp::explain_link_where(&snap, &memory, "all", Some("05e3:0749"), Some("OTHER")).unwrap();
    assert_eq!(one["ports"].as_array().unwrap().len(), 1, "{one}");
}

#[test]
fn explain_link_says_when_a_usb_id_is_not_attached() {
    let memory = Memory::default();
    let snap = snap_of(hub_on_usbc1());
    let out = port_map::mcp::explain_link_for(&snap, &memory, "all", Some("ffff:ffff")).unwrap();
    assert!(out["ports"].as_array().unwrap().is_empty(), "{out}");
    assert!(out["note"].as_str().unwrap().contains("No device with usb_id ffff:ffff is attached"));
}

#[test]
fn the_explain_tool_accepts_a_usb_id_filter() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":40,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let e = tools.iter().find(|t| t["name"] == "portmap_explain_link").unwrap();
    let props = &e["inputSchema"]["properties"];
    assert!(props.get("usb_id").is_some(), "{e}");
    assert!(props.get("serial").is_some(), "{e}");
    assert!(e["inputSchema"]["required"].is_null(), "filters stay optional");
    let desc = e["inputSchema"]["properties"]["usb_id"]["description"].as_str().unwrap();
    assert!(desc.contains("path"), "{desc}");
}

// ---------- placement confidence ----------

#[test]
fn explain_link_separates_the_measured_link_from_an_inferred_port() {
    let memory = Memory::default();
    let mut ports = hub_on_usbc1();
    // Mark the hub and its children as placed by the single-Thunderbolt-port rule.
    fn tag(d: &mut PortDevice, how: &str) {
        d.placement = Some(how.into());
        for c in d.children.iter_mut() {
            tag(c, how);
        }
    }
    use port_map::scan::Device as PortDevice;
    let p1 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    for d in ports[p1].devices.iter_mut() {
        for c in d.children.iter_mut() {
            tag(c, "single_thunderbolt_port");
        }
    }
    let snap = snap_of(ports);

    let out = port_map::mcp::explain_link_for(&snap, &memory, "all", Some("05e3:0749")).unwrap();
    let r = &out["ports"][0];
    // The measured link is still the reader's own 5 Gb/s.
    assert_eq!(r["negotiated_bps"], 5_000_000_000i64, "{r}");
    assert_eq!(r["placement"], "single_thunderbolt_port", "{r}");
    let note = r["placement_note"].as_str().unwrap();
    assert!(note.contains("was inferred"), "{note}");
    assert!(note.contains("read from the device"), "{note}");
    assert!(note.contains("only which port it is on was worked out"), "{note}");
}

#[test]
fn explain_link_returns_an_unplaceable_device_as_unplaced_not_disconnected() {
    let memory = Memory::default();
    use port_map::scan::{Device as PortDevice, DeviceDetail};
    let mut snap = snap_of(vec![]);
    snap.unplaced = vec![PortDevice {
        name: "USB3.0 Card Reader".into(),
        vendor: "Generic".into(),
        kind: "card".into(),
        link_bps: 5_000_000_000,
        state: "powered".into(),
        detail: Some(DeviceDetail {
            serial: "000000001539".into(),
            usb_id: "05e3:0749".into(),
            firmware: String::new(),
            speed: String::new(),
            storage: None,
            apple: None,
        }),
        ..Default::default()
    }];

    let out = port_map::mcp::explain_link_for(&snap, &memory, "all", Some("05e3:0749")).unwrap();
    let rows = out["ports"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "the device is reported, not dropped: {out}");
    let r = &rows[0];
    assert_eq!(r["verdict"], "unplaced", "{r}");
    assert!(r["port"].is_null(), "no port is claimed: {r}");
    assert_eq!(r["negotiated_bps"], 5_000_000_000i64, "the link is still reported: {r}");
    let text = r["explanation"].as_str().unwrap();
    assert!(text.contains("cannot tell which port it is on"), "{text}");
    assert!(text.contains("rather than disconnected") || text.contains("no port is claimed"), "{text}");
    assert!(out["note"].as_str().unwrap().contains("unplaced"));
}

#[test]
fn explain_link_does_not_call_an_unplaceable_device_missing() {
    let memory = Memory::default();
    let mut snap = snap_of(vec![]);
    snap.unplaced = vec![port_map::scan::Device {
        name: "Kindle".into(),
        vendor: "Amazon".into(),
        kind: "reader".into(),
        link_bps: 480_000_000,
        detail: Some(port_map::scan::DeviceDetail {
            serial: "G001".into(),
            usb_id: "1949:0324".into(),
            firmware: String::new(),
            speed: String::new(),
            storage: None,
            apple: None,
        }),
        ..Default::default()
    }];
    let out = port_map::mcp::explain_link_for(&snap, &memory, "all", Some("1949:0324")).unwrap();
    let note = out["note"].as_str().unwrap();
    assert!(!note.contains("No device with usb_id"), "it is attached, just unplaced: {note}");
    assert_eq!(out["ports"].as_array().unwrap().len(), 1);
}

// ---------- battery watch ----------

fn battery_view_with(percent: Option<i64>, state: &str) -> serde_json::Value {
    serde_json::json!({
        "selector": "USB-C 3",
        "ports": [{
            "kind": "USB-C", "number": 3,
            "devices": [{
                "name": "Quest 3", "usb_id": "2833:5013", "serial": "2G0YC1ZF9M0GJM",
                "percent": percent, "state": state, "guessed": false,
            }]
        }]
    })
}

#[test]
fn a_battery_watch_reports_a_percentage_change() {
    let before = battery_view_with(Some(38), "charging");
    let after = battery_view_with(Some(41), "charging");
    let d = port_map::mcp::describe_battery_changes(&before, &after);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("battery 38% -> 41%"), "{d:?}");
}

#[test]
fn a_battery_watch_reports_a_state_change() {
    let before = battery_view_with(Some(38), "charging");
    let after = battery_view_with(Some(38), "holding");
    let d = port_map::mcp::describe_battery_changes(&before, &after);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("charge state charging -> holding"), "{d:?}");
}

#[test]
fn a_battery_watch_says_reading_unavailable_not_stopped_charging() {
    let before = battery_view_with(Some(38), "charging");
    let after = battery_view_with(None, "charging");
    let d = port_map::mcp::describe_battery_changes(&before, &after);
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(d[0].contains("battery reading unavailable"), "{d:?}");
    // Losing the reading is not evidence the headset stopped charging.
    for line in &d {
        assert!(!line.contains("stopped charging"), "{line}");
    }

    // And a reading coming back says so without inventing a 0% before.
    let back = port_map::mcp::describe_battery_changes(&after, &before);
    assert_eq!(back.len(), 1, "{back:?}");
    assert!(back[0].contains("battery reading available at 38%"), "{back:?}");
    assert!(back[0].contains("was unavailable"), "{back:?}");
    assert!(!back[0].contains("0% ->"), "{back:?}");
}

#[test]
fn a_battery_watch_ignores_port_wattage_entirely() {
    // The battery view has no wattage field at all, so a draw change cannot appear in it.
    let view = battery_view_with(Some(38), "charging");
    let ports = view["ports"].as_array().unwrap();
    for p in ports {
        assert!(p.get("measured_draw_w").is_none(), "wattage is not part of a battery watch");
        assert!(p.get("offers_w").is_none(), "offered wattage is not part of a battery watch");
    }
}

#[test]
fn the_wait_tool_offers_a_battery_watch() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":50,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").unwrap();
    let watch = &w["inputSchema"]["properties"]["watch"];
    let modes: Vec<&str> = watch["enum"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(modes, vec!["device", "power", "battery", "all"], "{watch}");
    let desc = watch["description"].as_str().unwrap();
    assert!(desc.contains("battery reading unavailable"), "{desc}");
    assert!(desc.contains("never triggers a battery watch"), "{desc}");
    assert!(w["inputSchema"]["required"].is_null(), "watch stays optional");
}

#[test]
fn a_battery_watch_timeout_still_returns_the_last_sample() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":51,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"battery","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(body["timed_out"].is_boolean(), "{body}");
    if body["timed_out"] == true && body["changed"] == false {
        let last = body["last"].as_object().expect("last sample present");
        let ports = last["ports"].as_array().expect("last carries ports");
        let p3 = ports.iter().find(|p| p["number"] == 3).expect("USB-C 3 in last");
        assert!(p3["devices"].is_array(), "battery view carries devices");
        assert!(p3.get("measured_draw_w").is_none(), "no wattage in a battery view");
    }
}

// ---------- combined watch ----------

#[test]
fn the_all_watch_labels_each_event_with_its_type() {
    let before = serde_json::json!({
        "selector": "USB-C 3",
        "ports": [{
            "kind": "USB-C", "number": 3, "port": "USB-C 3",
            "device": {
                "kind": "USB-C", "number": 3, "connected": true, "offers_w": 15.0, "draw_w": 0.2,
                "devices": [{"name": "Quest 3", "usb_id": "2833:5013", "serial": "S1",
                             "kind": "headset", "link_bps": 480_000_000, "guessed": false,
                             "children": []}]
            },
            "power": {"kind": "USB-C", "number": 3, "connected": true,
                      "measured_draw_w": 0.2, "offers_w": 15.0},
            "battery": {"kind": "USB-C", "number": 3, "devices": [
                {"name": "Quest 3", "usb_id": "2833:5013", "serial": "S1",
                 "percent": 38, "state": "charging", "guessed": false}]},
        }]
    });
    let after = serde_json::json!({
        "selector": "USB-C 3",
        "ports": [{
            "kind": "USB-C", "number": 3, "port": "USB-C 3",
            "device": {
                "kind": "USB-C", "number": 3, "connected": false, "offers_w": 15.0, "draw_w": 3.6,
                "devices": []
            },
            "power": {"kind": "USB-C", "number": 3, "connected": false,
                      "measured_draw_w": 3.6, "offers_w": 15.0},
            "battery": {"kind": "USB-C", "number": 3, "devices": [
                {"name": "Quest 3", "usb_id": "2833:5013", "serial": "S1",
                 "percent": 41, "state": "charging", "guessed": false}]},
        }]
    });

    let evs = port_map::mcp::describe_all_changes(&before, &after);
    let types: Vec<&str> = evs.iter().map(|e| e["type"].as_str().unwrap()).collect();
    assert!(types.contains(&"device"), "{evs:?}");
    assert!(types.contains(&"power"), "{evs:?}");
    assert!(types.contains(&"battery"), "{evs:?}");
    for e in &evs {
        assert_eq!(e["port"], "USB-C 3", "{e}");
        assert!(!e["text"].as_str().unwrap().is_empty(), "{e}");
    }
    let bat = evs.iter().find(|e| e["type"] == "battery").unwrap();
    assert!(bat["text"].as_str().unwrap().contains("battery 38% -> 41%"), "{bat}");
    let pwr = evs.iter().find(|e| e["type"] == "power").unwrap();
    assert!(pwr["text"].as_str().unwrap().contains("0.2 W -> 3.6 W"), "{pwr}");
}

#[test]
fn the_all_watch_returns_a_timeline_with_shared_timestamps() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":60,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(body["timeline"].is_array(), "all watch carries a timeline: {body}");
    // Every event in a timeline is stamped, so same-scan events can share a stamp.
    for e in body["timeline"].as_array().unwrap() {
        assert!(e["at_ms"].is_number(), "{e}");
        assert!(e["type"].is_string(), "{e}");
    }
    // The single-mode shapes must not gain a timeline field.
    let other = rpc(r#"{"jsonrpc":"2.0","id":61,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"power","timeout_secs":1}}}"#).unwrap();
    let ob: serde_json::Value =
        serde_json::from_str(other["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(ob.get("timeline").is_none(), "single-mode watch unchanged: {ob}");
}

#[test]
fn the_all_watch_keeps_the_single_mode_shapes_unchanged() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":62,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").unwrap();
    let modes: Vec<&str> = w["inputSchema"]["properties"]["watch"]["enum"]
        .as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(modes, vec!["device", "power", "battery", "all"]);
    let desc = w["inputSchema"]["properties"]["watch"]["description"].as_str().unwrap();
    assert!(desc.contains("at_ms"), "{desc}");
    assert!(desc.contains("share one stamp"), "{desc}");
}

// ---------- sampled power series ----------

#[test]
fn sampling_is_opt_in_and_only_for_the_combined_watch() {
    let list = rpc(r#"{"jsonrpc":"2.0","id":70,"method":"tools/list"}"#).unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    let w = tools.iter().find(|t| t["name"] == "portmap_wait_for_change").unwrap();
    let s = &w["inputSchema"]["properties"]["sample_interval_secs"];
    assert_eq!(s["minimum"], 1);
    assert_eq!(s["maximum"], 60);
    assert!(w["inputSchema"]["required"].is_null(), "sampling stays optional");

    // Asking for samples on a single-mode watch is an error, not a silent ignore.
    let bad = rpc(r#"{"jsonrpc":"2.0","id":71,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"power","timeout_secs":1,"sample_interval_secs":2}}}"#).unwrap();
    assert_eq!(bad["result"]["isError"], true, "{bad}");
    let text = bad["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("only supported with watch"), "{text}");
}

#[test]
fn a_sampled_series_records_readings_below_the_change_threshold() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":72,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":7,"sample_interval_secs":2}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let samples = body["samples"].as_array().expect("samples series present");
    assert!(!samples.is_empty(), "at least one sample in 7s at 2s: {body}");
    for s in samples {
        assert_eq!(s["port"], "USB-C 3", "{s}");
        assert!(s["at_ms"].is_number(), "{s}");
        // The reading is either a number (possibly 0) or null, never missing.
        assert!(s.get("measured_draw_w").is_some(), "{s}");
    }
    // Samples are not events.
    assert_eq!(body["changes"].as_array().map(|a| a.len()).unwrap_or(0), 0, "{body}");
    assert_eq!(body["changed"], false, "{body}");
}

#[test]
fn no_samples_field_without_the_interval() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":73,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(body.get("samples").is_none(), "omitting the interval gives no series: {body}");
    assert!(body["timeline"].is_array(), "the timeline is still there");
}

// ---------- sampling gaps ----------

#[test]
fn each_sample_says_when_it_was_scheduled_and_when_it_ran() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":80,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":13,"sample_interval_secs":4}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let samples = body["samples"].as_array().expect("samples series present");
    assert!(!samples.is_empty(), "{body}");
    for s in samples {
        assert!(s["scheduled_ms"].is_number(), "every sample says its scheduled slot: {s}");
        assert!(s["at_ms"].is_number(), "and when it actually ran: {s}");
        // A sample never pretends to be earlier than its slot.
        assert!(s["at_ms"].as_i64().unwrap() >= s["scheduled_ms"].as_i64().unwrap(), "{s}");
    }
    // The slots step by the interval.
    let sched: Vec<i64> = samples.iter().map(|s| s["scheduled_ms"].as_i64().unwrap()).collect();
    for w in sched.windows(2) {
        assert_eq!(w[1] - w[0], 4000, "slots step by the interval: {sched:?}");
    }
    assert!(body["sampling_gaps"].is_array(), "gaps listed separately: {body}");
}

#[test]
fn a_run_that_got_no_reading_is_a_sample_not_a_gap() {
    // The scan ran and found no draw: that is a sample with a null reading. Only a slot
    // with no scan at all is a gap. Here the view has one port and the draw is null.
    let out = rpc(r#"{"jsonrpc":"2.0","id":81,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":5,"sample_interval_secs":2}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    let samples = body["samples"].as_array().expect("samples present");
    assert!(!samples.is_empty(), "{body}");
    for s in samples {
        // The field is always there and either a number or null - not missing.
        assert!(s.get("measured_draw_w").is_some(), "{s}");
        if s["measured_draw_w"].is_null() {
            assert!(s["at_ms"].is_number(), "a null reading still carries when the scan ran: {s}");
        }
    }
}

#[test]
fn no_gaps_list_without_the_interval() {
    let out = rpc(r#"{"jsonrpc":"2.0","id":82,"method":"tools/call","params":{"name":"portmap_wait_for_change","arguments":{"port":"USB-C 3","watch":"all","timeout_secs":1}}}"#).unwrap();
    let body: serde_json::Value =
        serde_json::from_str(out["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(body.get("sampling_gaps").is_none(), "no sampling, no gaps list: {body}");
    assert!(body.get("samples").is_none());
}

// ---------- Long waits keep the caller's timer alive ----------

#[test]
fn a_long_wait_emits_progress_so_a_short_client_timeout_does_not_cut_it_off() {
    // A client's per-request timeout resets on a progress notification. A wait long
    // enough that a 60s timeout could fire first must therefore send progress while it
    // is still blocked, and a short wait must not (it keeps the plain reply shape).
    let exe = env!("CARGO_BIN_EXE_port-map");
    let mut child = std::process::Command::new(exe)
        .arg("--mcp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"portmap_wait_for_change","arguments":{{"port":"all","timeout_secs":50}},"_meta":{{"progressToken":7}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let progress = text
        .lines()
        .filter(|l| l.contains("notifications/progress"))
        .count();
    assert!(progress >= 1, "a 50s wait must report progress, got {progress}: {text}");
    let last = text.lines().last().unwrap();
    assert!(last.contains("\"id\":7") || last.contains("\"id\": 7"), "the reply still arrives: {last}");
    assert!(!last.contains("notifications/progress"), "{last}");
    // The notification echoes the caller's token so the client can tie it to the call.
    assert!(text.contains("\"progressToken\":7") || text.contains("\"progressToken\": 7"), "{text}");
}

#[test]
fn a_short_wait_keeps_the_plain_reply_and_sends_no_progress() {
    let exe = env!("CARGO_BIN_EXE_port-map");
    let mut child = std::process::Command::new(exe)
        .arg("--mcp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let stdin = child.stdin.as_mut().unwrap();
        writeln!(
            stdin,
            r#"{{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{{"name":"portmap_wait_for_change","arguments":{{"port":"all","timeout_secs":2}},"_meta":{{"progressToken":8}}}}}}"#
        )
        .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        !text.contains("notifications/progress"),
        "a 2s wait returns well before any client timeout: {text}"
    );
    assert!(text.contains("timed_out"), "{text}");
}

// ---------- Pi entry timeout ----------

#[test]
fn the_pi_entry_sets_its_own_timeout_so_a_long_wait_can_return() {
    // A wait may run up to MAX_WAIT_SECS, but Pi's default per-request timeout is 60s.
    // The entry carries its own timeout so the tool returns its result instead of being
    // cut off first. Only the port-map entry's field is written.
    let dir = std::env::temp_dir().join(format!("pm-pi-timeout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".pi/agent")).unwrap();
    let cfg = dir.join(".pi/agent/mcp.json");
    std::fs::write(
        &cfg,
        r#"{"mcpServers":{"port-map":{"command":"/x/port-map","args":["--mcp"],"enabled":true},"other":{"command":"/y"}}}"#,
    )
    .unwrap();

    // The timeout is written by the binary that runs with this HOME.
    let exe = env!("CARGO_BIN_EXE_port-map");
    let out = std::process::Command::new(exe)
        .arg("--mcp-status")
        .env("HOME", &dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", String::from_utf8_lossy(&out.stderr));

    let text = std::fs::read_to_string(&cfg).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let pm = &v["mcpServers"]["port-map"];
    assert_eq!(pm["timeout"].as_u64(), Some(180), "port-map carries its own timeout: {pm}");
    // A gateway that forwards its own timeout to the MCP SDK names the field
    // requestTimeoutMs and reads milliseconds. Both are written; each reader ignores
    // the other.
    assert_eq!(
        pm["requestTimeoutMs"].as_u64(),
        Some(180_000),
        "port-map also carries the millisecond form: {pm}"
    );
    assert_eq!(pm["enabled"], true, "enabled stays as it was: {pm}");
    // Another server is untouched.
    assert_eq!(v["mcpServers"]["other"]["command"], "/y", "{v}");
    assert!(v["mcpServers"]["other"].get("timeout").is_none(), "{v}");
    assert!(v["mcpServers"]["other"].get("requestTimeoutMs").is_none(), "{v}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- network ----------

#[test]
fn the_demo_network_has_every_group_and_names_no_invented_peer_count() {
    let snap = port_map::scan::snapshot_full(true);
    let net = snap.network.expect("the demo carries a network");
    let titles: Vec<&str> = net.groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, vec!["Wi-Fi", "Ethernet", "VPNs", "Other interfaces"]);

    let wifi = &net.groups[0].interfaces[0];
    assert_eq!(wifi.iface, "en0");
    assert_eq!(wifi.wifi.as_ref().map(|w| w.ssid.as_str()), Some("Studio Wi-Fi"));
    // A Wi-Fi association rate is reported, and no port is invented for it.
    assert_eq!(wifi.port, None);
    assert!(wifi.peers.is_none(), "a demo peer count would be an invented number");

    // A wired interface that names a device in the tree is marked as belonging to that
    // device's row. It stays in the group so an agent reading the network sees it, and
    // the app draws it once, under the device.
    let wired: Vec<&port_map::network::NetIface> = net
        .groups
        .iter()
        .filter(|g| g.group == "netwired")
        .flat_map(|g| g.interfaces.iter())
        .collect();
    assert_eq!(wired.len(), 1);
    assert!(wired[0].attached, "the display's interface belongs to the display row");
    let usbc1 = snap.ports.iter().find(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    let display = &usbc1.devices[0];
    let claimed: Vec<&str> = display
        .interfaces
        .as_ref()
        .unwrap()
        .iter()
        .map(|i| i.iface.as_str())
        .collect();
    assert_eq!(claimed, vec!["anri0"]);

    // A virtual adapter says what it is attached to, so "Link up" is not the whole story.
    let other = net.groups.iter().find(|g| g.group == "netother").unwrap();
    assert_eq!(other.sub.as_deref(), Some("Virtual adapters and peer-to-peer radios"));
    for i in &other.interfaces {
        assert!(i.sub.is_some(), "{} says nothing about what it carries", i.iface);
    }
}

#[test]
fn a_network_tool_call_for_one_port_never_folds_wifi_or_vpns_into_it() {
    let snap = port_map::scan::snapshot_full(true);
    let net = snap.network.clone().unwrap();
    let v = port_map::mcp::network_view(&net, "USB-C 1", 0);
    // Wi-Fi, VPNs and port-less interfaces are in their own list.
    let sep: Vec<String> = v["wifi_vpn_and_portless"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["iface"].as_str().map(String::from))
        .collect();
    assert!(sep.contains(&"en0".to_string()), "Wi-Fi is listed separately: {sep:?}");
    assert!(sep.contains(&"utun6".to_string()), "the VPN is listed separately: {sep:?}");
    let on: Vec<String> = v["interfaces_on_port"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["iface"].as_str().map(String::from))
        .collect();
    assert!(!on.contains(&"en0".to_string()), "Wi-Fi is never folded onto a port: {on:?}");

    // An interface claimed by a device is still that port's interface when an agent
    // asks about the port: it is marked attached and listed here as well as on the device.
    let claimed: Vec<(String, bool)> = v["interfaces_on_port"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["iface"].as_str().unwrap().to_string(), i["attached"].as_bool().unwrap_or(false)))
        .collect();
    assert_eq!(claimed, vec![("anri0".to_string(), true)]);

    // A port with nothing proven on it says so instead of guessing.
    let e = port_map::mcp::network_view(&net, "USB-C 2", 0);
    assert_eq!(e["interfaces_on_port"].as_array().unwrap().len(), 0);
    assert!(e["note"].as_str().unwrap().contains("never used to place"));
    let _ = net;
}

#[test]
fn a_wifi_interface_carries_no_negotiated_rate_and_no_bar() {
    let snap = port_map::scan::snapshot_full(true);
    let net = snap.network.unwrap();
    let wifi = &net.groups[0].interfaces[0];
    assert!(wifi.wifi.is_some());
    // The association rate is the Wi-Fi rate; there is no separate negotiated link rate.
    assert!(wifi.negotiated_mbps.is_none());
}

#[test]
fn two_connected_vpns_never_share_one_tunnel_interface() {
    // macOS does not say which utun belongs to which VPN service. Each connected
    // tunnel must be attributed to at most one service, so two VPNs cannot both
    // report the same interface and the same address.
    let snap = port_map::scan::snapshot_full(false);
    let Some(net) = snap.network.as_ref() else { return };
    let Some(vpn) = net.groups.iter().find(|g| g.group == "netvpn") else { return };
    let mut seen: Vec<&str> = Vec::new();
    for i in &vpn.interfaces {
        if i.iface.is_empty() {
            continue;
        }
        assert!(!seen.contains(&i.iface.as_str()), "interface {} claimed by two VPNs", i.iface);
        seen.push(&i.iface);
    }
}

// ---------- interfaces a device presents ----------

/// An iPhone on the display's rear port that presents two Ethernet gadgets of its own.
fn iphone_on_the_display() -> (Vec<Port>, port_map::network::Network) {
    use port_map::network::{NetGroup, NetIface, NetTraffic, Network};
    let mut ports = hub_on_usbc1();
    let p1 = ports.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    // The iPhone sits under the display, beside the hub.
    ports[p1].devices[0].children.push(port_map::scan::Device {
        name: "iPhone".into(),
        vendor: "Apple Inc.".into(),
        kind: "phone".into(),
        link_bps: 480_000_000,
        vid: 0x05ac,
        pid: 0x12a8,
        state: "powered".into(),
        ..Default::default()
    });
    let gadget = |iface: &str, ipv4: Vec<String>| NetIface {
        iface: iface.into(),
        kind: "ethernet".into(),
        state: "active".into(),
        state_word: "Link up".into(),
        icon: Some("ethernet".into()),
        group: Some("netwired".into()),
        ipv4,
        product: Some("iPhone".into()),
        vid: Some(1452),
        pid: Some(4776),
        carrier: Some(true),
        max_mbps: Some(10000),
        traffic: Some(NetTraffic { rx_bps: 920.0, tx_bps: 858.0 }),
        ..Default::default()
    };
    let net = Network {
        groups: vec![NetGroup {
            group: "netwired".into(),
            title: "Ethernet".into(),
            sub: None,
            icon: Some("ethernet".into()),
            link: None,
            interfaces: vec![gadget("anri1", vec![]), gadget("en25", vec!["169.254.8.30".into()])],
        }],
    };
    (ports, net)
}

#[test]
fn an_interface_the_phone_presents_hangs_off_the_phone_row() {
    let (ports, mut net) = iphone_on_the_display();
    let mut snap = snap_of(ports);
    snap.network = Some(net.clone());
    port_map::network::annotate(&mut net, &mut snap);

    // Both interfaces are marked as belonging to the iPhone's own row, so the app draws
    // them there and not as loose Ethernet rows.
    assert!(
        net.groups[0].interfaces.iter().all(|i| i.attached),
        "both belong to the iPhone row: {:?}",
        net.groups[0].interfaces
    );
    let p1 = snap.ports.iter().position(|p| p.kind == "USB-C" && p.number == 1).unwrap();
    let iphone = snap.ports[p1].devices[0]
        .children
        .iter()
        .find(|d| d.name == "iPhone")
        .unwrap();
    let got: Vec<&str> = iphone.interfaces.as_ref().unwrap().iter().map(|i| i.iface.as_str()).collect();
    assert_eq!(got, vec!["anri1", "en25"]);
}

#[test]
fn a_tie_is_made_by_usb_id_and_never_by_interface_number() {
    // An interface naming a device that is not in the tree stays where it is.
    let (ports, mut net) = iphone_on_the_display();
    let mut snap = snap_of(ports);
    snap.ports[1].devices[0].children.retain(|d| d.name != "iPhone");
    port_map::network::annotate(&mut net, &mut snap);
    assert_eq!(net.groups[0].interfaces.len(), 2, "unmatched interfaces are not moved: {:?}", net.groups);
}
