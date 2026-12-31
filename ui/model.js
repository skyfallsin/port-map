// Port Map's model: the whole port/device/network tree and the words it is shown in.
// Pure data, no DOM — so the app, the designkit studio and the capture script all
// build exactly the same tree and every renderer draws the same screen.

const ICONS = {
  headset: '<path d="M3 10a4 4 0 0 1 4-4h10a4 4 0 0 1 4 4v4a3 3 0 0 1-3 3h-2.2a2 2 0 0 1-1.7-.9l-.5-.8a1.9 1.9 0 0 0-3.2 0l-.5.8a2 2 0 0 1-1.7.9H6a3 3 0 0 1-3-3z"/>',
  hub: '<rect x="3" y="9" width="18" height="6" rx="2"/><path d="M7 12h.01M11 12h.01M15 12h.01M12 9V5M12 5l-2 2M12 5l2 2"/>',
  display: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/>',
  card: '<path d="M7 3h8l3 3v13a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V4a1 1 0 0 1 1-1z"/><path d="M9.5 3v4M12 3v4M14.5 3.5V7"/>',
  storage: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 14h16M16.5 16.5h.01"/>',
  camera: '<rect x="3" y="7" width="13" height="10" rx="2"/><path d="M16 11l5-3v8l-5-3"/>',
  keyboard: '<rect x="2.5" y="6" width="19" height="12" rx="2"/><path d="M6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M7 14h10"/>',
  pointer: '<rect x="7" y="3" width="10" height="18" rx="5"/><path d="M12 7v3"/>',
  phone: '<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><path d="M11 18.5h2"/>',
  reader: '<rect x="6" y="2.5" width="12" height="19" rx="1.8"/><path d="M9 6.5h6M9 9.5h6M9 12.5h4"/><path d="M10.5 18.5h3"/>',
  audio: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="14" width="4" height="6" rx="1.5"/><rect x="17" y="14" width="4" height="6" rx="1.5"/>',
  headphones: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="14" width="4" height="6" rx="1.5"/><rect x="17" y="14" width="4" height="6" rx="1.5"/>',
  airpods: '<path d="M8 3.5a2 2 0 0 1 2 2v3a2 2 0 0 1-4 0v-3a2 2 0 0 1 2-2zM8 10.5V18M16 3.5a2 2 0 0 1 2 2v3a2 2 0 0 1-4 0v-3a2 2 0 0 1 2-2zM16 10.5V18"/>',
  midi: '<circle cx="12" cy="12" r="8.5"/><path d="M12 6.5h.01M8 8h.01M16 8h.01M7 12.5h.01M17 12.5h.01"/>',
  interface: '<rect x="3" y="6.5" width="18" height="11" rx="1.5"/><circle cx="8" cy="12" r="2.2"/><path d="M13.5 10h4.5M13.5 14h4.5"/>',
  laptop: '<rect x="5" y="5" width="14" height="10" rx="1.5"/><path d="M2.5 18.5h19"/>',
  wall: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M9.5 9.5v3M14.5 9.5v3M12 15.5v1"/>',
  socket: '<rect x="3" y="8.5" width="18" height="7" rx="3.5"/><path d="M8 12h8"/>',
  bluetooth: '<path d="M7 7.5l10 9-5 4V3.5l5 4-10 9"/>',
  mouse: '<rect x="6" y="3" width="12" height="18" rx="6"/><path d="M12 7v4"/>',
  trackpad: '<rect x="4" y="4" width="16" height="16" rx="2.5"/><path d="M12 14.5h.01"/>',
  unknown: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9.3 9.2a2.7 2.7 0 0 1 5.1 1.2c0 1.8-2.4 2.1-2.4 3.6M12 16.5h.01"/>',
  wifi: '<path d="M3.2 9.4a12.4 12.4 0 0 1 17.6 0M6.4 12.7a7.9 7.9 0 0 1 11.2 0M9.6 16a4 4 0 0 1 4.8 0"/><circle cx="12" cy="18.8" r=".9"/>',
  ethernet: '<rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7.5 10v2M12 10v2M16.5 10v2M9.5 13.6h5"/>',
  vpn: '<path d="M12 3.4l7 2.4v6c0 4-2.9 7.1-7 8.8-4.1-1.7-7-4.8-7-8.8V5.8z"/><path d="M9.4 11.8l2 2 3.4-3.6"/>',
  bridge: '<path d="M3 16.5h18M4.8 16.5v-5a7.2 7.2 0 0 1 14.4 0v5"/><path d="M4.8 11.5h14.4"/>',
  tunnel: '<ellipse cx="12" cy="7.6" rx="7" ry="3.2"/><path d="M5 7.6v8.8c0 1.8 3.1 3.2 7 3.2s7-1.4 7-3.2V7.6"/>',
  device: '<rect x="8" y="3" width="8" height="12" rx="1.5"/><path d="M10.5 7h.01M13.5 7h.01M12 15v6"/>',
};
const svg = (i) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="miter" aria-hidden="true">${i}</svg>`;

const num = (n, d = 1) => String(Number(n.toFixed(d)));
const watts = (w) => `${num(w, w < 20 ? 1 : 0)} W`;
const amps = (ma) => { const a = Math.abs(ma) / 1000; return a >= 1 ? `${num(a, 1)} A` : `${Math.round(Math.abs(ma) / 10) * 10} mA`; };

function supplierState(mac) { return !mac ? "charging" : mac.state === "draining" ? "draining" : mac.state === "holding" ? "holding" : "charging"; }

// --- per-column derivation (the "brains" behind the names) ---
function batteryOf(d) {
  const b = d.battery;
  if (!b) {
    if (d.state === "supplying") return null;
    return { muted: true, label: d.note || d.guessed ? "Can't read battery" : "Wired" };
  }
  const rate = b.net_ma == null ? "" : (b.net_ma >= 0 ? ", +" : ", −") + amps(b.net_ma);
  const label = { full: "Full", charging: "Charging" + rate, holding: "Holding level", draining: "Draining" + rate }[d.state] || "";
  return { percent: b.percent, state: d.state, label };
}
function powerOf(d, port) {
  if (d.note) return null; // off / not sharing data
  const direct = port && port.draw_w != null ? port.draw_w : null;
  const neg = d.battery && d.battery.negotiated_w != null ? d.battery.negotiated_w : null;
  const max = port && port.offers_w != null ? port.offers_w : d.offered_w != null ? d.offered_w : neg;
  const w = direct != null ? direct : neg;
  if (w == null) return null;
  return { w, max, sub: max != null ? `of ${watts(max)}` : "", frac: max ? Math.min(1, w / max) : 1 };
}
const chipOf = (d) => {
  if (d.guessed) return null;                            // a hint has not identified itself yet, so we cannot say
  if (/apple/i.test(d.vendor || "")) return null;      // iOS has no USB-debugging concept
  if (d.battery) return null;                           // already have the reading
  return (d.kind === "phone" || d.kind === "headset") ? "Needs USB debugging" : null;
};

// --- node builders: structured props, children kept for flattening ---
const node = (props, children) => ({ type: "node", props, children: (children || []).filter(Boolean) });

// Bluetooth vendor IDs → manufacturer name (macOS doesn't give a vendor string).
const BT_VENDORS = { "0x004c": "Apple", "0x05ac": "Apple" };
// Formal identity: manufacturer + model, de-duplicated when the model already names the maker.
function cleanVendor(vendor) {
  return (vendor || "")
    .replace(/\b(inc|incorporated|corp|corporation|company|co|ltd|limited|limit|gmbh|llc|technology|technologies|electronics|innovations|international)\b\.?/gi, "")
    .replace(/[.,]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function formalName(vendor, model) {
  const v = cleanVendor(vendor), m = (model || "").trim();
  if (!v || !m) return m || v;
  return m.toLowerCase().startsWith(v.toLowerCase()) ? m : `${v} ${m}`;
}

// Max data rate a port can carry, from what it supports (bits/sec).
function maxBpsOfPort(p) {
  const t = (p && p.transports_supported) || [];
  if (t.includes("CIO") || t.includes("USB4")) return 40e9;
  if (t.includes("USB3")) return 10e9;
  if (t.includes("USB2")) return 480e6;
  return 0;
}
function bpsLabel(bps) {
  if (bps >= 1e9) return `${+(bps / 1e9).toFixed(bps % 1e9 ? 1 : 0)} Gb/s`;
  return `${Math.round(bps / 1e6)} Mb/s`;
}
// Which link is the limit, only when the evidence actually proves it.
// A device that has negotiated a faster link before is proof that today's link is the
// cable or port. Nothing else is provable: a USB 3 device on a USB 2 cable reports itself
// as USB 2, so the spec version cannot tell a slow device from a slow cable. When there is
// no proof we return null and the UI states the speed without a verdict.
function bottleneck(d, ceil) {
  const bps = d.link_bps || 0;
  if (!bps || !ceil) return null;
  if ((d.seen_max_bps || 0) > bps) return "port";
  return null;
}

function deviceRow(d, port, where, role, maxBps) {
  const ceil = maxBps != null ? maxBps : (port ? maxBpsOfPort(port) : 0);
  const speed = (d.link_bps > 0 && ceil > 0) ? { got: d.link_bps, max: ceil, why: bottleneck(d, ceil) } : null;
  // The network interfaces this device presents are its own children: the device is
  // what offers them, so they hang off its row instead of floating beside it.
  const ifaces = (d.interfaces || []).map((i) => netRow(i, ""));
  return node({
    icon: ICONS[d.kind] ? d.kind : "device",
    role: role || "twig",
    state: d.state,
    name: (d.guessed ? "Last seen here: " : "") + formalName(d.vendor, d.name || "Unnamed device"),
    chip: chipOf(d),
    detail: where || (d.note ? d.note : ""),
    link: d.note ? "No data link" : d.link || "",
    speed,
    power: powerOf(d, port),
    battery: batteryOf(d),
    raw: { device: d, where: where || "" },
  }, [
    ...(d.children || []).map((c) => deviceRow(c, null, "", "twig", d.link_bps || ceil)),
    ...ifaces,
  ]);
}

function macBat(b) {
  if (!b) return null;
  const label = { charging: "Charging", full: "Full", holding: "Holding level", draining: "Losing charge", on_battery: "On battery" }[b.state] || "";
  return { percent: b.percent, state: b.state, label };
}

function portIcon(kind) {
  const k = (kind || "").toLowerCase();
  if (k.startsWith("usb-c") || k.startsWith("thunderbolt")) return "socket";
  if (k.startsWith("magsafe")) return "wall";
  if (k.startsWith("hdmi")) return "display";
  if (k.startsWith("sd")) return "card";
  if (k.includes("headphone") || k.includes("audio") || k.includes("3.5")) return "headphones";
  return "socket";
}

// The characteristic of an empty port: its data capabilities (even when nothing is connected).
function portCaps(p) {
  const t = p.transports_supported || [];
  const out = [];
  if (t.includes("CIO")) out.push("Thunderbolt");
  if (t.includes("USB4")) out.push("USB4");
  if (t.includes("USB3")) out.push("USB 3");
  else if (t.includes("USB2")) out.push("USB 2");
  if (t.includes("DisplayPort")) out.push("DisplayPort");
  if (t.includes("SD")) out.push("SD card");
  return out;
}
function portNuance(p) {
  const k = (p.kind || "").toLowerCase();
  const caps = portCaps(p);
  const bits = [];
  if (k.includes("magsafe")) bits.push("Power only");
  else if (k.includes("usb-c") || k.includes("thunderbolt")) {
    bits.push(caps.length ? caps.join(", ") : "USB-C");
    if (p.offers_w) bits.push(`up to ${watts(p.offers_w)}`);
  } else if (k.includes("hdmi")) bits.push("Video output" + (caps.includes("DisplayPort") ? " (DisplayPort)" : ""));
  else if (k.includes("sd")) bits.push("SD card reader");
  else if (k.includes("headphone") || k.includes("audio") || k.includes("3.5")) bits.push("Analog audio");
  else bits.push(caps.length ? caps.join(", ") : "No data");
  return bits.join(" \u00b7 ");
}

function buildNested(snap) {
  const mac = snap.machine.battery;
  const counts = {};
  snap.ports.forEach((p) => (counts[p.kind] = (counts[p.kind] || 0) + 1));
  const label = (p) => (counts[p.kind] > 1 ? `${p.kind} ${p.number}` : p.kind);

  const feed = snap.ports.find((p) => p.power_in && p.devices.length);

  const macKids = () => {
    const kids = [];
    for (const p of snap.ports) {
      if (p === feed) continue;
      for (const d of p.devices) kids.push(deviceRow(d, p, `On ${label(p)}`, "limb"));
    }
    const empties = snap.ports.filter((p) => p !== feed && !p.devices.length);
    if (empties.length) {
      kids.push(node({
        icon: "socket", role: "limb", quiet: true, group: "unused",
        name: `Unused ports (${empties.length})`,
      }, empties.map((p) => node({
        icon: portIcon(p.kind), role: "twig", quiet: true,
        name: label(p), detail: portNuance(p),
      }))));
    }
    if (snap.disks && snap.disks.length) kids.push(buildStorage(snap.disks));
    if (snap.bluetooth && snap.bluetooth.length) {
      kids.push(node({ icon: "bluetooth", role: "limb", state: "none", name: "Bluetooth", detail: "Wireless", link: "Bluetooth" },
        snap.bluetooth.map((bt) => {
          const mfr = BT_VENDORS[(bt.vendor_id || "").toLowerCase()] || "";
          const top = formalName(mfr, bt.detail) || bt.name;
          const friendly = bt.name && bt.name !== top ? bt.name : "";
          return node({
          icon: ICONS[bt.kind] ? bt.kind : "device",
          role: "twig", state: "none",
          name: top,
          detail: friendly,
          link: "Bluetooth",
          battery: bt.percent != null ? { percent: bt.percent, label: "" } : null,
          raw: { device: { name: bt.detail || top, vendor: mfr, link: "Bluetooth", state: "none", detail: { friendly: bt.name, address: bt.address, product_id: bt.product_id, vendor_id: bt.vendor_id }, battery: bt.percent != null ? { percent: bt.percent } : null } },
          });
        })));
    }
    // The network is this Mac's own, so it hangs off the Mac, not off a table of its
    // own. Wi-Fi, wired Ethernet, VPNs and port-less interfaces stay as separate groups;
    // nothing here invents a port for one.
    if (snap.network && snap.network.groups) kids.push(...buildNetwork(snap.network));
    return kids;
  };

  const macNode = (via) => node({
    icon: "laptop", role: "trunk", state: mac ? mac.state : "powered",
    name: formalName("Apple", snap.machine.model_name || "Mac"),
    detail: snap.machine.name || (via ? `Plugged in at ${label(via)}` : ""),
    link: via ? "Thunderbolt" : "",
    power: via ? { w: via.power_in.watts, sub: "in", frac: 1, solid: true } : null,
    battery: macBat(mac),
    raw: { mac: { machine: snap.machine, battery: mac, charger: via ? { name: via.devices[0].name, watts: via.power_in.watts } : null } },
  }, macKids());

  if (!feed) return [macNode(null)];

  const source = feed.devices[0];
  const pathBps = maxBpsOfPort(feed);
  const sourceNode = node({
    icon: ICONS[source.kind] ? source.kind : "device", role: "trunk", state: supplierState(mac),
    name: formalName(source.vendor, source.name), detail: "Powers this Mac over one cable",
    link: source.link === "Thunderbolt" ? "Thunderbolt" : source.link || "",
    power: { w: feed.power_in.watts, sub: "to Mac", frac: 1, solid: true },
    battery: null,
    // The display is a device like any other, so its row opens its own detail panel.
    raw: { device: source, where: "" },
  }, [
    // What the display itself offers comes first, before the Mac it is powering: an
    // interface the display presents is the display's, not something behind it.
    ...(source.interfaces || []).map((i) => netRow(i, "")),
    macNode(feed),
    ...(source.children || []).map((c) => deviceRow(c, null, "On the display's rear port", "twig", pathBps)),
    ...feed.devices.slice(1).map((d) => deviceRow(d, null, "", "twig", pathBps)),
  ]);

  return [node({ icon: "wall", role: "trunk", state: "powered", quiet: true, name: "Wall outlet", detail: "Assumed. This Mac can't see power cords." }, [sourceNode])];
}

// Flatten the nested tree into rows carrying depth + tree-line guides.
const WEIGHT = { trunk: 3, limb: 2, twig: 1 };
function flatten(nodes, collapsed = new Set(["unused"])) {
  const rows = [];
  const walk = (n, depth, ancestors, isLast) => {
    const guides = [];
    for (let a = 1; a < depth; a++) guides.push({ kind: ancestors[a] ? "pass" : "blank" });
    if (depth >= 1) guides.push({ kind: isLast ? "last" : "mid", w: WEIGHT[n.props.role] || 1 });
    const g = n.props.group;
    const isCollapsed = !!g && collapsed.has(g);
    const kids = n.children || [];
    // Only a row with children can be opened or closed. A child that carries its group's
    // id so collapsing applies to it is not itself a group.
    rows.push({ ...n.props, depth, guides, collapsible: !!g && kids.length > 0, collapsed: isCollapsed });
    if (isCollapsed) return;
    kids.forEach((c, i) => walk(c, depth + 1, { ...ancestors, [depth]: !isLast }, i === kids.length - 1));
  };
  nodes.forEach((n, i) => walk(n, 0, {}, i === nodes.length - 1));
  return rows;
}


// ----- detail drawer -----
const kv = (label, value, opts = {}) => (value == null || value === "") ? null : ({ type: "pkv", props: { label, value: String(value), copy: !!opts.copy, colour: opts.colour, open: opts.open || null }, children: [] });
const section = (title, kvs) => { const c = kvs.filter(Boolean); return c.length ? { type: "psection", props: { title }, children: c } : null; };
const stateWord = { charging: "Charging", holding: "Holding", draining: "Draining", full: "Full", supplying: "Supplying", powered: "Powered", on_battery: "On battery" };
const colourOf = (st) => (st === "draining" ? "red" : st === "charging" || st === "full" ? "green" : null);

// What an Apple device says about itself, from its registry node and the per-device
// record macOS keeps under its ECID. The record is a connect history, so the one time it
// holds is labelled as the last connection, never as now.
function appleDetail(d) {
  const a = (d.detail || {}).apple;
  if (!a) return null;
  // The registry alone gives a USB version, which the Device section already implies.
  // Only a record matched to this device's own ECID has an identity worth its own section.
  if (!a.serial_number && !a.product_type) return null;
  const model = a.marketing_name || a.product_type;
  return section("Apple device", [
    kv("Model", model),
    kv("Identifier", a.marketing_name && a.product_type ? a.product_type : null, { copy: true }),
    kv("Device serial", a.serial_number, { copy: true }),
    kv("IMEI", a.imei, { copy: true }),
    kv("IMEI 2", a.imei2, { copy: true }),
    kv("MEID", a.meid, { copy: true }),
    kv("iOS version", a.firmware_version),
    kv("Build", a.build_version, { copy: true }),
    kv("Region", a.region_info),
    kv("Last connected", a.connected_at_ms != null ? new Date(a.connected_at_ms).toLocaleString() : null),
    kv("Times seen", a.use_count != null ? String(a.use_count) : null),
    kv("USB release", a.usb_release),
    kv("USB spec", a.usb_spec),
    kv("Configurations", a.configurations != null ? (a.configuration != null ? `${a.configuration} of ${a.configurations} in use` : String(a.configurations)) : null),
  ]);
}

// The network interfaces a device presents, as their own sections, so a phone's USB
// Ethernet gadgets are readable in its detail panel as well as its row.
function deviceNetDetail(d) {
  const list = d.interfaces || [];
  if (!list.length) return [];
  const secs = [];
  for (const i of list) {
    const l = netLink(i);
    secs.push(section(`Network \u00b7 ${i.iface}`, [
      kv("Interface", i.iface, { copy: true }),
      kv("Service", i.service),
      kv("Address", i.mac, { copy: true }),
      kv("IPv4", (i.ipv4 || []).join(", ") || null, { copy: true }),
      kv("IPv6", (i.ipv6 || []).join(", ") || null, { copy: true }),
      kv("Link", l.link),
      kv("Duplex", i.duplex ? `${i.duplex} duplex` : null),
      kv("Port can do", i.max_mbps ? bpsLabel(i.max_mbps * 1e6) : null),
      kv("Driver", i.driver),
      i.traffic && kv("Received", BYTE_RATE(i.traffic.rx_bps)),
      i.traffic && kv("Sent", BYTE_RATE(i.traffic.tx_bps)),
    ]));
  }
  return secs;
}

function deviceDetailBlocks(d, where, speed) {
  const det = d.detail || {};
  const b = d.battery;
  const sub = [where, d.link].filter(Boolean).join(" \u00b7 ");
  const status = b ? batteryOf(d).label : d.state === "supplying" ? "Supplying" : d.note ? "No data link" : "Wired";
  const secs = [
    section("Device", [
      kv("Model", d.name, { copy: true }),
      kv("Named", det.friendly),
      kv("Made by", d.vendor),
      kv("Serial", det.serial, { copy: true }),
      d.guessed
        ? kv("Last seen here", d.last_known_on_port ? d.last_known_on_port.name : null)
        : kv("USB ID", det.usb_id, { copy: true }),
      kv("Address", det.address, { copy: true }),
      kv("Firmware", det.firmware),
      d.guessed
        ? kv("Link speed", "Unknown until it identifies itself")
        // The row says the link this Mac negotiated; a USB function's own speed is only
        // the wire it runs on, and naming it here would contradict the row.
        : kv("Link speed", d.link_bps > 0 ? (det.speed || d.link) : d.link),
      d.link_bps === 0 && det.speed ? kv("USB function speed", det.speed) : null,
      kv("Fastest seen", d.seen_max_bps ? bpsLabel(d.seen_max_bps) : null),
    ]),
    appleDetail(d),
    section("Power", [
      kv("Port offers", d.offered_w != null ? watts(d.offered_w) : null),
      kv("Negotiated", b && b.negotiated_w != null ? watts(b.negotiated_w) : null),
      kv("Delivering", d.supplies_w != null ? `${watts(d.supplies_w)} \u2192 Mac` : null),
    ]),
    b && section("Battery", [
      kv("Level", `${b.percent}%${stateWord[d.state] ? " \u00b7 " + stateWord[d.state].toLowerCase() : ""}`, { colour: colourOf(d.state) }),
      kv("Charge rate", b.net_ma != null ? (b.net_ma >= 0 ? "+" : "\u2212") + amps(b.net_ma) : null),
      kv("Temperature", b.temp_c != null ? `${num(b.temp_c, 0)}\u00b0C` : null),
      kv("Charger seen as", b.weak ? "Weak for this device" : null),
    ]),
    det.storage && section("Storage", [
      kv("Mounted as", `${det.storage.volume || "Untitled"} \u00b7 drive`, det.storage.mount ? { open: det.storage.mount } : {}),
      kv("Capacity", det.storage.capacity, { copy: true }),
      kv("Used", det.storage.used, { copy: true }),
      kv("Free", det.storage.free, { copy: true }),
      kv("Format", det.storage.filesystem),
      kv("Mount point", det.storage.mount, { copy: true, open: det.storage.mount }),
      kv("Disk", det.storage.node, { copy: true }),
    ]),
    ...deviceNetDetail(d),
    chipOf(d) && { type: "pnote", props: { title: "USB debugging", text: "Port Map can read this device's battery and model over USB, but only after you turn on USB debugging. On an Android phone, enable Developer options and then USB debugging; on a Meta Quest, enable Developer Mode. Until then its details stay limited." }, children: [] },
    speed && speed.why && { type: "pnote", props: { title: "Link limit", text: `This device has negotiated ${bpsLabel(d.seen_max_bps)} before, but only got ${bpsLabel(d.link_bps)} here. That points at the cable or the port it is running through, not the device.` }, children: [] },
  ];
  return { type: "ppanel", props: { icon: ICONS[d.kind] ? d.kind : "device", name: d.name, sub, state: d.state, status, hasBattery: !!b }, children: secs.filter(Boolean) };
}

function macDetailBlocks(m) {
  const b = m.battery || {};
  const secs = [
    section("Health", [
      kv("Condition", b.condition),
      kv("Maximum capacity", b.health_pct != null ? `${b.health_pct}%` : null),
      kv("Cycle count", b.cycle_count),
      kv("Full charge", b.full_mah != null && b.design_mah != null ? `${b.full_mah.toLocaleString()} / ${b.design_mah.toLocaleString()} mAh` : null),
    ]),
    section("Now", [
      kv("Level", `${b.percent}% \u00b7 ${(stateWord[b.state] || "").toLowerCase()}`, { colour: colourOf(b.state) }),
      kv("Charger", m.charger ? `${m.charger.name}, ${watts(m.charger.watts)}` : (b.external ? "Plugged in" : "On battery")),
      kv("Temperature", b.temp_c != null ? `${num(b.temp_c, 0)}\u00b0C` : null),
    ]),
  ];
  return { type: "ppanel", props: { icon: "laptop", name: m.machine.name || "This Mac", sub: "Internal battery", state: b.state, status: stateWord[b.state] || "", hasBattery: true }, children: secs.filter(Boolean) };
}

// ----- network: interfaces, their link state, observed traffic and known peers -----
// A network row is NOT a USB row. Its link state (up/down, default route) is kept apart from
// the USB link speed of the device it may run through, and traffic is bytes actually moved,
// never a speed test. A port tie comes from USB ancestry, never from an interface number.
const BYTE_RATE = (Bps) => {
  if (Bps == null) return null;
  if (Bps < 1024) return `${Math.round(Bps)} B/s`;
  if (Bps < 1024 * 1024) return `${num(Bps / 1024, 1)} kB/s`;
  return `${num(Bps / (1024 * 1024), Bps < 10 * 1024 * 1024 ? 1 : 0)} MB/s`;
};

// The link column for an interface: what it negotiated, against the most the port can do.
// A Wi-Fi association rate is not measured against a known maximum, so it carries no bar.
function netLink(i) {
  const w = i.wifi;
  if (w) {
    return {
      link: `${w.rate_mbps} Mb/s`,
      speed: null,
      lsub: [w.band, w.channel ? `ch ${w.channel}` : ""].filter(Boolean).join(" \u00b7 "),
    };
  }
  if (i.negotiated_mbps) {
    return {
      link: `${i.negotiated_mbps} Mb/s`,
      speed: null,
      lsub: [i.duplex === "full" ? "full duplex" : i.duplex === "half" ? "half duplex" : "", i.max_mbps ? `up to ${bpsLabel(i.max_mbps * 1e6)}` : ""].filter(Boolean).join(" \u00b7 "),
    };
  }
  if (i.carrier) {
    return {
      link: "Link up",
      speed: null,
      lsub: i.max_mbps ? `up to ${bpsLabel(i.max_mbps * 1e6)}` : "",
    };
  }
  if (i.state === "down") {
    return { link: "Link down", speed: null, lsub: i.max_mbps ? `up to ${bpsLabel(i.max_mbps * 1e6)}` : "" };
  }
  return { link: "", speed: null, lsub: "" };
}

function netRow(i, where) {
  const l = netLink(i);
  const isWifi = i.kind === "wifi" || !!i.wifi;
  const ssid = (i.wifi && i.wifi.ssid) || i.sub || "";
  const up = i.state === "active" || i.connected;
  // An interface drawn under the device that presents it is named after the device
  // again otherwise, which says nothing. Its own link is what it has to offer, so the
  // row says Ethernet for a wired one and what it is for the rest. A Wi-Fi row that is
  // the Mac's own radio is named by the network it joined, since that is what a person
  // looks for; the band and channel live beside the link speed.
  const own = i.attached
    ? (i.kind === "ethernet" ? "Ethernet" : isWifi ? "Wi-Fi" : i.name)
    : (isWifi && ssid ? ssid : i.name);
  // The BSD name belongs on the row that has no other identifier of its own; under a
  // device it is the one thing that names the interface, so it stays in the detail. A
  // Wi-Fi row that took the network as its name drops it from the detail.
  const detailParts = i.attached
    ? [i.iface, (i.ipv4 || [])[0], i.sub]
    : [isWifi && ssid ? null : i.sub, (i.ipv4 || [])[0], i.iface && i.iface !== own ? i.iface : null];
  const detail = detailParts.filter(Boolean).filter((p, n, a) => a.indexOf(p) === n).join(" \u00b7 ");
  return node({
    icon: i.icon || "ethernet",
    role: i.role || "twig",
    quiet: !!i.quiet,
    group: i.group,
    name: own,
    detail,
    link: l.link,
    speed: l.speed,
    lsub: l.lsub,
    // Traffic goes in the Power column and the state word in the Battery column, so a
    // network row is the same four-column row a device is.
    traffic: i.traffic ? { rx: BYTE_RATE(i.traffic.rx_bps), tx: BYTE_RATE(i.traffic.tx_bps) } : null,
    state: up ? "on" : "none",
    stateWord: i.state_word || "",
    chip: i.peers ? `${i.peers} known peer${i.peers === 1 ? "" : "s"}` : "",
    raw: { net: i, where: where || "" },
  });
}

// An interface that holds no address and has moved no traffic tells a person nothing:
// it is a leftover the system keeps, not a link this Mac is using. Zero traffic is a
// reading; counters macOS did not report are not the same as silence, so those stay.
function netWorthShowing(i) {
  // An interface the app draws under the device that presents it is not drawn again here.
  if (i.attached) return false;
  if ((i.ipv4 || []).length || (i.ipv6 || []).length) return true;
  if (i.wifi) return true;
  const t = i.traffic;
  if (!t) return true;
  return (t.rx_bps || 0) > 0 || (t.tx_bps || 0) > 0;
}

// Bytes to a decimal size the way diskutil counts (1 TB = 1e12 bytes), trimmed.
function fmtSize(bytes) {
  const b = bytes || 0;
  const trim = (n) => (n >= 100 ? Math.round(n) : n.toFixed(n >= 10 ? 0 : 1)).toString().replace(/\.0$/, "");
  if (b >= 1e12) return `${trim(b / 1e12)} TB`;
  if (b >= 1e9) return `${trim(b / 1e9)} GB`;
  if (b >= 1e6) return `${trim(b / 1e6)} MB`;
  return `${b} B`;
}

function diskDetail(d) {
  const parts = [];
  parts.push(d.internal ? "Internal" : "External");
  if (d.solid_state) parts.push("SSD");
  // Show the hardware model only when the row is named after a volume, not the model.
  if (d.model && d.name !== d.model) parts.push(d.model);
  return parts.join(" \u00b7 ");
}

// The Mac's real physical disks, as one group under the Mac. The heading carries the
// combined capacity; each disk is a row whose value column is its own capacity. Only
// real whole disks reach here — the scan drops synthesized APFS containers.
function buildStorage(disks) {
  const total = disks.reduce((s, d) => s + (d.size || 0), 0);
  return node({
    icon: "storage", role: "limb", state: "none", group: "storage",
    name: "Storage", detail: `${disks.length} ${disks.length === 1 ? "disk" : "disks"}`,
    value: fmtSize(total),
  }, disks.map((d) => node({
    icon: "storage", role: "twig", state: "none",
    name: d.name || d.model || d.node,
    detail: diskDetail(d),
    link: d.bus || "",
    value: fmtSize(d.size),
    raw: { disk: d },
  })));
}

// What one disk shows in the detail drawer.
function diskDetailBlocks(d) {
  return {
    type: "ppanel",
    props: { icon: "storage", name: d.name || d.model || d.node, sub: diskDetail(d) },
    children: [section("Disk", [
      kv("Capacity", fmtSize(d.size), { copy: true }),
      kv("Media", d.model, { copy: true }),
      kv("Location", d.internal ? "Internal" : "External"),
      kv("Bus", d.bus),
      kv("Type", d.solid_state ? "Solid state" : "Rotational"),
      kv("Device", `/dev/${d.node}`, { copy: true }),
    ])].filter(Boolean),
  };
}

// What macOS knows about the network, as rows. Wi-Fi, wired Ethernet, VPNs and
// port-less interfaces are kept as separate groups, and nothing here invents a port.
function buildNetwork(net) {
  if (!net || !net.groups) return [];
  const out = [];
  const make = (g) => {
    const shown = (g.interfaces || []).filter(netWorthShowing);
    const all = shown.map((i) => netRow(i, g.title || ""));
    if (!all.length) return;
    // A group heading is muted only when nothing in it is live. Wi-Fi and VPNs that
    // carry an active connection read as plainly as the device groups above them.
    const live = shown.some((i) => i.state === "active" || i.connected);
    out.push(node({
      icon: g.icon || "ethernet", role: "limb", state: live ? "on" : "none", quiet: !live,
      group: g.group, name: g.title, detail: g.sub || "",
      link: g.link || "",
    }, all));
  };
  net.groups.forEach(make);
  return out;
}

function netTableFor(snap, { collapsed = new Set(["netother", "netabsent"]) } = {}) {
  const rows = flatten(buildNetwork(snap.network), collapsed);
  return { type: "nettable", children: rows.map((r) => ({ type: "netrow", props: r, children: [] })) };
}

// A network interface's own detail: what macOS reports about it, and how the numbers
// were obtained. Peers are addresses macOS already holds; they are not proof of reach.
function netDetailBlocks(i, where) {
  const w = i.wifi || {};
  // A row whose name is its own BSD name would otherwise say that name twice.
  // A part that only repeats the row's own name is not worth saying again.
  const sub = [where, i.iface].filter((p) => p && p !== i.name).join(" \u00b7 ");
  // The same word the row shows. Only when macOS gave none does the detail work it out
  // from the state the collector recorded.
  const status = i.state_word || (i.state === "none" ? "No interface"
    : i.connected === false || i.state === "down" ? "Link down"
    : i.state === "active" || i.connected ? "Link up" : "No interface");
  const secs = [
    section("Network", [
      kv("BSD name", i.iface, { copy: true }),
      kv("Service", i.service),
      kv("Address", i.mac ? i.mac : null, { copy: true }),
      kv("IPv4", (i.ipv4 || []).join(", ") || null, { copy: true }),
      kv("IPv6", (i.ipv6 || []).join(", ") || null, { copy: true }),
      kv("Runs through", i.runs_through),
      // What a bridge carries, or which bridge a virtual member is under. A VPN's sub is
      // its own tunnel name, which the BSD name above already says; Wi-Fi's is the
      // network it joined, which has a section of its own.
      kv("Attached to", i.kind !== "wifi" && i.sub && i.sub !== i.iface ? i.sub : null),
      // macOS only hands its neighbour table to a process it trusts. Saying the count
      // is missing is not the same as saying there are no peers.
      kv("Known peers", i.peers != null ? String(i.peers) : "Not reported to this app"),
    ]),
    w.ssid && section("Wi-Fi", [
      kv("Network", w.ssid, { copy: true }),
      kv("Band", w.band ? [w.band, w.channel ? `channel ${w.channel}` : ""].filter(Boolean).join(" \u00b7 ") : null),
      kv("Security", w.security),
      kv("Signal", w.signal_dbm != null ? `${w.signal_dbm} dBm` : null),
    ]),
    i.kind === "ethernet" && section("Link", [
      kv("Link state", i.carrier ? "Carrier present" : "No carrier"),
      kv("Negotiated", i.negotiated_mbps ? `${i.negotiated_mbps} Mb/s${i.duplex ? ` \u00b7 ${i.duplex} duplex` : ""}` : "Not reported"),
      kv("Port can do", i.max_mbps ? bpsLabel(i.max_mbps * 1e6) : null),
      kv("Driver", i.driver),
    ]),
    i.traffic && section("Traffic observed", [
      kv("Received", BYTE_RATE(i.traffic.rx_bps)),
      kv("Sent", BYTE_RATE(i.traffic.tx_bps)),
    ]),
    i.peers != null && { type: "pnote", props: { title: "Peers", text: `${i.peers} address${i.peers === 1 ? " is" : "es are"} in macOS's neighbour table on this interface. That is what macOS already knows; it does not mean any of them answered.` }, children: [] },
  ];
  // The drawer says the same name the row does. Under a device that name is what the
  // interface is; the device it belongs to goes in the sub line.
  const title = i.attached ? (i.kind === "ethernet" ? "Ethernet" : i.name) : i.name;
  const subt = i.attached ? [i.name, i.iface].filter(Boolean).join(" \u00b7 ") : sub;
  return { type: "ppanel", props: { icon: i.icon || "ethernet", name: title, sub: subt, state: i.state === "active" || i.connected ? "on" : "none", status, hasBattery: false }, children: secs.filter(Boolean) };
}

// Everything the app and the studio adapter both need.
export {
  ICONS, svg, num, watts, amps, supplierState, batteryOf, powerOf, chipOf, node,
  cleanVendor, formalName, maxBpsOfPort, bpsLabel, bottleneck, deviceRow, macBat,
  portIcon, portCaps, portNuance, buildNested, WEIGHT, flatten,
  kv, section, stateWord, colourOf, deviceDetailBlocks, macDetailBlocks,
  BYTE_RATE, netLink, buildNetwork, netTableFor, netDetailBlocks,
  fmtSize, buildStorage, diskDetailBlocks,
};

// The whole screen as one tree: a table of flattened rows. Both the app and the
// designkit studio call this, so they cannot drift.
function tableFor(snap, { collapsed = new Set(["unused"]) } = {}) {
  const rows = flatten(buildNested(snap), collapsed);
  if (snap.unplaced && snap.unplaced.length) rows.push(...flatten(snap.unplaced.map((d) => deviceRow(d, null, "Connected, port unknown")), collapsed));
  return { type: "ptable", children: rows.map((r) => ({ type: "prow", props: r, children: [] })) };
}
export { tableFor };

// Saved devices: everything with findings recorded, plugged in or not, grouped by type.
// It is a node tree like the main table, so the app and the designkit studio draw the
// same panel. Each device is the same `prow` the table uses; the link count sits in the
// Battery column as a plain value, and clicking opens the saved-device drawer.
const KIND_LABELS = {
  display: "Displays", audio: "Audio", midi: "MIDI", interface: "Audio interfaces",
  headphones: "Headphones", airpods: "AirPods", network: "Network", storage: "Storage",
  hub: "Hubs & docks", dock: "Hubs & docks", keyboard: "Keyboards", mouse: "Mice",
  camera: "Cameras", phone: "Phones", headset: "Headsets", charger: "Chargers",
  card: "Card readers", cardreader: "Card readers", device: "Devices", other: "Other",
};
function kindLabel(k) { return KIND_LABELS[k] || (k ? k[0].toUpperCase() + k.slice(1) : "Other"); }

function savedRow(d) {
  const links = ((d.findings && d.findings.current) || []).filter((e) => /^https?:\/\//.test(e.value)).length;
  return {
    type: "prow",
    props: {
      name: d.name || d.key,
      icon: ICONS[d.kind] ? d.kind : "device",
      value: links ? `${links} link${links === 1 ? "" : "s"}` : null,
      state: "none",
      raw: { saved: d },
    },
    children: [],
  };
}

function savedPanel(list) {
  if (!list || !list.length) return null;
  const byKind = new Map();
  for (const d of list) {
    const k = d.kind || "other";
    if (!byKind.has(k)) byKind.set(k, []);
    byKind.get(k).push(d);
  }
  const groups = [...byKind].sort((a, b) => kindLabel(a[0]).localeCompare(kindLabel(b[0])));
  const children = [];
  for (const [kind, devs] of groups) {
    children.push({ type: "pkind", props: { label: kindLabel(kind) }, children: [] });
    for (const d of devs.sort((a, b) => (a.name || "").localeCompare(b.name || ""))) {
      children.push(savedRow(d));
    }
  }
  return { type: "ptable", props: { plain: true }, children };
}
export { KIND_LABELS, kindLabel, savedPanel };
