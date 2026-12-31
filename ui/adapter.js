// The DOM adapter: Port Map's tree is plain data, and these functions draw each
// node type. The app and the designkit studio both render through this module, so
// a screen built in the studio is the screen the app ships.
import { renderNode } from "./vendor/render-dom.mjs";
import { ICONS, svg, watts, bpsLabel } from "./model.js";

const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text != null) n.textContent = text; return n; };

function setIcon(badge, kind) { badge.innerHTML = svg(ICONS[kind] || ICONS.port || ""); }

// What only the app can do: collapse a group, open the detail drawer, reveal a path.
export const hooks = { toggleGroup: () => {}, openDrawer: () => {}, closeDrawer: () => {} };

function cellPower(p) {
  const c = el("div", "cell power");
  if (!p) return c;
  if (p.traffic) {
    // Network rows put bytes actually seen moving in the Power column. No counters at
    // all leaves the cell empty; zero traffic is a real zero.
    c.append(el("span", "pw", `\u2193 ${p.traffic.rx}`));
    c.append(el("span", "psub", `\u2191 ${p.traffic.tx}`));
    return c;
  }
  c.append(el("span", "pw", watts(p.w != null ? p.w : 0)));
  if (p.sub) c.append(el("span", "psub", p.sub));
  const m = el("div", `pmeter${p.solid ? " solid" : ""}`); const f = el("span"); f.style.width = `${Math.round((p.frac || 0) * 100)}%`; m.append(f); c.append(m);
  return c;
}
function cellBattery(b) {
  const c = el("div", "cell battery");
  if (!b) return c;
  // A plain data value (a disk's capacity) reads in full ink, left-aligned at the
  // column origin like every other row's leading content.
  if (b.plainValue != null) { c.append(el("span", "pct", b.plainValue)); return c; }
  // The column has one left edge: a row's first element (swatch when there is a live
  // state marker, otherwise the text itself) starts at the column origin, so the
  // coloured tag sits exactly where every other row's text begins.
  if (b.word != null) {
    // A network interface has a state word, not a charge. When the word only repeats
    // what the Link column already says, the cell stays empty rather than echoing it.
    if (!b.word) return c;
    c.append(el("span", b.state === "on" ? "blabel" : "bmuted", b.word));
    return c;
  }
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
  } else if (r.lsub) {
    c.append(el("span", "lsub", r.lsub));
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
  const batteryCell = r.value != null ? cellBattery({ plainValue: r.value }) : cellBattery(r.battery);
  if (r.collapsible) {
    if (r.value == null) batteryCell.classList.add("endcaret");
    batteryCell.append(el("span", `caret ${r.collapsed ? "closed" : "open"}`, r.collapsed ? "\u25b8" : "\u25be"));
  }
  row.append(dev, cellLink(r),
    r.traffic ? cellPower({ traffic: r.traffic }) : cellPower(r.power),
    r.stateWord
      ? cellBattery({ word: r.stateWord === r.link ? "" : r.stateWord, state: r.state })
      : batteryCell);
  if (r.collapsible) { row.classList.add("clickable"); row.addEventListener("click", () => hooks.toggleGroup(r.group)); }
  else if (r.raw && (r.raw.device || r.raw.mac || r.raw.net || r.raw.disk || r.raw.saved)) { row.classList.add("clickable"); row.addEventListener("click", () => hooks.openDrawer(r)); }
  return row;
}
const header = () => { const h = el("div", "prow head"); ["Device", "Link", "Power", "Battery"].forEach((t) => h.append(el("div", "cell", t))); return h; };
const adapter = {
  ptable: (p, kids) => { const t = el("div", "ptable"); if (!p.plain) t.append(header()); t.append(...kids); return t; },
  pkind: (p) => el("div", "saved-kind", p.label),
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
    x.addEventListener("click", () => hooks.closeDrawer());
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


export { adapter, renderNode };
