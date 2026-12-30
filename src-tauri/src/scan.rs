//! Reads the Mac's physical ports, the devices on each, and how each one is powered.
//!
//! Sources, all read-only:
//!   ioreg -c IOPort              physical ports, what is active on each, power coming in
//!   ioreg -p IOUSB               USB device tree, link speeds, per-port current limits
//!   ioreg -c AppleSmartBattery   the Mac's own battery
//!   system_profiler Thunderbolt  name of the device on a Thunderbolt port
//!   adb                          battery of Android devices that have USB debugging on
//!
//! Parsing and shaping are pure functions over plist values so they can be tested from fixtures.

use plist::Value;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::{HashMap, VecDeque};
use std::io::{Cursor, Read};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ---------- what the window receives ----------

#[derive(Serialize, Clone, Default, Debug)]
pub struct Snapshot {
    pub machine: Machine,
    pub ports: Vec<Port>,
    /// USB devices that could not be tied to a physical port.
    pub unplaced: Vec<Device>,
    /// Wireless peripherals on the Mac's Bluetooth radio.
    pub bluetooth: Vec<BtDevice>,
    pub demo: bool,
    pub taken_at_ms: u64,
    /// Network interfaces, read from macOS. Separate from the port tree: nothing
    /// here invents a port assignment.
    pub network: Option<crate::network::Network>,
    /// Real physical disks on this Mac (internal and external), never the synthesized
    /// APFS containers or recovery slices. Read by `snapshot_full` only.
    pub disks: Vec<Disk>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct BtDevice {
    pub name: String,
    pub kind: String,
    /// Battery level 0-100 where macOS reports it.
    pub percent: Option<i64>,
    /// Human label for the kind of device, e.g. "Magic Trackpad".
    pub detail: String,
    pub address: String,
    pub product_id: String,
    pub vendor_id: String,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Machine {
    pub name: String,
    pub model: String,
    /// Marketing model name, e.g. "MacBook Pro".
    pub model_name: String,
    pub battery: Option<MacBattery>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct MacBattery {
    pub percent: i64,
    /// charging | holding | draining | full | on_battery
    pub state: String,
    /// Watts into the battery (negative when it is emptying).
    pub net_w: f64,
    pub external: bool,
    pub minutes_remaining: Option<i64>,
    /// Battery health, for the detail panel.
    pub cycle_count: Option<i64>,
    pub health_pct: Option<i64>,
    pub full_mah: Option<i64>,
    pub design_mah: Option<i64>,
    pub temp_c: Option<f64>,
    pub condition: String,
    #[serde(skip)]
    pub ma: i64,
    #[serde(skip)]
    pub mv: i64,
    #[serde(skip)]
    pub full_flag: bool,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Port {
    pub kind: String,
    pub number: i64,
    pub connected: bool,
    pub transports: Vec<String>,
    /// What the port can carry even when empty (e.g. USB3, CIO/Thunderbolt, DisplayPort, SD).
    pub transports_supported: Vec<String>,
    pub power_in: Option<PowerIn>,
    /// Most this port offers a plugged-in device, in watts.
    pub offers_w: Option<f64>,
    /// Watts the Mac measures leaving this port right now, for everything attached to it.
    pub draw_w: Option<f64>,
    pub devices: Vec<Device>,
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct PowerIn {
    pub watts: f64,
    pub volts: f64,
    pub amps: f64,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Device {
    pub name: String,
    pub vendor: String,
    /// Icon to draw: headset, hub, display, card, storage, camera, keyboard, pointer, phone,
    /// audio, network, charger, device
    pub kind: String,
    pub link: Option<String>,
    /// Most the port it sits on offers it, in watts.
    pub offered_w: Option<f64>,
    /// Watts this device is sending to the Mac.
    pub supplies_w: Option<f64>,
    pub battery: Option<DeviceBattery>,
    /// A plain sentence shown under the device when there is something to explain.
    pub note: Option<String>,
    /// The name comes from memory of this port, not from the device itself.
    pub guessed: bool,
    /// The last device this Mac identified on this port. A hint, not a claim: when
    /// something is drawing power without a data link the name in `name` is only what
    /// was here before, and the current USB id and link speed stay unknown.
    #[serde(default)]
    pub last_known_on_port: Option<LastKnown>,
    /// charging | holding | draining | full | powered | supplying | none
    pub state: String,
    pub children: Vec<Device>,
    /// Identity shown in the detail panel (serial, USB id, firmware). Present for real USB devices.
    pub detail: Option<DeviceDetail>,

    #[serde(skip)]
    pub vid: i64,
    #[serde(skip)]
    pub pid: i64,
    /// How good the name is: 1 = what the USB device calls itself, 2 = its model name over adb.
    #[serde(skip)]
    pub name_rank: u8,
    #[serde(skip)]
    pub serial: String,
    #[serde(skip)]
    pub location: i64,
    #[serde(skip)]
    pub is_hub: bool,
    #[serde(skip)]
    pub raw_vendor: String,
    #[serde(skip)]
    pub child_limit_ma: Option<i64>,
    /// Negotiated USB link speed in bits/sec (0 when unknown, e.g. a Thunderbolt display).
    pub link_bps: i64,
    /// Fastest link this exact device has ever negotiated, from the learned cache.
    /// 0 when never seen before. Higher than today's link_bps => cable/port is the limit.
    #[serde(default)]
    pub seen_max_bps: i64,
    /// How this Mac decided which physical port this device is on, when that was
    /// inferred rather than read. Absent when the port came from the device's own
    /// location. "single_thunderbolt_port" means the USB tree sits behind a tunnelled
    /// Thunderbolt link and there is only one active Thunderbolt port to put it behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<String>,
    /// Network interfaces this device itself presents to this Mac, e.g. an iPhone's USB
    /// Ethernet gadget. Claimed only when macOS names this exact device as the interface's
    /// USB device; never by interface number. Absent when it presents none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interfaces: Option<Vec<crate::network::NetIface>>,
}

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct LastKnown {
    pub name: String,
    pub vendor: String,
    pub kind: String,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct DeviceBattery {
    pub percent: i64,
    /// Watts the device agreed to take from the port.
    pub negotiated_w: Option<f64>,
    /// The device itself says the charger is too weak.
    pub weak: bool,
    /// Milliamps into the battery, measured from its charge counter over `trend_secs`.
    pub net_ma: Option<f64>,
    pub trend_secs: Option<u64>,
    pub temp_c: Option<f64>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct DeviceDetail {
    /// Serial string the device reports; empty when it has none.
    pub serial: String,
    /// USB vendor:product, e.g. "1177:5985".
    pub usb_id: String,
    /// Firmware / device release, e.g. "1.00".
    pub firmware: String,
    /// Human link speed, e.g. "480 Mb/s".
    pub speed: String,
    /// Storage volume stats, when this device presents a mountable disk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage: Option<StorageInfo>,
    /// Things an Apple device tells macOS about itself in the registry and in the
    /// connect-history plist. Absent for devices that are not Apple USB devices.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apple: Option<AppleDevice>,
}

/// What an Apple USB device says about itself, from its registry node and the
/// per-device record macOS keeps under the device's ECID. Every field here is a
/// reading, never an inference. `connected_at` is the plist's `Connected` time: the
/// last time macOS recorded that device, so the app labels it as last connected.
#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct AppleDevice {
    /// Niche model identifier, e.g. "iPhone18,2".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_type: Option<String>,
    /// Marketing name resolved locally from the model identifier, e.g. "iPhone 17 Pro Max".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marketing_name: Option<String>,
    /// The device's own serial number, from the matched record.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imei: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imei2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region_info: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_count: Option<i64>,
    /// Unix milliseconds of the plist's `Connected` time. Last connected, not now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connected_at_ms: Option<i64>,
    /// The ECID this record was matched by, as hex, so the match can be checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecid: Option<String>,
    /// USB device release number, from the registry node (bcdDevice).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb_release: Option<String>,
    /// USB spec version the device reported, from the registry node (bcdUSB).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb_spec: Option<String>,
    /// Number of configurations the device advertises and the one in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configurations: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration: Option<i64>,
}

/// A mounted storage volume behind a USB device (Kindle, card reader, USB drive).
#[derive(Serialize, Clone, Default, Debug)]
pub struct StorageInfo {
    /// Total capacity, e.g. "6.5 GB".
    pub capacity: String,
    /// Used space with share, e.g. "1.4 GB (21%)".
    pub used: String,
    /// Free space, e.g. "5.2 GB".
    pub free: String,
    /// User-visible filesystem, e.g. "MS-DOS (FAT32)".
    pub filesystem: String,
    /// Mount point, e.g. "/Volumes/Kindle".
    pub mount: String,
    /// Volume name, e.g. "Kindle".
    pub volume: String,
    /// BSD device node, e.g. "disk77".
    pub node: String,
}

// ---------- small helpers ----------

fn run(cmd: &str, args: &[&str], timeout: Duration) -> Option<Vec<u8>> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().ok()?;
                return status.success().then_some(buf);
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => return None,
        }
    }
}

fn run_text(cmd: &str, args: &[&str], timeout: Duration) -> Option<String> {
    run(cmd, args, timeout).map(|b| String::from_utf8_lossy(&b).trim().to_string())
}

fn run_plist(cmd: &str, args: &[&str]) -> Option<Value> {
    let bytes = run(cmd, args, Duration::from_secs(6))?;
    if bytes.is_empty() {
        return None;
    }
    Value::from_reader(Cursor::new(bytes)).ok()
}

fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_dictionary()?.get(key)
}
fn s(v: &Value, key: &str) -> String {
    get(v, key).and_then(|x| x.as_string()).unwrap_or("").trim().to_string()
}
fn i(v: &Value, key: &str) -> Option<i64> {
    let x = get(v, key)?;
    x.as_signed_integer()
        .or_else(|| x.as_unsigned_integer().map(|u| u as i64))
        .or_else(|| x.as_real().map(|r| r as i64))
}
fn b(v: &Value, key: &str) -> Option<bool> {
    get(v, key)?.as_boolean()
}
fn kids(v: &Value) -> &[Value] {
    get(v, "IORegistryEntryChildren")
        .and_then(|x| x.as_array())
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

pub fn link_label(bps: i64) -> Option<String> {
    match bps {
        x if x <= 0 => None,
        x if x >= 1_000_000_000 => Some(format!("{} Gb/s", trim_num(x as f64 / 1e9))),
        x => Some(format!("{} Mb/s", trim_num(x as f64 / 1e6))),
    }
}
fn trim_num(n: f64) -> String {
    if (n - n.round()).abs() < 0.05 {
        format!("{}", n.round() as i64)
    } else {
        format!("{:.1}", n)
    }
}

fn human_bytes(n: i64) -> String {
    let f = n as f64;
    if f >= 1e9 { format!("{} GB", trim_num(f / 1e9)) }
    else if f >= 1e6 { format!("{} MB", trim_num(f / 1e6)) }
    else if f >= 1e3 { format!("{} KB", trim_num(f / 1e3)) }
    else { format!("{} B", n) }
}

/// Maps a USB device serial to the whole disk it presents: BSD node + byte size.
/// Walks IOService (a USB mass-storage device owns an IOMedia leaf). ioreg never
/// touches the filesystem, so this triggers no removable-volume privacy prompt.
fn collect_disks(v: &Value, serial: Option<String>, out: &mut HashMap<String, (String, i64)>) {
    match v {
        Value::Array(a) => { for x in a { collect_disks(x, serial.clone(), out); } }
        Value::Dictionary(_) => {
            let here = { let s0 = s(v, "USB Serial Number"); if s0.is_empty() { serial.clone() } else { Some(s0) } };
            let bsd = s(v, "BSD Name");
            if !bsd.is_empty() && b(v, "Whole") == Some(true) {
                if let Some(ref sr) = here {
                    let size = i(v, "Size").unwrap_or(0);
                    out.entry(sr.clone()).or_insert_with(|| (bsd.clone(), size));
                }
            }
            for c in kids(v) { collect_disks(c, here.clone(), out); }
        }
        _ => {}
    }
}
fn disk_map() -> HashMap<String, (String, i64)> {
    let mut out = HashMap::new();
    if let Some(v) = run_plist("ioreg", &["-a", "-r", "-c", "IOUSBHostDevice", "-l"]) {
        collect_disks(&v, None, &mut out);
    }
    out
}

fn fs_label(kind: &str) -> String {
    match kind {
        "msdos" => "MS-DOS (FAT)",
        "exfat" => "ExFAT",
        "hfs" => "Mac OS Extended",
        "apfs" => "APFS",
        "ntfs" => "NTFS",
        "" => "",
        other => return other.to_uppercase(),
    }
    .to_string()
}

/// Reads the kernel mount table (getmntinfo via `mount`) to find where a disk is
/// mounted and its filesystem. This reads no file content, so no privacy prompt.
/// Returns (mount_point, filesystem_type) for the whole disk `bsd`.
fn mount_entry(bsd: &str) -> Option<(String, String)> {
    let text = run_text("mount", &[], Duration::from_secs(3))?;
    for line in text.lines() {
        // e.g. "/dev/disk77 on /Volumes/Kindle (msdos, local, nodev, ...)"
        let Some(rest) = line.strip_prefix("/dev/") else { continue };
        let Some((dev, tail)) = rest.split_once(" on ") else { continue };
        let matches = dev == bsd || dev.starts_with(&format!("{bsd}s"));
        if !matches { continue }
        let Some((mount, parens)) = tail.rsplit_once(" (") else { continue };
        let fstype = parens.split([',', ')']).next().unwrap_or("").trim().to_string();
        return Some((mount.to_string(), fstype));
    }
    None
}

/// Builds storage detail for a mounted disk from ioreg size + the mount table.
/// Capacity, mount point, filesystem, and volume name only — used/free would need
/// a statfs on the volume, which is what triggers the removable-volume prompt.
fn volume_info(bsd: &str, size: i64) -> Option<StorageInfo> {
    let (mount, fstype) = mount_entry(bsd)?;
    if size <= 0 { return None; }
    let volume = std::path::Path::new(&mount)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    Some(StorageInfo {
        capacity: human_bytes(size),
        used: String::new(),
        free: String::new(),
        filesystem: fs_label(&fstype),
        mount,
        volume,
        node: bsd.to_string(),
    })
}

/// Fills in storage detail for any device that presents a mounted disk.
fn attach_storage(devs: &mut [Device], disks: &HashMap<String, (String, i64)>) {
    for d in devs.iter_mut() {
        if !d.serial.is_empty() {
            if let Some((bsd, size)) = disks.get(&d.serial) {
                if let Some(info) = volume_info(bsd, *size) {
                    if let Some(det) = d.detail.as_mut() { det.storage = Some(info); }
                }
            }
        }
        attach_storage(&mut d.children, disks);
    }
}

/// A real physical disk on this Mac: whole-media only, never an APFS synthesized
/// container or a recovery slice. Capacity and bus come from `diskutil info`; the
/// name prefers a volume mounted directly on the disk, else the hardware media name.
#[derive(Serialize, Clone, Default, Debug)]
pub struct Disk {
    /// BSD whole-disk node, e.g. "disk0".
    pub node: String,
    /// Friendly name: a mounted volume on this disk, else the media name.
    pub name: String,
    /// Hardware media name, e.g. "APPLE SSD AP2048Z".
    pub model: String,
    /// Capacity in bytes.
    pub size: i64,
    pub internal: bool,
    /// Bus it is on, e.g. "Apple Fabric", "USB", "Thunderbolt".
    pub bus: String,
    pub solid_state: bool,
}

/// The whole-disk node of a partition node, e.g. "disk62s6" -> "disk62". Splitting on
/// 's' is wrong because "disk" itself contains one, so take the leading run of digits.
fn whole_disk_of(dev: &str) -> String {
    let digits: String = dev
        .trim_start_matches("disk")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    format!("disk{}", digits)
}

/// Enumerates the Mac's real physical disks. `diskutil list -plist physical` already
/// filters out synthesized APFS containers and recovery media; one `diskutil info`
/// per disk fills capacity, bus and whether it is internal. Reads no file content.
fn disks_list() -> Vec<Disk> {
    let Some(list) = run_plist("diskutil", &["list", "-plist", "physical"]) else { return vec![] };
    let wholes = list
        .as_dictionary()
        .and_then(|d| d.get("WholeDisks"))
        .and_then(|w| w.as_array())
        .cloned()
        .unwrap_or_default();
    let mounts = run_text("mount", &[], Duration::from_secs(3)).unwrap_or_default();
    let mut out = Vec::new();
    for node in wholes {
        let Some(node) = node.as_string() else { continue };
        let Some(info) = run_plist("diskutil", &["info", "-plist", node]) else { continue };
        let Some(dict) = info.as_dictionary() else { continue };
        let gs = |k: &str| dict.get(k).and_then(|x| x.as_string()).unwrap_or("").to_string();
        let gb = |k: &str| dict.get(k).and_then(|x| x.as_boolean()).unwrap_or(false);
        let size = dict.get("TotalSize").and_then(|x| x.as_signed_integer()).unwrap_or(0);
        if size == 0 { continue; }
        let model = gs("MediaName");
        // A volume mounted directly on a partition of this disk gives the best name.
        let vol = mounts.lines().find_map(|l| {
            let dev = l.strip_prefix("/dev/")?;
            let (devnode, rest) = dev.split_once(" on ")?;
            if whole_disk_of(devnode) != node { return None; }
            let mount = rest.split(" (").next()?.trim();
            if mount == "/" { return None; }
            let name = std::path::Path::new(mount).file_name()?.to_str()?.to_string();
            (!name.is_empty()).then_some(name)
        });
        out.push(Disk {
            node: node.to_string(),
            name: vol.unwrap_or_else(|| model.clone()),
            model,
            size,
            internal: gb("Internal"),
            bus: gs("BusProtocol"),
            solid_state: gb("SolidState"),
        });
    }
    out
}

/// Public entry for the window's disks command: the demo fixture's disks, or a live read.
pub fn read_disks(demo: bool) -> Vec<Disk> {
    if demo { demo_snapshot().disks } else { disks_list() }
}

pub fn guess_kind(name: &str, vendor: &str, is_hub: bool) -> &'static str {
    let n = format!("{} {}", name, vendor).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["quest", "oculus", "vive", "headset vr"]) {
        "headset"
    } else if has(&["kindle", "e-reader", "ereader", "kobo", "remarkable"]) {
        "reader"
    } else if is_hub || has(&[" hub", "dock"]) {
        "hub"
    } else if has(&["display", "monitor"]) {
        "display"
    } else if has(&["card reader", "sd card"]) {
        "card"
    } else if has(&["video", "camera", "webcam", "facetime", "capture"]) {
        "camera"
    } else if has(&["keyboard"]) {
        "keyboard"
    } else if has(&["mouse", "trackpad", "trackball"]) {
        "pointer"
    } else if has(&["iphone", "ipad", "pixel", "galaxy", "android", "phone"]) {
        "phone"
    } else if has(&[
        "mpk", "akai", "midi", "keystation", "launchkey", "oxygen", "mpd", "keylab",
    ]) {
        "midi"
    } else if has(&[
        "steinberg", "yamaha", "focusrite", "scarlett", "presonus", "motu",
        "audient", "ixo", "interface", "dac", "ur22", "ur44", "apollo", "babyface",
    ]) {
        "interface"
    } else if has(&[
        "audio", "microphone", "speaker", "headphone", "headset", "earbud", "airpod", "buds",
    ]) {
        "headphones"
    } else if has(&["ethernet", "lan", "network"]) {
        "network"
    } else if has(&["ssd", "disk", "drive", "storage", "flash"]) {
        "storage"
    } else {
        "device"
    }
}

// ---------- USB tree ----------

/// A top-level USB controller and the devices under it.
#[derive(Debug, Default)]
pub struct Controller {
    pub location: i64,
    /// Carried over Thunderbolt, so its devices sit behind a Thunderbolt device.
    pub tunnelled: bool,
    pub limit_ma: Option<i64>,
    pub devices: Vec<Device>,
}

pub fn parse_usb(root: &Value) -> Vec<Controller> {
    kids(root)
        .iter()
        .map(|c| {
            let limit = i(c, "kUSBWakePortCurrentLimit");
            let class = format!("{} {}", s(c, "IOObjectClass"), s(c, "IORegistryEntryName"));
            Controller {
                location: i(c, "locationID").unwrap_or(-1),
                tunnelled: class.contains("XHCITR"),
                limit_ma: limit,
                devices: shape(kids(c), limit)
                    .into_iter()
                    .filter(|d| d.kind != "billboard")
                    .collect(),
            }
        })
        .collect()
}

/// Turns raw registry nodes into what a person sees plugged in.
///
/// A hub shows up twice (once for USB 2, once for USB 3) and often carries a tiny
/// "billboard" device that only exists to hold its real name. Both are folded into one hub.
/// Two identical hubs side by side would be folded together too; the registry gives no way
/// to tell that case apart.
fn shape(nodes: &[Value], parent_limit_ma: Option<i64>) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for n in nodes {
        let name = {
            let p = s(n, "USB Product Name");
            if p.is_empty() { s(n, "IORegistryEntryName") } else { p }
        };
        let vendor = s(n, "USB Vendor Name");
        let class = i(n, "bDeviceClass").unwrap_or(0);
        let own_limit = i(n, "kUSBWakePortCurrentLimit");
        let mut children = shape(kids(n), own_limit);
        let is_hub = class == 9 || name.to_lowercase().ends_with("hub");
        let bps = i(n, "UsbLinkSpeed").unwrap_or(0);
        let vid = i(n, "idVendor").unwrap_or(0);
        let pid = i(n, "idProduct").unwrap_or(0);
        let bcd = i(n, "bcdDevice").unwrap_or(0);
        let serial = s(n, "USB Serial Number");
        let apple = apple_device(n);
        // A detail block exists for anything macOS gave an identity: a USB id, or an
        // Apple device's own ECID, which a display can carry with no USB id at all.
        let detail = (vid > 0 || apple.is_some()).then(|| DeviceDetail {
            serial: serial.clone(),
            usb_id: if vid > 0 { format!("{:04x}:{:04x}", vid, pid) } else { String::new() },
            firmware: if bcd > 0 { format!("{:x}.{:02x}", bcd >> 8, bcd & 0xff) } else { String::new() },
            speed: link_label(bps).unwrap_or_default(),
            storage: None,
            apple,
        });

        // A device macOS has a per-device record for gets the model name a person knows
        // it by, resolved locally from its niche identifier; the USB product string is
        // what it called itself. Without a record the product string stays.
        let model_name = detail
            .as_ref()
            .and_then(|d| d.apple.as_ref())
            .and_then(|a| a.marketing_name.clone());

        let mut dev = Device {
            kind: String::new(),
            link: link_label(bps),
            link_bps: bps,
            offered_w: parent_limit_ma.map(|ma| ma as f64 * 5.0 / 1000.0),
            state: "powered".into(),
            serial,
            vid,
            pid,
            detail,
            name_rank: 1,
            location: i(n, "locationID").unwrap_or(-1),
            is_hub,
            raw_vendor: vendor.clone(),
            child_limit_ma: own_limit,
            name,
            vendor,
            ..Default::default()
        };

        if is_hub {
            // A billboard child (class 17) carries the hub's real name.
            if let Some(pos) = children.iter().position(|c| c.kind == "billboard") {
                let tag = children.remove(pos);
                dev.name = tag.name;
                dev.vendor = tag.vendor;
            }
        }
        // A billboard with no hub around it is not something a person plugged in.
        children.retain(|c| c.kind != "billboard");
        // Amazon (Lab126, vendor 0x1949) e-readers enumerate their storage volume with
        // the product string "Internal Storage" and no maker name. Give them an identity.
        if dev.vid == 0x1949 {
            if dev.vendor.trim().is_empty() {
                dev.vendor = "Amazon".into();
            }
            if dev.name.to_lowercase().contains("internal storage") {
                dev.name = "Kindle".into();
            }
        }
        // A USB product string like "iPhone" is all the device calls itself. When macOS
        // has a record for it, its model name is the one a person recognises.
        if let Some(m) = model_name {
            dev.name = m;
        }
        dev.kind = if class == 17 {
            "billboard".into()
        } else {
            guess_kind(&dev.name, &dev.vendor, is_hub).into()
        };
        dev.children = children;

        out.push(dev);
    }
    merge_twins(out)
}

/// Folds the USB 2 and USB 3 halves of one hub (same maker, same parent) into one device.
fn merge_twins(devs: Vec<Device>) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for mut dev in devs {
        let twin = if dev.is_hub {
            out.iter_mut().find(|d| d.is_hub && d.raw_vendor == dev.raw_vendor)
        } else {
            None
        };
        let Some(twin) = twin else {
            out.push(dev);
            continue;
        };
        // Keep the half that learned its real name from a billboard.
        if dev.vendor != dev.raw_vendor && twin.vendor == twin.raw_vendor {
            twin.name = dev.name.clone();
            twin.vendor = dev.vendor.clone();
            twin.kind = dev.kind.clone();
        }
        if dev.link_bps > twin.link_bps {
            twin.link_bps = dev.link_bps;
            twin.link = dev.link.clone();
        }
        twin.child_limit_ma = match (twin.child_limit_ma, dev.child_limit_ma) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let mut all = std::mem::take(&mut twin.children);
        all.append(&mut dev.children);
        // Halves of a hub further down only become neighbours once their parents are joined.
        twin.children = merge_twins(all);
    }
    out
}

// ---------- physical ports ----------

fn find_power_in(node: &Value) -> Option<PowerIn> {
    if let Some(win) = get(node, "WinningPowerSourceOption") {
        if b(node, "Active") != Some(false) {
            let mw = i(win, "Max Power (mW)").unwrap_or(0);
            let mv = i(win, "Voltage (mV)").unwrap_or(0);
            let ma = i(win, "Max Current (mA)").unwrap_or(0);
            if mw > 0 {
                return Some(PowerIn {
                    watts: mw as f64 / 1000.0,
                    volts: mv as f64 / 1000.0,
                    amps: ma as f64 / 1000.0,
                });
            }
        }
    }
    kids(node).iter().find_map(find_power_in)
}

pub fn parse_ports(root: &Value) -> Vec<Port> {
    let empty = Vec::new();
    let mut ports: Vec<Port> = root
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|n| !s(n, "PortTypeDescription").is_empty())
        .map(|n| Port {
            kind: s(n, "PortTypeDescription"),
            number: i(n, "PortNumber").unwrap_or(0),
            connected: b(n, "ConnectionActive").unwrap_or(false),
            transports: get(n, "TransportsActive")
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_string().map(String::from)).collect())
                .unwrap_or_default(),
            transports_supported: get(n, "TransportsSupported")
                .and_then(|a| a.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_string().map(String::from)).collect())
                .unwrap_or_default(),
            power_in: find_power_in(n),
            ..Default::default()
        })
        .collect();
    let rank = |k: &str| match k {
        "MagSafe 3" => 0,
        "USB-C" => 1,
        "HDMI" => 2,
        _ => 3,
    };
    ports.sort_by_key(|p| (rank(&p.kind), p.number));
    ports
}

/// Thunderbolt receptacle number -> (device name, vendor).
pub fn parse_thunderbolt(json: &serde_json::Value) -> HashMap<i64, (String, String)> {
    let mut out = HashMap::new();
    let Some(buses) = json.get("SPThunderboltDataType").and_then(|v| v.as_array()) else {
        return out;
    };
    for bus in buses {
        let Some(obj) = bus.as_object() else { continue };
        let receptacle = obj.values().find_map(|v| {
            v.as_object()?.iter().find_map(|(k, val)| {
                k.contains("receptacle_id").then(|| val.as_str()?.parse::<i64>().ok()).flatten()
            })
        });
        let device = obj.get("_items").and_then(|v| v.as_array()).and_then(|a| a.first());
        if let (Some(r), Some(d)) = (receptacle, device) {
            let name = d.get("_name").and_then(|v| v.as_str()).unwrap_or("Thunderbolt device");
            let vendor = d.get("vendor_name_key").and_then(|v| v.as_str()).unwrap_or("");
            out.insert(r, (name.to_string(), vendor.to_string()));
        }
    }
    out
}

fn bt_kind(minor: &str) -> &'static str {
    let m = minor.to_lowercase();
    if m.contains("trackpad") { "trackpad" }
    else if m.contains("mouse") { "mouse" }
    else if m.contains("keyboard") { "keyboard" }
    else if m.contains("airpod") || m.contains("earbud") || m.contains("buds") { "airpods" }
    else if m.contains("headphone") || m.contains("headset") || m.contains("speaker") { "headphones" }
    else if m.contains("phone") { "phone" }
    else { "device" }
}

fn bt_pct(s: &str) -> Option<i64> {
    s.trim().trim_end_matches('%').trim().parse::<i64>().ok()
}

/// Connected Bluetooth peripherals and their battery level, from `system_profiler
/// SPBluetoothDataType -json`. Battery is reported only for devices that expose it.
pub fn parse_bluetooth(root: &serde_json::Value) -> Vec<BtDevice> {
    let mut out = Vec::new();
    let Some(arr) = root.get("SPBluetoothDataType").and_then(|v| v.as_array()) else {
        return out;
    };
    for section in arr {
        let Some(conn) = section.get("device_connected").and_then(|v| v.as_array()) else {
            continue;
        };
        for entry in conn {
            let Some(obj) = entry.as_object() else { continue };
            for (name, info) in obj {
                let js = |k: &str| info.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                let minor = js("device_minorType");
                let percent = bt_pct(&js("device_batteryLevelMain")).or_else(|| {
                    match (bt_pct(&js("device_batteryLevelLeft")), bt_pct(&js("device_batteryLevelRight"))) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (Some(a), None) | (None, Some(a)) => Some(a),
                        _ => None,
                    }
                });
                out.push(BtDevice {
                    name: name.clone(),
                    kind: {
                        let k = bt_kind(&minor);
                        if k == "device" { bt_kind(&name) } else { k }
                    }.to_string(),
                    percent,
                    detail: minor.clone(),
                    address: js("device_address"),
                    product_id: js("device_productID"),
                    vendor_id: js("device_vendorID"),
                });
            }
        }
    }
    // macOS often lists one physical device twice (e.g. an AirPods BLE identity
    // endpoint and its audio endpoint). Collapse same-named entries, keeping the
    // richer one (a real model type and a battery level beat a bare BLE stub).
    let score = |d: &BtDevice| (!d.detail.is_empty()) as i32 * 2 + d.percent.is_some() as i32;
    let mut merged: Vec<BtDevice> = Vec::new();
    for d in out {
        match merged.iter_mut().find(|e| e.name == d.name) {
            Some(existing) if score(&d) > score(existing) => *existing = d,
            Some(_) => {}
            None => merged.push(d),
        }
    }
    merged
}

fn norm_addr(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}

/// Battery levels macOS exposes for HID peripherals, keyed by lowercase product name and
/// by normalized Bluetooth address. These appear even when a device is wired by USB
/// (e.g. a Magic Keyboard charging over its cable), so they fill gaps the USB and
/// Bluetooth scans leave.
pub fn parse_hid_batteries(root: &Value) -> (HashMap<String, i64>, HashMap<String, i64>) {
    let mut by_product = HashMap::new();
    let mut by_addr = HashMap::new();
    fn walk(v: &Value, by_product: &mut HashMap<String, i64>, by_addr: &mut HashMap<String, i64>) {
        if let Some(dict) = v.as_dictionary() {
            if let Some(p) = i(v, "BatteryPercent") {
                let prod = s(v, "Product");
                if !prod.is_empty() {
                    by_product.insert(prod.to_lowercase(), p);
                }
                let addr = s(v, "DeviceAddress");
                if !addr.is_empty() {
                    by_addr.insert(norm_addr(&addr), p);
                }
            }
            for (_k, val) in dict {
                walk(val, by_product, by_addr);
            }
        } else if let Some(arr) = v.as_array() {
            for item in arr {
                walk(item, by_product, by_addr);
            }
        }
    }
    walk(root, &mut by_product, &mut by_addr);
    (by_product, by_addr)
}

/// Attaches a battery level to any USB device that has none but whose name macOS reports
/// a HID battery for. Keeps devices that already have richer battery data untouched.
fn apply_hid_to_usb(devs: &mut [Device], by_product: &HashMap<String, i64>) {
    for d in devs {
        if d.battery.is_none() {
            if let Some(&p) = by_product.get(&d.name.to_lowercase()) {
                d.battery = Some(DeviceBattery { percent: p, ..Default::default() });
            }
        }
        apply_hid_to_usb(&mut d.children, by_product);
    }
}
/// Hangs USB devices on the physical port they came in through.
///
/// Built-in controllers map to USB-C ports by position: the controller at location
/// 0x0N000000 serves USB-C port N+1. A controller carried over Thunderbolt belongs to
/// the one port with a Thunderbolt link up; with more than one such port the devices are
/// returned as unplaced.
pub fn place(
    ports: &mut [Port],
    controllers: Vec<Controller>,
    thunderbolt: &HashMap<i64, (String, String)>,
) -> Vec<Device> {
    let mut unplaced = Vec::new();
    let tb_ports: Vec<i64> = ports
        .iter()
        .filter(|p| p.kind == "USB-C" && p.transports.iter().any(|t| t == "CIO"))
        .map(|p| p.number)
        .collect();

    // Name the device on each Thunderbolt port first.
    for p in ports.iter_mut().filter(|p| tb_ports.contains(&p.number) && p.kind == "USB-C") {
        let (name, vendor) = thunderbolt
            .get(&p.number)
            .cloned()
            .unwrap_or(("Thunderbolt device".into(), String::new()));
        p.devices.push(Device {
            kind: guess_kind(&name, &vendor, false).into(),
            link: Some("Thunderbolt".into()),
            state: "powered".into(),
            name,
            vendor,
            ..Default::default()
        });
    }

    for c in controllers {
        if c.tunnelled {
            // Which Thunderbolt port is this controller behind? Each active TB port already
            // carries a stub named for the device the bus reports there; a controller
            // belongs to the port whose device name turns up in the controller's own tree.
            // With a single TB port and no name match, it can only be that one.
            fn collect_names(ds: &[Device], out: &mut Vec<String>) {
                for d in ds {
                    out.push(d.name.to_lowercase());
                    collect_names(&d.children, out);
                }
            }
            let mut names = Vec::new();
            collect_names(&c.devices, &mut names);
            let matched = tb_ports.iter().copied().find(|n| {
                ports
                    .iter()
                    .find(|p| p.kind == "USB-C" && p.number == *n)
                    .and_then(|p| p.devices.first())
                    .map(|host| {
                        let hn = host.name.to_lowercase();
                        hn != "thunderbolt device"
                            && names.iter().any(|dn| dn.contains(&hn) || hn.contains(dn.as_str()))
                    })
                    .unwrap_or(false)
            });
            let (target_num, how) = match (matched, tb_ports.as_slice()) {
                // Tied to the port whose device the bus names, so the placement is
                // grounded in the device, not in there being only one port.
                (Some(n), _) => (Some(n), "matched_thunderbolt_device"),
                // The old fallback: a single active TB port is the only place it can be.
                (None, [one]) => (Some(*one), "single_thunderbolt_port"),
                _ => (None, ""),
            };
            let Some(num) = target_num else {
                unplaced.extend(c.devices);
                continue;
            };
            let port = ports
                .iter_mut()
                .find(|p| p.kind == "USB-C" && p.number == num)
                .expect("the matched port exists");
            let host = port.devices.first_mut().expect("thunderbolt device was added above");
            let inferred = Some(how.to_string());
            // Everything behind this link is on the inferred port, all the way down a hub.
            fn tag(d: &mut Device, how: &str) {
                d.placement = Some(how.to_string());
                for c in d.children.iter_mut() {
                    tag(c, how);
                }
            }
            for d in c.devices {
                // The Thunderbolt device's own internal hub is the device itself, not a guest.
                if d.is_hub {
                    let per_port = d.child_limit_ma.map(|ma| ma as f64 * 5.0 / 1000.0);
                    for mut child in d.children {
                        // A child carrying the host's own name is the same physical
                        // device as the Thunderbolt stub: its reading belongs on that row.
                        if child.name == host.name {
                            if host.detail.is_none() {
                                host.detail = child.detail;
                            }
                            if host.serial.is_empty() && !child.serial.is_empty() {
                                host.serial = child.serial;
                            }
                            for grand in child.children {
                                host.children.push(grand);
                            }
                            continue;
                        }
                        child.offered_w = child.offered_w.or(per_port);
                        if let Some(how) = &inferred {
                            tag(&mut child, how);
                        }
                        host.children.push(child);
                    }
                } else if d.name == host.name {
                    // The same physical device sits behind the Thunderbolt stub: this is
                    // its USB node, where its own identity is read. Attaching the reading
                    // to the row already on screen keeps the row from saying nothing
                    // about a device that did describe itself.
                    if host.detail.is_none() {
                        host.detail = d.detail;
                    }
                    // Its USB link speed is not copied: the row is a Thunderbolt
                    // connection, and 480 Mb/s is only the USB 2 wire inside it.
                    if host.serial.is_empty() && !d.serial.is_empty() {
                        host.serial = d.serial;
                    }
                    for child in d.children {
                        host.children.push(child);
                    }
                } else {
                    let mut d = d;
                    if let Some(how) = &inferred {
                        tag(&mut d, how);
                    }
                    host.children.push(d);
                }
            }
        } else {
            if c.devices.is_empty() {
                // Still record what the empty port would offer.
                if let Some(p) = builtin_port(ports, c.location) {
                    p.offers_w = c.limit_ma.map(|ma| ma as f64 * 5.0 / 1000.0);
                }
                continue;
            }
            match builtin_port(ports, c.location) {
                Some(p) => {
                    p.offers_w = c.limit_ma.map(|ma| ma as f64 * 5.0 / 1000.0);
                    p.devices.extend(c.devices);
                }
                None => unplaced.extend(c.devices),
            }
        }
    }

    // Whatever sends power into a port is shown as the supplier.
    for p in ports.iter_mut() {
        let Some(pin) = p.power_in.clone() else { continue };
        match p.devices.first_mut() {
            Some(d) => {
                d.supplies_w = Some(pin.watts);
                d.state = "supplying".into();
            }
            None => p.devices.push(Device {
                name: format!("{} W charger", pin.watts.round() as i64),
                kind: "charger".into(),
                supplies_w: Some(pin.watts),
                state: "supplying".into(),
                ..Default::default()
            }),
        }
    }

    // Ports that carry no USB tree still show that something is there.
    for p in ports.iter_mut() {
        if p.connected && p.devices.is_empty() {
            let display = p.kind == "HDMI" || p.transports.iter().any(|t| t == "DisplayPort");
            let (name, kind, note) = if display {
                ("Display", "display", None)
            } else if p.kind == "SD Card" {
                ("SD card", "card", None)
            } else {
                // The cable and the device answer on the power wires, but no USB device appeared.
                (
                    "Unidentified device",
                    "device",
                    Some("Attached, but it has not started a data link, so this Mac cannot tell what it is. A device that is switched off behaves this way.".to_string()),
                )
            };
            p.devices.push(Device {
                name: name.into(),
                kind: kind.into(),
                state: "none".into(),
                note,
                ..Default::default()
            });
        }
    }
    unplaced
}

fn builtin_port(ports: &mut [Port], location: i64) -> Option<&mut Port> {
    if location < 0 {
        return None;
    }
    let number = (location >> 24) + 1;
    ports.iter_mut().find(|p| p.kind == "USB-C" && p.number == number)
}

// ---------- the Mac's own battery ----------

pub fn parse_mac_battery(root: &Value) -> Option<MacBattery> {
    let n = root.as_array()?.first()?;
    let percent = i(n, "CurrentCapacity")?;
    let ma = i(n, "Amperage").unwrap_or(0);
    let mv = i(n, "Voltage").unwrap_or(0);
    let external = b(n, "ExternalConnected").unwrap_or(false);
    let full = b(n, "FullyCharged").unwrap_or(false);
    let state = if !external {
        "on_battery"
    } else if ma > 50 {
        "charging"
    } else if ma < -50 {
        "draining"
    } else if full || percent >= 100 {
        "full"
    } else {
        "holding"
    };
    let minutes = i(n, "TimeRemaining").filter(|m| *m > 0 && *m < 6000);
    let bd = get(n, "BatteryData");
    let bget = |key: &str| bd.and_then(|d| i(d, key)).filter(|c| *c > 0);
    let design = bget("DesignCapacity");
    let full_mah = bget("NominalChargeCapacity").or_else(|| bget("FullChargeCapacity"));
    let health = match (full_mah, design) {
        (Some(f), Some(d)) if d > 0 => Some(((f as f64 / d as f64) * 100.0).round() as i64),
        _ => None,
    };
    let condition = match health {
        Some(h) if h >= 80 => "Normal",
        Some(_) => "Service recommended",
        None => "",
    };
    Some(MacBattery {
        percent,
        state: state.into(),
        net_w: (ma as f64 / 1000.0) * (mv as f64 / 1000.0),
        external,
        minutes_remaining: minutes,
        cycle_count: i(n, "CycleCount").filter(|c| *c >= 0),
        health_pct: health,
        full_mah,
        design_mah: design,
        temp_c: i(n, "Temperature").or_else(|| bd.and_then(|d| i(d, "Temperature"))).map(|t| t as f64 / 100.0),
        condition: condition.into(),
        ma,
        mv,
        full_flag: full,
    })
}

/// The Mac's battery state while plugged in, judged on the average current over the last
/// minute. One reading is not enough: a full battery covers short bursts of load and then
/// tops itself back up, so single readings swing between large negative and positive values.
pub fn settle_mac_battery(b: &mut MacBattery, avg_ma: Option<f64>) {
    if !b.external {
        return;
    }
    let full = b.full_flag || b.percent >= 100;
    b.state = match avg_ma {
        Some(ma) if ma > 50.0 => "charging",
        Some(ma) if ma < -50.0 => "draining",
        Some(_) if full => "full",
        Some(_) => "holding",
        // Not enough readings yet: say only what one reading can support.
        None if full => "full",
        None if b.ma > 50 => "charging",
        None => "holding",
    }
    .into();
    b.net_w = match avg_ma {
        Some(ma) => (ma / 1000.0) * (b.mv as f64 / 1000.0),
        None if b.ma > 0 => b.net_w,
        None => 0.0,
    };
}

fn mac_average_ma(b: &MacBattery) -> Option<f64> {
    static H: OnceLock<Mutex<(bool, VecDeque<(Instant, i64)>)>> = OnceLock::new();
    let mut h = H.get_or_init(|| Mutex::new((false, VecDeque::new()))).lock().unwrap();
    // Plugging in or unplugging starts a fresh window.
    if h.0 != b.external {
        h.0 = b.external;
        h.1.clear();
    }
    let now = Instant::now();
    h.1.push_back((now, b.ma));
    while h.1.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_secs(90)) {
        h.1.pop_front();
    }
    let span = now.duration_since(h.1.front()?.0).as_secs();
    (span >= 40).then(|| h.1.iter().map(|(_, ma)| *ma as f64).sum::<f64>() / h.1.len() as f64)
}

/// Watts the Mac measures going out of each USB-C port, keyed by port number.
/// Only ports the Mac is powering are listed.
pub fn parse_power_out(root: &Value) -> HashMap<i64, f64> {
    let mut out = HashMap::new();
    let Some(n) = root.as_array().and_then(|a| a.first()) else { return out };
    let Some(list) = get(n, "PowerOutDetails").and_then(|v| v.as_array()) else { return out };
    for e in list {
        if let (Some(port), Some(mw)) = (i(e, "PortIndex"), i(e, "Watts")) {
            out.insert(port, mw as f64 / 1000.0);
        }
    }
    out
}

pub fn apply_power_out(ports: &mut [Port], out: &HashMap<i64, f64>) {
    for p in ports.iter_mut().filter(|p| p.kind == "USB-C" && p.connected) {
        p.draw_w = out.get(&p.number).copied();
    }
}

// ---------- Android devices over adb ----------

#[derive(Debug, Default, Clone, PartialEq)]
pub struct AdbBattery {
    pub level: i64,
    /// Android BatteryManager status: 2 charging, 3 discharging, 4 not charging, 5 full.
    pub status: i64,
    pub max_current_ua: i64,
    pub max_voltage_uv: i64,
    pub weak: bool,
    pub counter_uah: Option<i64>,
    pub temp_tenths: Option<i64>,
}

pub fn parse_dumpsys_battery(text: &str) -> Option<AdbBattery> {
    let mut m: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            m.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    let num = |k: &str| m.get(k).and_then(|v| v.parse::<i64>().ok());
    Some(AdbBattery {
        level: num("level")?,
        status: num("status")?,
        max_current_ua: num("max charging current").unwrap_or(0),
        max_voltage_uv: num("max charging voltage").unwrap_or(0),
        weak: m.get("weak charger").map(|v| v == "true").unwrap_or(false),
        counter_uah: num("charge counter"),
        temp_tenths: num("temperature"),
    })
}

/// Milliamps into the battery from two charge-counter readings, or None when the readings
/// are too close together to trust (the counter moves in coarse steps).
pub fn trend_ma(first_uah: i64, last_uah: i64, secs: u64) -> Option<f64> {
    if secs < 120 {
        return None;
    }
    Some((last_uah - first_uah) as f64 / 1000.0 / (secs as f64 / 3600.0))
}

pub fn battery_state(status: i64, level: i64, net_ma: Option<f64>) -> &'static str {
    // Some devices keep reporting "charging" at 100%.
    if status == 5 || (level >= 100 && net_ma.map_or(true, |ma| ma > -75.0)) {
        return "full";
    }
    match net_ma {
        Some(ma) if ma > 75.0 => "charging",
        Some(ma) if ma < -75.0 => "draining",
        Some(_) => "holding",
        None if status == 2 => "charging",
        None => "draining",
    }
}

type History = HashMap<String, VecDeque<(Instant, i64)>>;
fn history() -> &'static Mutex<History> {
    static H: OnceLock<Mutex<History>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(HashMap::new()))
}

fn adb_path() -> Option<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    [
        "/opt/homebrew/bin/adb".to_string(),
        "/usr/local/bin/adb".to_string(),
        format!("{home}/Library/Android/sdk/platform-tools/adb"),
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).exists())
}

fn find_by_serial<'a>(devs: &'a mut [Device], serial: &str) -> Option<&'a mut Device> {
    for d in devs.iter_mut() {
        if !d.serial.is_empty() && d.serial == serial {
            return Some(d);
        }
        if let Some(hit) = find_by_serial(&mut d.children, serial) {
            return Some(hit);
        }
    }
    None
}

fn attach_adb(ports: &mut [Port], unplaced: &mut [Device]) {
    let Some(adb) = adb_path() else { return };
    let Some(list) = run_text(&adb, &["devices", "-l"], Duration::from_secs(4)) else { return };
    let mut seen: Vec<String> = Vec::new();
    for line in list.lines().skip(1) {
        let mut parts = line.split_whitespace();
        let (Some(serial), Some("device")) = (parts.next(), parts.next()) else { continue };
        let model = parts
            .find_map(|p| p.strip_prefix("model:"))
            .map(|m| m.replace('_', " "));
        let Some(text) = run_text(&adb, &["-s", serial, "shell", "dumpsys", "battery"], Duration::from_secs(4))
        else {
            continue;
        };
        let Some(bat) = parse_dumpsys_battery(&text) else { continue };

        let target = ports
            .iter_mut()
            .find_map(|p| find_by_serial(&mut p.devices, serial))
            .or_else(|| find_by_serial(unplaced, serial));
        let Some(dev) = target else { continue };

        // The trend restarts when the device moves to another port.
        let key = format!("{serial}@{}", dev.location);
        seen.push(key.clone());
        let mut net = None;
        let mut span = None;
        if let Some(counter) = bat.counter_uah {
            let mut h = history().lock().unwrap();
            let q = h.entry(key).or_default();
            let now = Instant::now();
            q.push_back((now, counter));
            while q.front().is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_secs(600)) {
                q.pop_front();
            }
            if let Some((t0, c0)) = q.front() {
                let secs = now.duration_since(*t0).as_secs();
                net = trend_ma(*c0, counter, secs);
                span = net.map(|_| secs);
            }
        }

        if let Some(m) = model {
            dev.name = m;
            dev.name_rank = 2;
        }
        dev.state = battery_state(bat.status, bat.level, net).into();
        let watts = (bat.max_current_ua as f64 / 1e6) * (bat.max_voltage_uv as f64 / 1e6);
        dev.battery = Some(DeviceBattery {
            percent: bat.level,
            negotiated_w: (watts > 0.0).then_some(watts),
            weak: bat.weak,
            net_ma: net,
            trend_secs: span,
            temp_c: bat.temp_tenths.map(|t| t as f64 / 10.0),
        });
    }
    history().lock().unwrap().retain(|k, _| seen.contains(k));
}

// ---------- remembering devices ----------

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Known {
    pub name: String,
    pub vendor: String,
    pub kind: String,
    pub rank: u8,
    /// Fastest link this exact device has ever negotiated (bits/sec), remembered across scans.
    /// If it has run faster before, today's slower link is a cable or port problem, not the device.
    #[serde(default)]
    pub max_bps: i64,
    /// Every distinct port and link speed this device has been seen at, oldest first.
    /// Keyed by USB id and serial, never by a name remembered from a port.
    #[serde(default)]
    pub links: Vec<LinkVisit>,
}

/// One observation of a device's negotiated link: the port it sat on and the speed it
/// got there, with the first time that pair was seen and the last time it was confirmed.
/// A pair is recorded once; seeing it again only moves `last_ms`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LinkVisit {
    /// Port as the app names it, e.g. "USB-C 3". Empty when the device was not on a port.
    pub port: String,
    /// Negotiated link speed in bits/sec.
    pub bps: i64,
    /// When this port and speed were first seen, milliseconds since the Unix epoch.
    pub first_ms: i64,
    /// When this port and speed were last confirmed.
    pub last_ms: i64,
}

/// Best name learned for each device, and the last device identified on each port.
/// Devices are keyed by USB vendor id, product id and serial number.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Memory {
    pub devices: BTreeMap<String, Known>,
    pub ports: BTreeMap<String, String>,
}

pub fn device_key(d: &Device) -> Option<String> {
    (d.vid > 0).then(|| format!("usb:{:04x}:{:04x}:{}", d.vid, d.pid, d.serial))
}

/// The key findings are stored under: the USB key when the device has one, else an
/// Apple device's ECID. A device with neither cannot be stably annotated.
pub fn effective_key(d: &Device) -> Option<String> {
    device_key(d).or_else(|| {
        d.detail
            .as_ref()
            .and_then(|x| x.apple.as_ref())
            .and_then(|a| a.ecid.clone())
            .map(|e| format!("ecid:{}", e))
    })
}

pub fn memory_path() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::path::PathBuf::from(home).join("Library/Application Support/Port Map/devices.json")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Memory {
    pub fn load(path: &std::path::Path) -> Memory {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    fn learn(&mut self, devs: &mut [Device], port: &str, now_ms: i64) -> bool {
        let mut changed = false;
        for d in devs.iter_mut() {
            if let Some(key) = device_key(d) {
                let seen_max = self.devices.get(&key).map(|k| k.max_bps).unwrap_or(0);
                // Remember the fastest link this device has ever managed.
                if d.link_bps > seen_max {
                    let known = self.devices.entry(key.clone()).or_insert_with(|| Known {
                        name: d.name.clone(),
                        vendor: d.vendor.clone(),
                        kind: d.kind.clone(),
                        rank: d.name_rank,
                        max_bps: 0,
                        links: Vec::new(),
                    });
                    if d.link_bps > known.max_bps {
                        known.max_bps = d.link_bps;
                        changed = true;
                    }
                }
                d.seen_max_bps = seen_max.max(if d.link_bps > seen_max { d.link_bps } else { 0 });
                // Record where and how fast this device was seen. A port and speed pair is
                // one entry: seeing it again only moves `last_ms`. Nothing is recorded for a
                // hint, which has no USB id and so never reaches this branch.
                if d.link_bps > 0 {
                    let known = self.devices.entry(key.clone()).or_insert_with(|| Known {
                        name: d.name.clone(),
                        vendor: d.vendor.clone(),
                        kind: d.kind.clone(),
                        rank: d.name_rank,
                        max_bps: d.link_bps,
                        links: Vec::new(),
                    });
                    match known
                        .links
                        .iter_mut()
                        .find(|v| v.port == port && v.bps == d.link_bps)
                    {
                        Some(v) => {
                            // Only a real move in time is new information to save.
                            if now_ms > v.last_ms + 60_000 {
                                v.last_ms = now_ms;
                                changed = true;
                            }
                        }
                        None => {
                            known.links.push(LinkVisit {
                                port: port.to_string(),
                                bps: d.link_bps,
                                first_ms: now_ms,
                                last_ms: now_ms,
                            });
                            changed = true;
                        }
                    }
                }
                match self.devices.get(&key) {
                    // A better name was learned earlier: keep showing it.
                    Some(k) if k.rank > d.name_rank => {
                        d.name = k.name.clone();
                        d.vendor = k.vendor.clone();
                        d.kind = k.kind.clone();
                    }
                    Some(k) if k.name == d.name && k.kind == d.kind && k.rank == d.name_rank => {}
                    _ => {
                        let prev = self.devices.get(&key).cloned().unwrap_or_default();
                        let known = Known {
                            name: d.name.clone(),
                            vendor: d.vendor.clone(),
                            kind: d.kind.clone(),
                            rank: d.name_rank,
                            max_bps: prev.max_bps.max(d.link_bps),
                            links: prev.links,
                        };
                        self.devices.insert(key, known);
                        changed = true;
                    }
                }
            }
            changed |= self.learn(&mut d.children, port, now_ms);
        }
        changed
    }

    /// Records link history and names with the current time.
    pub fn apply(&mut self, ports: &mut [Port], unplaced: &mut [Device]) -> bool {
        self.apply_at(ports, unplaced, now_ms())
    }

    /// Records what is seen, swaps in better names learned earlier, and names a device that
    /// is attached without a data link after the last one identified on that port.
    /// `now_ms` is when this reading was taken; it is stored with each link observation.
    /// Returns true when there is something new to save.
    pub fn apply_at(&mut self, ports: &mut [Port], unplaced: &mut [Device], now_ms: i64) -> bool {
        let mut changed = self.learn(unplaced, "", now_ms);
        for p in ports.iter_mut() {
            let port_key = format!("{} {}", p.kind, p.number);
            changed |= self.learn(&mut p.devices, &port_key, now_ms);
            let Some(top) = p.devices.first_mut() else { continue };
            if let Some(key) = device_key(top) {
                if self.ports.get(&port_key) != Some(&key) {
                    self.ports.insert(port_key, key);
                    changed = true;
                }
            } else if top.note.is_some() && top.vid == 0 {
                let known = self.ports.get(&port_key).and_then(|k| self.devices.get(k));
                if let Some(k) = known {
                    top.name = k.name.clone();
                    top.vendor = k.vendor.clone();
                    top.kind = k.kind.clone();
                    top.guessed = true;
                    top.last_known_on_port = Some(LastKnown {
                        name: k.name.clone(),
                        vendor: k.vendor.clone(),
                        kind: k.kind.clone(),
                    });
                    top.note = Some(
                        "Something is attached to this port but has not started a data link, so its \
                         identity, USB id and link speed are unknown. The name shown is the last \
                         device seen on this port, which is a hint, not a reading."
                            .into(),
                    );
                }
            }
        }
        changed
    }
}

// ---------- putting it together ----------

pub fn snapshot(demo: bool) -> Snapshot {
    let taken_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if demo {
        return Snapshot { taken_at_ms, ..demo_snapshot() };
    }

    let short = Duration::from_secs(3);
    let battery_plist = run_plist("ioreg", &["-a", "-r", "-c", "AppleSmartBattery"]);
    let model_name = run("system_profiler", &["SPHardwareDataType", "-json"], short)
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|j| {
            j.get("SPHardwareDataType")
                .and_then(|a| a.get(0))
                .and_then(|h| h.get("machine_name"))
                .and_then(|v| v.as_str())
                .map(String::from)
        })
        .unwrap_or_default();
    let machine = Machine {
        name: run_text("scutil", &["--get", "ComputerName"], short).unwrap_or_else(|| "This Mac".into()),
        model: run_text("sysctl", &["-n", "hw.model"], short).unwrap_or_default(),
        model_name,
        battery: battery_plist.as_ref().and_then(parse_mac_battery).map(|mut b| {
            let avg = mac_average_ma(&b);
            settle_mac_battery(&mut b, avg);
            b
        }),
    };

    let mut ports = run_plist("ioreg", &["-a", "-r", "-c", "IOPort", "-l"])
        .as_ref()
        .map(parse_ports)
        .unwrap_or_default();
    let controllers = run_plist("ioreg", &["-a", "-p", "IOUSB", "-l"])
        .as_ref()
        .map(parse_usb)
        .unwrap_or_default();

    // Only ask for Thunderbolt names when a Thunderbolt link is up; it is the slow call.
    let has_tb = ports.iter().any(|p| p.transports.iter().any(|t| t == "CIO"));
    let thunderbolt = if has_tb {
        run("system_profiler", &["SPThunderboltDataType", "-json"], Duration::from_secs(8))
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .map(|j| parse_thunderbolt(&j))
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let mut unplaced = place(&mut ports, controllers, &thunderbolt);
    if let Some(b) = battery_plist.as_ref() {
        apply_power_out(&mut ports, &parse_power_out(b));
    }
    attach_adb(&mut ports, &mut unplaced);

    let bluetooth = run("system_profiler", &["SPBluetoothDataType", "-json"], Duration::from_secs(8))
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .map(|j| parse_bluetooth(&j))
        .unwrap_or_default();

    // HID battery levels fill in wired peripherals (keyboards) and Bluetooth devices
    // whose level the profiler dropped (trackpad).
    let (hid_by_product, hid_by_addr) = run_plist("ioreg", &["-a", "-r", "-k", "BatteryPercent", "-l"])
        .as_ref()
        .map(parse_hid_batteries)
        .unwrap_or_default();
    for p in &mut ports {
        apply_hid_to_usb(&mut p.devices, &hid_by_product);
    }
    apply_hid_to_usb(&mut unplaced, &hid_by_product);
    let mut bluetooth = bluetooth;
    for bt in &mut bluetooth {
        if bt.percent.is_none() {
            bt.percent = hid_by_product
                .get(&bt.name.to_lowercase())
                .or_else(|| hid_by_addr.get(&norm_addr(&bt.address)))
                .copied();
        }
    }

    let path = memory_path();
    let mut memory = Memory::load(&path);
    if memory.apply(&mut ports, &mut unplaced) {
        memory.save(&path);
    }

    // Pull capacity/used/free for anything that mounts as a disk (Kindle, readers, drives).
    let disks = disk_map();
    if !disks.is_empty() {
        for p in &mut ports { attach_storage(&mut p.devices, &disks); }
        attach_storage(&mut unplaced, &disks);
    }

    ports.push(headphone_jack_port());

    // The port tree alone. Network facts cost several seconds (the airport profiler is
    // slow), so they are read by `snapshot_full` only: a watch that polls every 250 ms
    // must not pay for them.
    Snapshot { machine, ports, unplaced, bluetooth, demo: false, taken_at_ms, network: None, disks: Vec::new() }
}

/// The same scan with the network added. Used by the window, `--json`, and the tools
/// that report network. Nothing here feeds the port tree; a port tie is only recorded
/// where the USB device really is in the tree.
pub fn snapshot_full(demo: bool) -> Snapshot {
    let mut snap = snapshot(demo);
    let mut net = match snap.network.take() {
        Some(n) => n,
        None => crate::network::snapshot(),
    };
    // Always run the claim, so the demo fixture goes through the same path as a real
    // scan and cannot show a shape a real machine can never produce.
    crate::network::annotate(&mut net, &mut snap);
    snap.network = Some(net);
    // Real disks are read here, not in snapshot(): one diskutil info per disk costs
    // too much for the 250 ms port watch. The demo fixture already carries its own.
    if !demo {
        snap.disks = disks_list();
    }
    snap
}

/// What the network screen shows in demo mode, shaped like a real scan.
fn demo_network() -> crate::network::Network {
    use crate::network::*;
    fn wifi() -> NetWifi {
        NetWifi {
            ssid: "Studio Wi-Fi".into(),
            rate_mbps: 650.0,
            band: "5 GHz".into(),
            phy: "802.11ac".into(),
            channel: 64,
            width_mhz: 80,
            mcs: Some(7),
            security: "WPA2 Personal".into(),
            signal_dbm: Some(-58),
            noise_dbm: Some(-95),
        }
    }
    // The demo mirrors what a real scan can show: the wired interface the display is
    // present is not invented here either — `annotate` claims it off the device row it
    // belongs to, exactly as it does for a real scan.
    Network {
        groups: vec![
            NetGroup {
                group: "netwifi".into(),
                title: "Wi-Fi".into(),
                sub: Some("Built-in, on en0".into()),
                icon: Some("wifi".into()),
                link: None,
                interfaces: vec![NetIface {
                    iface: "en0".into(),
                    name: Some("Wi-Fi".into()),
                    sub: Some("Studio Wi-Fi".into()),
                    kind: "wifi".into(),
                    state: "active".into(),
                    state_word: "Default route".into(),
                    icon: Some("wifi".into()),
                    group: Some("netwifi".into()),
                    ipv4: vec!["192.168.4.109".into()],
                    ipv6: vec!["fd4d:5a28:3811:4bbe:c1e:f578:2c7e:56d6/64".into()],
                    mac: Some("60:3e:5f:44:12:b4".into()),
                    service: Some("Wi-Fi".into()),
                    traffic: Some(NetTraffic { rx_bps: 4637472.0, tx_bps: 67712.0 }),
                    wifi: Some(wifi()),
                    ..Default::default()
                }],
            },
            NetGroup {
                group: "netwired".into(),
                title: "Ethernet".into(),
                sub: Some("Wired interfaces macOS knows about".into()),
                icon: Some("ethernet".into()),
                link: None,
                interfaces: vec![
                    NetIface {
                        iface: "anri0".into(),
                        name: Some("Studio Display".into()),
                        kind: "ethernet".into(),
                        state: "active".into(),
                        state_word: "Link up".into(),
                        icon: Some("ethernet".into()),
                        group: Some("netwired".into()),
                        mac: Some("22:c1:82:b0:1d:bc".into()),
                        service: Some("Display Ethernet".into()),
                        product: Some("Studio Display".into()),
                        vid: Some(1452),
                        pid: Some(4372),
                        port: Some("USB-C 1".into()),
                        runs_through: Some("USB-C 1".into()),
                        driver: Some("com.apple.driver.usb.cdc.ncm".into()),
                        carrier: Some(true),
                        max_mbps: Some(10000),
                        traffic: Some(NetTraffic { rx_bps: 1261.0, tx_bps: 1134.0 }),
                        ..Default::default()
                    },
                ],
            },
            NetGroup {
                group: "netvpn".into(),
                title: "VPNs".into(),
                sub: Some("Tunnels macOS reports".into()),
                icon: Some("vpn".into()),
                link: None,
                interfaces: vec![
                    NetIface {
                        iface: "utun6".into(),
                        name: Some("Tailscale".into()),
                        sub: Some("utun6".into()),
                        kind: "vpn".into(),
                        state: "active".into(),
                        state_word: "Connected".into(),
                        icon: Some("vpn".into()),
                        group: Some("netvpn".into()),
                        ipv4: vec!["100.72.97.27".into()],
                        service: Some("Tailscale".into()),
                        connected: Some(true),
                        traffic: Some(NetTraffic { rx_bps: 5.0, tx_bps: 0.0 }),
                        ..Default::default()
                    },
                    NetIface {
                        name: Some("fly-wireguard".into()),
                        kind: "vpn".into(),
                        state: "down".into(),
                        state_word: "Disconnected".into(),
                        icon: Some("vpn".into()),
                        group: Some("netvpn".into()),
                        service: Some("fly-wireguard".into()),
                        connected: Some(false),
                        quiet: true,
                        ..Default::default()
                    },
                ],
            },
            NetGroup {
                group: "netother".into(),
                title: "Other interfaces".into(),
                sub: Some("Virtual adapters and peer-to-peer radios".into()),
                icon: Some("bridge".into()),
                link: None,
                interfaces: vec![
                    NetIface {
                        iface: "vmenet0".into(),
                        name: Some("vmenet0".into()),
                        sub: Some("Bridged under bridge100".into()),
                        kind: "vmenet".into(),
                        state: "active".into(),
                        state_word: "Link up".into(),
                        icon: Some("tunnel".into()),
                        group: Some("netother".into()),
                        carrier: Some(true),
                        quiet: true,
                        ..Default::default()
                    },
                    NetIface {
                        iface: "bridge100".into(),
                        name: Some("bridge100".into()),
                        sub: Some("Carries vmenet0".into()),
                        kind: "bridge".into(),
                        state: "active".into(),
                        state_word: "Link up".into(),
                        icon: Some("bridge".into()),
                        group: Some("netother".into()),
                        ipv4: vec!["192.168.139.3".into()],
                        carrier: Some(true),
                        quiet: true,
                        ..Default::default()
                    },
                ],
            },
        ],
    }
}

/// The built-in 3.5 mm headphone jack. macOS doesn't list it as an IOPort, so we synthesize
/// it and read whether anything analog is plugged from Core Audio's output sources.
fn headphone_jack_port() -> Port {
    let rate = run("system_profiler", &["SPAudioDataType", "-json"], Duration::from_secs(4))
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|j| audio_jack_rate(&j));
    let plugged = rate.is_some();
    let link = match rate {
        Some(hz) => format!("Analog audio \u{00b7} {} kHz", (hz / 1000.0 * 10.0).round() / 10.0),
        None => "Analog audio".into(),
    };
    let devices = if plugged {
        vec![Device {
            name: "Wired headphones".into(),
            kind: "headphones".into(),
            link: Some(link),
            state: "none".into(),
            ..Default::default()
        }]
    } else {
        vec![]
    };
    Port {
        kind: "Headphone jack".into(),
        number: 1,
        connected: plugged,
        transports: vec![],
        transports_supported: vec![],
        power_in: None,
        offers_w: None,
        draw_w: None,
        devices,
    }
}

/// The jack's output sample rate when "External Headphones" is the active analog output,
/// i.e. the jack is in use. `None` means nothing is plugged into the jack.
fn audio_jack_rate(root: &serde_json::Value) -> Option<f64> {
    fn walk(v: &serde_json::Value) -> Option<f64> {
        if let Some(obj) = v.as_object() {
            if obj.get("coreaudio_output_source").and_then(|s| s.as_str()) == Some("External Headphones") {
                return obj.get("coreaudio_device_srate").and_then(|s| s.as_f64()).or(Some(0.0));
            }
            obj.values().find_map(walk)
        } else if let Some(arr) = v.as_array() {
            arr.iter().find_map(walk)
        } else {
            None
        }
    }
    walk(root)
}

/// What an Apple USB device says about itself. The registry node carries the ECID, which
/// is the same number macOS keys its per-device record by; that record is where the model
/// identifier, the device's own serial and the last-connected time come from. A record is
/// used only when the ECID matches exactly. Nothing is inferred from the USB serial.
fn apple_device(n: &Value) -> Option<AppleDevice> {
    let ecid = i(n, "UsbAppleDeviceECID").filter(|e| *e > 0)?;
    let key = format!("{:016X}", ecid as u64);
    let mut out = AppleDevice {
        ecid: Some(key.clone()),
        usb_release: bcd_label(i(n, "bcdDevice")),
        usb_spec: bcd_label(i(n, "bcdUSB")),
        configurations: i(n, "bNumConfigurations"),
        configuration: i(n, "kUSBCurrentConfiguration"),
        ..Default::default()
    };

    if let Some(rec) = ipod_record(&key) {
        out.fill_from(&rec);
        out.marketing_name = out.product_type.as_deref().and_then(marketing_name);
    }

    // A device with a registry node but no matching record still has readings worth
    // showing; anything the record would have supplied stays absent.
    Some(out)
}

impl AppleDevice {
    /// Copies the fields a per-device record holds. Only called with a record matched to
    /// this device's own ECID, never with one found some other way.
    fn fill_from(&mut self, rec: &Value) {
        let txt = |k: &str| {
            let v = s(rec, k);
            (!v.is_empty()).then_some(v)
        };
        self.product_type = txt("Product Type");
        self.serial_number = txt("Serial Number");
        self.imei = txt("IMEI");
        self.imei2 = txt("IMEI2");
        self.meid = txt("MEID");
        // Older records keep the version under a different key than newer ones.
        self.firmware_version = txt("Firmware Version String").or_else(|| txt("Software Version"));
        self.build_version = txt("Build Version");
        self.region_info = txt("Region Info");
        self.use_count = i(rec, "Use Count");
        // `Connected` is the only time a record holds, and it is a history entry: the
        // last time macOS recorded this device. Nothing newer exists here.
        self.connected_at_ms = get(rec, "Connected")
            .and_then(|d| d.as_date())
            .map(SystemTime::from)
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64);
    }
}

/// "1.20" style version from a USB BCD number: 0x0120 is 1.20, 0x0200 is 2.00.
fn bcd_label(v: Option<i64>) -> Option<String> {
    let v = v.filter(|v| *v > 0)?;
    Some(format!("{}.{:02x}", v >> 8, v & 0xff))
}

/// The per-device record macOS keeps for a connected Apple device, keyed by the
/// 16-hex ECID. Only ever read, never written, and only when the file is there.
fn ipod_record(ecid_hex: &str) -> Option<Value> {
    ipod_record_in(&ipod_plist_path(), ecid_hex)
}

fn ipod_plist_path() -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    format!("{}/Library/Preferences/com.apple.iPod.plist", home)
}

/// The same read, from a named file: so the match can be tested without depending on
/// whatever this Mac currently has plugged in.
fn ipod_record_in(path: &str, ecid_hex: &str) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    let root = Value::from_reader(Cursor::new(bytes)).ok()?;
    let devs = get(&root, "Devices")?;
    get(devs, ecid_hex).cloned()
}

/// Resolves a niche model identifier like "iPhone18,2" to the marketing name this Mac
/// already knows locally, from the CoreSimulator device-type bundles. Returns `None`
/// when the table has no entry, so the raw identifier is shown instead.
fn marketing_name(product_type: &str) -> Option<String> {
    let dir = "/Library/Developer/CoreSimulator/Profiles/DeviceTypes";
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let path = e.path().join("Contents/Resources/capabilities.plist");
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let Ok(pl) = Value::from_reader(Cursor::new(bytes)) else { continue };
        let Some(caps) = get(&pl, "capabilities") else { continue };
        if s(caps, "modelIdentifier") != product_type {
            continue;
        }
        // The bundle's own name is the marketing name; the plist carries it too.
        let name = s(caps, "marketing-name");
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

/// A fixed example for looking at the window without anything plugged in.
pub fn demo_snapshot() -> Snapshot {
    let dev = |name: &str, vendor: &str, kind: &str, link: &str, offered: Option<f64>, state: &str| Device {
        name: name.into(),
        vendor: vendor.into(),
        kind: kind.into(),
        link: (!link.is_empty()).then(|| link.to_string()),
        offered_w: offered,
        state: state.into(),
        ..Default::default()
    };
    let mut display = dev("Studio Display", "Apple Inc.", "display", "Thunderbolt", None, "supplying");
    display.supplies_w = Some(94.0);
    let mut hub = dev("Anker USB-C Hub Device", "Anker", "hub", "5 Gb/s", Some(7.5), "powered");
    let mut phone = dev("Pixel 8", "Google", "phone", "480 Mb/s", None, "draining");
    phone.battery = Some(DeviceBattery {
        percent: 23,
        negotiated_w: Some(7.5),
        weak: true,
        net_ma: Some(-410.0),
        trend_secs: Some(300),
        temp_c: Some(37.0),
    });
    hub.children = vec![dev("USB3.0 Card Reader", "Generic", "card", "5 Gb/s", None, "powered"), phone];
    display.children = vec![hub, dev("usb video", "", "camera", "480 Mb/s", Some(7.5), "powered")];

    let mut quest = dev("Quest 3S", "Oculus", "headset", "5 Gb/s", Some(15.0), "charging");
    quest.battery = Some(DeviceBattery {
        percent: 38,
        negotiated_w: Some(15.0),
        weak: false,
        net_ma: Some(950.0),
        trend_secs: Some(480),
        temp_c: Some(42.0),
    });
    let mut tablet = dev("Galaxy Tab", "Samsung", "phone", "480 Mb/s", Some(15.0), "holding");
    tablet.battery = Some(DeviceBattery {
        percent: 61,
        negotiated_w: Some(15.0),
        weak: false,
        net_ma: Some(20.0),
        trend_secs: Some(420),
        temp_c: Some(35.0),
    });

    let port = |kind: &str, number: i64, devices: Vec<Device>, offers: Option<f64>, transports: &[&str]| Port {
        kind: kind.into(),
        number,
        connected: !devices.is_empty(),
        transports: transports.iter().map(|t| t.to_string()).collect(),
        offers_w: offers,
        devices,
        ..Default::default()
    };
    let mut p1 = port("USB-C", 1, vec![display], Some(15.0), &["CC", "CIO"]);
    p1.power_in = Some(PowerIn { watts: 94.0, volts: 20.0, amps: 4.7 });

    Snapshot {
        machine: Machine {
            name: "Sample MacBook Pro".into(),
            model: "Mac15,9".into(),
            model_name: "MacBook Pro".into(),
            battery: Some(MacBattery {
                percent: 79,
                state: "charging".into(),
                net_w: 41.0,
                external: true,
                minutes_remaining: Some(61),
                ..Default::default()
            }),
        },
        ports: vec![
            port("MagSafe 3", 1, vec![], None, &[]),
            p1,
            Port { draw_w: Some(6.1), ..port("USB-C", 2, vec![tablet], Some(15.0), &["CC", "USB2"]) },
            Port { draw_w: Some(14.2), ..port("USB-C", 3, vec![quest], Some(15.0), &["CC", "USB3"]) },
            port("HDMI", 1, vec![], None, &[]),
            port("SD Card", 1, vec![], None, &[]),
            port("Headphone jack", 1, vec![dev("Wired headphones", "", "headphones", "Analog audio · 96 kHz", None, "none")], None, &[]),
        ],
        unplaced: vec![],
        bluetooth: vec![
            BtDevice {
                name: "Magic Trackpad".into(),
                kind: "trackpad".into(),
                percent: Some(82),
                detail: "Magic Trackpad".into(),
                address: "D0:C0:50:C7:FF:0F".into(),
                product_id: "0x0324".into(),
                vendor_id: "0x004C".into(),
            },
            BtDevice {
                name: "AirPods Pro".into(),
                kind: "airpods".into(),
                percent: Some(45),
                detail: "Headphones".into(),
                address: "A1:B2:C3:D4:E5:F6".into(),
                product_id: "0x200e".into(),
                vendor_id: "0x004C".into(),
            },
        ],
        demo: true,
        network: Some(demo_network()),
        taken_at_ms: 0,
        disks: vec![
            Disk { node: "disk0".into(), name: "APPLE SSD AP2048Z".into(), model: "APPLE SSD AP2048Z".into(), size: 2_001_111_162_880, internal: true, bus: "Apple Fabric".into(), solid_state: true },
            Disk { node: "disk4".into(), name: "Backup".into(), model: "Samsung T7".into(), size: 2_000_398_934_016, internal: false, bus: "USB".into(), solid_state: true },
        ],
    }
}

#[cfg(test)]
mod apple_tests {
    use super::*;

    fn record(entries: &[(&str, plist::Value)]) -> plist::Value {
        let mut d = plist::Dictionary::new();
        for (k, v) in entries {
            d.insert((*k).to_string(), v.clone());
        }
        plist::Value::Dictionary(d)
    }

    #[test]
    fn a_record_is_used_only_when_its_ecid_matches_exactly() {
        let rec = record(&[
            ("Product Type", plist::Value::String("iPhone18,2".into())),
            ("Serial Number", plist::Value::String("K4CJYJ76MD".into())),
            ("IMEI", plist::Value::String("351046979364237".into())),
            ("Firmware Version String", plist::Value::String("27.3".into())),
            ("Build Version", plist::Value::String("24C5049f".into())),
            ("Region Info", plist::Value::String("LL/A".into())),
            ("Use Count", plist::Value::Integer(224.into())),
            ("Connected", plist::Value::Date(
                plist::Date::from_xml_format("2026-12-29T06:55:00Z").unwrap(),
            )),
        ]);
        let mut root = plist::Dictionary::new();
        let mut devs = plist::Dictionary::new();
        devs.insert("001A35263640401C".into(), rec);
        root.insert("Devices".into(), plist::Value::Dictionary(devs));
        let path = std::env::temp_dir().join(format!("pm-ipod-{}.plist", std::process::id()));
        plist::to_file_xml(&path, &plist::Value::Dictionary(root)).unwrap();

        // The live device's own ECID finds its record.
        let hit = ipod_record_in(path.to_str().unwrap(), "001A35263640401C").expect("record");
        let mut a = AppleDevice::default();
        a.fill_from(&hit);
        assert_eq!(a.product_type.as_deref(), Some("iPhone18,2"));
        assert_eq!(a.serial_number.as_deref(), Some("K4CJYJ76MD"));
        assert_eq!(a.imei.as_deref(), Some("351046979364237"));
        assert_eq!(a.firmware_version.as_deref(), Some("27.3"));
        assert_eq!(a.build_version.as_deref(), Some("24C5049f"));
        assert_eq!(a.region_info.as_deref(), Some("LL/A"));
        assert_eq!(a.use_count, Some(224));
        // The plist's one time is a history entry, so it is the last connection.
        assert_eq!(a.connected_at_ms, Some(1798527300000));

        // A neighbour's ECID must not pick up somebody else's identity.
        assert!(ipod_record_in(path.to_str().unwrap(), "00096C8136E9801E").is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_device_with_no_record_keeps_its_registry_readings_and_invents_nothing() {
        let mut root = plist::Dictionary::new();
        root.insert("Devices".into(), plist::Value::Dictionary(plist::Dictionary::new()));
        let path = std::env::temp_dir().join(format!("pm-ipod-empty-{}.plist", std::process::id()));
        plist::to_file_xml(&path, &plist::Value::Dictionary(root)).unwrap();
        assert!(ipod_record_in(path.to_str().unwrap(), "001A35263640401C").is_none());
        let _ = std::fs::remove_file(&path);

        // A missing file is not an error either.
        assert!(ipod_record_in("/nonexistent/ipod.plist", "001A35263640401C").is_none());
    }

    #[test]
    fn a_device_with_only_an_ecid_still_keeps_its_apple_reading() {
        // A display can carry an Apple ECID with no USB id at all. The ECID is identity
        // enough for an apple reading to exist; nothing else is invented around it.
        let mut node = plist::Dictionary::new();
        node.insert("UsbAppleDeviceECID".into(), plist::Value::Integer(2379712776798254_i64.into()));
        node.insert("bcdDevice".into(), plist::Value::Integer(513.into()));
        node.insert("bcdUSB".into(), plist::Value::Integer(528.into()));
        let a = apple_device(&plist::Value::Dictionary(node)).expect("an ECID is identity");
        assert_eq!(a.ecid.as_deref(), Some("000874560EBA802E"));
        assert_eq!(a.usb_release.as_deref(), Some("2.01"));
        assert_eq!(a.usb_spec.as_deref(), Some("2.10"));
        // No record matched, so no identity field is borrowed from one.
        assert!(a.product_type.is_none());
        assert!(a.serial_number.is_none());
        assert!(a.marketing_name.is_none());
        assert!(a.imei.is_none());
        assert!(a.connected_at_ms.is_none());

        // A device with neither a USB id nor an ECID has no identity to describe.
        let mut plain = plist::Dictionary::new();
        plain.insert("bcdDevice".into(), plist::Value::Integer(513.into()));
        assert!(apple_device(&plist::Value::Dictionary(plain)).is_none());
    }

    #[test]
    fn a_model_identifier_resolves_locally_or_stays_raw() {
        // The local table is only present with Xcode installed. When it is, a known
        // identifier resolves; when it is not, nothing is invented.
        match marketing_name("iPhone18,2") {
            Some(n) => assert_eq!(n, "iPhone 17 Pro Max"),
            None => eprintln!("no CoreSimulator device table on this machine; skipped"),
        }
        assert_eq!(marketing_name("NoSuchDevice9,9"), None);
    }
}
