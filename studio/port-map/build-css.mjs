// The studio injects a project's CSS into its own document, so Port Map's app
// stylesheet has to be confined to the frame. This scopes every rule under the
// frame's token scope and turns the app's `body` box into the frame itself, so
// nothing leaks into the studio shell. Run after ui/style.css changes:
//   node studio/port-map/build-css.mjs
import { readFile, writeFile } from "node:fs/promises";

const SRC = new URL("../../ui/style.css", import.meta.url);
const OUT = new URL("./style.css", import.meta.url);
const SCOPE = ".dk-tokenscope";

function scopeSelector(head) {
  return head.split(",").map((part) => {
    const sel = part.trim();
    if (sel === "html" || sel === "body") return SCOPE;
    if (sel.startsWith("html ") || sel.startsWith("body ")) return SCOPE + sel.slice(4);
    if (sel.startsWith(":root")) return SCOPE + sel.slice(5);
    if (sel.startsWith(SCOPE)) return sel;
    return `${SCOPE} ${sel}`;
  }).join(", ");
}

function scopeCss(css) {
  let out = "";
  let i = 0;
  while (i < css.length) {
    const brace = css.indexOf("{", i);
    if (brace < 0) { out += css.slice(i); break; }
    const head = css.slice(i, brace).replace(/\/\*[\s\S]*?\*\//g, "").trim();
    let depth = 1, j = brace + 1;
    while (j < css.length && depth) {
      if (css[j] === "{") depth++;
      else if (css[j] === "}") depth--;
      j++;
    }
    const body = css.slice(brace + 1, j - 1);
    if (head.startsWith("@media")) out += `${head} {${scopeCss(body)}}`;
    else if (head.startsWith("@")) out += `${head} {${body}}`;
    else if (head) out += `${scopeSelector(head)} {${body}}`;
    i = j;
  }
  return out;
}

const css = await readFile(SRC, "utf8");
const header = "/* GENERATED from ui/style.css by studio/port-map/build-css.mjs — do not edit. */\n";
let out = scopeCss(css);
// The app's body box becomes the frame: same ground, same 40px gutters, same 22px top/bottom.
out += `\n${SCOPE} {\n  background: var(--paper);\n  color: var(--ink);\n  padding: var(--space-6) 40px var(--space-5);\n  display: block;\n  font-family: var(--font-family);\n  font-size: var(--font-size-base);\n  line-height: var(--font-line-height-base);\n  font-variant-numeric: tabular-nums;\n  -webkit-user-select: none;\n  user-select: none;\n  cursor: default;\n}\n`;
out += `${SCOPE} .dk-root { min-width: 1120px; }\n`;
await writeFile(OUT, header + out);
console.log("wrote studio/port-map/style.css");
