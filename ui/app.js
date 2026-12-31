// Port Map's window wiring: read the snapshot, build the tree, draw it, handle clicks.
// The tree, its words and the drawing live in model.js and adapter.js, which the
// designkit studio imports too — so a screen built in the studio is this screen.
import { renderNode, adapter, hooks } from "./adapter.js";
import {
  num, watts, amps, supplierState, batteryOf, powerOf, chipOf, node, cleanVendor, formalName,
  maxBpsOfPort, bpsLabel, bottleneck, deviceRow, macBat, portIcon, portCaps, portNuance,
  buildNested, flatten, tableFor, deviceDetailBlocks, macDetailBlocks,
  netDetailBlocks, diskDetailBlocks,
} from "./model.js";

const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };

function openDrawer(r) {
  // A group row carries no detail of its own; only a row that is itself one thing opens
  // a panel. Clicking a group toggles it instead, so nothing here can throw on a row
  // that has nothing to describe.
  const raw = r.raw || {};
  const block = raw.net
    ? netDetailBlocks(raw.net, raw.where || "")
    : raw.disk ? diskDetailBlocks(raw.disk)
    : raw.mac ? macDetailBlocks(raw.mac)
    : raw.device ? deviceDetailBlocks(raw.device, raw.where, r.speed)
    : null;
  if (!block) return;
  const body = document.querySelector("#drawer .drawer-body");
  body.replaceChildren(renderNode(block, adapter, { data: {} }));
  if (raw.device) mountFindings(body, idParts(raw.device));
  document.getElementById("drawer").hidden = false;
  document.getElementById("scrim").hidden = false;
}

// Agent- and user-authored findings about a device, shown under the hardware detail and
// editable here. The hardware read never changes; these are a separate local note store
// keyed by the same device identity the MCP tools use. The panel only appears when the
// device has a stable identity to key against.
function idParts(device) {
  const d = device.detail || {};
  const a = d.apple || {};
  return { usb_id: d.usb_id || null, serial: d.serial || null, ecid: a.ecid || null };
}
function hasIdentity(p) { return !!(p.usb_id || p.ecid); }

// A stored device key ("usb:05ac:1114:SERIAL" or "ecid:...") back into the identity
// parts the findings commands take, so a saved device can be read, added to or cleared.
function partsFromKey(key) {
  if (typeof key === "string" && key.startsWith("usb:")) {
    const seg = key.slice(4).split(":");
    const usb_id = (seg[0] || "") + ":" + (seg[1] || "");
    const serial = seg.slice(2).join(":");
    return { usb_id, serial: serial || null, ecid: null };
  }
  if (typeof key === "string" && key.startsWith("ecid:")) {
    return { usb_id: null, serial: null, ecid: key.slice(5) };
  }
  return { usb_id: null, serial: null, ecid: null };
}

async function mountFindings(body, parts, preloaded) {
  if (!window.__TAURI__) return;
  const panel = document.createElement("div");
  panel.className = "findings";
  body.appendChild(panel);

  const invoke = window.__TAURI__.core.invoke;
  const render = (data) => {
    panel.replaceChildren();
    const head = document.createElement("div");
    head.className = "findings-head";
    head.textContent = "Findings";
    panel.appendChild(head);

    if (!hasIdentity(parts)) {
      const note = document.createElement("div");
      note.className = "findings-empty";
      note.textContent = "No stable identity to attach findings to.";
      panel.appendChild(note);
      return;
    }

    const current = (data && data.findings && data.findings.current) || [];
    if (current.length === 0) {
      const note = document.createElement("div");
      note.className = "findings-empty";
      note.textContent = "Nothing recorded yet.";
      panel.appendChild(note);
    }
    for (const e of current) {
      const row = document.createElement("div");
      row.className = "finding";
      const f = document.createElement("span"); f.className = "finding-field"; f.textContent = e.field;
      let v;
      if (/^https?:\/\//.test(e.value)) {
        v = document.createElement("a");
        v.className = "finding-value link";
        v.textContent = e.value.replace(/^https?:\/\//, "");
        v.href = "#";
        v.addEventListener("click", (ev) => { ev.preventDefault(); invoke("open_url", { url: e.value }); });
      } else {
        v = document.createElement("span"); v.className = "finding-value"; v.textContent = e.value;
      }
      const who = document.createElement("span"); who.className = "finding-src";
      who.textContent = e.source + " \u00b7 " + new Date(e.at_ms).toLocaleDateString();
      row.append(f, v, who);
      panel.appendChild(row);
    }

    const form = document.createElement("div");
    form.className = "findings-add";
    const field = document.createElement("input");
    field.placeholder = "field (note)"; field.className = "finding-in field";
    const value = document.createElement("input");
    value.placeholder = "what you know about this device"; value.className = "finding-in value";
    const add = document.createElement("button"); add.className = "finding-add-btn"; add.textContent = "Add";
    const save = async () => {
      if (!value.value.trim()) return;
      const out = await invoke("record_device_finding", {
        usbId: parts.usb_id, serial: parts.serial, ecid: parts.ecid,
        field: field.value.trim() || "note", value: value.value.trim(), source: "you",
      });
      render(out);
      renderSaved();
    };
    add.addEventListener("click", save);
    value.addEventListener("keydown", (ev) => { if (ev.key === "Enter") save(); });
    form.append(field, value, add);
    panel.appendChild(form);

    if (current.length) {
      const clear = document.createElement("button");
      clear.className = "finding-clear"; clear.textContent = "Clear all findings";
      clear.addEventListener("click", async () => {
        const out = await invoke("clear_device_findings", { usbId: parts.usb_id, serial: parts.serial, ecid: parts.ecid });
        render(out);
        renderSaved();
      });
      panel.appendChild(clear);
    }
  };

  if (preloaded) { render(preloaded); return; }
  if (!hasIdentity(parts)) { render(null); return; }
  try {
    render(await invoke("device_findings", { usbId: parts.usb_id, serial: parts.serial, ecid: parts.ecid }));
  } catch { render(null); }
}
function closeDrawer() {
  document.getElementById("drawer").hidden = true;
  document.getElementById("scrim").hidden = true;
}

hooks.openDrawer = openDrawer;
hooks.closeDrawer = closeDrawer;

// ----- Saved devices: everything with findings, grouped by type, plugged in or not -----
const KIND_LABELS = {
  display: "Displays", audio: "Audio", midi: "MIDI", interface: "Audio interfaces",
  headphones: "Headphones", airpods: "AirPods", network: "Network", storage: "Storage",
  hub: "Hubs & docks", dock: "Hubs & docks", keyboard: "Keyboards", mouse: "Mice",
  camera: "Cameras", phone: "Phones", headset: "Headsets", charger: "Chargers",
  card: "Card readers", cardreader: "Card readers", device: "Devices", other: "Other",
};
function kindLabel(k) { return KIND_LABELS[k] || (k ? k[0].toUpperCase() + k.slice(1) : "Other"); }

function openSavedDrawer(d) {
  const body = document.querySelector("#drawer .drawer-body");
  body.replaceChildren();
  // Build the same detail block a connected device gets, so the header and sections look
  // identical. A saved device may be unplugged, so it is shown as last-seen: no live link
  // speed, just the identity we remembered plus whatever findings were written about it.
  const parts = partsFromKey(d.key);
  const dev = {
    name: d.name, vendor: d.vendor || "", kind: d.kind, link: "", state: "none",
    guessed: true, last_known_on_port: null,
    detail: { usb_id: parts.usb_id, serial: parts.serial },
  };
  body.appendChild(renderNode(deviceDetailBlocks(dev, "", null), adapter, { data: {} }));
  mountFindings(body, parts, { findings: d.findings });
  document.getElementById("drawer").hidden = false;
  document.getElementById("scrim").hidden = false;
}

async function renderSaved() {
  const host = document.getElementById("saved");
  if (!host || !window.__TAURI__) return;
  let list = [];
  try { list = await window.__TAURI__.core.invoke("saved_devices"); } catch { return; }
  host.replaceChildren();
  if (!list.length) {
    const empty = document.createElement("p");
    empty.className = "muted fine"; empty.textContent = "No devices have findings recorded yet.";
    host.appendChild(empty);
    return;
  }

  const byKind = new Map();
  for (const d of list) {
    const k = d.kind || "other";
    if (!byKind.has(k)) byKind.set(k, []);
    byKind.get(k).push(d);
  }
  for (const [kind, devs] of [...byKind].sort((a, b) => kindLabel(a[0]).localeCompare(kindLabel(b[0])))) {
    const group = document.createElement("div");
    group.className = "saved-group";
    const gh = document.createElement("div");
    gh.className = "saved-kind"; gh.textContent = kindLabel(kind);
    group.appendChild(gh);
    for (const d of devs.sort((a, b) => (a.name || "").localeCompare(b.name || ""))) {
      const row = document.createElement("button");
      row.type = "button"; row.className = "saved-row";
      const nm = document.createElement("span"); nm.className = "saved-name"; nm.textContent = d.name || d.key;
      const links = ((d.findings && d.findings.current) || []).filter((e) => /^https?:\/\//.test(e.value)).length;
      const meta = document.createElement("span"); meta.className = "saved-meta";
      meta.textContent = links ? links + (links === 1 ? " link" : " links") : "";
      row.append(nm, meta);
      row.addEventListener("click", () => openSavedDrawer(d));
      group.appendChild(row);
    }
    host.appendChild(group);
  }
}
setInterval(renderSaved, 20000);
renderSaved();

// Two top tabs: the live port map, and the saved-devices list. Only one shows at a time;
// the saved list is never on by default. Switching refreshes the saved list so it picks
// up anything an agent wrote while the ports tab was open.
function selectTab(name) {
  const ports = name !== "saved";
  document.getElementById("app").hidden = !ports;
  document.getElementById("saved").hidden = ports;
  for (const t of document.querySelectorAll(".tab")) {
    t.setAttribute("aria-selected", t.dataset.tab === name ? "true" : "false");
  }
  if (!ports) renderSaved();
}
for (const t of document.querySelectorAll(".tab")) {
  t.addEventListener("click", () => selectTab(t.dataset.tab));
}

const collapsed = new Set(["unused", "netother"]);
if (new URLSearchParams(location.search).has("expand")) collapsed.clear();
let lastSnap = null;
let lastNet = null;
let lastDisks = null;

function toggleGroup(id) {
  if (collapsed.has(id)) collapsed.delete(id);
  else collapsed.add(id);
  paint();
}
hooks.toggleGroup = toggleGroup;

// The network is the Mac's own set of interfaces, so it is drawn as part of the one
// table, under the Mac's row. The two reads arrive on their own schedules: ports every
// few seconds, network far less often. paint() joins whatever each has.
function paint() {
  if (!lastSnap) return;
  const snap = { ...lastSnap };
  if (lastNet) snap.network = lastNet;
  if (lastDisks) snap.disks = lastDisks;
  document.getElementById("sample-note").hidden = !snap.demo;
  const table = tableFor(snap, { collapsed });
  const rows = table.children.map((c) => c.props);
  document.getElementById("app").replaceChildren(renderNode(table, adapter, { data: {} }));
  return rows;
}

function render(snap) {
  lastSnap = snap;
  if (snap.network) lastNet = snap.network;
  if (snap.disks && snap.disks.length) lastDisks = snap.disks;
  const rows = paint() || [];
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

// Network reading takes seconds while the ports take milliseconds, so it is asked for
// on its own and far less often. It never blocks the port refresh.
async function readNetwork() {
  if (!window.__TAURI__) return null;
  try {
    const net = await window.__TAURI__.core.invoke("network");
    return net && net.groups ? net : null;
  } catch { return null; }
}
async function netTick() {
  const net = await readNetwork();
  if (!net) return;
  lastNet = net;
  paint();
}
setInterval(netTick, 15000);
netTick();

// Disks, like the network, cost a few seconds to read, so they are asked for on their
// own slow tick and never block the port refresh.
async function readDisks() {
  if (!window.__TAURI__) return null;
  try {
    const d = await window.__TAURI__.core.invoke("disks");
    return Array.isArray(d) ? d : null;
  } catch { return null; }
}
async function disksTick() {
  const d = await readDisks();
  if (!d) return;
  lastDisks = d;
  paint();
}
setInterval(disksTick, 30000);
disksTick();

let lastGood = 0;
async function tick() {
  const error = document.getElementById("error");
  try {
    render(await read()); lastGood = Date.now(); error.hidden = true;
  }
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

// ----- Top-right: one dropdown with Copy prompt and Enable MCP server -----
const agentBtn = document.getElementById("agent-btn");
const agentMenu = document.getElementById("agent-menu");
const agentHint = document.getElementById("agent-hint");
const agentCopy = document.getElementById("agent-copy");
const mcpToggle = document.getElementById("mcp-toggle");
let hintTimer = null;

function hint(text) {
  clearTimeout(hintTimer);
  agentHint.textContent = text || "";
  agentHint.hidden = !text;
  if (text) hintTimer = setTimeout(() => hint(null), 6000);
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
  const agents = state.agents || [];
  agentBtn.setAttribute("aria-checked", String(on));
  agentBtn.querySelector(".mcp-label").textContent = on
    ? (agents.length ? `${agents.length} agent${agents.length === 1 ? "" : "s"} connected` : "MCP server enabled")
    : "Connect your AI agent";
  mcpToggle.setAttribute("aria-checked", String(on));
  mcpToggle.textContent = on ? "Disable MCP server" : "Enable MCP server";
  mcpToggle.title = on ? "The MCP server is on. Click to turn it off." : "Turn the MCP server on.";
}

async function refreshMcp() {
  if (!window.__TAURI__) return; // plain browser preview: no switch
  try { paintMcp(await window.__TAURI__.core.invoke("mcp_state")); } catch {}
}

mcpToggle.addEventListener("click", async () => {
  openMenu(false);
  if (!window.__TAURI__) return;
  const next = agentBtn.getAttribute("aria-checked") !== "true";
  try {
    paintMcp(await window.__TAURI__.core.invoke("mcp_set", { on: next }));
    hint(next ? "MCP server on. Agents can connect now." : "MCP server off.");
  } catch {}
});

const PREVIEW_PROMPT = `Port Map is a macOS app on this machine that reads the Mac's physical ports, the USB devices on each, their negotiated link speeds, and how each is powered. It exposes that as a read-only MCP server over stdio.\n\nDo these three things:\n\n1. Install its skill so you can find Port Map in future sessions:\n\n     ~/.local/bin/port-map --skill-install\n\n2. Add the read-only MCP server, named "port-map", as a stdio server:\n\n     command: ~/.local/bin/port-map\n     args:    --mcp\n\n   In Pi that is:\n\n     pi mcp add port-map -- ~/.local/bin/port-map --mcp\n\n3. Call portmap_snapshot once to confirm it works. That first call also switches Port Map's\n   agent connection on, so the app shows "AI agent connected" from then on.\n\nIt offers three read-only tools: portmap_snapshot, portmap_ports and portmap_devices.`;

agentCopy.addEventListener("click", async () => {
  openMenu(false);
  let text;
  if (window.__TAURI__) {
    try { text = await window.__TAURI__.core.invoke("mcp_prompt"); } catch {}
  }
  if (!text) text = PREVIEW_PROMPT;
  try { await navigator.clipboard.writeText(text); } catch {}
  hint("Prompt copied. Paste it into your AI agent.");
});

refreshMcp();
setInterval(refreshMcp, 4000);
