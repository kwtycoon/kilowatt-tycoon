# Extracting the Kilowatt Tycoon simulation engine

**Design and local pilot · v2 design baseline `a265a27` · [run the pilot](../tools/network/README.md)**

[`kwt-engine`](../crates/kwt-engine/src/lib.rs) is a workspace member. The game is its first consumer. The [opt-in host](../examples/network/main.rs) reuses the game's Bevy schedule. Drivers take time to reach the charger, wait for access, connect, charge and leave even when nobody is watching.

The [Dirtworks day](../src/systems/utility_billing/dirtworks_day.rs) is the financial regression check. The [measurements](NETWORK_BENCHMARK.md) separate one-site physical timing, ten-site capacity and the two-site connected scenario.

[Control authorities](CONTROL_AUTHORITIES.md) covers external decisions. [Network simulator](NETWORK_SIMULATOR.md) describes the eventual service. The steps below are the common delivery order for all three specs.

## Crate boundaries

The [root package](../Cargo.toml) remains the default member. Both the game and the [native simulator](../examples/network/main.rs) enable the engine's `northstar` feature through this package. The [production schedule](../src/systems/schedule.rs) still registers each simulation step once. Game imports re-export the engine's data types, so each Bevy world has one driver, movement and technician component type.

| Shared behavior in `kwt-engine` | Inputs and effects in `kilowatt_tycoon` |
| --- | --- |
| [Metering](../crates/kwt-engine/src/metering.rs) and [pricing](../crates/kwt-engine/src/pricing.rs) consume each interval once, weight demand by duration and split tariffs at boundaries. | Read the clock and grid events, reconcile open visits and post charges to the company ledger. |
| [Dispatch](../crates/kwt-engine/src/dispatch.rs) reserves physical capacity in arrival order, applies solar, storage and grid limits, and calculates [conversion losses](../crates/kwt-engine/src/rack.rs). | Supply the installed equipment in stable order, weather, service pulses and operator settings. Apply the resulting flows to the cabinets. |
| [Drivers](../crates/kwt-engine/src/driver.rs) and [sessions](../crates/kwt-engine/src/session.rs) track delivered energy, interruptions, completion, contract and retail receipts. | Resolve charger entities and apply contact loads, faults, ads, reputation and financial postings. |
| [Connector handling](../crates/kwt-engine/src/handling.rs) owns fitting, latch confirmation, stuck and returning transitions. [Lead wear](../crates/kwt-engine/src/connector/wear.rs) follows the mated head. | The 3D rig supplies path measurements, physical clearance and rescue timing. The passenger fixture supplies fixed walking times. The flat game retains instant connections. |
| [Traffic](../crates/kwt-engine/src/traffic.rs) moves vehicles through junctions and handles arrival, departure and retries. [Technicians](../crates/kwt-engine/src/technician.rs) queue jobs, travel, arrive and track billable work. | Supply site-specific lane masks, exits, repair requests, upgrades and the 3D pedestrian surface. The [network calendar](../crates/kwt-engine/src/operations.rs) assigns travel between sites before local dispatch. |

The game and simulator still share site construction, queue assignment, ECS registration and campaign resources through the root package. The standalone server remains a later step. Northstar brings Bevy rendering dependencies into the build. A headless world runs without installing the renderer. The default engine build omits Northstar for lightweight rule tests.

```text
kilowatt_tycoon (existing game and v2 fixtures) ──▶ kwt-engine
kwt-server      (future native runner)          ──▶ kwt-engine
```

| Package | Responsibility |
| --- | --- |
| `kilowatt_tycoon` | Install the shared simulation in the existing Bevy app. Keep campaign rules, saves, progression, input, both views, audio and synthetic feeds. Retain systems here until each can move safely. |
| `kwt-engine` | Own shared site rules, ECS components, movement, energy accounting, outlet controls, network accounts and scheduling. Keep presentation and protocol transports in the hosts. |
| `kwt-server` | Add when the [runner can stand alone](NETWORK_SIMULATOR.md#runner-dependencies). Build a headless Bevy app for each site, supply elapsed time and inputs, and handle persistence, real connections and browser access. |
| [`kwtycoon_sim`](../v2/sim/Cargo.toml) | Preserve the independent showcase package and the game's development dependency. Exclude `v2/sim` from the new workspace so its [own lockfile](../v2/sim/Cargo.lock) and standalone tests keep working. |

Keep the root profiles, Bevy patches, [Cargo aliases](../.cargo/config.toml), feature defaults and launch target. Update the [root lockfile](../Cargo.lock) for the local package without unrelated upgrades. When moving ECS systems, match the game's pinned Bevy source and version and its [Northstar dependency](../Cargo.toml). Check for duplicate ECS packages. Build the engine independently so game features cannot hide missing dependencies. The headless host needs no window, GPU, renderer, audio device or connected browser.

## Start with the running tests

The [game](../src/main.rs) installs [`ChargeOpsPlugin`](../src/lib.rs). [`LivePlugin`](../v2/live/mod.rs) adds the 3D view to that same world. F6 keeps the company and clock. Use the production systems under `src/`. Leave [`v2/sim`](../v2/sim/src/lib.rs) and its [showcase](../v2/bevy/main.rs) independent.

| Existing code | What it already proves | What to reuse |
| --- | --- | --- |
| [`station_app`](../src/systems/station.rs) | A windowless Bevy app can run a real property, pathfinding, arrivals, queues, dispatch and charging at a fixed step. | Keep the site roots, equipment sync, Northstar and existing `schedule::configure` and `schedule::vehicles` calls. It still uses image resources and registers some systems by hand. |
| [`dirtworks_full_day`](../src/systems/utility_billing/dirtworks_day.rs) | The station harness runs three MCS cabinets, scripted arrivals, solar, storage, brownouts, utility billing and synthetic OCPP, OCPI and OpenADR observations. | Reuse the scenario, stepping loop and report checks. The fixture explicitly runs closing systems. Preserve that order and close once. |
| [Energy traces](../tests/energy_trace_test.rs) | Small prepared visits isolate final intervals, interruptions, service limits and pricing. | Keep these expectations independent of the full-day harness. They make a mismatch easier to diagnose. |

The native `headless` feature shares [station setup](../src/systems/station.rs) and the full-day fixture with the example. The fixture uses accelerated time, instant handling and synthetic feeds. The [headless tests](../src/systems/headless/tests.rs) separately compare an independent v2 service-clock run with the elapsed-time runner at every tick. Real-time handling uses the shared timing waypoints with fixed passenger walking times. The game still derives its walking times from the rig.

## Incremental extraction

| Step | Smallest change | Evidence before proceeding |
| --- | --- | --- |
| E0 · Capture v2 | Add [baseline checks](#first-change-to-review) before moving logic. | Existing amounts, schedule, pause, closing and save behavior are recorded. |
| E1 · Create the crate | Add the workspace, library and path dependency. Keep all current callers in place. | The game launches as before. Engine, game, showcase and WASM checks pass separately. |
| E2 · Move calculations | Start with [`session_demand`](#first-extraction). Move battery taper mathematics next in a separate change. | Game dispatch calls the engine. Engine unit tests and game-level energy traces agree with v2. |
| E3 · Share data types | Move only the values needed by extracted rules. Keep old imports working with re-exports. | Existing callers compile, saved companies load and round trips preserve values. |
| E4 · Share Bevy systems | Move one group at a time. Start with dispatch, charging and utility billing. Preserve site setup, traffic, queues and [physical handling](#headless-movement-and-handling) as they move. | Each writer runs once in its [original phase](#preserve-the-production-schedule). Compare independent runs before and after each move. |
| E5 · Prove one site | Reconcile the [Dirtworks day](#first-change-to-review), then run [Quick Charge Express](NETWORK_SIMULATOR.md#one-site-proof) headlessly in real time. | A driver enters, queues, parks, connects, charges, unplugs and exits under the shared Bevy schedule with zero viewers. |
| E6 · Benchmark ten sites | Repeat that workload in [ten isolated worlds](NETWORK_SIMULATOR.md#ten-site-benchmark) in one process. Separately test [midnight and restart](#continuous-time) and [mixed sites](NETWORK_SIMULATOR.md#two-site-integration-test). | Record CPU, memory, timing and simulation outcomes against the one-site run. Report any missed real-time target before scaling further. |
| E7 · Connect chargers | Test [admission](CONTROL_AUTHORITIES.md#charging-admission) and limits in memory, then loopback OCPP, then a test CSMS. | All start paths respect permission. Outlet changes, denial, remote stop and reconnect preserve energy and payment identity. |
| E8 · Share operations | Introduce [company accounting and fleet contracts](NETWORK_SIMULATOR.md#company-accounts-and-fleet-contracts) and [field service](#technician-visits) separately. | Each workflow works locally before partner control. Duplicate results cannot double a payment, assignment or booking. |
| E9 · Expose the service | Add browser access, inventory and hosting in [separate increments](NETWORK_SIMULATOR.md#delivery-gates). | Each can be disabled without affecting local play. |

**Change discipline.** Review the workspace setup, each extraction and any behavior changes in separate pull requests. Keep the original game entry points, defaults and save format. Compare independent runs so each world has only one writer. If results diverge, revert the last move and its caller together, leaving earlier extractions intact.

### First change to review

Capture the existing full-day results before sharing any more systems. Expect 1,440 one-minute energy samples and 86,400 billed seconds. Allow extra updates for wind-down. Require a balanced ledger, matching cash, no open transactions and as many closed transactions as completed sessions in this fixture. Compare metered Wh, purchases, export credits and peak demand using the existing tolerances. At E5 check the runner report against these expectations.

| Existing fixture | Result to preserve |
| --- | --- |
| [Single-tick sale](../tests/energy_trace_test.rs) | A 12 kWh request closes at 12,000 Wh and $5.40. One OCPP start, one stop and one OCPI CDR. |
| [Interrupted sale](../tests/energy_trace_test.rs) | A 100 kWh request interrupted after 16 kWh closes at 16,000 Wh and $7.20. The next tick adds no second sale. |
| [Real-time service](../src/systems/time.rs) | At 30 and 120 frames per second the driver gains 1 kWh over 45 active seconds. Paused time contributes no energy. |
| [Inactive property](../tests/energy_trace_test.rs) | A stored 65 kW reading contributes zero billed seconds and no new transaction or meter sample. |

Check receipt, site revenue, company ledger, cash and completed count separately. The $7.20 interruption pays without scoring a completed session. Include [Garage clearance](../src/systems/garage/settlement/clearance.rs) and [closing time](../src/systems/time.rs) alongside ordinary charging. Record today's [partial charge after replacement](../tests/driver_systems_test.rs) before defining new protocol behavior.

### First extraction

[`session_demand` and its tests](../crates/kwt-engine/src/charging.rs) retain the final-interval arithmetic. For a 150 kW offer over 60 seconds with 0.5 kWh remaining, the average demand is 30 kW. [Game dispatch](../src/systems/power_dispatch.rs) calls this rule after battery acceptance and before capacity allocation. The game retains an independent dispatch test.

The [vehicle battery](../crates/kwt-engine/src/driver/battery.rs) passes numerical inputs to `AcceptanceCurve`. The [energy module](../crates/kwt-engine/src/energy.rs) supplies shared balances and meter samples. Keep serialized names and unit conversions stable as more wrappers move.

A re-export preserves an import path. It cannot preserve access to `pub(crate)` fields or let the game add inherent methods to an engine type. Move related methods with the type or keep a game wrapper. Preserve serialization names, defaults and rounding. When a move would pull `GameState`, Garage, a Bevy entity or image assets into a numerical function, keep that dependency in the caller.

## Network and site ownership

The [resource installer](../src/resources/mod.rs) and [`Company` save](../src/save/snapshot.rs) already group the clock, game state, fleet, technician and sites. Use this division as a guide while the campaign stays in one Bevy world. The first runner can keep its existing resources. Avoid a second hierarchy of company objects.

| Concern and v2 starting point | Shared by the network | Owned by each site |
| --- | --- | --- |
| [`MultiSiteManager` and `SiteState`](../src/resources/multi_site.rs), [`BelongsToSite`](../src/components/site.rs) | Site directory, durable identities, membership and configuration revisions | Layout, installed equipment, local entities, electrical topology and operating state |
| [`GameClock`](../src/resources/game_clock.rs) and [time systems](../src/systems/time.rs) | One simulation timeline, interval boundaries and run policy | Local calendar, opening hours, tariff windows, weather, demand and random streams |
| [Chargers](../src/components/charger.rs) and [drivers](../src/systems/driver.rs) | Station identity mapping, policy defaults and network reporting | Charger state, arrivals, queue, contact, allocation, energy, customer visits, receipts and satisfaction |
| [`GameState`](../src/resources/game_state.rs) and [ledger](../src/resources/ledger.rs) | Company ledger, cash balance and company totals | Site counters, meter registers, utility periods, pending costs and amounts earned |
| [`FleetContractManager`](../src/resources/fleet.rs) and [fleet systems](../src/systems/fleet.rs) | Contract terms, booking windows, assignments, performance, penalties and retainers | Assigned vehicle, agreed rate, physical service and outcome |
| [`TechnicianState`](../src/resources/technician.rs) and [repair requests](../src/resources/repair_requests.rs) | Work orders, dispatch approval, roster, availability, travel and bookings | Fault occurrence, local repair request, bay access, work, parts consumed and release |

The campaign keeps progression, reputation rewards, win conditions, view selection and day reports. The host handles storage, authentication, subscriptions and sockets. Pass stable IDs and amounts across worlds. Keep Bevy entities and presentation resources local.

### Headless movement and handling

Keep the existing simulation running when rendering is absent. Extract each dependency with a comparison against v2.

1. **Route and drive.** Use [`schedule::vehicles`](../src/systems/schedule.rs) with site pathfinding, Northstar and the [shared vehicle systems](../crates/kwt-engine/src/traffic.rs). Preserve transforms, footprints, lane choice, braking, junction conflicts, reversing, blocked paths and rerouting. Movement consumes the next path cell and updates `AgentPos`. A reservation cannot park a vehicle or free an occupied bay.
2. **Wait and park.** Retain waiting tiles, queue promotion, patience, the trip from the waiting area to the bay and actual arrival detection. Keep the vehicle in the simulation during departure until it reaches the exit. Check congestion and clearance with the [traffic fixtures](../src/systems/northstar_movement/queue_test.rs) and [turning tests](../v2/live/parking_test/clearance.rs).
3. **Connect and disconnect.** Both the [3D rig](../v2/live/handling/latch.rs) and [headless host](../src/systems/headless/mod.rs) call the same [latch controller](../crates/kwt-engine/src/handling.rs). A short charge still needs time to step away. An interrupted approach must return from the reached depth. A stuck lead waits for a release and any physical handover. [Instant handling](../src/systems/driver.rs) remains available for existing 2D play and legacy fixtures.
4. **Display the result.** The [3D traffic view](../v2/live/traffic.rs) projects movement into meshes, steering and suspension. Keep animation, camera effects and sound in the client. The shared simulation owns positions, occupancy, readiness and completion. A remote camera change cannot alter the pace of handling.

Install exactly one writer for connector phases per world. Enabling `PhysicalConnections` without a system advancing `ConnectorOperation` would strand drivers in `Fitting`. The [admission checks](CONTROL_AUTHORITIES.md#physical-readiness) apply even with no client.

### Preserve the production schedule

[`SystemsPlugin`](../src/systems/mod.rs) calls [`schedule::install`](../src/systems/schedule.rs). Extract registrations in place. Retain the set names, explicit ordering edges, deferred command visibility and run conditions that the game depends on. Keep game-specific run conditions and registration in the game. An engine calculation can ship while its ECS wrapper stays in v2. Share the entire system only when its resources, queries and outputs can be used by both hosts.

1. Apply site selection, input, time, environment and grid synchronization in their existing order. A network site takes its identity from the host.
2. Run spawning, pathfinding, movement and arrival before charger updates. Preserve the current handling phase and deferred command visibility. A seated connector becomes eligible at the next appropriate admission check.
3. Resolve equipment faults and grid events before allocation. Apply an authorized external ceiling at the [dispatch boundary](CONTROL_AUTHORITIES.md#power-limits) when one exists.
4. Run dispatch, charge the vehicle, assign queued drivers, update patience and thermal state, then consume the interval in utility billing. Keep grid input, cabinet losses, service tests and energy at the vehicle distinct.
5. In the game, leave `ActionExecution` after billing. Keep booking and hero work available before opening. Preserve closing settlement before [OCPP](../src/ocpp/mod.rs) and [OCPI](../src/ocpi/mod.rs) observe the visit. [OpenADR](../src/openadr/mod.rs) observes utility billing.

The [production ordering test](../src/systems/schedule/tests.rs) checks dependencies. The [live plugin test](../v2/live/schedule_test.rs) initializes schedules. Neither proves a sale ran once. Count registrations and observe actual intervals in the fixtures. Keep [dispatch](../src/systems/power_dispatch.rs), [charging](../src/systems/driver.rs) and [billing](../src/systems/utility_billing.rs) in `PowerDispatch`, `ChargingUpdate` and `UtilityBilling` respectively. Billing consumes a pending sample, so a second invocation can otherwise go unnoticed.

Keep site roots and transforms as simulation inputs. The existing test harness can use empty image resources during extraction. Move visual work in [scene construction](../src/systems/scene.rs), floating money and toasts behind observations. Verify the one-site run without installing a renderer or loading graphics assets.

### Preserve site selection

Reuse the [OCPI objects for the selected site](BROWSER_VIEWER.md#browser-handoff) as inputs to the game. The [one-time import](BROWSER_VIEWER.md#physics-and-controls) creates normal Bevy entities. After loading, the local game renders directly from its own world.

The campaign stores multiple properties but dispatch, charging, billing and [protocol observations](../src/protocol_session.rs) follow `viewed_site_id`. Preserve the inactive-property test and existing exceptions like [demand boosts](../src/systems/time.rs). In E6 give each world one owned, selected property. The host supplies the same interval to every site. Changing a browser subscription cannot select the simulated property or advance time.

### Visits and settlement

A **customer visit** follows the vehicle. An **outlet transaction** covers energy at one installation under one transaction identity. A **settlement** records the billable result. One visit can span multiple transactions. The [driver recovery path](../src/systems/driver.rs) preserves energy when a charger is replaced or the driver switches bays. [`SessionMeter`](../src/protocol_session.rs) can fall back to the driver's cumulative energy.

For E7, test 12 kWh on A followed by 18 kWh on B. A's register must rise by 12 kWh and B's by 18 kWh. The site delivered 30 kWh and the customer pays once for 30 kWh at the applicable prices. Start a second vehicle on B to check its opening register. The connected adapter must use outlet deltas even when the final game receipt holds the driver's cumulative energy. Keep unbilled energy visible on abandonment. See [transaction identity](NETWORK_SIMULATOR.md#configuration-and-identity).

Keep [`settle_meter`](../src/systems/driver.rs) and the current `GameState` calls through the E5 comparison. For E8, separate site settlement from company posting behind the existing caller. The campaign still posts synchronously. A connected site sends a single result to the company. Preserve ad revenue, interrupted visits and fleet outcomes separately. Audit other direct writes including grid overload and failed-session counters. Neither a protocol stop nor a dashboard total can post a second sale.

### Continuous time

- **Campaign and Dirtworks regression.** Keep [`GameClock`](../src/resources/game_clock.rs), pause, speed multipliers, the final fractional interval, wind-down and [day-end reporting](../src/states/day_end/report.rs). The report flushes costs across owned sites and resets meters.
- **Headless real time from E5.** Start with one fixed 30 Hz simulation step at 1× elapsed time. Drive the existing ordered Bevy schedule once per step. Movement, handling, charging, thermal state and billing share the same elapsed interval. Keep the campaign speed settings local. Audit `visual_multiplier` in movement, `drama_multiplier` in thermal logic and the 3D handling rate. Each must consume elapsed time only once on the server.
- **Late ticks.** Track elapsed time with a monotonic clock. Preserve outstanding time and run bounded catch-up steps. Report lag instead of skipping motion or stretching one step. [Vehicle movement](../crates/kwt-engine/src/traffic.rs) limits progress per traffic update. A one-second jump changes how far cars can travel. Protocol deadlines, snapshots and rendering never trigger a simulation step.
- **Local midnight.** Split the interval at the boundary. Close only that site's period. Carry open visit energy and accrued price forward without counting it again. Keep outlet registers, queues, repair progress and transaction bindings. Preserve first-come order using a monotonic start sequence. [Dispatch](../src/systems/power_dispatch.rs) currently sorts by time of day, which wraps. Leave the campaign's closing behavior intact.

Test an older vehicle charging across midnight, a new arrival after midnight and a price change. Reconcile energy in each period and one final receipt. Repeat across a restart and with a second site in a different time zone. Ending a run is a separate explicit operation.

### Technician visits

Start E8 with one technician. [`RepairRequestRegistry`](../src/resources/repair_requests.rs) matches site, charger and fault occurrence. [`TechnicianState`](../src/resources/technician.rs) represents one company worker. Keep future bookings outside the [recoverable dispatch queue](../src/systems/technician/dispatch.rs).

1. Preserve the campaign's [visible technician check](../src/systems/technician.rs) and [offscreen waiting tests](../tests/day_boundary_hardening_test.rs). In the headless world, simulate the technician's walk from the entrance to the assigned work position. Derive readiness from movement and access without requiring a rendered avatar. Both hosts must check the correct charger, customer access, connector state and isolation.
2. The [network calendar](NETWORK_SIMULATOR.md#work-orders-and-technician-visits) advances travel once after site confirmation. The site revalidates on arrival, applies work and verification, then reports outcome and release separately. Retain the request's parts billing guard across retries. Compare with [paused booking and billing tests](../src/systems/hero_incidents.rs).
3. Defer a second worker until [equipment lock ownership](../src/systems/garage/settlement/isolation.rs) distinguishes individual technicians across reassignment and restart. Today `Worker::Technician` identifies a role.

## Regression checks

Run the relevant gates before and after each extraction. Keep [electrical protection](../src/systems/power_dispatch/protection_tests.rs), [legacy saves](../src/save/tests/compat.rs), [site isolation](../tests/multi_site_test.rs), [ledger reconciliation](../tests/ledger_integration_test.rs) and [fleet resume](../src/systems/fleet.rs) covered. Check opening saves, paused and closed stations, interrupted Garage work, site switching and F6.

CI tests the engine independently. The game remains the default workspace member, so its test command alone can miss failures in engine unit tests.

```sh
cargo test --locked -p kwt-engine
cargo check --locked -p kwt-engine --features northstar
cargo test --locked --workspace --features v2,headless --lib --bins --tests
cargo test --locked --features v2,headless --lib -- headless:: dirtworks_full_day
cargo check --locked -p kwt-engine --target wasm32-unknown-unknown
cargo tree --locked -p kwt-engine --edges normal
```

Run the current game and showcase checks separately. As a test moves, confirm it runs under the engine package before removing its old filter. A run with zero matching tests provides no coverage.

```sh
cargo check --locked -p kilowatt_tycoon --bin kilowatt_tycoon
cargo test --locked --features v2 --example v2
cargo test --locked --manifest-path v2/sim/Cargo.toml
cargo test --locked -p kwt-engine -- final_interval_draws_only_the_energy_the_car_can_take taper_crosses_the_knee_independently_of_tick_size
cargo v2-check -- dirtworks_full_day quick_charge_express_clears first_street_clears
cargo v2-check -- northstar_movement::tests:: parking_test::clearance::
cargo v2-check -- schedule:: schedule_test:: systems::time:: protocol_session:: save:: fleet
cargo test --locked --features v2 --test energy_trace_test --test day_boundary_hardening_test --test driver_systems_test --test multi_site_test --test ledger_integration_test
v2/tools/verify-live.sh --quick --logs-only smoke sites return
cargo check --locked --target wasm32-unknown-unknown --features v2 --bin kilowatt_tycoon
```

The [quick alias](../.cargo/config.toml) covers the library and game binary. Run integration tests explicitly. For lifecycle changes, include the [browser purchase, repair and site reload tests](../tests/e2e/specs/gameplay-flow.spec.ts) and the [existing CI matrix](../.github/workflows/ci.yml). Use disposable saves as described in [Architecture](ARCHITECTURE.md#small-verification-loops).
