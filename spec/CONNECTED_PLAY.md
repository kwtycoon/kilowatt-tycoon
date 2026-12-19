# Connected play in the v2 game

Open the regular game with `?network` to let an embedding page supply the company. For a local trial, run `cargo v2-dev --network-demo` from the workspace root. The native demo starts Express, Edison, First Street and Eight Bay. Pick a station, follow a car with **F**, cycle with **N**, or select a cabinet and press **Z**, **M** or **K** to inspect it. Open **Manage** to review operations, prices and power. Every tab can explore independently.

See the [control inventory](controls/README.md) for each interaction and its current coverage. The [HUD checks](HUD_PARITY.md) explain how to compare modes and which game features still need work.

## One game and one simulation per network

```mermaid
flowchart TD
    Game["kilowatt_tycoon · shared game HUD and 3D scene"] --> Mode{Launch mode}
    Mode -->|Solo| Solo["Local company and simulation systems"]
    Mode -->|Connected| Session["Per-tab Session and projection"]
    Solo -->|State| ECS["Same game components, menus and controls"]
    Session -->|Confirmed state| ECS
    ECS -->|Local input| Solo
    ECS -->|Player intent| Session
    Session <-->|Commands, observations and grant| Host["Private embedding host"]
    Host -->|Step, execute, save, restore| Company["kilowatt_tycoon · network::Company"]
    Company -->|Company observations| Host
    Company --> Network["kwt-server · Network"]
    Network --> Stations["kwt-engine · one station world per site"]
    Solo --> Engine["kwt-engine · shared simulation rules"]
```

* [Startup](../src/lib.rs) selects the authority before registering systems. Both modes load the same game assets and use the same [v2 scene](../v2/live/mod.rs), regular sidebar, hero, inspectors and game menu. Connected play skips the local simulation, campaign entry, save handling and external API plugins. Its menu leaves the game in Playing. One tab can read Controls or change sound and units while another tab operates the network.
* [Session](../src/network.rs) tracks observations and the current grant. [Projection](../src/network/projection.rs) applies the displayed site's installation, readings and actors to the game world. Camera, site choice, focus, local drafts and entity handles belong to one tab. The [ownership controls](../v2/live/deck/network.rs) occupy the solo time controls' regular space.
* [Company](../src/network/company.rs) owns the shared game state, including progress, money, the lot and one hero per site. It wraps the existing [Network](../crates/kwt-server/src/network.rs). Advance only the company, in bounded batches of fixed 30 Hz steps. Restore its checkpoint to recover both game and station state. A standalone network is sufficient for an operational simulation. Its station-only observations omit the company and property data needed for gameplay.
* Each [station](../crates/kwt-engine/src/headless/station.rs) advances vehicle motion, parking, admission, physical connector operations, energy, meters and repairs. [Connector animation](../v2/live/handling/network.rs) samples the confirmed stage and progress. Additional tabs never schedule extra simulation steps.

## Artifacts

| Artifact | Contents | Consumer |
| --- | --- | --- |
| `kwt-engine` | Shared simulation and installation rules. Wasm includes the two TMX files and their shared TSX directly from the source tree. Native uses the filesystem. | Game and network library |
| `kwt-server` | Rust library with `Network`, commands and observations. The native CLI remains available. | Host links the library into its own build. The game reuses the command and observation types. |
| `target/kwt-game-web.tar.gz` | Normal Trunk release with HTML, JS, game Wasm, both art qualities when available, audio and startup packs | Static web root for solo and connected games |
| `target/wasm-company/` | [GameCompany test consumer](../examples/wasm_company.rs) with generated bindings | Filesystem-free company and two-tab game tests |
| `target/wasm-network/` | Station network test consumer with generated bindings | Standalone network acceptance test |

After [web setup](../README.md#wasm), run `npm --prefix v2 run game:bundle`. The unpacked release is in `target/kwt-game-web/`. Keep the entire build together, including its relative paths. Serve the compressed sidecars alongside the original files. Use the same layout revision in the host and client. Only the frontend needs art and audio.

## Page integration

Start the game with `?network`. Attach the page integration before launch or use the existing `window.wasmBindings` if it has already initialized. Trunk dispatches `TrunkApplicationStarted` when the bindings are ready. The [bindings](../v2/live/network/web.rs) are synchronous. An invalid input throws an error the page can handle.

| Call | Behavior |
| --- | --- |
| `networkSnapshot(json, true)` | Join, recover after a gap, replace a subscription or restore. Supply a complete nonempty `Company::snapshot_for` result for gameplay. This clears queued input, interpolation history and any previous grant. |
| `networkControl(json)` | Supply the current connection's network-wide control state. Send after every join or resync. |
| `networkSnapshot(json, false)` | Supply a later tick for the same network and ordered site list. Prefer `Company::snapshot_since` for events between updates. Invalid layouts, mismatched site ticks and stale updates leave the prior picture intact. |
| `networkPresent(tick)` | Optional fractional presentation tick between the last two snapshots. Positions and angles interpolate. Meter readings, attempts and other discrete state change at the confirmed boundary. The default is the latest tick. |
| `networkTakeIntents()` | Drain a JSON string with `revision` and `intents`, or return `undefined` when empty. Each item carries either the existing `command` or a `control` request. The queue holds at most 32 items. |
| `networkDisconnect()` | Keep the last confirmed scene, clear queued input and revoke local control until a full resync and fresh grant. |

For example, a page can use the following callbacks with its own connection. The callback arguments named `json` are strings. The page should stop forwarding updates from an old connection before rejoining.

```js
function gameCallbacks(game, submit) {
  return {
    join(snapshot, grant) {
      game.networkSnapshot(snapshot, true)
      game.networkControl(grant)
    },
    update(json) { game.networkSnapshot(json, false) },
    control(json) { game.networkControl(json) },
    draw(tick) { game.networkPresent(tick) },
    flush() {
      const json = game.networkTakeIntents()
      if (json !== undefined) submit(json)
    },
    disconnect() { game.networkDisconnect() },
  }
}
```

Pass `window.wasmBindings` and the host's submission function to `gameCallbacks`. Call `flush` regularly while connected, including on tabs awaiting control. The page can omit `draw` to show the latest tick immediately.

The host supplies transport, scheduling, routing, access checks, credentials, persistence and deployment. A host can publish snapshots less often than it steps the network. For example, three ticks per observation gives ten updates per simulated second. Call `networkPresent` to interpolate during playback. A paused stream cannot advance gameplay. Browser frames never call `Company::step`.

Use the last delivered `event_cursor` for that connection when building the next update. The optional `transitions` batch covers that cursor through the new observation. For example, a fault can start and clear before the next picture. The game can then record both changes. A fresh subscription or an expired cursor needs a full snapshot and a fresh grant. A full snapshot establishes the baseline without replaying the history.

Keep the browser payload scoped to what the recipient may see. `snapshot_for` filters sites for presentation. It also includes company-wide fields. The game only consumes the [snapshot fields](../src/network.rs) it needs, so the host can omit tokens, traces and unrelated company data. Keep credentials and checkpoints outside the browser. Preserve integer identifiers when forwarding JSON.

### One controller across all sites

Control is assigned to an individual connection. The same person opening a second tab has a second connection. The host sends each tab an individualized view. For example, while a request is pending the current controller might receive

```json
{"revision":7,"owner":"Alex","yours":true,"requested_by":"Sam","waiting":false}
```

Sam receives the same revision and owner with `yours: false` and `waiting: true`. Use `owner: null` and `yours: false` for an unclaimed network. Increment the revision for each change, including requests. Every tab can navigate and inspect. The controller can release control or grant a pending request. Only the host can make a grant effective.

1. Drain intents and check the authenticated connection and revision against current host state. Recheck at application time. A UI indicator cannot authorize a write.
2. Handle `request`, `handoff` and `release` in the host. Choose host policies for disconnect, expiry and competing requests. Send the new control state to every tab. A change of revision drops stale queued input.
3. Check the intended network, connection grant and permitted site. For an authorized game command, call `Company::execute_game` with a typed `GameCommand`, or `Company::execute_json` on the command object serialized as JSON. The game validates the network, site, installation and applicable charger or physical attempt. Keep trusted network operations separate. Distinguish applied, pending and rejected outcomes. Publish confirmed changes to every subscriber. Pending equipment work can take several ticks.
4. On connection loss, signal disconnect. After reconnect, replace the picture and grant control explicitly. Do not replay old commands.

### State needed for the scene

The layout revision establishes a compatible base map. Use the company's current lot and equipment for player edits. The installation revision changes with equipment edits. Address an outlet with its stable charger identity, and a physical contact with its attempt, visit and optional session. Use the displayed station and current grant when deciding which action is available.

Visits supply vehicle, inlet, pose, charge target, energy and handoff progress. Outlets supply leads, contact, fault, withdrawal, power and meter readings. Paint and wardrobe derive from visit identity. Technician position comes from the station. The property supplies the site's upgrades, pricing strategy, traffic, hero and cart.

A host with additional sidewalk pedestrians may include an optional `people` object on each site. Keys are stable local actor IDs. The [interpolation fixture](../src/network/tests.rs) uses positions in site-local game coordinates, heading in radians, distance walked in metres and a wardrobe index. The game draws those actors with its existing rigs. The network does not simulate those extra pedestrians.

## Verification

Run these from the checkout root. Install the matching [Wasm tools](../tools/network/README.md#run-the-network-without-a-filesystem) first.

```sh
cargo test --locked -p kwt-server --lib
cargo v2-check network::tests
cargo v2-check live::schedule_test
sh tools/network/test-wasm.sh
tools/network/test-company.sh
npm --prefix v2 run game:bundle
npm --prefix v2 exec -- playwright install chromium
KWT_GAME_DIST=target/kwt-game-web npm --prefix v2 run test:network
```

The two scripts build different test guests. The [browser test](../v2/tests/network-3d.mjs) also accepts the default `dist/` produced by `trunk build`. It loads two tabs from staged files, drives real game controls, changes sites independently, transfers authority, restores the network in a fresh Wasm instance and compares the resulting meter and session state. No hosted service is required.
