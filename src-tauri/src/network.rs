// Read-only network facts. Nothing here probes, scans, pings, or configures anything:
// it reads what macOS already holds — `ifconfig`, the routing table, the neighbour table,
// `netstat` counters, the Wi-Fi association, the VPN status, and the service order.
// A port tie comes from USB ancestry (see scan.rs), never from an interface number.
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Serialize, Clone, Default, Debug)]
pub struct NetWifi {
    pub ssid: String,
    pub rate_mbps: f64,
    pub band: String,
    pub phy: String,
    pub channel: u32,
    pub width_mhz: u32,
    pub mcs: Option<u32>,
    pub security: String,
    pub signal_dbm: Option<i32>,
    pub noise_dbm: Option<i32>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct NetTraffic {
    pub rx_bps: f64,
    pub tx_bps: f64,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct NetIface {
    pub iface: String,
    pub kind: String,
    pub state: String,
    pub state_word: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<String>,
    /// This interface is drawn under the device row that presents it, not as a row of
    /// the network groups. The record stays in the groups so an agent reading the
    /// network still sees every interface; the app uses this to draw it once.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub attached: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ipv4: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ipv6: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mac: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runs_through: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    /// For a USB-attached adapter, the USB device it is, so it can be tied to a port.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negotiated_mbps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_mbps: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi: Option<NetWifi>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connected: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traffic: Option<NetTraffic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peers: Option<u32>,
    #[serde(skip_serializing_if = "is_false")]
    pub quiet: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct NetGroup {
    pub group: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub interfaces: Vec<NetIface>,
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Network {
    pub groups: Vec<NetGroup>,
}

fn run(cmd: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                break;
            }
        }
    }
    let buf = reader.join().unwrap_or_default();
    Some(String::from_utf8_lossy(&buf).to_string())
}

/// Parse the pieces of `ifconfig -a` we need: name, flags, addresses, media, status.
struct RawIface {
    name: String,
    running: bool,
    ipv4: Vec<String>,
    ipv6: Vec<String>,
    mac: Option<String>,
    media: Option<String>,
    status: Option<String>,
    /// The member interfaces a bridge carries, in `ifconfig` order.
    members: Vec<String>,
}

fn parse_ifconfig(text: &str) -> Vec<RawIface> {
    let mut out: Vec<RawIface> = Vec::new();
    for line in text.lines() {
        let is_head = !line.starts_with('\t') && !line.starts_with(' ') && line.contains(':');
        if is_head {
            let name = line.split(':').next().unwrap_or("").trim().to_string();
            let flags = line
                .split('<')
                .nth(1)
                .and_then(|s| s.split('>').next())
                .unwrap_or("");
            out.push(RawIface {
                name,
                running: flags.contains("RUNNING"),
                ipv4: vec![],
                ipv6: vec![],
                mac: None,
                media: None,
                status: None,
                members: vec![],
            });
            continue;
        }
        let Some(cur) = out.last_mut() else { continue };
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("ether ") {
            cur.mac = Some(rest.split_whitespace().next().unwrap_or("").to_string());
        } else if let Some(rest) = t.strip_prefix("inet ") {
            if let Some(addr) = rest.split_whitespace().next() {
                cur.ipv4.push(addr.to_string());
            }
        } else if let Some(rest) = t.strip_prefix("inet6 ") {
            if let Some(addr) = rest.split_whitespace().next() {
                if !addr.starts_with("fe80") {
                    cur.ipv6.push(addr.to_string());
                }
            }
        } else if let Some(rest) = t.strip_prefix("media: ") {
            cur.media = Some(rest.trim().to_string());
        } else if let Some(rest) = t.strip_prefix("status: ") {
            cur.status = Some(rest.trim().to_string());
        } else if let Some(rest) = t.strip_prefix("member: ") {
            if let Some(m) = rest.split_whitespace().next() {
                cur.members.push(m.to_string());
            }
        }
    }
    out
}

/// macOS hands a process without the right entitlement `02:00:00:00:00:00` instead of
/// the real hardware address. That is a placeholder, not an address, so it is dropped.
fn real_mac(mac: &str) -> Option<String> {
    let m = mac.trim().to_lowercase();
    if m.is_empty() || m == "02:00:00:00:00:00" || m.chars().all(|c| c == '0' || c == ':') {
        None
    } else {
        Some(m)
    }
}

/// "100baseTX <full-duplex>" → (100, "full"). Only when a number is actually there.
fn negotiated_from_media(media: &str) -> (Option<u32>, Option<String>) {
    let low = media.to_lowercase();
    let mbps = if low.contains("10gbase") {
        Some(10000)
    } else if low.contains("2500base") {
        Some(2500)
    } else if low.contains("5gbase") {
        Some(5000)
    } else if low.contains("1000base") {
        Some(1000)
    } else if low.contains("100base") {
        Some(100)
    } else if low.contains("10base") {
        Some(10)
    } else {
        None
    };
    let duplex = if low.contains("full-duplex") {
        Some("full".to_string())
    } else if low.contains("half-duplex") {
        Some("half".to_string())
    } else {
        None
    };
    (mbps, duplex)
}

fn parse_routes(text: &str) -> (Option<String>, Option<String>) {
    let mut v4 = None;
    let mut v6 = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.first() != Some(&"default") {
            continue;
        }
        // "default 192.168.4.1 UGScg en0" / "default link#28 UCSIg utun6"
        let gw = f.get(1).copied().unwrap_or("");
        if let Some(last) = f.last() {
            if last.starts_with("en") || last.starts_with("utun") || last.starts_with("bridge") {
                if gw.contains('.') && v4.is_none() {
                    v4 = Some((*last).to_string());
                } else if gw.contains(':') && v6.is_none() {
                    v6 = Some((*last).to_string());
                }
            }
        }
    }
    (v4, v6)
}

fn parse_arp_peers(text: &str) -> BTreeMap<String, u32> {
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for line in text.lines() {
        // "? (192.168.4.20) at c4:f7:c1:3b:38:17 on en0 ifscope [ethernet]"
        let Some(on) = line.split(" on ").nth(1) else { continue };
        let iface = on.split_whitespace().next().unwrap_or("");
        if iface.is_empty() || line.contains("(incomplete)") || line.contains("permanent") {
            continue;
        }
        *counts.entry(iface.to_string()).or_insert(0) += 1;
    }
    counts
}

/// Counters in bytes, from `netstat -ib`: per interface, the `<Link>` row.
fn parse_counters(text: &str) -> HashMap<String, (u64, u64)> {
    let mut out: HashMap<String, (u64, u64)> = HashMap::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        // Anchor on the `<Link#N>` token: the Address column is blank on that row, so the
        // field positions are not fixed.
        let Some(li) = f.iter().position(|x| x.starts_with("<Link#")) else { continue };
        // The tail is always the same seven counters — Ipkts Ierrs Ibytes Opkts Oerrs
        // Obytes Coll — while the Address column in the middle comes and goes, so count
        // from the right.
        let n = f.len();
        if n < li + 8 {
            continue;
        }
        let (Ok(ib), Ok(ob)) = (f[n - 5].parse::<u64>(), f[n - 2].parse::<u64>()) else {
            continue;
        };
        out.insert(f[0].trim_end_matches('*').to_string(), (ib, ob));
    }
    out
}

/// How fast traffic is actually moving, over a short window. Observed bytes, not a speed test.
fn read_rates(window: Duration) -> HashMap<String, NetTraffic> {
    let a = run("netstat", &["-ibn"], Duration::from_secs(8))
        .map(|t| parse_counters(&t))
        .unwrap_or_default();
    let t0 = Instant::now();
    std::thread::sleep(window);
    let b = run("netstat", &["-ibn"], Duration::from_secs(8))
        .map(|t| parse_counters(&t))
        .unwrap_or_default();
    let secs = t0.elapsed().as_secs_f64().max(0.001);
    let mut out: HashMap<String, NetTraffic> = HashMap::new();
    for (name, (ib2, ob2)) in b {
        if let Some((ib1, ob1)) = a.get(&name) {
            let rx = ib2.saturating_sub(*ib1) as f64 / secs;
            let tx = ob2.saturating_sub(*ob1) as f64 / secs;
            out.insert(name, NetTraffic { rx_bps: rx, tx_bps: tx });
        }
    }
    out
}

/// The real hardware address of an interface. `ifconfig` hands a process without the
/// network entitlement a placeholder, while `networksetup` reports the true address.
fn read_mac(iface: &str) -> Option<String> {
    let text = run("networksetup", &["-getmacaddress", iface], Duration::from_secs(3))?;
    let line = text.lines().next()?;
    let mac = line.split("Ethernet Address:").nth(1)?.split_whitespace().next()?;
    real_mac(mac)
}

/// The rate the link actually settled at, from `networksetup -getmedia`. Only when it
/// names one: "autoselect" alone is not a negotiated speed.
fn read_negotiated(iface: &str) -> (Option<u32>, Option<String>) {
    let Some(text) = run("networksetup", &["-getmedia", iface], Duration::from_secs(3)) else {
        return (None, None);
    };
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Active:") {
            return negotiated_from_media(rest.trim());
        }
    }
    (None, None)
}

/// Wi-Fi association details from `system_profiler SPAirPortDataType -json`.
fn read_wifi(iface: &str) -> Option<NetWifi> {
    // The airport profiler is the slow call (~7 s here), so it gets a wide ceiling.
    let text = run(
        "system_profiler",
        &["SPAirPortDataType", "-json"],
        Duration::from_secs(25),
    )?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let arr = v.get("SPAirPortDataType")?.as_array()?;
    for entry in arr {
        let ifs = entry.get("spairport_airport_interfaces")?.as_array()?;
        for i in ifs {
            if i.get("_name").and_then(|x| x.as_str()) != Some(iface) {
                continue;
            }
            let cur = i.get("spairport_current_network_information")?;
            let s = |k: &str| cur.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let ch_raw = s("spairport_network_channel"); // "64 (5GHz, 80MHz)"
            let channel: u32 = ch_raw
                .split_whitespace()
                .next()
                .and_then(|x| x.parse().ok())
                .unwrap_or(0);
            let band = if ch_raw.contains("6GHz") {
                "6 GHz"
            } else if ch_raw.contains("5GHz") {
                "5 GHz"
            } else if ch_raw.contains("2GHz") {
                "2.4 GHz"
            } else {
                ""
            };
            let width_mhz: u32 = ch_raw
                .split(',').nth(1)
                .map(|s| s.replace("MHz", "").replace(')', ""))
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            let sn = s("spairport_signal_noise"); // "-58 dBm / -95 dBm"
            let nums: Vec<i32> = sn
                .split('/')
                .filter_map(|p| p.split_whitespace().next().and_then(|x| x.parse().ok()))
                .collect();
            return Some(NetWifi {
                ssid: s("_name"),
                rate_mbps: cur
                    .get("spairport_network_rate")
                    .and_then(|x| x.as_f64())
                    .unwrap_or(0.0),
                band: band.to_string(),
                phy: s("spairport_network_phymode"),
                channel,
                width_mhz,
                mcs: cur
                    .get("spairport_network_mcs")
                    .and_then(|x| x.as_u64())
                    .map(|x| x as u32),
                security: {
                    let raw = s("spairport_security_mode");
                    match raw.trim_start_matches("spairport_security_mode_") {
                        "wpa2_personal" => "WPA2 Personal".to_string(),
                        "wpa3_personal" => "WPA3 Personal".to_string(),
                        "wpa_personal" => "WPA Personal".to_string(),
                        "none" => String::new(),
                        other => other.replace('_', " "),
                    }
                },
                signal_dbm: nums.first().copied(),
                noise_dbm: nums.get(1).copied(),
            });
        }
    }
    None
}

/// VPN services and whether each is connected, from `scutil --nc list`.
fn read_vpns() -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let Some(text) = run("scutil", &["--nc", "list"], Duration::from_secs(4)) else {
        return out;
    };
    for line in text.lines() {
        let connected = line.contains("(Connected)");
        let disconnected = line.contains("(Disconnected)");
        if !connected && !disconnected {
            continue;
        }
        // ... VPN (com.wireguard.macos) "fly-wireguard"
        let name = line
            .rsplit('"')
            .nth(1)
            .unwrap_or("")
            .to_string();
        if name.is_empty() {
            continue;
        }
        out.push((name, connected));
    }
    out
}

/// The service order, with each service's device, from `networksetup -listnetworkserviceorder`.
fn read_services() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(text) = run(
        "networksetup",
        &["-listnetworkserviceorder"],
        Duration::from_secs(4),
    ) else {
        return out;
    };
    let mut pending: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix('(') {
            // "(1) Display Ethernet" or "(Hardware Port: Display Ethernet, Device: en8)"
            if t.contains("Hardware Port:") {
                continue;
            }
            if let Some(name) = rest.split(')').nth(1) {
                pending = Some(name.trim().to_string());
            }
        } else if let Some(rest) = t.strip_prefix('(') {
            let _ = rest;
        }
    }
    // second pass for (Hardware Port: X, Device: Y) lines
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('(') && !t.contains("Hardware Port:") && !t.contains("Device:") {
            if let Some(name) = t.split(')').nth(1) {
                if !name.trim().is_empty() {
                    names.push(name.trim().to_string());
                }
            }
        }
    }
    let devices: Vec<String> = text
        .lines()
        .filter(|l| l.contains("Hardware Port:"))
        .map(|l| {
            l.split("Device:")
                .nth(1)
                .map(|s| s.trim().trim_end_matches(')').trim().to_string())
                .unwrap_or_default()
        })
        .collect();
    for (i, n) in names.into_iter().enumerate() {
        out.push((n, devices.get(i).cloned().unwrap_or_default()));
    }
    let _ = pending;
    out
}

/// What `SPEthernetDataType` says about a wired interface: how fast it can go, its
/// driver, and — for a USB-attached adapter — which USB device it is. That is the
/// only honest way to tie an interface to a port: match the USB device it names.
#[derive(Clone, Default)]
struct EthCap {
    max_mbps: Option<u32>,
    driver: Option<String>,
    product: Option<String>,
    vid: Option<u32>,
    pid: Option<u32>,
}

fn read_ethernet_caps() -> HashMap<String, EthCap> {
    let mut out = HashMap::new();
    let Some(text) = run("system_profiler", &["SPEthernetDataType", "-json"], Duration::from_secs(8)) else {
        return out;
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return out };
    let Some(arr) = v.get("SPEthernetDataType").and_then(|x| x.as_array()) else { return out };
    for e in arr {
        let Some(dev) = e.get("spethernet_BSD_Device_Name").and_then(|x| x.as_str()) else { continue };
        let max = e
            .get("spethernet_max_link_speed")
            .and_then(|x| x.as_str())
            .and_then(|s| {
                if s.contains("10000") { Some(10000) }
                else if s.contains("2500") { Some(2500) }
                else if s.contains("5000") { Some(5000) }
                else if s.contains("1000") { Some(1000) }
                else if s.contains("100") { Some(100) }
                else if s.contains("10") { Some(10) }
                else { None }
            });
        let driver = e.get("spethernet_driver").and_then(|x| x.as_str()).map(String::from);
        let hex = |k: &str| e.get(k).and_then(|x| x.as_str())
            .and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok());
        let usb = e.get("spethernet_bus").and_then(|x| x.as_str()) == Some("spethernet_usb_device");
        out.insert(
            dev.to_string(),
            EthCap {
                max_mbps: max,
                driver,
                product: if usb {
                    e.get("spethernet_product_name").and_then(|x| x.as_str()).map(String::from)
                } else {
                    None
                },
                vid: if usb { hex("spethernet_vendor-id") } else { None },
                pid: if usb { hex("spethernet_product-id") } else { None },
            },
        );
    }
    out
}

/// Tie each wired interface to the port it is sitting on, and to the USB device that
/// actually presents it, but only where that device really is in the port tree. An
/// interface macOS names as one device belongs to that device's row, not to a group of
/// its own; nothing is ever assigned by interface number.
///
/// Takes the whole snapshot because a claimed interface moves onto a node in the device
/// tree, which lives under a port.
pub fn annotate(net: &mut Network, snap: &mut crate::scan::Snapshot) {
    /// The port's own name: "USB-C 1", or just the kind when there is one of it.
    fn pname(p: &crate::scan::Port) -> String {
        if p.number > 1 || p.kind == "USB-C" || p.kind == "MagSafe 3" || p.kind == "HDMI" {
            format!("{} {}", p.kind, p.number)
        } else {
            p.kind.clone()
        }
    }
    /// Every device under a port, as the chain of child indices that reaches it plus the
    /// names along the way. Index paths, so the claim lands on the exact node it matched.
    fn walk(
        ds: &[crate::scan::Device],
        pn: &str,
        at: &mut Vec<usize>,
        trail: &mut Vec<String>,
        out: &mut Vec<Match>,
    ) {
        for (n, d) in ds.iter().enumerate() {
            at.push(n);
            trail.push(d.name.clone());
            out.push(Match {
                port: pn.to_string(),
                at: at.clone(),
                trail: trail.clone(),
                vid: d.vid,
                pid: d.pid,
            });
            walk(&d.children, pn, at, trail, out);
            at.pop();
            trail.pop();
        }
    }

    let mut matches: Vec<Match> = Vec::new();
    for p in &snap.ports {
        let mut at = Vec::new();
        let mut trail = Vec::new();
        walk(&p.devices, &pname(p), &mut at, &mut trail, &mut matches);
    }

    // Work out every claim first, then move the interfaces: a group may not be mutated
    // while it is being decided on. Each claim remembers which tree node it matched, so
    // the attach cannot land on a different node that happens to share a name.
    let mut moving: Vec<(usize, NetIface)> = Vec::new();
    for g in &mut net.groups {
        for i in &mut g.interfaces {
            // A display or adapter row has no name of its own: fall back to what the
            // system calls the service, then to the BSD name.
            if i.name.is_none() {
                i.name = i.product.clone().or_else(|| i.service.clone()).or_else(|| {
                    Some(i.iface.clone()).filter(|s| !s.is_empty())
                });
            }
            // Only a USB-attached interface can be sitting on a port, and only when the
            // USB device it names really is in the tree — and is the only one.
            let (Some(vid), Some(pid)) = (i.vid, i.pid) else { continue };
            let want_name = i.product.clone().unwrap_or_default();
            let hits: Vec<usize> = matches
                .iter()
                .enumerate()
                .filter(|(_, m)| {
                    (m.vid == vid as i64 && m.pid == pid as i64)
                        || (want_name.len() > 3 && m.trail.last().map(|n| n.eq_ignore_ascii_case(&want_name)).unwrap_or(false))
                })
                .map(|(n, _)| n)
                .collect();
            // Ambiguous means unproven: leave it unplaced rather than guess.
            if hits.len() != 1 {
                continue;
            }
            let m = &matches[hits[0]];
            let device = m.trail.last().cloned().unwrap_or_default();
            let parents: Vec<String> = m.trail[..m.trail.len().saturating_sub(1)].to_vec();
            // The device name is the tree's own name; the service is what macOS calls the
            // interface, shown only when it says something different.
            i.name = Some(device.clone()).filter(|d| !d.is_empty()).or(i.name.clone());
            i.sub = i.service.clone().filter(|s| *s != device && !s.eq_ignore_ascii_case(&device));
            i.port = Some(m.port.clone());
            i.runs_through = Some(if parents.is_empty() {
                m.port.clone()
            } else {
                format!("{}, under {}", m.port, parents.join(", "))
            });
            // Marked on the record itself, so the copy drawn under the device and the
            // one an agent reads both say where they belong.
            i.attached = true;
            moving.push((hits[0], i.clone()));
        }
    }

    if moving.is_empty() {
        return;
    }

    // Each claimed interface stays in its group, marked as attached, so an agent reading
    // the network still sees every interface; the app draws an attached one only under
    // the device row that presents it.
    for (n, i) in &moving {
        let m = &matches[*n];
        let Some(p) = snap.ports.iter_mut().find(|p| pname(p) == m.port) else { continue };
        let node: &mut crate::scan::Device = match m.at.split_first() {
            Some((&first, rest)) => {
                let Some(d) = p.devices.get_mut(first) else { continue };
                match rest.iter().try_fold(d, |acc, &k| acc.children.get_mut(k)) {
                    Some(d) => d,
                    None => continue,
                }
            }
            None => continue,
        };
        node.interfaces.get_or_insert_with(Vec::new).push(i.clone());
    }
}

/// One place in the device tree that could own an interface.
struct Match {
    port: String,
    /// Child indices from the port down to the device.
    at: Vec<usize>,
    /// Every device name from the port's top device down to this one.
    trail: Vec<String>,
    vid: i64,
    pid: i64,
}

pub fn snapshot() -> Network {
    let ifconfig = run("ifconfig", &["-a"], Duration::from_secs(4)).unwrap_or_default();
    let raw = parse_ifconfig(&ifconfig);

    let route_v4 = run("netstat", &["-rn", "-f", "inet"], Duration::from_secs(4))
        .map(|t| parse_routes(&t).0)
        .unwrap_or(None);
    let routes_all = run("netstat", &["-rn"], Duration::from_secs(4))
        .map(|t| parse_routes(&t).0)
        .unwrap_or(None);
    let default_iface = route_v4.or(routes_all);

    // `arp` prints nothing under an app that has no access to the neighbour table. That
    // is "not reported", not "no peers": an empty table would prove nothing anyway.
    let peer_text = run("arp", &["-an"], Duration::from_secs(4)).unwrap_or_default();
    let peers: Option<BTreeMap<String, u32>> = if peer_text.trim().is_empty() {
        None
    } else {
        Some(parse_arp_peers(&peer_text))
    };
    // The airport profiler takes several seconds; read it while the traffic sample waits
    // instead of one after the other.
    let wifi_thread = std::thread::spawn(|| read_wifi("en0"));
    let rates = read_rates(Duration::from_millis(1500));
    let wifi = wifi_thread.join().unwrap_or(None);
    let netsvc = read_services();
    let vpns = read_vpns();
    let ethcaps = read_ethernet_caps();

    let svc_name_for = |iface: &str| -> Option<String> {
        netsvc
            .iter()
            .find(|(_, dev)| dev == iface)
            .map(|(name, _)| name.clone())
    };

    let mut groups: Vec<NetGroup> = Vec::new();

    // --- Wi-Fi ---
    if let Some(w) = raw.iter().find(|i| i.name == "en0") {
        let active = w.running && w.status.as_deref() == Some("active");
        let is_default = default_iface.as_deref() == Some("en0");
        let mut i = NetIface {
            iface: "en0".into(),
            kind: "wifi".into(),
            state: if active { "active".into() } else { "down".into() },
            state_word: if is_default { "Default route".into() } else if active { "Link up".into() } else { "Link down".into() },
            name: Some("Wi-Fi".into()),
            sub: wifi.as_ref().map(|x| x.ssid.clone()),
            icon: Some("wifi".into()),
            group: Some("netwifi".into()),
            ipv4: w.ipv4.clone(),
            ipv6: w.ipv6.clone(),
            mac: read_mac("en0"),
            service: svc_name_for("en0"),
            ..Default::default()
        };
        i.wifi = wifi.clone();
        i.traffic = rates.get("en0").cloned();
        i.peers = peers.as_ref().and_then(|p| p.get("en0").copied());
        groups.push(NetGroup {
            group: "netwifi".into(),
            title: "Wi-Fi".into(),
            sub: Some("Built-in, on en0".into()),
            icon: Some("wifi".into()),
            link: None,
            interfaces: vec![i],
        });
    }

    // --- Wired Ethernet, including USB-attached network devices ---
    let mut wired: Vec<NetIface> = Vec::new();
    let mut ethernet_like: Vec<&RawIface> = raw
        .iter()
        .filter(|i| {
            (i.name.starts_with("anri") || (i.name.starts_with("en") && i.name != "en0"))
                && (i.media.is_some() || i.status.is_some() || !i.ipv4.is_empty() || i.mac.is_some())
        })
        .collect();
    ethernet_like.sort_by(|a, b| a.name.cmp(&b.name));
    for w in ethernet_like {
        // Only an interface that has a link or an address says anything useful. A slot
        // macOS always lists (Thunderbolt's en1-en3, adapters with media: none) is not a
        // wired link and would just be noise.
        let active = w.status.as_deref() == Some("active") && w.running;
        if !active && w.ipv4.is_empty() {
            continue;
        }
        let (mut neg, mut duplex) = w
            .media
            .as_deref()
            .map(negotiated_from_media)
            .unwrap_or((None, None));
        if neg.is_none() {
            let (n2, d2) = read_negotiated(&w.name);
            neg = n2;
            if d2.is_some() {
                duplex = d2;
            }
        }
        let cap = ethcaps.get(&w.name).cloned().unwrap_or_default();
        let mut i = NetIface {
            iface: w.name.clone(),
            kind: "ethernet".into(),
            state: if active { "active".into() } else { "down".into() },
            state_word: if default_iface.as_deref() == Some(w.name.as_str()) {
                "Default route".into()
            } else if active {
                "Link up".into()
            } else {
                "Link down".into()
            },
            icon: Some("ethernet".into()),
            group: Some("netwired".into()),
            ipv4: w.ipv4.clone(),
            ipv6: w.ipv6.clone(),
            mac: read_mac(&w.name),
            service: svc_name_for(&w.name),
            carrier: Some(active),
            negotiated_mbps: neg,
            duplex,
            max_mbps: cap.max_mbps,
            driver: cap.driver.clone(),
            product: cap.product.clone(),
            vid: cap.vid,
            pid: cap.pid,
            ..Default::default()
        };
        i.traffic = rates.get(&w.name).cloned();
        i.peers = peers.as_ref().and_then(|p| p.get(&w.name).copied());
        wired.push(i);
    }
    // A saved service whose interface does not exist right now is a leftover
    // configuration for an adapter that is not plugged in. The Mac does not have it,
    // so it is not a row.
    if !wired.is_empty() {
        groups.push(NetGroup {
            group: "netwired".into(),
            title: "Ethernet".into(),
            sub: Some("Wired interfaces macOS knows about".into()),
            icon: Some("ethernet".into()),
            link: None,
            interfaces: wired,
        });
    }

    // --- VPNs ---
    if !vpns.is_empty() {
        let mut ifs: Vec<NetIface> = Vec::new();
        // macOS does not name the tunnel interface a VPN service owns, so an interface
        // is only ever given to ONE service and never to a second: a tunnel carrying an
        // address is a candidate, and once claimed it is off the list.
        let mut claimed: Vec<String> = Vec::new();
        for (name, connected) in &vpns {
            let utun = if *connected {
                let named = raw
                    .iter()
                    .find(|i| {
                        i.name.starts_with("utun")
                            && !claimed.contains(&i.name)
                            && !i.ipv4.is_empty()
                            && svc_name_for(&i.name).as_deref() == Some(name.as_str())
                    })
                    .or_else(|| {
                        raw.iter().find(|i| {
                            i.name.starts_with("utun")
                                && !claimed.contains(&i.name)
                                && !i.ipv4.is_empty()
                        })
                    })
                    .or_else(|| {
                        raw.iter().find(|i| {
                            i.name.starts_with("utun")
                                && !claimed.contains(&i.name)
                                && i.ipv6.iter().any(|a| !a.starts_with("fe80"))
                        })
                    })
                    .map(|i| i.name.clone());
                if let Some(u) = &named {
                    claimed.push(u.clone());
                }
                named
            } else {
                None
            };
            let r = utun.as_ref().and_then(|u| raw.iter().find(|i| &i.name == u));
            let mut i = NetIface {
                iface: utun.clone().unwrap_or_default(),
                kind: "vpn".into(),
                state: if *connected { "active".into() } else { "none".into() },
                state_word: if *connected { "Connected".into() } else { "Disconnected".into() },
                name: Some(name.clone()),
                sub: utun.clone(),
                icon: Some("vpn".into()),
                group: Some("netvpn".into()),
                ipv4: r.map(|x| x.ipv4.clone()).unwrap_or_default(),
                ipv6: r.map(|x| x.ipv6.clone()).unwrap_or_default(),
                service: Some(name.clone()),
                connected: Some(*connected),
                quiet: !*connected,
                ..Default::default()
            };
            if let Some(u) = &utun {
                i.traffic = rates.get(u).cloned();
            }
            ifs.push(i);
        }
        groups.push(NetGroup {
            group: "netvpn".into(),
            title: "VPNs".into(),
            sub: Some("Tunnels macOS reports".into()),
            icon: Some("vpn".into()),
            link: None,
            interfaces: ifs,
        });
    }

    // --- Everything else with no port of its own: bridges and their virtual members ---
    let bridge_of = |n: &str| -> Option<String> {
        raw.iter()
            .find(|b| b.name.starts_with("bridge") && b.members.iter().any(|m| m == n))
            .map(|b| b.name.clone())
    };
    let mut other: Vec<NetIface> = Vec::new();
    for w in &raw {
        let n = w.name.as_str();
        let is_other = n.starts_with("bridge")
            || n.starts_with("vmenet")
            || n == "awdl0"
            || n == "llw0"
            || n == "nan0";
        if !is_other {
            continue;
        }
        // macOS calls an interface active when it has a carrier. A bridge with nobody on
        // it and the low-latency twin of a peer-to-peer radio are not active links.
        let active = w.status.as_deref().map(|s| s == "active").unwrap_or(w.running);
        if !active && w.ipv4.is_empty() {
            continue;
        }
        // What this interface is attached to is the one thing macOS tells us for free.
        let sub = if !w.members.is_empty() {
            let names: Vec<&str> = w.members.iter().map(|m| m.as_str()).collect();
            Some(format!(
                "Carries {}",
                names.join(", ")
            ))
        } else if n.starts_with("awdl") || n.starts_with("llw") {
            Some("AirDrop and Continuity peer-to-peer radio".into())
        } else if n.starts_with("nan") {
            Some("Wi-Fi Aware peer-to-peer".into())
        } else {
            bridge_of(n).map(|b| format!("Bridged under {}", b))
        };
        let icon = if n.starts_with("vmenet") { "tunnel" } else { "bridge" };
        let mut i = NetIface {
            iface: n.to_string(),
            kind: if n.starts_with("vmenet") { "vmenet".into() } else { "bridge".into() },
            state: if active { "active".into() } else { "down".into() },
            state_word: if active { "Link up".into() } else { "Link down".into() },
            name: Some(n.to_string()),
            sub,
            icon: Some(icon.into()),
            group: Some("netother".into()),
            ipv4: w.ipv4.clone(),
            ipv6: w.ipv6.clone(),
            mac: w.mac.as_deref().and_then(real_mac),
            carrier: Some(active),
            quiet: true,
            ..Default::default()
        };
        i.traffic = rates.get(n).cloned();
        i.peers = peers.as_ref().and_then(|p| p.get(n).copied());
        // A Thunderbolt bridge is the one named one.
        if n == "bridge0" && svc_name_for("bridge0").is_some() {
            i.service = svc_name_for("bridge0");
        }
        other.push(i);
    }
    if !other.is_empty() {
        groups.push(NetGroup {
            group: "netother".into(),
            title: "Other interfaces".into(),
            sub: Some("Virtual adapters and peer-to-peer radios".into()),
            icon: Some("bridge".into()),
            link: None,
            interfaces: other,
        });
    }

    Network { groups }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_gives_a_negotiated_rate_only_when_it_says_one() {
        assert_eq!(negotiated_from_media("autoselect (100baseTX <full-duplex>)"), (Some(100), Some("full".into())));
        assert_eq!(negotiated_from_media("autoselect"), (None, None));
        assert_eq!(negotiated_from_media("autoselect (1000baseT <full-duplex>)"), (Some(1000), Some("full".into())));
    }

    #[test]
    fn a_placeholder_mac_is_not_an_address() {
        assert_eq!(real_mac("02:00:00:00:00:00"), None);
        assert_eq!(real_mac("00:00:00:00:00:00"), None);
        assert_eq!(real_mac("ee:49:00:00:00:00"), Some("ee:49:00:00:00:00".to_string()));
    }

    #[test]
    fn routes_pick_the_default_interface_and_ignore_link_routes() {
        let t = "default 192.168.4.1 UGScg en0\n100.64/10 link#28 UCS utun6\n";
        assert_eq!(parse_routes(t), (Some("en0".into()), None));
    }

    #[test]
    fn arp_counts_known_peers_per_interface() {
        let t = "? (192.168.4.1) at 1c:b:8b:18:5e:85 on en0 ifscope [ethernet]\n? (192.168.4.20) at c4:f7:c1:3b:38:17 on en0 ifscope [ethernet]\n? (192.168.4.109) at 6a:81:ec:d6:1d:fc on en0 ifscope permanent [ethernet]\n? (169.254.169.254) at (incomplete) on en0 [ethernet]\n";
        let c = parse_arp_peers(t);
        assert_eq!(c.get("en0"), Some(&2));
    }

    #[test]
    fn counters_read_the_link_row_only() {
        // Both real shapes: a Link row with a MAC column and one without.
        let t = "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\nen0 1500 192.168.4.0 6a:81:ec:d6:1d:fc 100 0 5000 10 0 900 0\nlo0 16384 <Link#1> 500 0 7000 500 0 7000 0\nen0 1500 <Link#4> 6a:81:ec:d6:1d:fc 200 0 9000 20 0 1200 0\ngif0* 1280 <Link#2> 0 0 0 0 0 0 0\n";
        let c = parse_counters(t);
        assert_eq!(c.get("en0"), Some(&(9000, 1200)), "a Link row with a MAC column");
        assert_eq!(c.get("lo0"), Some(&(7000, 7000)), "a Link row with no MAC column");
        assert_eq!(c.get("gif0"), Some(&(0, 0)));
    }

    #[test]
    fn ifconfig_keeps_state_apart_from_addresses() {
        let t = "en24: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\tether ee:49:00:00:00:00\n\tinet 192.168.15.201 netmask 0xffffff00 broadcast 192.168.15.255\n\tmedia: autoselect (100baseTX <full-duplex>)\n\tstatus: active\n";
        let raw = parse_ifconfig(t);
        assert_eq!(raw.len(), 1);
        assert!(raw[0].running);
        assert_eq!(raw[0].mac.as_deref(), Some("ee:49:00:00:00:00"));
        assert_eq!(raw[0].ipv4, vec!["192.168.15.201"]);
        assert_eq!(raw[0].status.as_deref(), Some("active"));
    }

    #[test]
    fn a_bridge_reports_its_members_and_a_quiet_bridge_is_not_active() {
        let t = "bridge0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500\n\tmember: en1 flags=3<LEARNING,DISCOVER>\n\t        ifmaxaddr 0 port 10 priority 0 path cost 0\n\tmember: en2 flags=3<LEARNING,DISCOVER>\n\tstatus: inactive\n";
        let raw = parse_ifconfig(t);
        assert_eq!(raw[0].members, vec!["en1", "en2"]);
        assert_eq!(raw[0].status.as_deref(), Some("inactive"));
    }
}
