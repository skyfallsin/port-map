// DOM renderer for the designkit engine. All the logic (resolution, each,
// when/if/else, slots, state) lives in resolve.mjs; this file only turns a
// resolved tree into real DOM. Other stacks (React, Vue, Lit) have their own
// equally-thin renderer over the same resolved tree.
import { resolveTree, stackStyle, applyChildSizing, coerce } from "./resolve.mjs";

function el(tag, props = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "style" && typeof v === "object") Object.assign(node.style, v);
    else if (k === "text") node.textContent = v;
    else node.setAttribute(k, v);
  }
  for (const c of children) if (c) node.appendChild(c);
  return node;
}

// Lazily inject a media rule so a row stacks vertically below a width.
const stackAtRules = new Set();
function ensureStackAtRule(n) {
  if (stackAtRules.has(n)) return;
  stackAtRules.add(n);
  let sheet = document.getElementById("dk-responsive");
  if (!sheet) {
    sheet = document.createElement("style");
    sheet.id = "dk-responsive";
    document.head.appendChild(sheet);
  }
  sheet.appendChild(document.createTextNode(
    `@media (max-width:${n}px){.dk-stackat-${n}{flex-direction:column!important;align-items:stretch!important}}`
  ));
}

function stack(type, props, childEls) {
  const classes = [type === "hstack" ? "dk-hstack" : "dk-vstack"];
  if (type === "hstack" && props.stackAt != null) {
    const n = Number(props.stackAt);
    ensureStackAtRule(n);
    classes.push(`dk-stackat-${n}`);
  }
  const node = el("div", { class: classes.join(" "), style: stackStyle(type, props) }, childEls);
  const dir = type === "hstack" ? "row" : "column";
  for (const c of childEls) applyChildSizing(c, dir);
  return node;
}

// Walk a resolved node (or array) into DOM.
function walk(r, adapter, ctx) {
  if (r == null) return null;
  if (Array.isArray(r)) { const out = []; r.forEach((x) => appendTo(out, walk(x, adapter, ctx))); return out; }

  const childEls = [];
  for (const c of r.children) appendTo(childEls, walk(c, adapter, ctx));

  let element;
  if (r.type === "__root__") element = el("div", { class: "dk-root" }, childEls);
  else if (r.type === "vstack" || r.type === "hstack") element = stack(r.type, r.props, childEls);
  else {
    const slotEls = {};
    for (const [name, arr] of Object.entries(r.slots)) {
      slotEls[name] = [];
      arr.forEach((x) => appendTo(slotEls[name], walk(x, adapter, ctx)));
    }
    const impl = adapter[r.type];
    element = impl ? impl(r.props, childEls, ctx, slotEls) : el("div", { class: "dk-unknown", text: `?${r.type}` });
  }

  if (element && element.dataset) {
    if (r.id != null) element.dataset.dkid = r.id;
    if (r.props && r.props.width != null) element.dataset.dkW = String(r.props.width);
    if (r.props && r.props.height != null) element.dataset.dkH = String(r.props.height);
    if (r.action) element.dataset.action = r.action;
    if (r.set) element.dataset.set = r.set;
  }
  return element;
}

function appendTo(list, result) {
  if (result == null) return;
  if (Array.isArray(result)) result.forEach((x) => x && list.push(x));
  else list.push(result);
}

export function renderNode(node, adapter, ctx, scope = null) {
  return walk(resolveTree(node, ctx, scope), adapter, ctx);
}

// Mounts a tree and keeps it live: state changes re-render the whole tree.
export function mount(container, node, adapter, ctx = {}) {
  const state = { ...(ctx.state || {}) };
  const live = { ...ctx, state };
  live.setState = (patch) => { Object.assign(state, patch); draw(); };

  function draw() {
    container.textContent = "";
    const root = renderNode(node, adapter, live);
    if (Array.isArray(root)) root.forEach((n) => n && container.appendChild(n));
    else if (root) container.appendChild(root);
  }

  container.addEventListener("click", (e) => {
    const setEl = e.target.closest("[data-set]");
    if (setEl) {
      const [k, val] = setEl.dataset.set.split("=");
      live.setState({ [k]: coerce(val) });
      return;
    }
    const actEl = e.target.closest("[data-action]");
    if (actEl && live.onAction) live.onAction(actEl.dataset.action, actEl);
  });

  draw();
  return live;
}
