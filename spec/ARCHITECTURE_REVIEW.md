# Architecture review after the Bevy upgrade

Reviewed 2026-12-19 on `v2` at `ba4ddce`. The replay and autosave fixes landed in `780c858` and `58b0f95`. Use the [release tracker](V2_RELEASE_PLAN.md) to claim work and record release evidence. This review explains which changes to make first and how to test them. The [architecture guide](ARCHITECTURE.md) describes the running game.

## Decision

Keep one simulation per station, one clock per connected company and one game world per client. Keep the 2D and 3D cameras on that world. Keep the [company library](../crates/kwt-company/src/lib.rs) independent of the client. Compare the same commands and checkpoints through both the game and an external host. Keep the protocol adapters independent of the renderer and the host's transport.

The highest risks are where one action crosses independently updated state. A build touches the network, equipment, operator and ledger. A reply can arrive before or after the next picture. An edited setting can be serialized correctly and still fail to trigger a save. Start with these behaviors before reorganizing large files.

## Scope and ownership

A static inventory at the review revision covered all 808 tracked Rust files, including examples and tests. It found 609 component and 219 resource declarations by attribute. These counts include markers, test fixtures and feature-specific declarations. Runtime counts depend on the selected features and game state. The deeper checks below follow selected paths across modules. They do not certify every branch or platform.

| Area | Rust files | Responsibility and review result |
| --- | ---: | --- |
| [kwt-engine](../crates/kwt-engine/src/lib.rs) | 87 | Owns site, grid, navigation, equipment, vehicle, queue, handling, session, metering, dispatch, power, pricing, RF, repairs, fleet and clock rules. [Schedule](../crates/kwt-engine/src/schedule.rs) orders the shared phases. Keep headless, campaign and test fixtures on the same rules. |
| [kwt-server](../crates/kwt-server/src/lib.rs) | 29 | Owns network time, station coordination, identities, commands, observation, journal, business reporting, equipment changes, scenarios and checkpoints. The CLI, pump, scale and replay use this same API. Keep historical IDs stable through refits. |
| [kwt-ocpp](../crates/kwt-ocpp/src/lib.rs) and [kwt-ocpi](../crates/kwt-ocpi/src/lib.rs) | 12 + 7 | OCPP 1.6J and 2.0.1 own station configuration, profiles, metering, transactions and wire formats. OCPI owns roaming projection, commands, profiles and wire formats. Both consume the server event timeline. Keep outstanding requests with the matching checkpoint. |
| [Game library](../src/lib.rs) and [entry point](../src/main.rs) | 249 | Components, resources, systems, hooks, events and observers implement the campaign. States, UI, helpers, audio, data, API and errors connect it to a player. Save, return visits and weekly reports span shifts. At review time Company and the network client shared this crate. See ARCH-002 below for the split. Solo OCPP, OCPI, OpenADR and protocol feeds need separate coverage from host commands. |
| [Live client](../v2/live/mod.rs) | 376 | Scene, models, terrain, lighting, actors, camera, HUD, menus, picking and Garage share the world. Field work and handling cross into gameplay. Network projection, imports, Explore and campaign startup must each install only the applicable writers. Keep capture, recording and verification paths out of gameplay decisions. |
| [3D geometry](../v2/bevy/) | 27 | Charger, vehicle, scenery and surface builders supply geometry used directly by the live client. Retain these modules when cleaning tools. They do not own station state. |
| [Examples](../examples/) and [integration tests](../tests/) | 3 + 18 | Exercise public Rust entry points, Wasm exports, recovery, campaigns and controls. Add external consumer checks so workspace features cannot hide a missing dependency. |

Outside Rust, the [page](../index.html), [browser scripts](../assets/js/), [site import contract](../v2/site-import/), [model tools](../v2/tools/), [host packaging](../tools/network/), [browser tests](../tests/e2e/) and [CI](../.github/workflows/ci.yml) connect those boundaries. Validate asset and binding versions at packaging time. Keep host credentials and authority out of the public game bundle.

## Findings in priority order

### 1. Preserve edits and detect replay differences

- [x] **Closed-station autosave.** [The save stamp](../src/save.rs) included battery mode and omitted the editable peak-shaving threshold. The setting changed from 60% to 65% and Continue restored 60%. The stamp now includes the threshold. A [regression test](../src/save/tests.rs) uses the real strategy control and a new app reading the same folder.
- [x] **Multi-site replay.** [Outlet installation](../crates/kwt-server/src/observe.rs) scopes a charger serial to its location. The [replay](../crates/kwt-server/src/bench.rs) compared raw observations, so the second site always failed. Project only the expected location into each fixture. Check the actual event against its local outlet and compare the ordered visits, meter readings, receipts and bill. This rule applies to the fixed fixture. Historical outlet indexes in a refitted network belong to the installation at emission. See SRV-003.
- [x] **QA-002.** The [closed-station tests](../src/save/tests.rs) change and reload each of the 18 strategy controls independently. An unchanged second pass leaves the backup alone. [Company recovery](../src/save/tests/recovery.rs) rejects other formats and preserves active equipment and agreed rates. [Audio settings](../src/save/storage/audio.rs) belong to the device. A saved company no longer stores them.

### 2. Give an embedding host a retry contract

The [session tracker](../src/network/feedback.rs) correlates replies and discards duplicate responses. [GameCompany.execute](../examples/wasm_company.rs) accepts a command body. Repeating the same `EnergyPrice` increase at tick zero on EightBay, seed 42, returned two applied results and moved the price from $0.45 to $0.50 to $0.55. This matches the [existing contract](CONNECTED_PLAY.md#page-integration). Lost replies become a problem when an embedding host retries a write. Two intentional clicks still need to work.

- [x] **NET-002 / HUD-003.** The [installed loopback host](../examples/connected/runtime.mjs) validates the tab and current grant before applying a command. Its checkpoint keeps the company, grants and the last 64 replies per tab together. A duplicate receives the original result. A conflicting or expired request requires correction or resync. Production authentication and durable storage belong to the embedding application.
- [x] **Acceptance.** The [host tests](../tools/network/test-connected.mjs) lose a reply, restore and resend. A second click carries a new number and applies once. A pending Stop retains the attempt and result across two restarts and produces one receipt. The [browser test](../v2/tests/embedded-3d.mjs) drops an actual HTTP response and checks handoff.
- [x] **Clock.** The page receives the outcome separately, then includes the change in the next scheduled snapshot. [Session::push](../src/network.rs) requires a strictly newer tick. Joining or retrying does not advance the simulation.

### 3. Make construction and settlement easier to audit

A rejected cabinet sale could still change the station. Injecting a pending kit into the campaign reproduced an equipment removal and a journal cursor advance from 5 to 6. Both the campaign balance and the returned status implied that nothing had happened.

- [x] **ARCH-002 / NET-004.** [Company construction](../crates/kwt-company/src/company/construction.rs) stages the lot and ledger, rejects pending scene work and prepares the purchased kits. [Network installation](../crates/kwt-server/src/installation.rs) validates serial capacity and the [station](../crates/kwt-engine/src/headless/station/installation.rs) checks the entire order before applying it. New units have their cable, finish and admission mode before the first equipment event. Committing the staged ledger and operator target needs no further fallible lookup.
- [x] **Acceptance.** [Company tests](../crates/kwt-company/src/company/tests.rs) cover rejected sales, invalid restore and an unrelated live visit through a checkpoint. [Network tests](../crates/kwt-server/src/tests.rs) reject duplicate, retained, unknown and mismatched pads and invalid finishes, then verify an immediate successful installation. The tests compare the original cursor, serial, equipment, campaign snapshot and the eventual business report.
- [x] **Posting ownership.** [Network accounts](../crates/kwt-server/src/operations.rs) expose typed postings and their unique keys. [Company settlement](../crates/kwt-company/src/company/accounts.rs) uses those kinds for utility, fleet and repair entries. Both ledgers round each repair debit and credit separately. A three-visit regression caught a one-cent error from rounding cumulative cabinet expenses. The [tests](../crates/kwt-company/src/company/tests.rs) compare cash, orders and reports after each restart.
- [ ] **PROTO-004.** Match the physical register, protocol samples, sessions, receipts, idle fees and ledger across a tariff change and midnight. Repeat with a restored session and reversed limit removal.

### 4. Extract Company behind a tested contract

The old `src/portable.rs` file selected resource, helper, component and system modules again for builds without graphics. A new rule or import could compile in only one configuration. The [shared library](../crates/kwt-company/src/lib.rs) now declares these modules once. The root `headless` feature also enables the solo feeds and their graphics dependencies. The renderer-free host uses `--no-default-features --features host-protocols`.

- [x] **ARCH-002.** The [company host example](../crates/kwt-company/examples/company_host.rs) compares ticks and event cursors on every step and samples delivered energy, calendar, business reports and cents through two restores. The same fixture before and after extraction reached tick 2700, event 292, one 350 Wh sale and a 20,025-cent repair across UTC midnight. [The client](../src/network.rs) keeps the existing public imports and owns local grants, session projection, browser bindings and presentation. [The library](../crates/kwt-company/src/company.rs) owns commands, frames and checkpoints.
- [x] **ENG-001.** In `d3c5d2c`, [station and network examples](../tools/network/test_rust_consumers.py) build in separate applications with their own dependency resolution. Binaries run from an unrelated directory with bundled map bytes. The [layout tests](../crates/kwt-engine/tests/headless.rs) compare all four layouts with explicit directories and reject missing inputs.
- [ ] **SRV-002.** A Company consumer now joins the station and network examples. Repeat all three with the actual candidate tag and verify native and Wasm layout revisions against the same published manifests.
- [x] **SDK-005.** The [workerd runner](../tools/network/workerd/test.py) compares every batch and final CDRs with a continuous run after replacing a process with one pending host reply during a live charge.
- [x] **PROTO-001.** The [protocol matrix](PROTOCOL_SUPPORT.md) separates physical changes, adapter responses and requests that require a host. The [server](../crates/kwt-server/src/control.rs) now records the end of pending authorization even when the user unlocks instead of declining. The [OCPI test](../crates/kwt-ocpi/tests/integration.rs) checkpoints before release, retries after restore and expects one callback with no charge.
- [ ] **PROTO-003.** [Adapter timelines](../crates/kwt-server/src/adapter.rs) and [OCPP checkpoints](../crates/kwt-ocpp/src/checkpoint.rs) need the same network, equipment, epoch and event history as [OCPI](../crates/kwt-ocpi/src/lib.rs). Replace the host mid-charge with unacknowledged commands. Verify no duplicate delivery, settlement or final record. Repeat against independent peers per PROTO-002.

### 5. Isolate input, simulation and rendering changes

- [x] **Sidebar.** [NavigationState](../src/ui/sidebar/mod.rs) drives panel selection directly. Garage and Operations share a pane. A parallel panel resource and two unreachable map-edit tools were removed.
- [x] **Installed equipment.** [Grid](../crates/kwt-engine/src/grid.rs) uses the bidirectional bay and pad link for both reporting and sales. A single revision counter signals changes. The sidebar, save and grid suites passed after removing the duplicate flags.

- [x] **Panic handling.** Bevy 0.20 routes a system panic through the app error handler. During `--verify-jam-tech` the previous handler logged the failed assertion and repeated it every frame. [The handler and regression tests](../src/errors.rs) distinguish a captured panic from a returned error, even when their severity is identical. Native runs now propagate the original panic once.
- [x] **Backend isolation.** The [installed routing example](../examples/connected/protocol-routes.mjs) and [tests](../tools/network/test-routing.mjs) keep identical local transaction numbers separate across networks, including after an equipment swap. The integration application supplies trusted connection identities.

- [x] **Connected menu.** Bevy 0.20 resources also act as unique components. Reusing the selected page resource as a marker on each [menu panel](../v2/live/menu.rs) broke navigation to Controls. The panel now carries its own marker. The regression test `connected_controls_and_back_switch_the_visible_panel` failed on the old implementation and passed in `c4f66db`.
- [ ] **3D-002 / HUD-001.** [The shared input module](../src/ui/input.rs) contains the Bevy 0.20 compatibility alias for press handling. Migrate one control family at a time. Test a same-frame touch, held press, drag off, focus loss, modal overlay and a rebuilt button at both scales. Assert a single action and no map click through a panel.
- [ ] **QA-002.** Separate decisions from drawing in [Garage control](../v2/live/garage.rs), [actor synchronization](../v2/live/people.rs) and [operator orders](../v2/live/host/orders.rs). Start with one cart delivery and isolation sequence. Replay paused, resumed, switched between views and restored. Require one authorization, one physical action and one invoice. Leave geometry-only builders intact unless a behavior requires a change.
- [ ] **CI-002.** [Schedule tests](../v2/live/schedule_test.rs) exercise registration without a GPU. Keep real native and browser launches as separate checks. The upgrade exposed initialization order and [imported material](../v2/live/models.rs) issues that compilation alone missed. Include alternate finishes, mipmaps, shader loading, first paint, both camera directions, picking and a paid session. Keep software-rendered functional results separate from hardware frame budgets.

## How to hand off a change

Use the linked release ID for ownership. Include the smallest failing input, the tested revision and the observable result. For cross-boundary changes include both an independent library check and a client or host check. Follow the [small verification loops](ARCHITECTURE.md#small-verification-loops) and the [platform matrix](V2_RELEASE_PLAN.md#platform-matrix). A successful local fixture leaves independent protocol and hardware checks open.
