# Extracting the Kilowatt Tycoon simulation engine

**Design · v2 design baseline `a265a27` · [run a live network](../tools/network/README.md#run-a-live-network-on-your-own-servers)**

The game and [network library](../crates/kwt-server/src/lib.rs) depend directly on [`kwt-engine`](../crates/kwt-engine/src/lib.rs). Each host supplies its own policies and inputs. A station simulates drivers, queues, charging and repairs even with no viewers.

In [connected play](CONNECTED_PLAY.md), the game consumes network observations and submits commands through the embedding page. Only the host advances station worlds. The ordinary game scene, vehicle rigs, camera, selection and controls stay in the game crate.

The [Dirtworks day](../src/systems/utility_billing/dirtworks_day.rs) is the financial regression check. The [measurements](NETWORK_BENCHMARK.md) separate one-site physical timing, ten-site capacity and the two-site connected scenario.

[Control authorities](CONTROL_AUTHORITIES.md) covers external decisions. [Network simulator](NETWORK_SIMULATOR.md) describes the eventual service. The steps below are the common delivery order for all three specs.

## Crate boundaries

The [root package](../Cargo.toml) remains the default workspace member. Each host enables the engine's `northstar` feature independently. The [game schedule](../src/systems/schedule.rs) and [standalone station](../crates/kwt-engine/src/headless/station.rs) register the shared phases and supply their own resources.

| Shared behavior in `kwt-engine` | Inputs and effects in the game and server |
| --- | --- |
| [Map loading](../crates/kwt-engine/src/grid/map.rs), [placement](../crates/kwt-engine/src/grid.rs) and [navigation](../crates/kwt-engine/src/navigation.rs) turn authored terrain into a playable grid with gates, bays, waiting spaces and routes. | Choose the map and campaign settings. Supply prices, orders, site selection and world offsets. |
| [Equipment](../crates/kwt-engine/src/equipment.rs) creates the site root, assigns local charger IDs, reconciles installed models and binds transformers to placements. | Apply purchased kits and ads, restore saved service history, post refunds and attach sprites. |
| [Station billing](../crates/kwt-engine/src/metering/station.rs) reconciles open visits, consumes each interval once and accrues operating costs. The [meter](../crates/kwt-engine/src/metering.rs) weights demand by duration and splits import and export at tariff boundaries. | Supply tariff, perk and service rates. Track grid event totals and post charges to the company ledger. |
| [Weather](../crates/kwt-engine/src/weather.rs) owns conditions, forecasts, location temperatures and effects on solar, charging, demand and waiting. Each continuous station advances a seeded forecast every eight hours. | Supply site identity, local start and seed. Solo preserves its clock, news and authored challenge forecasts. Connected tabs read the selected station’s conditions. |
| [Station dispatch](../crates/kwt-engine/src/dispatch/station.rs) builds the [breaker panel](../crates/kwt-engine/src/dispatch/panel.rs), ranks requests by arrival, applies solar, storage and independent utility and operator import ceilings, and records utilization and cabinet flows. | Select the site and supply elapsed time, operating policy, maintenance blocks and scenario effects. |
| [Transformer protection](../crates/kwt-engine/src/power/thermal.rs) distributes loads across phases and banks, updates temperature and voltage, and calculates throttling, warnings and ignition. | Supply climate, time scale and upgrades. Dispatch firetrucks and apply penalties. |
| [Charger faults](../crates/kwt-engine/src/faults.rs) enforce output and cooldowns, detect faults, clear software faults and process [remote commands](../crates/kwt-engine/src/faults/remote.rs). [Wear](../crates/kwt-engine/src/faults/wear.rs) uses maintenance, canopy coverage and the [charging lead](../crates/kwt-engine/src/rf/cable.rs). The [radio scan](RF.md) decides which chargers can be reached. | Supply the monitoring contract, incident stream and time. Handle tutorials, scripted events, notifications, service orders, reputation and failure counters. |
| [Driver lifecycle](../crates/kwt-engine/src/lifecycle.rs) chooses compatible bays, reserves waiting spaces, spawns vehicles, processes arrivals and promotes queues. It handles patience, rerouting, abandoned visits and departures. | Supply demand, bookings, time, site conditions and vehicle visuals. Apply reputation changes and settle payments through the [game systems](../src/systems/driver.rs). |
| [Station charging](../crates/kwt-engine/src/charging/station.rs) resolves the local outlet, delivers energy, applies contact and wave loads, and closes [session receipts](../crates/kwt-engine/src/session.rs). Closing a receipt updates charger totals, including energy from interrupted sessions. Only completed visits increase the session count. | Provide lake motion and contract rates. Choose tutorial exceptions and apply ads, reputation, financial postings and visual effects. |
| [Connector handling](../crates/kwt-engine/src/handling.rs) owns fitting, latch confirmation, stuck and returning transitions. [Lead wear](../crates/kwt-engine/src/connector/wear.rs) follows the mated head. | The 3D rig supplies path measurements, physical clearance and rescue timing. The passenger fixture supplies fixed walking times. The flat game retains instant connections. |
| [Traffic](../crates/kwt-engine/src/traffic.rs) moves vehicles through junctions and handles arrival, departure and retries. [Lane preferences](../crates/kwt-engine/src/navigation/lanes.rs) route vehicles around stalls and queues. | Supply the road layout and exits for each site. |
| The [clock](../crates/kwt-engine/src/clock.rs) handles speed, pause, elapsed time, closing intervals and wind-down budgets. [Utility periods](../crates/kwt-engine/src/period.rs) track continuous operation through midnight and offset changes. | Provide elapsed frames and water motion in the campaign. Supply the local start and one tick per network step in the simulator. |
| The [Bevy schedule](../crates/kwt-engine/src/schedule.rs) orders phases and registers vehicle, energy and crew systems. The [windowless app](../crates/kwt-engine/src/headless.rs) initializes Northstar, site indexes, the clock and messages. | Supply campaign run conditions, scenario systems, network controls, reporting and views. |
| [Technician dispatch](../crates/kwt-engine/src/technician/dispatch.rs) reconciles requests, queues approvals and prioritizes rescues. [Visits](../crates/kwt-engine/src/technician/visit.rs) advance travel and work, check access and route the worker between jobs. [Repairs](../crates/kwt-engine/src/technician/repair.rs) settle attempts, reset hardware and track retries. | Supply elapsed time, site visibility, upgrades, rates, failure draws and pedestrian access. The [game systems](../src/systems/technician.rs) post ledger entries, reputation and visual feedback. The [headless host](../crates/kwt-server/src/service.rs) admits trips authorized by the network calendar. |
| [Fleet terms](../crates/kwt-engine/src/fleet.rs) define arrival windows, contracted rates, daily counts and breach rules. | The [game](../src/resources/fleet.rs) manages offers and progression. The [server](../crates/kwt-server/src/contracts.rs) assigns bookings and settles the company account. |

The standalone station runs both retail and contracted visits. Northstar brings rendering dependencies into the build. The server installs no renderer. The default engine build omits Northstar for lightweight rule tests.

```text
kilowatt_tycoon (existing game and v2 fixtures) ──▶ kwt-engine
kwt-server      (native network runner)         ──▶ kwt-engine
```

| Package | Responsibility |
| --- | --- |
| `kilowatt_tycoon` | Install the shared simulation in the existing Bevy app. Keep campaign rules, saves, progression, input, both views, audio and synthetic feeds. |
| `kwt-engine` | Own shared site rules, ECS components, scheduling, site construction, movement, billing, equipment and on-site repairs. |
| `kwt-server` | Coordinate station worlds, network accounts, fleet bookings, the technician calendar, commands and observations. The [Python adapter](../tools/network/README.md) handles persistence, sockets and browser access. |

Keep the root profiles, workspace dependencies, [Cargo aliases](../.cargo/config.toml), feature defaults and launch target. Update the [root lockfile](../Cargo.lock) for the local package without unrelated upgrades. When moving ECS systems, inherit [Bevy and Northstar](../Cargo.toml) from the workspace. Check for duplicate ECS packages. Build the engine independently so game features cannot hide missing dependencies. The headless host needs no window, GPU, renderer, audio device or connected browser.

## Start with the running tests

The [game](../src/main.rs) installs [`ChargeOpsPlugin`](../src/lib.rs). [`LivePlugin`](../v2/live/mod.rs) adds the 3D view to that same world. F6 keeps the company and clock. Use the production systems under `src/`. The [showcase](../v2/README.md#quick-charge-express-sample) exercises this same code.

| Existing code | What it already proves | What to reuse |
| --- | --- | --- |
| [`station_app`](../src/systems/station.rs) | A windowless Bevy app can run a real property, pathfinding, arrivals, queues, dispatch and charging at a fixed step. | Keep the site roots, equipment sync, Northstar and existing `schedule::configure` and `schedule::vehicles` calls. It runs without image resources. The host supplies the campaign systems and resources to the shared schedule. |
| [`dirtworks_full_day`](../src/systems/utility_billing/dirtworks_day.rs) | The station harness runs three MCS cabinets, scripted arrivals, solar, storage, brownouts, utility billing and synthetic OCPP, OCPI and OpenADR observations. | Reuse the scenario, stepping loop and report checks. The fixture explicitly runs closing systems. Preserve that order and close once. |
| [Energy traces](../tests/gameplay/energy_trace_test.rs) | Small prepared visits isolate final intervals, interruptions, service limits and pricing. | Keep these expectations independent of the full-day harness. They make a mismatch easier to diagnose. |

The game's `headless` feature enables the [Dirtworks example](../examples/dirtworks.rs), an accelerated campaign day with instant handling and synthetic feeds. The [campaign parity test](../src/systems/station/parity.rs) compares driver movement and outlet states with an independently clocked engine station every tick. The server builds without game features.

### Run a standalone station

The [filesystem-free network test](../tools/network/README.md#run-the-network-without-a-filesystem) executes the same engine on `wasm32-unknown-unknown`. Choose `Maps::Bundled` to use the same embedded TMX maps and TSX on native and Wasm. Native callers may also supply a maps directory. A missing or invalid explicit path returns an error. Both readers hash the actual resources as Tiled loads them. The station checkpoint records the resulting layout revision, including the transformer, capacity and ordered charger installation. Restore rejects unversioned layouts or changed sources before binding a visit to a new world.

The [station example](../crates/kwt-engine/examples/station.rs) runs two simulated minutes without the game crate. Enable the `northstar` feature. Construct [`headless::Station`](../crates/kwt-engine/src/headless/station.rs) with `Maps::Bundled` or a maps directory, site ID, [layout](../crates/kwt-engine/src/headless/layout.rs), local start in seconds and seed. Each `step()` advances one 30 Hz interval. Call `script()` once before each step while accepting the fixture's arrival waves, or supply a driver schedule directly. Stop supplying arrivals and keep stepping to drain the station.

After a completed step, call [`Station::checkpoint()`](../crates/kwt-engine/src/headless/station/checkpoint.rs) before issuing the next inputs. Store the versioned `StationCheckpoint` with a lossless Serde codec. For JSON enable `serde_json`'s `float_roundtrip` feature to preserve fractional meter balances. `Station::restore(Maps::Bundled, checkpoint)` builds a fresh world, verifies the layout, rebinds visits, queues, controls and repair requests by stable IDs, and resumes both random streams. The next `step()` advances exactly one interval. The host must restore its own extensions and observers before stepping. Campaign saves keep their existing format.

The [engine tests](../crates/kwt-engine/tests/simulation/headless.rs) build all four layouts, run Quick Charge Express through departure and settle a visit across a price change at midnight. The [network parity test](../crates/kwt-server/src/tests.rs) checks each outlet's active state, lead, power, revenue and receipt sequence every tick for two minutes per layout.

```sh
cargo run --locked -p kwt-engine --features northstar --example station
cargo test --locked -p kwt-engine --features northstar --test simulation -- headless::
cargo test --locked -p kwt-server standalone_station_matches_network_outlets_each_tick
cargo run --locked -p kwt-server -- replay 10 120 0
```

## Incremental extraction

| Step | Smallest change | Evidence before proceeding |
| --- | --- | --- |
| E0 · Capture v2 | Add [baseline checks](#first-change-to-review) before moving logic. | Existing amounts, schedule, pause, closing and save behavior are recorded. |
| E1 · Create the crate | Add the workspace, library and path dependency. Keep all current callers in place. | The game launches as before. Engine, game and WASM checks pass separately. |
| E2 · Move calculations | Start with [`session_demand`](#first-extraction). Move battery taper mathematics next in a separate change. | Game dispatch calls the engine. Engine unit tests and game-level energy traces agree with v2. |
| E3 · Share data types | Move only the values needed by extracted rules. Update callers to use the shared types directly. | Current-format companies round trip and the game rejects earlier formats. |
| E4 · Share Bevy systems | Move one group at a time. Start with dispatch, charging and utility billing. Preserve site setup, traffic, queues and [physical handling](#headless-movement-and-handling) as they move. | Each writer runs once in its [original phase](#preserve-the-production-schedule). Compare independent runs before and after each move. |
| E5 · Prove one site | Reconcile the [Dirtworks day](#first-change-to-review), then run [Quick Charge Express](NETWORK_SIMULATOR.md#one-site-proof) headlessly in real time. | A driver enters, queues, parks, connects, charges, unplugs and exits under the shared Bevy schedule with zero viewers. |
| E6 · Benchmark ten sites | Repeat that workload in [ten isolated worlds](NETWORK_SIMULATOR.md#ten-site-benchmark) in one process. Separately test [midnight and restart](#continuous-time) and [mixed sites](NETWORK_SIMULATOR.md#two-site-integration-test). | Record CPU, memory, timing and simulation outcomes against the one-site run. Report any missed real-time target before scaling further. |
| E7 · Connect chargers | Test [admission](CONTROL_AUTHORITIES.md#charging-admission) and limits in memory, then loopback OCPP, then a test CSMS. | All start paths respect permission. Outlet changes, denial, remote stop and reconnect preserve energy and payment identity. |
| E8 · Share operations | Introduce [company accounting and fleet contracts](NETWORK_SIMULATOR.md#company-accounts-and-fleet-contracts) and [field service](#technician-visits) separately. | Each workflow works locally before partner control. Duplicate results cannot double a payment, assignment or booking. |
| E9 · Expose the service | Add browser access, inventory and hosting in [separate increments](NETWORK_SIMULATOR.md#delivery-gates). | Each can be disabled without affecting local play. |

**Change discipline.** Review the workspace setup, each extraction and any behavior changes in separate pull requests. Keep the original game entry points and defaults. Before release, support only the [current format](V2_RELEASE_PLAN.md#release-decisions). Update [save writers and fixtures](RETURN_VISITS.md#when-changing-saved-fields) together. Compare independent runs so each world has only one writer. If results diverge, revert the last move and its caller together, leaving earlier extractions intact.

### First change to review

Capture the existing full-day results before sharing any more systems. Expect 1,440 one-minute energy samples and 86,400 billed seconds. Allow extra updates for wind-down. Require a balanced ledger, matching cash, no open transactions and as many closed transactions as completed sessions in this fixture. Compare metered Wh, purchases, export credits and peak demand using the existing tolerances. At E5 check the runner report against these expectations.

| Existing fixture | Result to preserve |
| --- | --- |
| [Single-tick sale](../tests/gameplay/energy_trace_test.rs) | A 12 kWh request closes at 12,000 Wh and $5.40. One OCPP start, one stop and one OCPI CDR. |
| [Interrupted sale](../tests/gameplay/energy_trace_test.rs) | A 100 kWh request interrupted after 16 kWh closes at 16,000 Wh and $7.20. The next tick adds no second sale. |
| [Real-time service](../src/systems/time.rs) | At 30 and 120 frames per second the driver gains 1 kWh over 45 active seconds. Paused time contributes no energy. |
| [Inactive property](../tests/gameplay/energy_trace_test.rs) | A stored 65 kW reading contributes zero billed seconds and no new transaction or meter sample. |

Check receipt, site revenue, company ledger, cash and completed count separately. The $7.20 interruption pays without scoring a completed session. Include [Garage clearance](../src/systems/garage/settlement/clearance.rs) and [closing time](../src/systems/time.rs) alongside ordinary charging. Record today's [partial charge after replacement](../tests/gameplay/driver_systems_test.rs) before defining new protocol behavior.

### First extraction

[`session_demand` and its tests](../crates/kwt-engine/src/charging.rs) retain the final-interval arithmetic. For a 150 kW offer over 60 seconds with 0.5 kWh remaining, the average demand is 30 kW. [Station dispatch](../crates/kwt-engine/src/dispatch/station.rs) calls this rule after battery acceptance and before capacity allocation. The game retains an independent dispatch test.

The [vehicle battery](../crates/kwt-engine/src/driver/battery.rs) passes numerical inputs to `AcceptanceCurve`. The [energy module](../crates/kwt-engine/src/energy.rs) supplies shared balances and meter samples. Keep serialized names and unit conversions stable as more wrappers move.

A re-export preserves an import path. It cannot preserve access to `pub(crate)` fields or let the game add inherent methods to an engine type. Move related methods with the type or keep a game wrapper. Preserve serialization names, defaults and rounding. When a move would pull `GameState`, Garage, a Bevy entity or image assets into a numerical function, keep that dependency in the caller.

## Network and site ownership

The [resource installer](../src/resources/mod.rs) and [`Company` save](../src/save/snapshot.rs) already group the clock, game state, fleet, technician and sites. Use this division as a guide while the campaign stays in one Bevy world. The first runner can keep its existing resources. Avoid a second hierarchy of company objects.

| Concern and v2 starting point | Shared by the network | Owned by each site |
| --- | --- | --- |
| [`MultiSiteManager` and `SiteState`](../crates/kwt-company/src/resources/multi_site.rs), [`BelongsToSite`](../crates/kwt-engine/src/site.rs) | Site directory, durable identities, membership and configuration revisions | Layout, installed equipment, local entities, electrical topology and operating state |
| [`GameClock`](../crates/kwt-engine/src/clock.rs) and [time systems](../src/systems/time.rs) | One simulation timeline, interval boundaries and run policy | Local calendar, opening hours, tariff windows, weather, demand and random streams |
| [Chargers](../crates/kwt-engine/src/charger.rs) and [drivers](../crates/kwt-engine/src/lifecycle.rs) | Station identity mapping, policy defaults and network reporting | Charger state, arrivals, queue, contact, allocation, energy, customer visits, receipts and satisfaction |
| [`GameState`](../crates/kwt-company/src/resources/game_state.rs) and [ledger](../crates/kwt-company/src/resources/ledger.rs) | Company ledger, cash balance and company totals | Site counters, meter registers, utility periods, pending costs and amounts earned |
| [`FleetContractManager`](../src/resources/fleet.rs) and [fleet systems](../src/systems/fleet.rs) | Contract terms, booking windows, assignments, performance, penalties and retainers | Assigned vehicle, agreed rate, physical service and outcome |
| [`TechnicianState`](../crates/kwt-engine/src/technician.rs) and [repair requests](../crates/kwt-engine/src/technician/requests.rs) | Work orders, dispatch approval, roster, availability, travel and bookings | Fault occurrence, local repair request, bay access, work, parts consumed and release |

The campaign keeps progression, reputation rewards, win conditions, view selection and day reports. The host handles storage, authentication, subscriptions and sockets. Pass stable IDs and amounts across worlds. Keep Bevy entities and presentation resources local.

### Headless movement and handling

Keep the existing simulation running when rendering is absent. Extract each dependency with a comparison against v2.

1. **Route and drive.** Use [`schedule::vehicles`](../crates/kwt-engine/src/schedule.rs) with site pathfinding, Northstar and the [shared vehicle systems](../crates/kwt-engine/src/traffic.rs). Preserve transforms, footprints, lane choice, braking, junction conflicts, reversing, blocked paths and rerouting. Movement consumes the next path cell and updates `AgentPos`. A reservation cannot park a vehicle or free an occupied bay.
2. **Wait and park.** Retain waiting tiles, queue promotion, patience, the trip from the waiting area to the bay and actual arrival detection. Keep the vehicle in the simulation during departure until it reaches the exit. Check congestion and clearance with the [traffic fixtures](../src/systems/northstar_movement/queue_test.rs) and [turning tests](../v2/live/parking_test/clearance.rs).
3. **Connect and disconnect.** Both the [3D rig](../v2/live/handling/latch.rs) and [headless passenger](../crates/kwt-engine/src/headless/passenger.rs) call the same [latch controller](../crates/kwt-engine/src/handling.rs). A short charge still needs time to step away. An interrupted approach must return from the reached depth. A stuck lead waits for a release and any physical handover. [Instant handling](../src/systems/driver.rs) remains available for existing 2D play and legacy fixtures.
4. **Display the result.** The [3D traffic view](../v2/live/traffic.rs) projects movement into meshes, steering and suspension. Keep animation, camera effects and sound in the client. The shared simulation owns positions, occupancy, readiness and completion. A remote camera change cannot alter the pace of handling.

Install exactly one writer for connector phases per world. Enabling `PhysicalConnections` without a system advancing `ConnectorOperation` would strand drivers in `Fitting`. The [admission checks](CONTROL_AUTHORITIES.md#physical-readiness) apply even with no client.

### Preserve the production schedule

[`SystemsPlugin`](../src/systems/mod.rs) calls [`schedule::install`](../src/systems/schedule.rs). The [engine schedule](../crates/kwt-engine/src/schedule.rs) accepts the visibility, play and open-station conditions from the host. Retain the set names, explicit ordering edges, deferred command visibility and run conditions that the game depends on. Keep game-specific run conditions and registration in the game. An engine calculation can ship while its ECS wrapper stays in v2. Share the entire system only when its resources, queries and outputs can be used by both hosts.

1. Apply site selection, input, time, environment and grid synchronization in their existing order. A network site takes its identity from the host.
2. Run spawning, pathfinding, movement and arrival before charger updates. Preserve the current handling phase and deferred command visibility. A seated connector becomes eligible at the next appropriate admission check.
3. Resolve equipment faults and grid events before allocation. Apply an authorized external ceiling at the [dispatch boundary](CONTROL_AUTHORITIES.md#power-limits) when one exists.
4. Run dispatch, charge the vehicle, assign queued drivers, update patience and thermal state, then consume the interval in utility billing. Keep grid input, cabinet losses, service tests and energy at the vehicle distinct.
5. In the game, leave `ActionExecution` after billing. Keep booking and hero work available before opening. Preserve closing settlement before the [solo protocols](../src/protocols.rs) observe the visit. [OpenADR](../src/openadr.rs) observes utility billing.

The [production ordering test](../src/systems/schedule/tests.rs) checks dependencies. The [live plugin test](../v2/live/schedule_test.rs) initializes schedules. Neither proves a sale ran once. Count registrations and observe actual intervals in the fixtures. Keep [dispatch](../src/systems/power_dispatch.rs), [charging](../src/systems/driver.rs) and [billing](../src/systems/utility_billing.rs) in `PowerDispatch`, `ChargingUpdate` and `UtilityBilling` respectively. Billing consumes a pending sample, so a second invocation can otherwise go unnoticed. The [standalone interval tests](../crates/kwt-engine/tests/simulation/station_energy.rs) exercise the same engine code in a plain Bevy world. They check that a service pulse contributes to transformer load and the utility bill while the driver pays only for energy delivered to the vehicle.

Keep site roots and transforms as simulation inputs. The [engine construction test](../crates/kwt-engine/tests/simulation/site.rs) builds Quick Charge Express directly in a Bevy world and replaces hardware on occupied pads. The [headless visit test](../crates/kwt-server/src/tests.rs) checks that the station completes visits without image resources or charger sprites. The game attaches artwork in [scene construction](../src/systems/scene.rs).

### Preserve site selection

Reuse the [OCPI objects for the selected site](BROWSER_VIEWER.md#browser-handoff) as inputs to the game. The [one-time import](BROWSER_VIEWER.md#physics-and-controls) creates normal Bevy entities. After loading, the local game renders directly from its own world.

The campaign stores multiple properties but dispatch, charging, billing and [protocol observations](../src/protocols.rs) follow `viewed_site_id`. Preserve the inactive-property test and existing exceptions like [demand boosts](../src/systems/time.rs). In E6 give each world one owned, selected property. The host supplies the same interval to every site. Changing a browser subscription cannot select the simulated property or advance time.

### Charger incidents

Keep the state check and cooldown step before fault injection. Run detection, driver ejection and downtime in that order before dispatch. Injection cuts power immediately. Detection uses elapsed time across midnight. A reported software fault still waits for the contract delay before automatic repair. A physically trapped driver keeps the bay after payment until the lead is released.

The [engine tests](../crates/kwt-engine/tests/simulation/station_faults.rs) use explicit draws and a plain Bevy world. The [headless tests](../crates/kwt-server/src/tests.rs) cover midnight, replay, a jammed visit and technician handoff. Run `cargo test --locked -p kwt-engine --test simulation -- station_faults::` and `cargo test --locked --features v2,headless --lib -- headless::` for those paths.

### Visits and settlement

A **customer visit** follows the vehicle. An **outlet transaction** covers energy at one installation under one transaction identity. A **settlement** records the billable result. One visit can span multiple transactions. The [driver recovery path](../src/systems/driver.rs) preserves energy when a charger is replaced or the driver switches bays. [`SessionMeter`](../src/protocols.rs) can fall back to the driver's cumulative energy.

For E7, test 12 kWh on A followed by 18 kWh on B. A's register must rise by 12 kWh and B's by 18 kWh. The site delivered 30 kWh and the customer pays once for 30 kWh at the applicable prices. Start a second vehicle on B to check its opening register. The connected adapter must use outlet deltas even when the final game receipt holds the driver's cumulative energy. When a driver gives up, bill only the energy that has yet to be settled. A visit with zero delivery stays free. See [transaction identity](NETWORK_SIMULATOR.md#configuration-and-identity).

Keep [`settle_meter`](../src/systems/driver.rs) and the current `GameState` calls through the E5 comparison. For E8, separate site settlement from company posting behind the existing caller. The campaign still posts synchronously. A connected site sends a single result to the company. Preserve ad revenue, interrupted visits and fleet outcomes separately. Audit other direct writes including grid overload and failed-session counters. Neither a protocol stop nor a dashboard total can post a second sale.

### Continuous time

- **Campaign and Dirtworks regression.** Keep [`GameClock`](../crates/kwt-engine/src/clock.rs), pause, speed multipliers, the final fractional interval, wind-down and [day-end reporting](../src/states/day_end/report.rs). The report flushes costs across owned sites and resets meters.
- **Headless real time.** The [network clock](../crates/kwt-server/src/clock.rs) anchors all stations and adapters to one UTC second. Every completed step is 1/30 s. Convert total steps to elapsed time at each boundary so fractional nanoseconds never accumulate. A checkpoint restores that same UTC origin and completed tick.
- **Late ticks.** The host passes Unix milliseconds to `ticks_due` and runs bounded catch-up batches. An early wake or backward correction cannot rewind the simulation. The [host guide](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run) covers deadlines, external schedules, offset changes and accelerated replay.
- **Local midnight.** [`Periods::advance`](../crates/kwt-engine/src/period.rs) closes the local utility meter before the first tick of the new day. The customer retains the accrued price and energy. When the receipt arrives, the engine settles the carried kWh in each earlier period exactly once. It rebases local session starts to keep first-come ordering through midnight and UTC offset changes. Queues, hardware and technician work stay live.

Test an older vehicle charging across midnight, a new arrival after midnight and a price change. Reconcile energy in each period and one final receipt. Repeat across a restart and with a second site in a different time zone. Ending a run is a separate explicit operation.

### Technician visits

The engine models one technician. [`RepairRequestRegistry`](../crates/kwt-engine/src/technician/requests.rs) matches the site, charger and fault occurrence. The game supplies the [campaign rate card](../crates/kwt-company/src/resources/technician.rs). The [network calendar](NETWORK_SIMULATOR.md#work-orders-and-technician-visits) keeps future bookings outside the local queue and advances travel between sites once. The headless host rechecks the incident and places the technician on the property before local dispatch.

Both hosts use [`Crew`](../crates/kwt-engine/src/technician/crew.rs) to check the worker's site, cabinet, phase and bay. The headless worker walks from the entrance without a renderer. The engine checks customer access, connector state and service holds before advancing billable time. The 3D host also supplies physical approach and contact information. [Billing](../crates/kwt-engine/src/technician/billing.rs) charges parts once per request and labour per attempt. [Approved service calls](../crates/kwt-engine/src/technician/service.rs) retain the installation details and price cap.

Run `cargo test --locked -p kwt-engine --test simulation -- technician::` for [standalone dispatch and repair checks](../crates/kwt-engine/tests/simulation/technician.rs). Add `--features northstar` for worker positioning. Host regressions cover [offscreen waiting](../tests/gameplay/day_boundary_hardening_test.rs), [paused booking and billing](../src/systems/hero_incidents.rs) and [headless handoff](../crates/kwt-server/src/tests.rs).

Defer a second worker until [equipment lock ownership](../src/systems/garage/settlement/isolation.rs) distinguishes individual technicians across reassignment and restart. Today `Worker::Technician` identifies a role.

## Regression checks

Run the relevant gates before and after each extraction. Keep [electrical protection](../src/systems/power_dispatch/protection_tests.rs), [save recovery](../src/save/tests/recovery.rs), [site isolation](../tests/gameplay/multi_site_test.rs), [ledger reconciliation](../tests/gameplay/ledger_integration_test.rs) and [fleet resume](../src/systems/fleet.rs) covered. Check opening saves, paused and closed stations, interrupted Garage work, site switching and F6.

CI tests the engine and server independently and checks the server dependency tree for either game package. The game remains the default workspace member.

```sh
cargo test --locked -p kwt-engine
cargo check --locked -p kwt-engine --features northstar
cargo test --locked -p kwt-server
cargo test --locked --workspace --features v2,headless --lib --bins --tests
cargo test --locked --features v2,headless --lib -- campaign_clock_and_elapsed_host_agree dirtworks_full_day
cargo check --locked -p kwt-engine --target wasm32-unknown-unknown
cargo tree --locked -p kwt-engine --edges normal
```

Run the game and engine checks separately. As a test moves, confirm it runs under the engine package before removing its old filter. A run with zero matching tests provides no coverage.

```sh
cargo check --locked -p kilowatt_tycoon --bin kilowatt_tycoon
cargo v2-check -- quick_charge_showcase
cargo test --locked -p kwt-engine -- final_interval_draws_only_the_energy_the_car_can_take taper_crosses_the_knee_independently_of_tick_size
cargo v2-check -- dirtworks_full_day quick_charge_express_clears first_street_clears
cargo v2-check -- northstar_movement::tests:: parking_test::clearance::
cargo v2-check -- schedule:: schedule_test:: systems::time:: protocols:: save:: fleet
cargo test --locked --test gameplay -- energy_trace_test:: day_boundary_hardening_test:: driver_systems_test:: multi_site_test:: ledger_integration_test::
v2/tools/verify-live.sh --logs-only smoke sites return
cargo check --locked --target wasm32-unknown-unknown --features v2 --bin kilowatt_tycoon
```

The [quick alias](../.cargo/config.toml) covers the library and game binary. Run integration tests explicitly. For lifecycle changes, include the [browser purchase, repair and site reload tests](../tests/e2e/specs/gameplay-flow.spec.ts) and the [existing CI matrix](../.github/workflows/ci.yml). Use disposable saves as described in [Architecture](ARCHITECTURE.md#small-verification-loops).
