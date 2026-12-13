# Connected play in the v2 game

Open the regular game with `?network` to let an embedding page supply the company. For a local trial, run `cargo v2-dev --network-demo` from the workspace root. The native demo starts Express, Edison, First Street and Eight Bay. Pick a station, follow a car with **F**, cycle with **N**, or select a cabinet and press **Z**, **M** or **K** to inspect it. Open **Manage** to review operations, prices and power. Every tab can explore independently.

The [v2.0 release scope](V2_RELEASE_PLAN.md#connected-scope-for-v20) covers running an existing network. Open Garage to inspect the crew, queue and equipment. Use field repairs and technician dispatch for shared service. Campaign setup, property rental, hands-on workshop jobs, player fleet and return bookings, theft, hacking and security purchases stay in solo play.

See the [control inventory](controls/README.md) for each interaction and its current coverage. The [HUD checks](HUD_PARITY.md) explain how to compare modes and which game features still need work.

## Try the installed host

Build the pair with `make web` after [web setup](../README.md#wasm). From the checkout root launch the packaged demo with `node target/kwt-host/examples/serve.mjs`. To use the same two archives in a new directory, copy them there and run

```sh
mkdir game
tar -xzf kwt-game-web.tar.gz -C game
npm install --offline --ignore-scripts --no-audit --no-fund ./kwt-host.tar.gz
node node_modules/@kwt/host/examples/serve.mjs ./game
```

1. Open the printed `?network` link twice. The first tab controls Express, Edison, First Street and Eight Bay. The other can observe any site.
2. Open **Manage → Pricing**. Raise the energy price in the first tab. Check the confirmed change in both tabs. Try the same action in the second tab and look for **View only**.
3. Request control in the second tab. Open its menu and grant the request from the first tab. Close the menu and release control. The host clock keeps running throughout.
4. Close the tabs and stop Node with Ctrl+C. The demo keeps the company in memory. Restarting the process creates a new company.

For [lower graphics load](MOBILE.md#tablet-graphics) on a tablet, open the same host with `?network&quality=low`. Each tab can choose its own graphics setting.

The [server](../examples/connected/serve.mjs) binds to loopback and admits local users as new players. It assigns an opaque token per connection, checks the origin and serves the public build plus one [page script](../examples/connected/connect.js). The [Node host](../examples/connected/wasm-host.mjs) uses the shared [player sessions](../crates/kwt-company/src/player/sessions.rs) to check the grant revision, connection and network scope at application time. It accepts game commands and ownership requests. Users of this demo can see all four sites. Keep the host archive, credentials and checkpoints outside the served directory. A deployed application must supply authentication, permissions and durable storage.

The page sends one poll at a time. It retries a lost command reply once with the same request numbers. If an observation times out after 30 seconds, the page also retries once with the same tab, tick and event cursor. This lets a slow first render finish without losing control. A refused observation or a failed retry disconnects the tab and starts a fresh session.

The host follows the [player session policy](PROTOCOL_INTEGRATION.md#player-sessions-without-node): a repeated request returns the saved result, and an expired or conflicting one is refused. A new request can repeat the same action. The [offline tests](../tools/network/test-connected.mjs) checkpoint the company, grants and reply history together after the first step, replace the host and retry. Persist that whole private record, plus any adapter state and outstanding peer requests, atomically before acknowledging durable writes.

To use your own company, [attach the Node server](PROTOCOL_INTEGRATION.md#attach-the-game-to-an-existing-company) with `serve(directory, { host: new Host(company) })`. Your scheduler retains control of time and your application owns shutdown. You can also use `Host.join`, `Host.poll` and `Host.leave` with your own private transport.

## Connect to a native Rust company

After `make web`, run these commands from the checkout root. On Windows use `game_host.exe`.

```sh
cargo build --locked -p kwt-company --example game_host
node target/kwt-host/examples/native.mjs target/kwt-game-web target/debug/examples/game_host
```

Open the printed URL in two tabs. The [Rust application](../crates/kwt-company/examples/game_host.rs) supplies Express at site 23 and Edison at site 41. Switch the observer to site 41. Keep the controller on site 23 and raise its price in Manage. The observer can inspect either station and request control. The native application owns both sites, advances them even with no open tabs, and limits catch-up to 30 ticks per wake.

The [loopback bridge](../examples/connected/native.mjs) starts the executable as a child process. It serves the same game and [connection script](../examples/connected/connect.js) used by the Wasm demo. It checks the Rust application's compatibility data, assigns tokens and forwards private requests over standard input and output. The browser receives only its own response. On Ctrl+C the server closes the pipe. This demo keeps state in memory.

For your own Rust HTTP service, [handle the player batch](#handle-a-batch-in-rust) directly. You can also supply [asynchronous handlers](PROTOCOL_INTEGRATION.md#serve-the-page-with-a-different-backend) to the Node page server. Keep sign-in, permission checks and persistence in your application. Never expose the pipe or serve the private host archive.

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
* [Company](../crates/kwt-company/src/company.rs) owns the shared game state, including progress, money, the lot and one hero per site. It wraps the existing [Network](../crates/kwt-server/src/network.rs). Advance only the company, in bounded batches of fixed 30 Hz steps. Restore its checkpoint to recover both game and station state. A standalone network is sufficient for an operational simulation. Its station-only observations omit the company and property data needed for gameplay.
* Each [station](../crates/kwt-engine/src/headless/station.rs) advances vehicle motion, parking, admission, physical connector operations, energy, meters and repairs. [Connector animation](../v2/live/handling/network.rs) samples the confirmed stage and progress. Additional tabs never schedule extra simulation steps.

## Artifacts

| Artifact | Contents | Consumer |
| --- | --- | --- |
| `kwt-engine` | Shared simulation and installation rules. Native and Wasm can use the same [bundled layouts](ENGINE.md#network-and-site-ownership). Set `KWT_MAPS` on a native server to select an external directory. | Game and network library |
| `kwt-server` | Rust library with `Network`, commands and observations. The native CLI remains available. | Host links the library into its own build. The game reuses the command and observation types. |
| `target/kwt-game-web.tar.gz` | Normal Trunk release with HTML, JS, game Wasm, both art qualities when available, audio and startup packs | Static web root for solo and connected games |
| `target/kwt-host.tar.gz` | Private company and adapter bindings, declarations, manifest and runnable examples | Install under Node or load the Wasm in a private host |
| `target/wasm-company/` | [GameCompany test consumer](../examples/wasm_company.rs) with generated bindings | Filesystem-free company and two-tab game tests |
| `target/wasm-network/` | Station network test consumer with generated bindings | Standalone network acceptance test |

After [web setup](../README.md#wasm), run `npm --prefix v2 run game:bundle`. The unpacked release is in `target/kwt-game-web/`. Keep the entire build together, including its relative paths. Serve the compressed sidecars alongside the original files. Use the same layout revision in the host and client. Only the frontend needs art and audio.

## Page integration

Start the game with `?network`. Attach the page integration before launch or use the existing `window.wasmBindings` if it has already initialized. Trunk dispatches `TrunkApplicationStarted` when the bindings are ready. The [bindings](../v2/live/network/web.rs) are synchronous. An invalid input throws an error the page can handle.

On the packaged network page, run `await window.kwGameReady` after the bindings become available and before requesting a seat. The launcher resolves this promise when the engine leaves its loading screen. The [page connector](../examples/connected/connect.js) waits so that a slow first scene cannot use up the session’s idle timeout. Closing the tab during startup leaves the seat available.

| Call | Behavior |
| --- | --- |
| `networkCompatibility()` | Return JSON for the game version, command and snapshot interface, clock frequency and layout revisions. [Check compatibility](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades) before granting a tab control. |
| `networkSnapshot(json, true)` | Join, recover after a gap, replace a subscription or restore. Supply a complete nonempty `Company::snapshot_for` result for gameplay. This clears queued input, interpolation history and any previous grant. |
| `networkControl(json)` | Supply the current connection's network-wide control state. Send after every join or resync. |
| `networkSnapshot(json, false)` | Supply a later tick for the same network and ordered site list. Prefer `Company::snapshot_since` for events between updates. Invalid layouts, mismatched site ticks and stale updates leave the prior picture intact. |
| `networkViewSite(siteId)` | Select a station by numeric ID from the current snapshot. Local to this browser, including spectators; emits no intent. Unknown IDs throw without changing the view. |
| `networkPresent(tick)` | Optional fractional presentation tick between the last two snapshots. Positions and angles interpolate. Meter readings, attempts and other discrete state change at the confirmed boundary. The default is the latest tick. |
| `networkTakeIntents()` | Drain `{revision, requests}` as a JSON string or return `undefined` when empty. Each request contains `{id, intent}` with one game `command` or a `control` request. Keep the ID and intent together on retry. |
| `networkOutcome(request, json)` | Give the originating tab the `CommandOutcome` JSON for this request. Returns false for an unknown, expired or already handled reply. A grant or control update still goes through `networkControl`. |
| `networkSaveStatus(json)` | Optional. Report the host’s storage state independently of the clock. Returns false for a disconnected game, another network or a stale or repeated revision. |
| `networkDisconnect()` | Keep the last confirmed scene, clear queued input and revoke local control until a full resync and fresh grant. |

If the application persists the company, it can include a `save_status` on the response from its own `PlayerHost.poll`. The [example page](../examples/connected/connect.js) forwards this to the game. Use `{ network_id, revision, state }` with an increasing unsigned 32-bit revision per network, maintained across restarts. Import `HostSaveState` from `@kwt/host` or `@kwt/host/node`. Report `Failed` when a write fails and `Retrying` when starting another attempt. Use `Stored` only after the private transaction commits. The bell shows a confirmation when saving recovers. Regular successful saves stay quiet. Keep the checkpoint, tokens and error details on the host. Leave the field out for in-memory applications. Observations and command receipts alone say nothing about durability.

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
    outcome(request, json) { return game.networkOutcome(request, json) },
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

### Handle a batch in Rust

Use `kwt-company` with its default features. The [protocol example](../examples/protocol_host.rs) runs the same single-controller policy as the installed [Node host](../examples/connected/wasm-host.mjs). It refuses an observer write, restores an active visit with both protocol adapters, retries a lost player outcome and stops the visit through OCPI.

```rust
use kwt_company::{Company, player::{PlayerSessions, PollRequest}};

// Authenticate the caller before resolving its private connection token.
// Create one session table per company and keep it between requests.
fn poll(
    company: &mut Company,
    players: &mut PlayerSessions,
    token: &str,
    now_ms: i64,
    body: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let request: PollRequest = serde_json::from_str(body)?;
    let response = players.poll(company, token, now_ms, request)?;
    Ok(serde_json::to_string(&response)?)
}
```

1. Construct `PlayerSessions::new(&company)` once. Compare the game’s `networkCompatibility()` JSON with `Company::compatibility()?`, then call `players.join(token, now_ms)?` for each authenticated connection. The host supplies a fresh opaque token and integer Unix milliseconds. Only admit users allowed to see and operate the entire company. The first tab controls it. Other tabs can request control.
2. Poll with `{}` for the opening frame. On later polls send `{"tick":42,"cursor":8,"batch":null}` using the last delivered tick and event cursor. Replace `null` with the decoded `networkTakeIntents()` object when present. Send only the response to that connection. The [page](../examples/connected/connect.js) applies the optional snapshot, current grant and replies in order. At the same tick a valid cursor allows a response without a snapshot. An expired cursor or future tick triggers a full resync and refuses new writes from that view.
3. Keep the simulation on one scheduler. Call `players.leave(token)` on disconnect and `players.expire(now_ms)` when idle. Poll and join also expire idle connections. The limits are in [player sessions](PROTOCOL_INTEGRATION.md#player-sessions-without-node).
4. Persist `players.checkpoint(&company)?` in the same private transaction as the company, adapters and outstanding work. A company checkpoint alone omits connection tokens and retry records. Use `PlayerSessions::restore(&company, &saved)?` before the first retry. The policy checks the network ID, start epoch, tick, event cursor and grant consistency. Keep saved records from separate forks together with their own company even if those coordinates match.

For restricted site access or a different ownership policy, implement your own handler. The game and the host use the same [player messages](../crates/kwt-company/src/player.rs). Serialize `kwt_company::player::Control` separately for each connection. Decode the string from `networkTakeIntents()` with `serde_json::from_str::<kwt_company::player::Batch>`. The decoder checks the complete envelope, up to 32 requests and strictly increasing positive request numbers.

1. Authenticate the connection and check its network and site permissions. Bind a request number to that connection, grant revision and intent. A matching retry gets the recorded outcome. Reject reuse with different content.
2. Before applying each new request, recheck the control revision. A transfer earlier in the same batch can invalidate later input. Handle `Intent::Control` in your ownership policy.
3. For an authorized `Intent::Command`, pass its `GameCommand` to `Company::execute_game`. Send the originating tab the request number and the serialized `kwt_company::server::CommandOutcome`. Record results with the company checkpoint before acknowledging durable writes.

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

### Concurrent edits and retries

The player protocol uses optimistic concurrency. These checks have different scopes.

| Field | What it protects |
| --- | --- |
| Batch `revision` | The [host](../crates/kwt-company/src/player/sessions.rs) checks the current controller and grant before applying a new command. |
| Command `installation` | The [company](../crates/kwt-company/src/company.rs) checks the equipment revision at the targeted site. A refit invalidates an old edit, including a sale on a pad with a new charger. Meter changes leave it valid. |
| Per-connection request `id` | If a reply is lost, retry the identical request and revision. The host can return its recorded outcome without a second charge, including after a [handoff and restore](../crates/kwt-company/src/player/tests.rs). A conflicting or expired retry fails. |

These fields travel in the message body. The equipment check plays the same role as HTTP `If-Match`. The [placement client](../src/network/placement.rs) submits one distinct cell at a time. An applied edit at installation 17 requires both its own receipt and a view showing 18 before the next cell can go out. A rejected cell leaves 17 valid if the equipment is unchanged. Seeing 19 instead cancels the remaining drag. Start a fresh placement after changing sites, tools or control.

### Feedback and activity

For each `{ id, intent }` in `batch.requests`, let `host.poll` check the current grant and execute the command. With a custom policy, check authorization, call `executeGame(company, intent.command)` and return the result to that connection using `networkOutcome(id, JSON.stringify(outcome))`. Forward the outcome unchanged, including its tick and event cursor. Supply a display-safe reason for host refusals. The host handles `intent.control` and sends the updated grant. Each ID correlates feedback within a connection. The host checks authority and remembers previous outcomes for retries.

For a reboot, bind `fault_revision` to the selected outlet in the displayed frame. Two successive faults may both have no technician ticket. The host checks the current installation, charger and fault revision and chooses a soft reboot for communication or payment issues, or a hard reboot for firmware. The two cooldowns are independent.

A dispatch names the technician incident instead. A pending request creates one work order. Follow `calendar.orders` by its site, `charger_id` and incident through travel, work and the technician’s departure. The current attempt’s net `invoice_cents` appears after settlement, including zero for a fully covered visit. Its absence during work means the bill is still open. Never attach a historical invoice to replacement equipment by pad or array position.

When a customer cannot unplug, **Watch** follows that visit locally for either role. A latch already stuck when charging ends waives the idle fee. The customer still pays for the energy delivered. The controller can send the operator for free with **H** or call a technician. Both actions name the current charger and incident. The operator uses a repair order at zero cost. A late Stop cannot interrupt work. Recall explicitly stands the operator down. The host rejects another responder for the same jam and rechecks the ticket on arrival.

Applied and rejected replies settle the request. A pending reply means the physical action still has to finish. For example, accepting a driver can precede both power delivery and the first meter sample. Either the reply or the new observation can arrive first. The HUD matches the exact visit, session or repair attempt. When a new visit or fault takes over the charger, the old request cannot confirm work on its replacement. The host sends the observation first. A rejection at that same tick can still explain the conflict to the requesting tab, for example `fault changed` after a reboot. The next observation expires that request. Handoff, resync and disconnection clear outstanding replies immediately. Confirmed events remain in shared history. A card follows the charger ID across a refit only while the original visit awaits admission or the same reported fault remains active. High-frequency hero movement uses the observed pose. A changed price, cash balance or charge reading always comes from a confirmed observation.

The company keeps the latest 48 activity records, including changes between snapshots, in its checkpoint. Each snapshot contains only records for its visible sites plus company-wide milestones. A full join fills the regular notification history without replaying cards. Keep the activity sequence and the work calendar when forwarding frames. Each tab owns its unread flags, dismissed cards, navigation and tips. A power shortcut carries the original activity sequence. The company checks the originating lot, period, current event and unlocks before applying it.

Each [driver](../crates/kwt-engine/src/driver.rs) owns their patience level and remaining balance. The [company](../crates/kwt-company/src/company/activity.rs) supplies a waiting cost factor from the site's amenities and promotions. The [engine](../crates/kwt-engine/src/lifecycle/departure.rs) applies it and the current weather to that driver's personal rate. A purchase or sale changes future waiting costs without resetting a driver's patience.

Sustained critical heat can trip a station. An overload record with a nonempty `failed` list identifies the affected transformer pads and supersedes the heat warning. Each ignition costs $5,000 and 10 reputation. The host starts automatic suppression immediately and completes it after ten seconds of shared time. The crew’s deadline survives a restore. Remove the wreck for no refund and install a replacement to restore power. No tab needs to be watching the site.

### Weather and power

Each site publishes `weather` with the current condition, base temperature in Fahrenheit and two forecast periods. The [engine](../crates/kwt-engine/src/weather.rs) applies the location’s climate offset once. Continuous stations advance every eight hours from their initial local schedule. A clock adjustment changes local daylight without rerolling the forecast. Restoring the station preserves its forecast and random stream. Hover the temperature for the outlook and its effects.

Solar follows local daylight and the [weather multipliers](GAMEPLAY.md#weather-and-news) of the solo game. The meter accounts for local consumption, storage, curtailment and sales after that.

**Open breaker** in a charger's inspector cuts that charger. **Manage → Power controls → Open main breaker** cuts every charger at the current site and leaves other sites running. Only the controller can operate them. A charger needs both handles closed. An open breaker ends the sale at the current meter reading. Closing it keeps any withdrawal or load limit. To pause and keep the session open, use the session pause control.

Manage → Power controls can cap grid purchases for 15 minutes. The operator and utility each own one ceiling at the site meter. The host publishes both in `import_limits`, the lower active value in `import_limit_kw` and actual draw in `grid.current_kw`. Clearing a preset removes only the operator ceiling. Cabinet limits and the charging power target stay in force.

### Authoritative time

Start the shared Company with a [UTC epoch and site offsets](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run). Every tab receives the same `clock` on a snapshot, even if it views a different station. UTC controls the company reporting day. The selected site's `local_seconds` controls its displayed time, tariff and demand. The host services overdue ticks and records changes to local offsets. Clients interpolate motion between accepted frames, retain the last committed readings during a disconnection and resync on a new timeline. Connected play has no local pause or speed control. Demand Blitz lasts exactly four hours on this clock. Carbon credits use delivered energy through UTC midnight, including unfinished visits. Day one uses the starting market rate. Later rates are drawn from the regular market range with a seed from the UTC reporting date, so replay and restore agree.

For an external CSMS, call `createCompany({ networkId, sites })` and [attach the adapters](EMBEDDING.md#attach-charging-protocols-in-node) to that same company. Restore the owner and adapters together on restart. The host catches up from the saved epoch with `ticks_due(Date.now())`. The solo game's `OCPP_ENDPOINT` stream follows its own game speed. Connected play leaves external connections with the host.

The native `--network-demo` starts at simulated noon with 24 seconds of accelerated fixture traffic already processed. It uses the same Company deadlines for subsequent frames, so a slow frame delays the next update without dropping any simulation steps.

### State needed for the scene

The layout revision establishes a compatible base map. Use the company's current lot and equipment for player edits. The installation revision changes with equipment edits. Address an outlet with its stable charger identity, and a physical contact with its attempt, visit and optional session. Use the displayed station and current grant when deciding which action is available.

Visits supply vehicle, inlet, pose, charge target, energy and handoff progress. Outlets supply leads, contact, fault, withdrawal, power and meter readings. Paint and wardrobe derive from visit identity. Technician position comes from the station. The property supplies the site's upgrades, strategy, tariff, grid event, rolling power history, radio readings, connector demand, traffic, hero and cart. The service calendar supplies bookings and travel. Garage uses these readings to launch the regular inspector. The hands-on workshop remains a solo activity.

A host with additional sidewalk pedestrians may include an optional `people` object on each site. Keys are stable local actor IDs. The [interpolation fixture](../src/network/tests.rs) uses positions in site-local game coordinates, heading in radians, distance walked in metres and a wardrobe index. The game draws those actors with its existing rigs. The network does not simulate those extra pedestrians.

## Verification

The browser runner, test coverage, HUD review and extended trial are in [verify connected play](../tools/network/README.md#verify-connected-play).
