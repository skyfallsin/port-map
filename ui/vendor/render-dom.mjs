// Renders a block tree (from parse.mjs or plain JSON) into real DOM, using an
// adapter that maps canonical piece names to implementations.
//
// Built-in layout pieces (every adapter gets these for free):
//   vstack / hstack  -> a flex container; props.gap maps to a px gap.
//   if / else        -> conditional block pair (see below).
//
// An adapter entry is a function (props, childEls, ctx) => HTMLElement.
// ctx carries { data, state, setState, onAction } for the host app.
//
// Value resolution in props and conditions:
//   "$a.b"        -> read path a.b from scope (current list item), then state, then data.
//   "{{ expr }}"  -> evaluate a JS expression with `item`, `state`, `data` in scope.
//   anything else -> literal.
//
// Supported (the engine so far):
//   - nesting, vstack/hstack
//   - each="path"            repeat a block over a list, item becomes scope
//   - when="…" / unless="…"  show/hide a block
//   - if cond="…" + else     conditional pair with an else branch
//   - action="name"          delegated click -> ctx.onAction(name, el)
//   - set="key=value"        delegated click -> ctx.setState({key: value}) and re-render
//   - slot="name"            place a child into a named slot; impl gets (props, childEls, ctx, slots)
//   - hstack wrap            items wrap to the next line when they do not fit
//   - hstack stackAt=N       a row flips to a column below N px wide (injected media rule)
//
// The engine is complete for its scope.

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

function stack(dir, props, childEls) {
  const style = {
    display: "flex",
    flexDirection: dir,
    gap: props.gap != null ? `${props.gap}px` : "0",
    alignItems: props.align || (dir === "row" ? "center" : "stretch"),
    justifyContent: props.justify || "flex-start",
  };
  if (props.wrap) style.flexWrap = "wrap";
  const classes = [dir === "row" ? "dk-hstack" : "dk-vstack"];
  // stackAt=N: flip a row to a column below N px wide.
  if (dir === "row" && props.stackAt != null) {
    const n = Number(props.stackAt);
    ensureStackAtRule(n);
    classes.push(`dk-stackat-${n}`);
  }
  return el("div", { class: classes.join(" "), style }, childEls);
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

// Build the child element list for a node, handling `if`/`else` pairing and
// flattening arrays returned by `each`. Children carrying a slot="name" prop are
// collected separately into a slots map instead of the default list.
function renderChildren(children, adapter, ctx, scope) {
  const out = [];
  const slots = {};
  const push = (child, result) => {
    const name = child.props && child.props.slot;
    if (name) { (slots[name] ||= []); appendTo(slots[name], result); }
    else appendTo(out, result);
  };
  for (let i = 0; i < children.length; i++) {
    const child = children[i];
    if (child.type === "else") continue; // consumed by its preceding `if`
    if (child.type === "if") {
      const pass = truthy(child.props.cond ?? child.props.when, scope, ctx);
      const next = children[i + 1];
      const branch = pass ? child : (next && next.type === "else" ? next : null);
      if (branch) for (const c of branch.children || []) push(c, renderNode(c, adapter, ctx, scope));
      continue;
    }
    push(child, renderNode(child, adapter, ctx, scope));
  }
  return { out, slots };
}

export function renderNode(node, adapter, ctx, scope = null) {
  if (!node) return null;
  if (node.type === "__root__") {
    const frag = el("div", { class: "dk-root" });
    for (const c of renderChildren(node.children, adapter, ctx, scope).out) frag.appendChild(c);
    return frag;
  }

  const props = node.props || {};

  // repeat over a list: item becomes the local scope
  if (props.each != null) {
    const list = resolve("$" + props.each, scope, ctx) || [];
    const inner = { ...node, props: { ...props } };
    delete inner.props.each;
    const results = [];
    for (const item of Array.isArray(list) ? list : []) appendTo(results, renderNode(inner, adapter, ctx, item));
    return results;
  }

  if (props.when != null && !truthy(props.when, scope, ctx)) return null;
  if (props.unless != null && truthy(props.unless, scope, ctx)) return null;

  const rprops = {};
  for (const [k, v] of Object.entries(props)) rprops[k] = resolve(v, scope, ctx);

  const { out: childEls, slots } = renderChildren(node.children || [], adapter, ctx, scope);

  let element;
  if (node.type === "vstack") element = stack("column", rprops, childEls);
  else if (node.type === "hstack") element = stack("row", rprops, childEls);
  else {
    const impl = adapter[node.type];
    element = impl ? impl(rprops, childEls, ctx, slots) : el("div", { class: "dk-unknown", text: `?${node.type}` });
  }

  if (element && element.dataset) {
    if (props.action) element.dataset.action = props.action;
    if (props.set) element.dataset.set = props.set; // "key=value"
  }
  return element;
}

// --- value resolution ---
function resolve(v, scope, ctx) {
  if (typeof v !== "string") return v;
  if (v[0] === "$") {
    const path = v.slice(1).split(".");
    const a = dig(scope, path); if (a !== undefined) return a;
    const b = dig(ctx && ctx.state, path); if (b !== undefined) return b;
    return dig(ctx && ctx.data, path);
  }
  const m = v.match(/^\{\{([\s\S]*)\}\}$/);
  if (m) return evalExpr(m[1], scope, ctx);
  return v;
}

const exprCache = new Map();
function evalExpr(src, scope, ctx) {
  let fn = exprCache.get(src);
  if (!fn) {
    try { fn = new Function("item", "state", "data", `"use strict"; return (${src});`); }
    catch { fn = () => undefined; }
    exprCache.set(src, fn);
  }
  try { return fn(scope || {}, (ctx && ctx.state) || {}, (ctx && ctx.data) || {}); }
  catch { return undefined; }
}

function dig(obj, path) {
  let cur = obj;
  for (const key of path) { if (cur == null) return undefined; cur = cur[key]; }
  return cur;
}
function truthy(cond, scope, ctx) {
  if (cond == null) return false;
  if (typeof cond === "string" && cond[0] !== "$" && !/^\{\{/.test(cond)) {
    return !!resolve("$" + cond, scope, ctx); // bare word treated as a ref
  }
  return !!resolve(cond, scope, ctx);
}

function appendTo(list, result) {
  if (result == null) return;
  if (Array.isArray(result)) result.forEach((r) => r && list.push(r));
  else list.push(result);
}

// Mounts a tree and keeps it live: state changes re-render the whole tree.
export function mount(container, node, adapter, ctx = {}) {
  const state = { ...(ctx.state || {}) };
  const live = { ...ctx, state };
  live.setState = (patch) => { Object.assign(state, patch); draw(); };

  function draw() {
    container.textContent = "";
    const root = renderNode(node, adapter, live);
    if (root) container.appendChild(root);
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

function coerce(v) {
  if (v === "true") return true;
  if (v === "false") return false;
  if (/^-?\d+(\.\d+)?$/.test(v)) return Number(v);
  return v;
}
