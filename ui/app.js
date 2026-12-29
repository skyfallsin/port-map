// Port Map's window wiring: read the snapshot, build the tree, draw it, handle clicks.
// The tree, its words and the drawing live in model.js and adapter.js, which the
// designkit studio imports too — so a screen built in the studio is this screen.
import { renderNode, adapter, hooks } from "./adapter.js";
import {
  num, watts, amps, supplierState, batteryOf, powerOf, chipOf, node, cleanVendor, formalName,
  maxBpsOfPort, bpsLabel, bottleneck, deviceRow, macBat, portIcon, portCaps, portNuance,
  buildNested, flatten, tableFor, deviceDetailBlocks, macDetailBlocks,
  netTableFor, netDetailBlocks,
} from "./model.js";

const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };

function openDrawer(r) {
  const block = r.raw.net
    ? netDetailBlocks(r.raw.net, r.raw.where || "")
    : r.raw.mac ? macDetailBlocks(r.raw.mac) : deviceDetailBlocks(r.raw.device, r.raw.where, r.speed);
  const body = document.querySelector("#drawer .drawer-body");
  body.replaceChildren(renderNode(block, adapter, { data: {} }));
  document.getElementById("drawer").hidden = false;
  document.getElementById("scrim").hidden = false;
}
function closeDrawer() {
  document.getElementById("drawer").hidden = true;
  document.getElementById("scrim").hidden = true;
}

hooks.openDrawer = openDrawer;
hooks.closeDrawer = closeDrawer;

const collapsed = new Set(["unused"]);
const netCollapsed = new Set(["netother"]);
if (new URLSearchParams(location.search).has("expand")) collapsed.clear();
let lastSnap = null;
let lastNet = null;
function toggleGroup(id) {
  if (netCollapsed.has(id)) {
    netCollapsed.delete(id);
  } else if (collapsed.has(id)) {
    collapsed.delete(id);
  } else if (id.startsWith("net")) {
    netCollapsed.add(id);
  } else {
    collapsed.add(id);
  }
  // Repaint only the table the click belongs to.
  if (id.startsWith("net")) paintNetwork(lastNet ? { network: lastNet } : {});
  else if (lastSnap) render(lastSnap);
}
hooks.toggleGroup = toggleGroup;

function render(snap) {
  lastSnap = snap;
  document.getElementById("sample-note").hidden = !snap.demo;
  const table = tableFor(snap, { collapsed });
  const rows = table.children.map((c) => c.props);
  document.getElementById("app").replaceChildren(renderNode(table, adapter, { data: {} }));
  // Network facts arrive on their own schedule; a snapshot without them (the static
  // sample, or a watch) leaves whatever network is already drawn alone.
  if (snap.network) { lastNet = snap.network; paintNetwork(snap); }
  const q = new URLSearchParams(location.search);
  if (q.has("drawer") && !window.__drawn) {
    window.__drawn = true;
    const want = q.get("drawer").toLowerCase();
    const row = rows.find((r) => (r.name || "").toLowerCase().includes(want));
    if (row) openDrawer(row);
  }
}

// The network table is its own section under the port table, outside the node the port
// refresh replaces — so redrawing the ports never wipes it. It stays hidden until
// network facts have been read, which leaves a snapshot without them looking as before.
function paintNetwork(snap) {
  const host = document.getElementById("net");
  const net = snap.network;
  if (!net || !net.groups || !net.groups.length) { host.hidden = true; host.replaceChildren(); return; }
  host.replaceChildren(renderNode(netTableFor({ network: net }, { collapsed: netCollapsed }), adapter, { data: {} }));
  host.hidden = false;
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
  paintNetwork({ network: net });
}
setInterval(netTick, 15000);
netTick();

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
