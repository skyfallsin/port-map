// Builds the studio's capture.json for a screen by calling Port Map's own model —
// the same tableFor()/netTableFor() the app calls. No hand-written rows.
//   node studio/port-map/export-capture.mjs net            → capture.json
//   node studio/port-map/export-capture.mjs drawer <name>  → capture-drawer.json
//   node studio/port-map/export-capture.mjs ports <snap>   → capture-ports.json
import { readFile, writeFile } from "node:fs/promises";
import { netTableFor, netDetailBlocks } from "../../ui/model.js";

const which = process.argv[2] || "net";
const readData = async () => JSON.parse(await readFile(new URL("./data.json", import.meta.url), "utf8"));

if (which === "net") {
  const doc = { type: "__root__", children: [{ type: "vstack", props: { gap: 16 }, children: [netTableFor({ network: await readData() }, { collapsed: new Set(["netother"]) })] }] };
  await writeFile(new URL("./capture.json", import.meta.url), JSON.stringify(doc, null, 2));
  console.log("wrote capture.json");
} else if (which === "drawer") {
  const want = (process.argv[3] || "").toLowerCase();
  const data = await readData();
  let hit = null;
  for (const g of data.groups) for (const i of [...(g.interfaces || []), ...(g.absent || [])]) {
    if ((i.name || "").toLowerCase().includes(want)) hit = hit || { i, g };
  }
  if (!hit) { console.error("no interface matches " + want); process.exit(1); }
  const doc = { type: "__root__", children: [{ type: "vstack", props: { gap: 16 }, children: [netTableFor({ network: data }, { collapsed: new Set(["netother"]) }), netDetailBlocks(hit.i, hit.g.title)] }] };
  await writeFile(new URL("./capture-drawer.json", import.meta.url), JSON.stringify(doc, null, 2));
  console.log("wrote capture-drawer.json for", hit.i.name);
} else {
  const { tableFor } = await import("../../ui/model.js");
  const snapPath = process.argv[3] || new URL("../../ui/sample.json", import.meta.url).pathname;
  const snap = JSON.parse(await readFile(snapPath, "utf8"));
  const doc = { type: "__root__", children: [{ type: "vstack", props: { gap: 16 }, children: [tableFor(snap, { collapsed: new Set(["unused"]) })] }] };
  await writeFile(new URL("./capture-ports.json", import.meta.url), JSON.stringify(doc, null, 2));
  console.log("wrote capture-ports.json");
}
