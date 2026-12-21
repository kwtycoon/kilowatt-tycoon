# Launch the game from a location

Use the [browser plugin spec](../../spec/BROWSER_PLUGIN.md) for a locations list in an existing SaaS, or the [CSMS recipe](../../spec/CSMS_INTEGRATION.md) to add a button directly. The [browser design](../../spec/BROWSER_VIEWER.md) covers ownership, units and refresh. For a trial with your own API, see the [read-only adapter](../../spec/VIEWER_LOCAL.md).

| Code | Responsibility |
| --- | --- |
| [v1 contract](contract/v1/) and [API](index.mjs) | JSON schemas, generated TypeScript, fixtures and the shared browser validator. |
| [Offline packaging](extension/) | Stage a Chrome MV3 extension from the same Trunk release and produce an integration ZIP. |
| [client.mjs](client.mjs) | Copyable parent helper. Mount one game, answer each ready message with a fresh snapshot and close the frame. |
| [demo](demo/) | Mock locations list, synthetic current sessions and starting traffic selector. |
| [host](host/) and [adapters](adapters/) | Local trial only. Serve two origins and optionally call a read-only API from Node. |
| [Game launcher](../../assets/js/launch.js) and [site projection](../../assets/js/site/) | Receive one snapshot, validate it and discard the transient handoff. Shipped as part of the normal game. |
| [v2 opening](../live/preview/site.rs) and [sessions](../live/preview/site/sessions.rs) | Use the real grid, charger index and Bevy entities. Resume connected drivers once and let the game run. |
| [Demand](../../crates/kwt-company/src/resources/demand.rs) and [road traffic](../../src/systems/ambient_traffic.rs) | Apply the selected arrival frequency to both customers and drive-bys. |

## What to plan for

- **It is a one-time copy.** Later changes in your system don't reach the game, and nothing the player does comes back. Mount the game again to refresh. It is never saved, so a reload starts from a new snapshot.
- **Watch the units.** Connector ratings are in watts. Limits and readings are in kW. Session energy and battery size are in kWh. `location` is an OCPI 2.3.0 Location, and a bare Location also works.
- **The game picks the map** unless you set `layout`. First Street, QuickCharge, Fleet Plaza and Canal Street are `adaptive` in the [layout catalog](../../assets/js/site/layouts.json) and grow to fit your charger count. Scooter Alley, Marina, Frostpeak and Dirtworks have fixed bays. Unfamiliar plug types are drawn as the closest model and reported as a warning.
- **Add your own timeout.** If a browser policy blocks the iframe, `mountSite` reports nothing.
- **Check data before sending it** with `validateSnapshot` from [index.mjs](index.mjs). It returns the chosen layout and warnings, or throws an error with a `code` and `field`.

```mermaid
sequenceDiagram
    participant H as Your page
    participant G as Game iframe
    H->>G: Load game URL with #embed=your origin
    G->>H: kwt:ready (request_id)
    H->>G: kwt:open (site snapshot)
    G->>H: kwt:accepted (layout, cabinets)
    G->>H: kwt:started (positions, warnings)
    Note over H,G: Or kwt:error (code, field). Nothing follows either one.
```

## Run from the repository root

```sh
npm --prefix v2 ci
npm --prefix v2 run viewer:mock
```

Open [the list](http://127.0.0.1:8794/) or [the quiet depot](http://127.0.0.1:8794/?site=depot&traffic=off). The mock runs separately from the regular Trunk game at `http://127.0.0.1:8795/`.

## Build the web game and offline kit

With the [WASM toolchain](../../README.md#wasm), the v2 dependencies above and the `zip` command installed, run these commands from the repository root.

```sh
trunk build --release
KWT_VIEWER_ENGINE="$PWD/dist" npm --prefix v2 run viewer:bundle
```

The full game is in `dist/`. Load `target/kwt-extension/` unpacked in Chrome, or send `target/kwt-site-import-v1.zip` to the plugin developer. The archive contains `extension/game/`, the offline locations demo, `sdk/index.mjs` with declarations, the v1 contract and the guides. Verify the archive with `(cd target && shasum -a 256 -c kwt-site-import-v1.zip.sha256)`.

Running `npm --prefix v2 run viewer:bundle` without the environment variable builds a separate release under `target/kwt-extension-web/`. To update the schema, edit the JSON in [contract/v1](contract/v1/), run `npm --prefix v2 run contract` and rebuild. The generated checks are static JavaScript so the extension can validate without runtime code generation.

## Verify in a second terminal

```sh
npm --prefix v2 run test:contract
cargo test --locked -p kwt-engine --lib
cargo v2-check
npm --prefix v2 exec -- playwright install chromium
npm --prefix v2 run test:viewer
npm --prefix v2 run test:extension
```

CI doesn't run `test:viewer` or `test:extension`. Run them yourself after changing the handoff. The browser tests use the mock and a WebGL-capable Chromium. Set `KWT_MOCK_URL` if the list runs on another port. They exercise full-game controls, real-time charging, traffic changes, refresh, switching, replacing a severed lead at Riverside and opening the main breaker at the depot.

The offline test uses Chrome for Testing with extensions enabled. It launches an isolated temporary profile, loads the unpacked extension, turns networking off and tests both the mock list and a content script on a loopback portal. It checks the 3D and classic views, all seven fault types and failed launches. Set `KWT_EXTENSION_DIR` to the extracted ZIP's `extension/` folder to run against the bundled SDK, schemas and fixtures.
