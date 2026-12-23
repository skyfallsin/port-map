#!/usr/bin/env node
// Generates ui/tokens.css from design/tokens.json using the shared designkit.
// Run after editing tokens:  node design/build-tokens.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { tokensToCss } from "../../designkit/tokens/build.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const tokens = JSON.parse(readFileSync(join(here, "tokens.json"), "utf8"));
writeFileSync(join(here, "..", "ui", "tokens.css"), tokensToCss(tokens));
console.log("wrote ui/tokens.css");
