# Running a network of simulated charging sites

**Design and local pilot · v2 design baseline `a265a27` · [run the pilot](../tools/network/README.md)**

An operator starts a network, signs in from a browser and visits any site. Another operator sees the same drivers, meter readings and faults. Closing both tabs leaves the chargers connected. A backend limit changes actual energy delivery and a partner can retrieve the resulting inventory and availability.

Both the game and [`kwt-server`](../crates/kwt-server/Cargo.toml) use [`kwt-engine`](SIMULATION_ENGINE.md#crate-boundaries). The server runs the full Bevy simulation headlessly, including vehicle movement, queues and the time spent handling a connector. First [prove Quick Charge Express](#one-site-proof) at real speed. Then [benchmark ten copies](#ten-site-benchmark) on the same machine. Use the measurements to decide how many sites one runner can host.

## Implemented pilot

Run `tools/network/run.sh` from the repo root. [Setup and scope](../tools/network/README.md) covers sign-in, live protocol options, inventory pulls and the repair-order API. [Measurements](NETWORK_BENCHMARK.md) cover the one-site proof, ten-world baseline and two-site protocol tests.

* [The owner](../tools/network/runtime.py) drives one native [network](../crates/kwt-server/src/network.rs). Each site owns a Bevy world. The network owns company cash, the fleet manager and the technician calendar. The owner checkpoints the network in SQLite and verifies the remaining journal replay before reconnecting.
* The [native scale runner](../tools/network/README.md#hundreds-of-native-sites) exercises hundreds of sites and thousands of chargers with the same network coordinator. Each site runs at full speed even when the host requests only aggregate totals or views one site. [Measure connected capacity separately](NETWORK_BENCHMARK.md#native-networks) before expanding the browser pilot.
* [The console](../tools/network/dashboard.js) interpolates poses and shows measured power, visits, physical connector stages and activity. The console also uses the [game’s F2 monitor](../assets/js/protocol_feed.js) to trace [simulated driver tokens](../tools/network/README.md#follow-a-driver) across protocols. The pilot still launches one-time imports.
* The [network interface](NETWORK_INTERFACE.md) defines durable equipment, attempt and session IDs, command outcomes, event replay and checkpoint compatibility for the game and host integrations.
* [Connected play](CONNECTED_PLAY.md) in the normal 3D game accepts a continuous stream of network observations and returns commands and control requests. The embedding page provides transport and login. The [two-tab test](../v2/tests/network-3d.mjs) exercises a network-wide handoff, independent cameras and site selection, interpolation and resync.
* The local pilot exercises E0–E8 and the browser and inventory portions of E9, including [read-only site imports](BROWSER_VIEWER.md) through OCPI. Independent CSMS testing, partner interoperability, long-running recovery, cloud hosting and synchronization over a deployed connection remain separate gates. Current measurements apply to this machine and workload only.

## Runner dependencies

The [engine roadmap](SIMULATION_ENGINE.md#incremental-extraction) has separate checks for the game and server.

| Stage | Where the runner lives | What it proves |
| --- | --- | --- |
| E0–E4 · Game fixtures | Keep v2 tests in `kilowatt_tycoon`. As each calculation moves, the existing systems call `kwt-engine`. | The game and its fixtures use the same implementation. The engine builds in isolation. |
| E5 · One site | Run `cargo run --locked -p kwt-server -- replay 1 120 0` and the [campaign parity check](../src/systems/station/parity.rs). | The [Dirtworks day](../src/systems/utility_billing/dirtworks_day.rs) still reconciles. Quick Charge Express completes physical visits with no renderer or viewer. |
| E6 · Ten sites | Repeat the verified one-site workload in ten Bevy worlds in one native process. | The benchmark measures the cost of the same behavior at both scales. |
| Independent server | Test `kwt-server` independently with `cargo test --locked -p kwt-server`. | Its dependency tree excludes `kilowatt_tycoon`. Repeat the same proof and benchmark on the new host. |

Each [server station](../crates/kwt-server/src/lib.rs) wraps one [engine station](SIMULATION_ENGINE.md#run-a-standalone-station). The server supplies network inputs and observes completed intervals. The game keeps its own launch path, campaign state, saves and [Dirtworks example](../examples/dirtworks.rs).

## One-site proof

Use the [Quick Charge Express map](../assets/maps/02_quick_charge_express.tmx) with the two pads from [`quick_charge_express_clears`](../src/systems/northstar_movement/queue_test.rs). Start with an explicit script, controlled weather and randomness, no browser, no CSMS and no remote dependencies. Run the [shared Bevy schedule](SIMULATION_ENGINE.md#headless-movement-and-handling) in wall-clock time at a proposed fixed 30 Hz. Every step advances the whole simulation by 1/30 second.

1. **Create congestion.** Send a burst of compatible vehicles through the entrance. Use short, positive energy requests and enough patient drivers to fill both bays and force a wait. Repeat the burst to sustain activity. Fix the arrival times, IDs, vehicle mix and requests once this exercises the queue reliably.
2. **Trace a complete visit.** Record tick, visit ID, position, movement phase, bay and connector phase. Follow a queued vehicle from entry through waiting, promotion, driving to the bay, parking, walking, insertion, first energy, final meter, removal, stowing, return to the vehicle and exit. Measure time spent in each phase.
3. **Check physical consequences.** Verify nonzero travel and handling times, exclusive bay occupancy and zero energy before seated contact. In a separate fault case, block a destination during approach. Verify the vehicle waits or reroutes along a legal path. Inject a stuck plug and confirm that the bay stays occupied. Test the full technician release at E8.
4. **Reconcile.** For the congestion run, stop new arrivals and let traffic clear. Account for each vehicle from entry to exit. Compare queue order, phase transitions, outlet Wh, utility intervals, receipts and costs with an independently run game fixture using the same inputs and time step. Retain the trace and resource measurements as the single-site baseline.

Do not use the accelerated Dirtworks day as the timing reference. Existing [route coverage](../src/systems/northstar_movement/traffic_test.rs) exercises layouts and speeds. The new test must also demonstrate [timed contact](CONTROL_AUTHORITIES.md#physical-readiness) with no client. Resolve a failed one-site check before collecting scale results.

## Ten-site benchmark

Run one site and then ten independent copies of that same Quick Charge Express workload. Keep site IDs distinct. Use one process, one elapsed clock and identical per-site logic, input schedules and seeds. Align arrival bursts to expose peak load. Use the same release build, machine and instrumentation for both runs. Record the revision, build features, CPU, available memory, operating system and worker thread count.

**Proposed measurement window.** Warm up for one minute, then measure ten minutes of active traffic at 1×. Run each size three times. Compare the number of completed steps at the ten-minute mark against 18,000 scheduled steps per site. Report startup, catch-up and final drain separately. Keep viewers and live sockets disconnected for this comparison. Repeat with those costs included as each integration lands.

| Measure | Report for one and ten |
| --- | --- |
| Time budget | Median, p95, p99 and maximum elapsed work per whole network step, excluding intentional sleep. Count missed deadlines, catch-up steps and the largest and final simulation lag. |
| Resources | Process CPU in cores used, steady and peak resident memory, memory growth and incremental cost per additional site. Keep process totals alongside per-site figures. |
| Actual work | Per-site arrivals, completed and abandoned visits, queue depth, wait and travel times, connector durations, Wh and receipts. Include active vehicles at the end of the measured window. |
| Correctness | Compare each world's trace with the single-site baseline at matching ticks after normalizing IDs. Check for lost or duplicated steps, state leaking between sites, premature charging, double booking and duplicate settlement. |

**Decision.** At 30 Hz the ten worlds together have about 33.3 ms per step. The proposed target is a 99th percentile step time within that budget, no growing backlog and matching site outcomes in every run. Report missed deadlines even when the target is met. If ten fall behind, profile routing, movement, handling, power and billing separately. Measure a smaller site count or test another process. Keep physical behavior and timing intact. Repeat the benchmark on each candidate host.

## Native capacity

Use `network scale 250 270` as a repeatable 2,000-charger workload. Each site owns eight cabinets on the existing First Street map. Preserve the full movement, handling, dispatch, metering and departure schedule. Require all chargers to supply power concurrently, one payment and exit per visit and no accumulating simulation lag. Run the [control and subscription check](../tools/network/test_scale.py) separately. The historical one- and ten-site proofs remain the trace comparison for changes to the game.

Keep a single coordinator while the [measured workload](NETWORK_BENCHMARK.md#native-networks) fits. Scale the detail feed with the number of viewed sites. A subscriber change only affects serialization. On a larger host, measure the tick budget again with protocol traffic, durability and subscribers enabled before introducing parallel workers. Preserve the input cutoff and deterministic posting order across workers.

## Two-site integration test

Use this separate functional fixture to catch interference between different sites. The ten-site benchmark measures capacity. This test checks independent routing, electrical limits and controls. Run each step without a browser.

| Site | Installed hardware | Initial visits |
| --- | --- | --- |
| Quick Charge Express, Edison | 180 kVA utility limit, 500 kVA transformer, `DC-01` with `DCFC150Mixed` and `DC-02` with `DCFC150Nacs` | A CCS1 vehicle on the first cabinet, then a NACS vehicle one second later |
| First Street, Santa Clarita | 60 kVA utility limit, two `L2` and one `L2Nacs` at 11.5 kW each | Two compatible vehicles drawing 11.5 kW each. Leave `AC-03` idle. |

These are proposed test settings. The site names and [archetype geography](../crates/kwt-company/src/resources/multi_site.rs) are familiar, while the capacities deliberately constrain one site. Use the [installed pad definitions](../crates/kwt-engine/src/grid.rs) for the leads. There are five independently usable outlets and seven physical connectors. Both DC cabinets have two leads and serve one vehicle apiece.

| Step | Exercise | Pass condition |
| --- | --- | --- |
| E6 · Local | Script four arrivals on the flat part of the [battery curves](../crates/kwt-engine/src/driver/battery.rs). Keep weather and density neutral, with no solar, storage or random incidents. Advance at 30 Hz. | Compare steady intervals after all four vehicles have driven in and connected. Edison stays within 180 kVA. First Street supplies 23 kW. Each site matches its own run in isolation, even with site order reversed. |
| E7 · In memory | After 60 seconds of concurrent charging cap `DC-01` at 20 kW. Withdraw idle `AC-03` and restore it. Clear the cap. | `DC-02` can use the freed capacity. The AC sessions continue unchanged. First-come order returns after clearing. Reconcile outlet Wh, vehicle energy, receipts and utility intervals including losses. |
| E7 · Connected | Repeat with a loopback CSMS and then a test backend. Use the hybrid setup below with an availability override for `AC-03`. | Five independent sockets and four confirmed transactions. Correlate each meter and stop with its outlet transaction. Only real station traffic reaches the peer. |
| E8 · Company | Enable the shared ledger with a positive tariff. Replay one receipt. | Four completed visits in this fixture yield four charging payments. The balance is unchanged on replay. |
| E9 · Inventory | Read both Locations twice and change a single connector's status. | All five outlets and seven connectors remain present. |

A disposable local experiment using v2 dispatch, an adapted profile evaluator and a mock CSMS observed **138.0 → 20.0 kW** on DC-01 and **19.3 → 137.3 kW** on DC-02. First Street stayed at 23 kW. Those readings illustrate the expected redistribution for that setup. Use capacity, energy conservation, correct identities and site independence as the lasting assertions. The experiment was outside the game and supplies no installed runner or conformance guarantee.

## How it fits together

Each site world owns [local simulation](SIMULATION_ENGINE.md#network-and-site-ownership). The network coordinates commitments shared across properties. These are simulation responsibilities inside `kwt-engine` as they move out of v2. The native host supplies the clock readings, storage and [adapters](CONTROL_AUTHORITIES.md#responsibilities-by-crate).

```text
Native host
  ├── kwt-engine
  │   ├── Network timeline and site directory           E6
  │   ├── Edison          drivers, grid, chargers, meters
  │   ├── Santa Clarita   drivers, grid, chargers, meters
  │   └── Company ledger, fleet contracts, calendar    E8
  ├── Station adapters and real OCPP connections        E7
  └── Browser and partner interfaces                    E9
```

### One network interval

1. The host paces the network on a monotonic clock. Begin each fixed step with one input cutoff. Later inputs wait. Include only the assignments and [authorized commands](CONTROL_AUTHORITIES.md#command-and-event-boundary) applicable to each site.
2. Step each world once, sequentially. Each consumes its own queue and produces ordered observations. A site cannot read another site's entities or mutate shared resources.
3. Collect results in site ID and local sequence order. At E6 compare site reports. From E8 apply shared effects once, using the originating IDs. A technician released in this step becomes available for another site in the next step.

Keep socket I/O and subscribers outside the loop. An in-process pilot can stall if a site fails. Stop the run on an incomplete step, report the affected site and retain the last complete summary with its timestamp. Never present a stale reading as part of a fresh total. This limitation is acceptable for the local test. Before unattended operation, test a stalled site and decide whether it needs isolation. Distributed scheduling and coordination across processes remain future work.

### Company accounts and fleet contracts

The v2 fixtures can keep their existing [`GameState`](../crates/kwt-company/src/resources/game_state.rs). An independent host reads settlement and cost results from the engine. Compare revenue and expense **changes** through E7. Never add together the fixtures' opening cash. E8 introduces shared workflows one at a time.

- **Company accounts.** Use one opening balance. Switch each covered result to a single [company consumer](SIMULATION_ENGINE.md#visits-and-settlement). Keep site reporting separate. Deduplicate payments by network, site and settlement ID, utility postings by site, period and charge type, and service costs by request or attempt as appropriate. The campaign keeps its [day-end posting rules](../src/states/day_end/report.rs).
- **Fleet.** Today [`fleet_spawn_system`](../src/systems/fleet.rs) matches the viewed site's archetype. In the runner keep one [contract manager](../src/resources/fleet.rs). Bind a contract to one eligible property before adding a pool. Assign a due vehicle once with a booking ID, earliest service time and agreed price. The site handles queueing and charging. A payment and a contractual outcome are independent. Record each outcome once and each earned retainer once per contract period.

## Configuration and identity

Use fixed inputs for the local fixture. The following example illustrates the later E7 connected setup. A configuration parser and CLI can wait until needed.

```yaml
version: 1
network_id: demo-network
clock: realtime
reporting_time_zone: UTC
seed: 42
control: hybrid
csms_ref: test-backend
sites:
  - id: express
    archetype: GasStation
    time_zone: America/New_York
    grid_kva: 180
    transformer_kva: 500
    chargers:
      - { id: DC-01, model: DCFC150Mixed }
      - { id: DC-02, model: DCFC150Nacs }
  - id: first-street
    archetype: ParkingLot
    time_zone: America/Los_Angeles
    grid_kva: 60
    chargers:
      - { id: AC-01, model: L2 }
      - { id: AC-02, model: L2Nacs }
      - { id: AC-03, model: L2, availability: csms }
```

Resolve a site template or explicit layout into [`SiteGrid`](../crates/kwt-engine/src/grid.rs) and a validated electrical plan. Record actual positions, transformer banks, phase assignments, hardware models, connector mapping, timezone and assumptions in the resolved revision. Reject an unusable layout or ambiguous hardware mapping. A collection of nameplate ratings cannot determine the service limit. Credentials live behind a server-side reference.

| Identity | Rule |
| --- | --- |
| Network and shared resources | Scope site IDs, technicians, orders, service visits, contracts and assignments to a network. Keep the same technician ID across travel and changes of site. |
| Site and installed equipment | Give each installation a durable ID scoped to its network and site. Keep human labels editable. Replacing a cabinet retires its identity even if the bay label is reused. |
| OCPP station and connector | Map explicitly to the backend's registered station ID and numbered connector. Require uniqueness across all networks using that backend. Keep the binding stable across restarts. |
| OCPI inventory | Persist the partner, country code, party ID, Location ID, EVSE UID and Connector ID. Keep any public EVSE ID separately. Model each independently usable outlet and its actual leads. |
| Customer visit | Give the driver a stable visit ID before admission. Keep it when a fault forces a move between bays. |
| Outlet transaction | Give each transaction its own ID, installation, lead, opening register and driver energy baseline. Bind the CSMS ID and any OCPI Session and CDR IDs to the appropriate transaction. Scope partner IDs by issuer. |
| Settlement | Link the final billable outcome to its visit and contributing transactions. Retain measured Wh on unbilled departures. Protocol records cannot create an extra sale. |

For installed hosts, follow the [network and partner mapping](PROTOCOL_INTEGRATION.md#sharing-a-backend-across-companies). Use the assigned code for both the CSMS endpoint and the CPO inventory. The game’s local feed has a separate display namespace.

In v2, [`network_charger_id`](../src/protocol_session.rs) preserves first-site names and prefixes later sites. [PortsRegistry](../src/ocpp/ports_registry.rs) tracks connector commissioning. [OCPI session numbering](../src/ocpi/queue.rs) starts locally. Preserve these conventions for existing game exports. Independent worlds need explicit namespacing to prevent identical local counters or `chg_01` labels from colliding. Never expose a Bevy `Entity` as an external ID.

For edits, validate the expected revision and preview the inventory diff. Apply a valid revision at a tick boundary. A tariff can have an effective time. Drain affected outlet transactions before planned hardware replacement, backend changes or removal. A fault can force an earlier transfer. Close the old transaction and preserve its mapping for late messages and receipts.

## Time, traffic and connections

### One site across midnight

The [network clock](../crates/kwt-server/src/clock.rs) derives UTC from a whole-second epoch and the total completed ticks at 30 Hz. [Live pacing](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run) uses host-supplied Unix milliseconds. Work and queue deadlines use elapsed ticks. Real time advances one simulated second per wall second. Solo campaign and Dirtworks keep their own time controls.

[Period closure](SIMULATION_ENGINE.md#continuous-time) must leave a vehicle connected. For example, deliver 2 kWh before local midnight and 3 kWh afterwards. Attribute 2 and 3 kWh to the correct utility periods, preserve both price portions and settle one 5 kWh visit. No meter reset may erase unsettled energy. Repeat over a daylight-saving change. When Edison closes a period, Santa Clarita continues untouched. Company reports, technician shifts and fleet contracts share UTC. Local tariff and utility days can close independently.

### Traffic and transport

The [native station configuration](../crates/kwt-server/src/lib.rs) defaults to scripted incidents. Wear, cooldowns, detection and downtime still advance. Use the `Fault` and `Jam` inputs to reproduce a specific outage or trapped lead. Setting `random_faults` to `true` enables spontaneous failures, jam rolls and [radio and internet outages](RF.md#outages) using separate streams seeded by the station's `seed`. Leave this off for the scripted benchmark.

The [traffic generator](../crates/kwt-engine/src/headless/demand.rs) samples realistic requests on the local clock. Arrival probability follows the local hour. Random draws depend on seed, site and elapsed second so a repeated local hour receives fresh arrivals. Use [custom demand or accelerated waves](PROTOCOL_INTEGRATION.md#configure-demand) for experiments. Explicit scenarios and fleet bookings retain their own timing.

In the connected part of E7, have the host read sockets concurrently. Keep deadlines, heartbeat and bounded reconnect retries per station. Measure the [existing thread-per-connection design](../src/ocpp/connection.rs) before changing transport. Earlier work at `3d93ed4` on `jw/ocppclient` offers examples of scripted setup, epoch selection and assertions.

## Recovery

At a completed tick, [`Network::checkpoint`](../crates/kwt-server/src/checkpoint.rs) captures the company and every [engine station](SIMULATION_ENGINE.md#run-a-standalone-station). The [private pipe](../crates/kwt-server/src/pump.rs) accepts `"checkpoint": true` on an advance request and returns an opaque string alongside the normal state. Checkpoints include sites outside the current watch list. Start a fresh process with `{"restore":"<checkpoint>"}` to receive the normal metadata and the full `restored` state. The next batch must start at that tick.

The [local owner](../tools/network/README.md#recovery-and-limits) stores protocol state and delivery records in SQLite alongside the simulation checkpoint. It verifies recovery before enabling external effects. A [campaign save](../src/save/snapshot.rs) restores a playable morning and remains separate from live network recovery.

| Step | Persist when introduced | Recovery test |
| --- | --- | --- |
| E6 | Clock, script position, active routes and next cells, transforms, speed, bay reservations, queue, handling phase and progress, equipment, storage, meters, open energy, accrued prices, receipts and last interval | Restart mid-turn, during fitting and mid-charge across midnight. Rebuild occupancy and compare with an uninterrupted run. Reject an incompatible checkpoint without destroying the last good copy. |
| E7 | Pending admissions, outlet baselines, transaction bindings, active profiles, command IDs, pending outbound messages and acknowledgements | Lose a start reply, disconnect after delivery, or restart between local settlement and stop confirmation. Reconcile uncertain outcomes before retrying. |
| E8 | Applied posting IDs, outstanding site results, fleet assignments, bookings, worker location, remaining travel and service acknowledgements | Interrupt between site receipt and company posting, during travel and during repair. Retry with original IDs. Never pay, release or dispatch twice. |
| E9 | Subscription sequences, partner import cursors and active runner ownership | Replace a runner, reconnect observers and resume a partial inventory pull. Reject stale writers. |

The [bounded OCPP log](../src/ocpp/queue.rs) cannot serve as a recovery journal. Before connecting an external peer, persist pending effects with their originating transitions. On a live restart, record downtime and restart at current UTC without inventing energy or work. Re-evaluate expired limits and missed appointments. Keep unresolved operations visible for reconciliation.

## Work orders and technician visits

At E8 start with one worker and two sites. Prove local scheduling before connecting a maintenance partner. The [field service policy](CONTROL_AUTHORITIES.md#field-service-authority) governs intake, approval and scheduling regardless of OCPP mode.

1. **Order.** Publish a stable incident ID for a serviceable fault. An authenticated partner submits the network, site, installation, incident and priority. Scope its order ID by tenant, network and sender. Associate it with the existing repair request. Return the existing result for duplicates and flag conflicting orders.
2. **Dispatch.** Accept a separate authorized dispatch against the order revision with an optional worker and arrival window. Approval may leave the order waiting for a slot.
3. **Schedule.** Reserve travel and estimated work together. Check shift, current location and onward commitments. Use the [v2 travel model](../src/systems/technician.rs), including zero transfer on the same property. Store instants in UTC and display local windows.
4. **Visit.** Confirm the incident before departure. The network advances travel. On arrival the site simulates the walk to the equipment, [checks readiness](SIMULATION_ENGINE.md#technician-visits) and performs the repair. A replaced cabinet or resolved fault invalidates the job. Blocked access can delay later visits. A booking alone leaves charger availability unchanged.
5. **Result.** Give each attempt a separate service visit ID. Report resolution or `NeedsRetry`. Release the technician when the site confirms departure. A retry requires a new approved attempt on the same request so the parts charge cannot recur.

Prioritize trapped drivers, then priority and age. Offer the earliest feasible slot, or leave work pending. Change or cancel future bookings against their revision. After departure, wait for safe release before reassignment. Defer a second technician until [personal equipment locks](../src/systems/garage/settlement/isolation.rs) identify the worker across restart and handover.

For example, one technician expects to leave site A at 09:30. With a configured 20-minute transfer, offer site B 09:50 for a requested 09:40 arrival. If a blocked bay delays departure until 09:45, report 10:05. If that misses B's agreed window, request rescheduling before starting the trip.

Expose the order, assignment, travel, wait, work and result through status reads and retryable partner notifications with stable IDs. The browser can display the same timeline later.

## Browser and feed

The [browser game](BROWSER_VIEWER.md) can start from either pilot site. The [local adapter](VIEWER_LOCAL.md#connect-the-native-network-pilot) reads OCPI inventory and sessions plus optional OCPP outlet measurements. Each click starts a temporary local game with its own actors, clock, traffic and F2 feed. The console retains network control and its network-wide F2 feed.

1. Authenticate the operator and check network membership. Give viewers read access, operators scoped commands and administrators configuration access. Keep credentials out of browsers and logs.
2. Send a timestamped summary and site snapshot with stable vehicle IDs, position, heading, speed, movement phase, queue and bay assignments, connector progress and meter state. Include event sequence numbers. On gaps, replay retained events or refresh. Bound subscriber queues and flag stale sites.
3. Submit commands with operation IDs and target revisions. Show pending, rejected and observed states. Use the owning backend's administrative API for delegated actions or show them as unavailable.
4. Supply a remote source for the [F2 feed](../README.md#nerd-curtain). The current [WASM bridge](../src/protocol_feed.rs) publishes tab-local logs. Preserve direction, site, charger, visit, transaction and call correlation. Keep protocol records distinct from simulation events.
5. For exact motion, add the simulator's authoritative vehicle poses and physical contact stages to the existing read-only 3D visit. Interpolate those poses instead of inferring travel from OCPI. A remote browser cannot advance server traffic, finish a plug operation or settle a visit. Keep campaign saves and leaderboard submissions disabled in remote mode.

Closing a tab ends its subscription. Changing the selected site affects only that viewer. An explicit stop drains or interrupts remaining sessions and closes connections.

## OCPI inventory

Choose one publisher for a given inventory and partner. If an external charge point operator (CPO) already manages the virtual chargers, let it publish the roaming view. Kilowatt Tycoon can compare that view with its observations. If Kilowatt Tycoon acts as the test CPO, build a separate partner-facing service using the [OCPI 2.3.0 Locations module](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc) and [transport conventions](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/transport_and_format.asciidoc).

### Publish a simulated network

[`ocpi_location_system`](../src/ocpi/message_gen.rs) currently emits a Location containing a single EVSE per charger. Replaying each as a full Location replacement could erase its siblings. Maintain one complete Location per site in the pilot. Merge by EVSE UID and Connector ID and update parent timestamps on child changes. Retain removal history. A temporary outage changes operational status while the hardware's connector rating stays fixed.

The [read-only pilot](../tools/network/inventory.py) implements discovery, static test credentials, complete Locations, pagination and incremental pulls. [Roaming projections](../tools/network/roaming.py) expose Tariffs, Sessions and CDRs. The [connected Company CPO](PROTOCOL_INTEGRATION.md#connect-an-emsp) handles credential exchange, token authorization, pushes, asynchronous commands, charging preferences and schedules. Its [independent eMSP tests](../tools/network/interop/README.md#emsp-regressions) exercise an installed package over HTTPS.

### Import a partner network

Use an authorized receiver integration to pull Locations and supported tariffs from a CPO. Stage the import, map standards and ratings to supported hardware, then show additions, conflicts and unresolved equipment. Preserve source IDs and tag inferred values for grid capacity, transformer topology, layout, arrival mix and maintenance state. Require explicit test backend bindings before connecting imported stations.

Keep the initial import read-only toward the partner. Subsequent syncs update partner-owned metadata. Local simulated faults, meter readings and transactions stay in the sandbox. Advance the sync cursor only after all pages are applied. Replaying a page must be harmless. A partial pull cannot retire missing equipment. Avoid publishing imported changes back to their origin.

## Hosted deployment option

Evaluate Cloudflare after [one site](#one-site-proof), [ten sites](#ten-site-benchmark) and recovery have been measured locally. Repeat the same workload on the proposed host before choosing site density. Keep the native process as the reference.

| Component | Proposed work |
| --- | --- |
| Worker | Login integration, tenant authorization, API routing, browser subscriptions and scoped OCPI routes |
| Durable Object per network | Serialize configuration revisions, grant one active runner ownership, track subscriptions and supervise replacement. Keep simulation state changes in the runner. |
| `kwt-server` in a Container | Supply intervals to `kwt-engine`, hold OCPP sockets and deliver results. A replacement must restore the network before accepting writes. |
| Persistent storage | Keep configuration and ownership revisions in transactional storage. Store checkpoints and critical delivery records durably. Archive larger traces separately, for example in R2. |

Cloudflare's [Container API](https://developers.cloudflare.com/containers/api/durable-object-container/) gives a Durable Object lifecycle control. Configure and renew activity for running networks, handle deployment and process exits, and verify recovery with no viewers. [Outbound WebSockets cannot hibernate](https://developers.cloudflare.com/durable-objects/best-practices/websockets/). [Alarms can be retried](https://developers.cloudflare.com/durable-objects/api/alarms/), so use them for idempotent supervision. The runner owns simulation time.

Compare with a Rust/WASM site in a Durable Object only after measuring the dependency footprint. Measure sustained CPU, memory per active site, connection count, command latency, clock drift, checkpoint size, restart time and cost per connected charger-hour. Hosting choice and site density remain open until measured.

## Delivery gates

The [engine roadmap](SIMULATION_ENGINE.md#incremental-extraction) owns the sequence. Complete the [one-site proof](#one-site-proof) before the [ten-site benchmark](#ten-site-benchmark). Run the [two-site integration test](#two-site-integration-test) at each applicable step. These additional checks cover later workflows and deployment choices.

| Increment | Exit condition |
| --- | --- |
| E8 · Fleet | Two eligible sites compete for one due vehicle. Only one receives it. A price change and a replayed outcome preserve the dispatch rate and one contractual result. |
| E8 · Field service | Duplicate dispatch, a blocked bay, cancellation, a replacement cabinet and restart during repair cause no overlap, stale work or duplicate charge. |
| E9 · Browser | Compare the same script with zero and two observers. Joining, following a vehicle and closing both tabs leave routes, wait times, contact transitions and energy unchanged. A viewer cannot issue writes. |
| E9 · Inventory | Repeated imports and status updates preserve siblings, local assumptions and connector identities. An interrupted pull resumes safely. |
| E9 · Hosting | An unattended run crosses local midnight and survives runner replacement. Verify tenant isolation, stale-site handling and operating costs before selecting a host. |
| E9 · Game viewer | Joining, switching sites and leaving preserve the player's company and the server's operation. F6 continues to work locally. |
