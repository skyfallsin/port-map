#!/usr/bin/env node
// Builds Port Map's generated assets:
//  - ui/tokens.css   from design/tokens.json via the shared designkit
//  - ui/vendor/*.mjs copied from designkit's structure engine
// Run after editing tokens or bumping designkit:  node design/build.mjs
import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { tokensToCss } from "../../designkit/tokens/build.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const ui = join(here, "..", "ui");
const kit = join(here, "..", "..", "designkit");

const tokens = JSON.parse(readFileSync(join(here, "tokens.json"), "utf8"));
writeFileSync(join(ui, "tokens.css"), tokensToCss(tokens));
console.log("wrote ui/tokens.css");

mkdirSync(join(ui, "vendor"), { recursive: true });
for (const f of ["resolve.mjs", "render-dom.mjs"]) {
  copyFileSync(join(kit, "engine", f), join(ui, "vendor", f));
  console.log(`vendored ui/vendor/${f}`);
}
