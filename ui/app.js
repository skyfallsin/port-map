import { renderNode } from "./vendor/render-dom.mjs";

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
  device: '<rect x="8" y="3" width="8" height="12" rx="1.5"/><path d="M10.5 7h.01M13.5 7h.01M12 15v6"/>',
};
const svg = (i) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="miter" aria-hidden="true">${i}</svg>`;
function setIcon(badge, kind) {
  badge.innerHTML = svg(ICONS[kind] || ICONS.device);
}
const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };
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
  return node({
    icon: ICONS[d.kind] ? d.kind : "device",
    role: role || "twig",
    state: d.state,
    name: (d.guessed ? "Probably " : "") + formalName(d.vendor, d.name || "Unnamed device"),
    chip: chipOf(d),
    detail: where || (d.note ? d.note : ""),
    link: d.note ? "No data link" : d.link || "",
    speed,
    power: powerOf(d, port),
    battery: batteryOf(d),
    raw: { device: d, where: where || "" },
  }, (d.children || []).map((c) => deviceRow(c, null, "", "twig", d.link_bps || ceil)));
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
  }, [macNode(feed), ...(source.children || []).map((c) => deviceRow(c, null, "On the display's rear port", "twig", pathBps)), ...feed.devices.slice(1).map((d) => deviceRow(d, null, "", "twig", pathBps))]);

  return [node({ icon: "wall", role: "trunk", state: "powered", quiet: true, name: "Wall outlet", detail: "Assumed. This Mac can't see power cords." }, [sourceNode])];
}

// Flatten the nested tree into rows carrying depth + tree-line guides.
const WEIGHT = { trunk: 3, limb: 2, twig: 1 };
function flatten(nodes) {
  const rows = [];
  const walk = (n, depth, ancestors, isLast) => {
    const guides = [];
    for (let a = 1; a < depth; a++) guides.push({ kind: ancestors[a] ? "pass" : "blank" });
    if (depth >= 1) guides.push({ kind: isLast ? "last" : "mid", w: WEIGHT[n.props.role] || 1 });
    const g = n.props.group;
    const isCollapsed = !!g && collapsed.has(g);
    rows.push({ ...n.props, depth, guides, collapsible: !!g, collapsed: isCollapsed });
    if (isCollapsed) return;
    const kids = n.children || [];
    kids.forEach((c, i) => walk(c, depth + 1, { ...ancestors, [depth]: !isLast }, i === kids.length - 1));
  };
  nodes.forEach((n, i) => walk(n, 0, {}, i === nodes.length - 1));
  return rows;
}

// --- adapters: the engine calls these to draw the table ---
function cellPower(p) {
  const c = el("div", "cell power");
  if (!p) return c;
  c.append(el("span", "pw", watts(p.w != null ? p.w : 0)));
  if (p.sub) c.append(el("span", "psub", p.sub));
  const m = el("div", `pmeter${p.solid ? " solid" : ""}`); const f = el("span"); f.style.width = `${Math.round((p.frac || 0) * 100)}%`; m.append(f); c.append(m);
  return c;
}
function cellBattery(b) {
  const c = el("div", "cell battery");
  if (!b) return c;
  if (b.muted) { c.append(el("span", "bmuted", b.label)); return c; }
  c.append(el("span", "swatch")); c.append(el("span", "pct", `${b.percent}%`)); c.append(el("span", "blabel", b.label));
  return c;
}
function cellLink(r) {
  const c = el("div", "cell link");
  if (!r.link && !r.speed) return c;
  if (r.link) c.append(el("span", "lk", r.link));
  if (r.speed) {
    c.append(el("span", "lsub", `of ${bpsLabel(r.speed.max)}`));
    const m = el("div", "lmeter"); const f = el("span");
    const frac = Math.min(1, r.speed.got / r.speed.max);
    f.style.width = `${Math.round(frac * 100)}%`;
    if (r.speed.why) {
      const who = "limited by the cable or port";
      m.title = `${bpsLabel(r.speed.got)} of ${bpsLabel(r.speed.max)} \u2014 ${who}`;
      m.classList.add("capped");
    }
    m.append(f); c.append(m);
  }
  return c;
}
function rowEl(r) {
  const row = el("div", `prow ${r.state || "none"}${r.quiet ? " quiet" : ""}`);
  if (r.depth != null) row.dataset.depth = r.depth;
  const dev = el("div", "cell device");
  for (const g of r.guides || []) {
    if (g.kind === "blank") { dev.append(el("span", "guide")); continue; }
    const s = el("span", `guide ${g.kind}${g.w ? " w" + g.w : ""}`);
    if (g.kind === "pass" || g.kind === "mid") s.append(el("i", "cont"));
    dev.append(s);
  }
  const badge = el("span", "badge"); setIcon(badge, r.icon); dev.append(badge);
  const txt = el("div", "dtext");
  const nameRow = el("div", "nameRow");
  nameRow.append(el("span", "name", r.name)); if (r.chip) nameRow.append(el("span", "chip", r.chip)); txt.append(nameRow);
  if (r.detail) txt.append(el("div", "detail", r.detail));
  dev.append(txt);
  const batteryCell = cellBattery(r.battery);
  if (r.collapsible) {
    batteryCell.classList.add("endcaret");
    batteryCell.append(el("span", `caret ${r.collapsed ? "closed" : "open"}`, r.collapsed ? "\u25b8" : "\u25be"));
  }
  row.append(dev, cellLink(r), cellPower(r.power), batteryCell);
  if (r.collapsible) { row.classList.add("clickable"); row.addEventListener("click", () => toggleGroup(r.group)); }
  else if (r.raw && (r.raw.device || r.raw.mac)) { row.classList.add("clickable"); row.addEventListener("click", () => openDrawer(r)); }
  return row;
}
const header = () => { const h = el("div", "prow head"); ["Device", "Link", "Power", "Battery"].forEach((t) => h.append(el("div", "cell", t))); return h; };

const adapter = {
  ptable: (p, kids) => { const t = el("div", "ptable"); t.append(header(), ...kids); return t; },
  prow: (p) => rowEl(p),
  ppanel: (p, kids) => {
    const w = el("div", "panel");
    const head = el("div", "panel-head");
    const badge = el("span", "badge"); setIcon(badge, p.icon); head.append(badge);
    const t = el("div", "panel-title");
    t.append(el("div", "name", p.name));
    if (p.sub) t.append(el("div", "detail", p.sub));
    head.append(t);
    if (p.status) {
      const plain = !p.hasBattery;
      const pill = el("span", `pill ${plain ? "plain" : p.state || "none"}`);
      if (!plain) pill.append(el("span", "swatch"));
      pill.append(el("span", null, p.status));
      head.append(pill);
    }
    const x = el("button", "panel-x", "\u00d7"); x.type = "button"; x.setAttribute("aria-label", "Close");
    x.addEventListener("click", closeDrawer);
    head.append(x);
    w.append(head, ...kids);
    return w;
  },
  psection: (p, kids) => { const s = el("section", "panel-sec"); s.append(el("h3", null, p.title), ...kids); return s; },
  pnote: (p) => { const s = el("section", "panel-sec"); if (p.title) s.append(el("h3", null, p.title)); s.append(el("p", "pnote", p.text)); return s; },
  pkv: (p) => {
    const r = el("div", "kv");
    r.append(el("span", "kv-label", p.label));
    const right = el("div", "kv-right");
    if (p.copy) {
      const btn = el("button", "kv-copy", "Copy"); btn.type = "button";
      btn.addEventListener("click", (e) => { e.stopPropagation(); navigator.clipboard.writeText(String(p.value)).then(() => { btn.textContent = "Copied"; setTimeout(() => (btn.textContent = "Copy"), 1200); }); });
      right.append(btn);
    }
    right.append(el("span", `kv-value${p.colour ? " c-" + p.colour : ""}`, p.value));
    if (p.open) {
      const link = el("button", "kv-open", "Open"); link.type = "button"; link.title = `Open ${p.open} in Finder`;
      link.addEventListener("click", (e) => { e.stopPropagation(); if (window.__TAURI__) window.__TAURI__.core.invoke("reveal", { path: p.open }).catch(() => {}); });
      right.append(link);
    }
    r.append(right);
    return r;
  },
};

// ----- detail drawer -----
const kv = (label, value, opts = {}) => (value == null || value === "") ? null : ({ type: "pkv", props: { label, value: String(value), copy: !!opts.copy, colour: opts.colour, open: opts.open || null }, children: [] });
const section = (title, kvs) => { const c = kvs.filter(Boolean); return c.length ? { type: "psection", props: { title }, children: c } : null; };
const stateWord = { charging: "Charging", holding: "Holding", draining: "Draining", full: "Full", supplying: "Supplying", powered: "Powered", on_battery: "On battery" };
const colourOf = (st) => (st === "draining" ? "red" : st === "charging" || st === "full" ? "green" : null);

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
      kv("USB ID", det.usb_id, { copy: true }),
      kv("Address", det.address, { copy: true }),
      kv("Firmware", det.firmware),
      kv("Link speed", det.speed || d.link),
      kv("Fastest seen", d.seen_max_bps ? bpsLabel(d.seen_max_bps) : null),
    ]),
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

function openDrawer(r) {
  const block = r.raw.mac ? macDetailBlocks(r.raw.mac) : deviceDetailBlocks(r.raw.device, r.raw.where, r.speed);
  const body = document.querySelector("#drawer .drawer-body");
  body.replaceChildren(renderNode(block, adapter, { data: {} }));
  document.getElementById("drawer").hidden = false;
  document.getElementById("scrim").hidden = false;
}
function closeDrawer() {
  document.getElementById("drawer").hidden = true;
  document.getElementById("scrim").hidden = true;
}

const collapsed = new Set(["unused"]);
if (new URLSearchParams(location.search).has("expand")) collapsed.clear();
let lastSnap = null;
function toggleGroup(id) {
  if (collapsed.has(id)) collapsed.delete(id); else collapsed.add(id);
  if (lastSnap) render(lastSnap);
}

function render(snap) {
  lastSnap = snap;
  document.getElementById("sample-note").hidden = !snap.demo;
  const rows = flatten(buildNested(snap));
  if (snap.unplaced && snap.unplaced.length) rows.push(...flatten(snap.unplaced.map((d) => deviceRow(d, null, "Connected, port unknown"))));
  const table = { type: "ptable", children: rows.map((r) => ({ type: "prow", props: r, children: [] })) };
  document.getElementById("app").replaceChildren(renderNode(table, adapter, { data: {} }));
  const q = new URLSearchParams(location.search);
  if (q.has("drawer") && !window.__drawn) {
    window.__drawn = true;
    const want = q.get("drawer").toLowerCase();
    const row = rows.find((r) => (r.name || "").toLowerCase().includes(want));
    if (row) openDrawer(row);
  }
}

async function read() {
  if (window.__TAURI__) return window.__TAURI__.core.invoke("snapshot");
  const res = await fetch("sample.json");
  return res.json();
}

let lastGood = 0;
async function tick() {
  const error = document.getElementById("error");
  try { render(await read()); lastGood = Date.now(); error.hidden = true; }
  catch (e) { error.textContent = `Could not read the ports: ${e}. Trying again.`; error.hidden = false; }
}
setInterval(() => {
  if (!lastGood) return;
  const s = Math.round((Date.now() - lastGood) / 1000);
  document.getElementById("updated").textContent = s < 3 ? "Updated just now." : `Updated ${s} seconds ago.`;
}, 1000);
tick();
setInterval(tick, 4000);

document.getElementById("scrim").addEventListener("click", closeDrawer);
document.addEventListener("keydown", (e) => { if (e.key === "Escape") closeDrawer(); });

// ----- One AI-agents button: status + a menu of agent actions -----
const mcpBtn = document.getElementById("mcp-toggle");
const mcpCopy = document.getElementById("agent-copy");
const agentBtn = document.getElementById("agent-btn");
const agentMenu = document.getElementById("agent-menu");
const agentHint = document.getElementById("agent-hint");
const skillBtn = document.getElementById("skill-btn");
let hintTimer = null;

function hint(text) {
  if (!text) { agentHint.hidden = true; agentHint.textContent = ""; return; }
  agentHint.textContent = text;
  agentHint.hidden = false;
  clearTimeout(hintTimer);
  hintTimer = setTimeout(() => hint(null), 4000);
}

function openMenu(open) {
  agentMenu.hidden = !open;
  agentBtn.setAttribute("aria-expanded", String(open));
}

agentBtn.addEventListener("click", (e) => {
  e.stopPropagation();
  openMenu(agentMenu.hidden);
});
document.addEventListener("click", () => openMenu(false));
agentMenu.addEventListener("click", (e) => e.stopPropagation());
document.addEventListener("keydown", (e) => { if (e.key === "Escape") openMenu(false); });

function paintMcp(state) {
  const on = !!state.enabled;
  agentBtn.setAttribute("aria-checked", String(on));
  agentBtn.querySelector(".mcp-label").textContent = on ? "AI Agents can connect" : "AI Agents can't connect";
  mcpBtn.textContent = on ? "Disconnect agents" : "Connect agents";
}

async function refreshMcp() {
  if (!window.__TAURI__) return; // plain browser preview: no switch
  try { paintMcp(await window.__TAURI__.core.invoke("mcp_state")); } catch {}
}

mcpBtn.addEventListener("click", async () => {
  openMenu(false);
  if (!window.__TAURI__) return;
  const next = agentBtn.getAttribute("aria-checked") !== "true";
  try {
    paintMcp(await window.__TAURI__.core.invoke("mcp_set", { on: next }));
    hint(next ? "AI agents can connect now." : "AI agents can no longer connect.");
  } catch {}
});

mcpCopy.addEventListener("click", async () => {
  openMenu(false);
  let text;
  if (window.__TAURI__) {
    try { text = await window.__TAURI__.core.invoke("mcp_prompt"); } catch {}
  }
  if (!text) {
    // Browser preview: build the prompt here from the binary path.
    text = `Port Map is a macOS app on this machine that reads the Mac's physical ports, the USB devices on each, their negotiated link speeds, and how each is powered. It exposes that as a read-only MCP server over stdio.\n\nAdd it to your MCP servers as a stdio server named "port-map":\n\n  command: ~/.local/bin/port-map\n  args:    --mcp\n\nIn Pi that is:\n\n  pi mcp add port-map -- ~/.local/bin/port-map --mcp\n\nIt offers three read-only tools: portmap_snapshot, portmap_ports and portmap_devices. Once added, call portmap_snapshot to confirm it works.`;
  }
  try {
    await navigator.clipboard.writeText(text);
    hint("Prompt copied. Paste it to your agent.");
  } catch {}
});

// ----- Install-for-agent skill stubs (the way Rex onboards an agent) -----
function paintSkill(state) {
  const items = (state && state.items) || [];
  const here = items.filter((i) => i.state !== "not_installed");
  const installed = here.length > 0 && here.every((i) => i.state === "current" || i.state === "installed");
  skillBtn.textContent = installed ? "Skill installed" : "Install skill";
  skillBtn.dataset.installed = installed ? "true" : "false";
}

async function refreshSkill() {
  if (!window.__TAURI__) return;
  try { paintSkill(await window.__TAURI__.core.invoke("skill_state")); } catch {}
}

skillBtn.addEventListener("click", async () => {
  openMenu(false);
  if (!window.__TAURI__) return;
  const on = skillBtn.dataset.installed === "true";
  try {
    if (on) {
      await window.__TAURI__.core.invoke("skill_remove");
      paintSkill({ items: [] });
      hint("Skill removed.");
    } else {
      const res = await window.__TAURI__.core.invoke("skill_install");
      paintSkill(res);
      hint("Installed. Your agent will find Port Map.");
      setTimeout(() => refreshSkill(), 2400);
    }
  } catch {}
});

refreshMcp();
refreshSkill();
setInterval(refreshMcp, 4000);
