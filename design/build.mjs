#!/usr/bin/env node
// Builds Port Map's generated assets:
//  - ui/tokens.css   from design/tokens.json via the shared designkit
//  - ui/vendor/*.mjs copied from designkit's structure engine
// Run after editing tokens or bumping designkit:  node design/build.mjs
import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { execFileSync } from "node:child_process";

const here = dirname(fileURLToPath(import.meta.url));
const ui = join(here, "..", "ui");
const kit = join(here, "..", "designkit");

// Pull designkit to the latest on its tracked branch before building, so the
// generated tokens and vendored engine are always current. Skips (with a note)
// if offline or the submodule isn't checked out yet.
try {
  execFileSync("git", ["-C", kit, "pull", "--ff-only", "--quiet"], { stdio: ["ignore", "ignore", "pipe"] });
  const at = execFileSync("git", ["-C", kit, "rev-parse", "--short", "HEAD"]).toString().trim();
  console.log(`designkit at ${at}`);
} catch (e) {
  console.warn(`designkit pull skipped (${String(e.message || e).split("\n")[0]}); using checked-out version`);
}

const { tokensToCss } = await import(join(kit, "tokens", "build.mjs"));

const tokens = JSON.parse(readFileSync(join(here, "tokens.json"), "utf8"));
writeFileSync(join(ui, "tokens.css"), tokensToCss(tokens));
console.log("wrote ui/tokens.css");

mkdirSync(join(ui, "vendor"), { recursive: true });
for (const f of ["resolve.mjs", "render-dom.mjs"]) {
  copyFileSync(join(kit, "engine", f), join(ui, "vendor", f));
  console.log(`vendored ui/vendor/${f}`);
}
