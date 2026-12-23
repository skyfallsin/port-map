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
  audio: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="14" width="4" height="6" rx="1.5"/><rect x="17" y="14" width="4" height="6" rx="1.5"/>',
  laptop: '<rect x="5" y="5" width="14" height="10" rx="1.5"/><path d="M2.5 18.5h19"/>',
  wall: '<rect x="4" y="4" width="16" height="16" rx="3"/><path d="M9.5 9.5v3M14.5 9.5v3M12 15.5v1"/>',
  socket: '<rect x="3" y="8.5" width="18" height="7" rx="3.5"/><path d="M8 12h8"/>',
  unknown: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9.3 9.2a2.7 2.7 0 0 1 5.1 1.2c0 1.8-2.4 2.1-2.4 3.6M12 16.5h.01"/>',
  device: '<rect x="8" y="3" width="8" height="12" rx="1.5"/><path d="M10.5 7h.01M13.5 7h.01M12 15v6"/>',
};
const svg = (i) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${i}</svg>`;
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
    return { muted: true, label: d.note || d.guessed ? "Can't read battery" : "No battery" };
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
const chipOf = (d) => (d.kind === "phone" || d.kind === "headset") ? "Needs USB debugging" : null;

// --- node builders: structured props, children kept for flattening ---
const node = (props, children) => ({ type: "node", props, children: (children || []).filter(Boolean) });

function deviceRow(d, port, where, role) {
  return node({
    icon: ICONS[d.kind] ? d.kind : "device",
    role: role || "twig",
    state: d.state,
    name: (d.guessed ? "Probably " : "") + (d.name || "Unnamed device"),
    chip: chipOf(d),
    detail: where || (d.note ? d.note : ""),
    link: d.note ? "No data link" : d.link || "",
    power: powerOf(d, port),
    battery: batteryOf(d),
  }, (d.children || []).map((c) => deviceRow(c, null, "", "twig")));
}

function macBat(b) {
  if (!b) return null;
  const label = { charging: "Charging", full: "Full", holding: "Holding level", draining: "Losing charge", on_battery: "On battery" }[b.state] || "";
  return { percent: b.percent, state: b.state, label };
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
    const empties = snap.ports.filter((p) => p !== feed && !p.devices.length).map(label);
    if (empties.length) kids.push(node({ icon: "socket", role: "limb", quiet: true, name: empties.join(", "), detail: "Nothing plugged in", battery: { muted: true, label: "Empty" } }));
    return kids;
  };

  const macNode = (via) => node({
    icon: "laptop", role: "trunk", state: mac ? mac.state : "powered",
    name: snap.machine.name || "This Mac",
    detail: via ? `Plugged in at ${label(via)}` : "",
    link: via ? "Thunderbolt" : "",
    power: via ? { w: via.power_in.watts, sub: "in", frac: 1, solid: true } : null,
    battery: macBat(mac),
  }, macKids());

  if (!feed) return [macNode(null)];

  const source = feed.devices[0];
  const sourceNode = node({
    icon: ICONS[source.kind] ? source.kind : "device", role: "trunk", state: supplierState(mac),
    name: source.name, detail: "Powers this Mac over one cable",
    link: source.link === "Thunderbolt" ? "Thunderbolt" : source.link || "",
    power: { w: feed.power_in.watts, sub: "to Mac", frac: 1, solid: true },
    battery: null,
  }, [macNode(feed), ...(source.children || []).map((c) => deviceRow(c, null, "On the display's rear port", "twig")), ...feed.devices.slice(1).map((d) => deviceRow(d, null, "", "twig"))]);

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
    rows.push({ ...n.props, depth, guides });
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
function rowEl(r) {
  const row = el("div", `prow ${r.state || "none"}${r.quiet ? " quiet" : ""}`);
  const dev = el("div", "cell device");
  for (const g of r.guides || []) {
    if (g.kind === "blank") { dev.append(el("span", "guide")); continue; }
    const s = el("span", `guide ${g.kind}${g.w ? " w" + g.w : ""}`);
    if (g.kind === "pass" || g.kind === "mid") s.append(el("i", "cont"));
    dev.append(s);
  }
  const badge = el("span", "badge"); badge.innerHTML = svg(ICONS[r.icon] || ICONS.device); dev.append(badge);
  const txt = el("div", "dtext");
  const nameRow = el("div", "nameRow"); nameRow.append(el("span", "name", r.name)); if (r.chip) nameRow.append(el("span", "chip", r.chip)); txt.append(nameRow);
  if (r.detail) txt.append(el("div", "detail", r.detail));
  dev.append(txt);
  row.append(dev, el("div", "cell link", r.link || ""), cellPower(r.power), cellBattery(r.battery));
  return row;
}
const header = () => { const h = el("div", "prow head"); ["Device", "Link", "Power", "Battery"].forEach((t) => h.append(el("div", "cell", t))); return h; };

const adapter = {
  ptable: (p, kids) => { const t = el("div", "ptable"); t.append(header(), ...kids); return t; },
  prow: (p) => rowEl(p),
};

function render(snap) {
  document.getElementById("sample-note").hidden = !snap.demo;
  const rows = flatten(buildNested(snap));
  if (snap.unplaced && snap.unplaced.length) rows.push(...flatten(snap.unplaced.map((d) => deviceRow(d, null, "Connected, port unknown"))));
  const table = { type: "ptable", children: rows.map((r) => ({ type: "prow", props: r, children: [] })) };
  document.getElementById("app").replaceChildren(renderNode(table, adapter, { data: {} }));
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
