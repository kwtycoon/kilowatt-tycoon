# Launch the game from a location

Use the [browser plugin spec](../../spec/BROWSER_PLUGIN.md) for a locations list in an existing SaaS, or the [CSMS recipe](../../spec/CSMS_INTEGRATION.md) to add a button directly. The [browser design](../../spec/BROWSER_VIEWER.md) covers ownership, units and refresh. For a trial with your own API, see the [read-only adapter](../../spec/VIEWER_LOCAL.md).

| Code | Responsibility |
| --- | --- |
| [client.mjs](client.mjs) | Copyable parent helper. Mount one game, answer each ready message with a fresh snapshot and close the frame. |
| [demo](demo/) | Mock locations list, synthetic current sessions and starting traffic selector. |
| [host](host/) and [adapters](adapters/) | Local trial only. Serve two origins and optionally call a read-only API from Node. |
| [Game launcher](../../assets/js/launch.js) and [site projection](../../assets/js/site/) | Receive one snapshot, validate it and discard the transient handoff. Shipped as part of the normal game. |
| [v2 opening](../live/preview/site.rs) and [sessions](../live/preview/site/sessions.rs) | Use the real grid, charger index and Bevy entities. Resume connected drivers once and let the game run. |
| [Demand](../../src/resources/demand.rs) and [road traffic](../../src/systems/ambient_traffic.rs) | Apply the selected arrival frequency to both customers and drive-bys. |

## Run from the repository root

```sh
npm --prefix v2 ci
npm --prefix v2 run viewer:mock
```

Open [the list](http://127.0.0.1:8794/) or [the quiet depot](http://127.0.0.1:8794/?site=depot&traffic=off). The mock runs separately from the regular Trunk game at `http://127.0.0.1:8795/`.

## Verify in a second terminal

```sh
node --test v2/site-import/tests/*.test.mjs
cargo test --locked -p kwt-engine --lib
cargo v2-check
npm --prefix v2 exec -- playwright install chromium
npm --prefix v2 run test:viewer
```

The browser tests use the mock and a WebGL-capable Chromium. Set `KWT_MOCK_URL` if the list runs on another port. They exercise full-game controls, real-time charging, traffic changes, refresh, switching, and a garage job that clears the depot.
