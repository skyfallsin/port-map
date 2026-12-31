// Builds the studio's capture.json for a screen by calling Port Map's own model —
// the same tableFor() the app calls. No hand-written rows.
//   node studio/port-map/export-capture.mjs            → capture.json (the whole screen)
//   node studio/port-map/export-capture.mjs drawer <name>  → capture-drawer.json
// data.json is one live snapshot (ports, devices, bluetooth, network), so the capture
// shows the one table the window draws: the Mac's own subtree carries its interfaces.
import { readFile, writeFile } from "node:fs/promises";
import { tableFor, netDetailBlocks, savedPanel } from "../../ui/model.js";

const which = process.argv[2] || "screen";
const readData = async () => JSON.parse(await readFile(new URL("./data.json", import.meta.url), "utf8"));
const page = (snap, extra = []) => ({
  type: "__root__",
  children: [{ type: "vstack", props: { gap: 16 }, children: [tableFor(snap, { collapsed: new Set(["unused", "netother"]) }), ...extra] }],
});

if (which === "drawer") {
  const want = (process.argv[3] || "").toLowerCase();
  const snap = await readData();
  let hit = null;
  for (const g of snap.network.groups) for (const i of g.interfaces || []) {
    if ((i.name || "").toLowerCase().includes(want)) hit = hit || { i, g };
  }
  if (!hit) { console.error("no interface matches " + want); process.exit(1); }
  const doc = page(snap, [netDetailBlocks(hit.i, hit.g.title)]);
  await writeFile(new URL("./capture-drawer.json", import.meta.url), JSON.stringify(doc, null, 2));
  console.log("wrote capture-drawer.json for", hit.i.name);
} else {
  const snap = await readData();
  const saved = savedPanel(snap.saved || []);
  await writeFile(new URL("./capture.json", import.meta.url), JSON.stringify(page(snap, saved ? [saved] : []), null, 2));
  console.log("wrote capture.json" + (saved ? " with both panels (ports + saved devices)" : ""));
}
