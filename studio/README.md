# Port Map studio projects

These are designkit studio projects that live in this repo, so the mockup is edited
against the app's own renderer and cannot drift from it.

- `port-map/` — the whole window: the one table, with the Mac's own subtree carrying
  its ports, its Bluetooth peripherals and its network interfaces.
- `port-map-drawer/` — the same screen with one interface's detail panel open.

The adapter in each is `ui/adapter.js`, the app's adapter; the CSS is `ui/style.css`,
scoped to the frame by `port-map/build-css.mjs`; the capture is produced by
`port-map/export-capture.mjs`, which calls `ui/model.js` — the same `tableFor()` the app
calls. Nothing here is drawn by hand.

`data.json` in each is one live snapshot (`port-map --json`), so the capture carries the
ports, the Bluetooth peripherals and the network together.

## Open it

    cd designkit
    DK_EXT_ROOT=/Users/pradeep/personal/fun/port-map node studio/server.mjs

then open `http://localhost:4321/studio/index.html?ext=1&p=studio/port-map`
(or `...&p=studio/port-map-drawer`).

## Rebuild after a change

    node studio/port-map/build-css.mjs                      # ui/style.css -> scoped style.css
    node studio/port-map/export-capture.mjs                  # capture.json
    node studio/port-map/export-capture.mjs drawer "Tailscale"  # capture-drawer.json
    cp studio/port-map/capture-drawer.json studio/port-map-drawer/capture.json
    rm studio/port-map/capture-drawer.json
