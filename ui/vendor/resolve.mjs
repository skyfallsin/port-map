// Neutral core of the engine — NO DOM, no framework. Turns a block tree
// (from parse.mjs or plain JSON) plus a ctx into a *resolved tree* of plain
// objects. Every stack-specific renderer (DOM, React, Vue, Lit, …) walks this
// same resolved tree, so the logic below is shared by all of them.
//
// A resolved node:
//   { type, props, children:[resolved…], slots:{name:[resolved…]}, action, set }
// Layout nodes keep type "vstack"/"hstack" so each renderer lays them out
// natively. `each` is already expanded, `when`/`unless` applied, `if`/`else`
// chosen, `$refs` and `{{expr}}` evaluated, slots grouped.

export function resolveTree(node, ctx = {}, scope = null) {
  if (!node) return null;
  if (node.type === "__root__") {
    return { type: "__root__", props: {}, children: resolveChildren(node.children, ctx, scope), slots: {}, action: null, set: null };
  }
  const props = node.props || {};

  // repeat over a list: each item becomes the local scope
  if (props.each != null) {
    const list = resolve("$" + props.each, scope, ctx) || [];
    const inner = { ...node, props: { ...props } };
    delete inner.props.each;
    const out = [];
    for (const item of Array.isArray(list) ? list : []) push(out, resolveTree(inner, ctx, item));
    return out; // an array, flattened by the caller
  }

  if (props.when != null && !truthy(props.when, scope, ctx)) return null;
  if (props.unless != null && truthy(props.unless, scope, ctx)) return null;

  const rprops = {};
  for (const [k, v] of Object.entries(props)) {
    if (k === "each" || k === "when" || k === "unless" || k === "slot" || k === "action" || k === "set") continue;
    rprops[k] = resolve(v, scope, ctx);
  }
  const { out, slots } = groupChildren(node.children || [], ctx, scope);
  return {
    type: node.type,
    props: rprops,
    children: out,
    slots,
    action: props.action || null,
    set: props.set || null, // "key=value"
  };
}

function resolveChildren(children, ctx, scope) {
  return groupChildren(children || [], ctx, scope).out;
}

// Handles if/else pairing, each-array flattening, and slot grouping.
function groupChildren(children, ctx, scope) {
  const out = [];
  const slots = {};
  const place = (child, resolved) => {
    const name = child.props && child.props.slot;
    if (name) { (slots[name] ||= []); push(slots[name], resolved); }
    else push(out, resolved);
  };
  for (let i = 0; i < children.length; i++) {
    const child = children[i];
    if (child.type === "else") continue; // consumed by its preceding `if`
    if (child.type === "if") {
      const pass = truthy(child.props.cond ?? child.props.when, scope, ctx);
      const next = children[i + 1];
      const branch = pass ? child : (next && next.type === "else" ? next : null);
      if (branch) for (const c of branch.children || []) place(c, resolveTree(c, ctx, scope));
      continue;
    }
    place(child, resolveTree(child, ctx, scope));
  }
  return { out, slots };
}

function push(list, resolved) {
  if (resolved == null) return;
  if (Array.isArray(resolved)) resolved.forEach((r) => r && list.push(r));
  else list.push(resolved);
}

// --- value resolution (shared by every stack) ---
export function resolve(v, scope, ctx) {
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

export function coerce(v) {
  if (v === "true") return true;
  if (v === "false") return false;
  if (/^-?\d+(\.\d+)?$/.test(v)) return Number(v);
  return v;
}

// Shared layout intent for a stack node (every web renderer uses the same CSS).
export function stackStyle(type, props) {
  const style = {
    display: "flex",
    flexDirection: type === "hstack" ? "row" : "column",
    gap: props.gap != null ? `${props.gap}px` : "0",
    alignItems: props.align || (type === "hstack" ? "center" : "stretch"),
    justifyContent: props.justify || "flex-start",
  };
  if (props.wrap) style.flexWrap = "wrap";
  return style;
}
