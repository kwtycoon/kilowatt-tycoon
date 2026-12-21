# Inside `kwt-engine`

`kwt-engine` is the set of rules that decide what happens at a charging site: how cars drive, who gets a charger, how much power flows, what breaks and what it costs. The solo game and the servers share these rules. The [spec index](README.md) covers the clients, hosts and contracts around it.

## The short version

- **It is a rule library, not a program.** A host supplies the site, policy, demand and clock.
- **There are two ways to use it.** [`headless::Station`](../crates/kwt-engine/src/headless/station.rs) is a ready-made world for one site, used by the servers. The solo game plugs the same rules into its own world.
- **One integer drives a Station:** the tick, 30 per second. Every clock is calculated from it, and the engine never reads real time.
- **Power is first come, first served.** When supply is short, later cars get what is left, which can be nothing.
- **Sites come from four built-in layouts.** You can change equipment later, but not supply your own map. See [Accepting a custom site](#accepting-a-custom-site).

## Two hosts, one rule set

| Job | Shared engine code | Servers, through `Station` | Solo game |
| --- | --- | --- | --- |
| Clock | `clock`, `schedule` | Calculated from the tick, always 1× | Frame time × game speed |
| Demand | `lifecycle::Entrance` | `TrafficProfile`, or arrivals you queue | Its own demand model, fleets and passing cars |
| Driving | `traffic`, `navigation` | 1× speed | 3× or 6× speed |
| Plugging in | `handling::Latch` | Fixed timings (`Passengers`) | 3D animation, or instant in a 2D-only build |
| Power and billing | `dispatch`, `charging`, `metering` | Neutral `OperatingPolicy` unless the host changes it | Adds game events, hacks and operating costs |
| Faults | `faults` | None, unless given a `FaultRolls` seed | Random, plus theft and hackers |
| Repairs | `technician::FieldService` | One worker, sent by the host | One worker, sent by the player or automatically |
| Transformer fire | `power::thermal` | Heat only. Company adds fire | Yes |

The [parity test](../src/systems/station/parity.rs) checks that both hosts agree tick for tick. It covers only the Express layout, healthy equipment and 120 seconds.

The connected game is in neither column. It displays host snapshots and doesn't simulate.

**What `kwt-server` adds around a Station:** commands, permanent IDs, reservations, power limits, an event journal and scheduling. It inserts its own systems at fixed points in the tick, so the engine knows nothing about protocols.

### Crate boundaries

The game, [`kwt-server`](../crates/kwt-server/src/lib.rs) and [`kwt-company`](../crates/kwt-company/src/lib.rs) depend directly on the engine and supply their own resources to its [schedule](../crates/kwt-engine/src/schedule.rs). The engine owns site rules, ECS components, scheduling, site construction, movement, billing, equipment and on-site repairs. Hosts keep campaign rules, saves, progression, input, views, audio, protocols, accounts and the technician calendar.

- **Features.** Traffic, navigation and `headless` exist only with the `northstar` feature, which brings rendering dependencies into the build. The default build omits it for lightweight rule tests. The server installs no renderer and needs no window, GPU, audio device or browser.
- **Entities stay local.** Pass stable IDs and amounts across worlds. Keep Bevy entities and presentation resources in the host.
- **Moving code.** A re-export preserves an import path, but not access to `pub(crate)` fields or inherent methods on an engine type. Move related methods with the type or keep a game wrapper. Keep serialized names, defaults and rounding. When a move would pull `GameState`, Garage, an entity or image assets into a numerical function, keep that dependency in the caller.

## One tick

`Station::step()` does the following:

1. Rolls the weather, if an 8-hour boundary has been reached.
2. Closes the daily meter, if the previous tick ended at local midnight.
3. Expires site import limits that are due.
4. Advances the tick and recalculates every clock.
5. Runs the world once, in the order below.
6. Moves late receipts back to the day the energy was delivered.

```mermaid
flowchart LR
    A["Radio scan"] --> B["Spawn one car"] --> C["Plan routes"] --> D["Move cars<br/>and technician"] --> E["Arrivals<br/>start charging"] --> F["Wear, faults,<br/>ejections"] --> G["Share out power"]
    G --> H["Deliver energy,<br/>close receipts"] --> I["Promote queue"] --> J["Patience"] --> K["Transformer heat"] --> L["Utility bill"] --> M["Repairs"] --> N["Plug handling"]
```

The order lives in [`schedule.rs`](../crates/kwt-engine/src/schedule.rs). Both hosts use the same phases, and a Station fills only some of them. The game's phase table is in [ARCHITECTURE.md](ARCHITECTURE.md#systems-srcsystems).

**Two effects arrive one tick late by design.** A plug seated in this tick starts charging in the next one. Transformer heat limits power from the next tick.

### Rules that must hold

| Rule | If you break it |
| --- | --- |
| Power is shared out before energy is delivered | The Station panics, because there is no price for the interval |
| Each interval is billed exactly once | Wrong bills. The Station also refuses to save with an unbilled interval |
| Only `Periods::advance` moves time | Time is counted twice |
| Cars that have left are removed before routes are retried | Their cells still look occupied |
| Results never depend on entity order. Sort by charger, pad or driver ID | Restored saves drift from the original |
| Set `FaultRolls` before installing equipment | Installed plugs can never jam |
| Any new saved field is added to the [checkpoint](../crates/kwt-engine/src/headless/station/checkpoint.rs) by hand | It is lost on restore, with no compiler warning |
| One writer per world advances connector phases | Enabling `PhysicalConnections` without one strands drivers in `Fitting` |

Billing consumes a pending sample, so a second billing pass can go unnoticed. Count registrations in fixtures, not only ordering edges.

## Time, randomness and saves

**Days.** Meters close at local midnight, with cars still charging. Their energy is split between the days. The local offset can change by exactly one hour at a time, for daylight saving.

**Randomness.** The same seed and inputs give the same run. There are five seeded streams:

| Stream | Decides | Includes the site ID |
| --- | --- | --- |
| Demand | Who arrives each second | Yes |
| Weather | Conditions for each 8-hour period | Yes |
| `ScriptRandom` | Bay choice, drivers who give up at the gate, repair success | **No** |
| `FaultRolls` | Faults and jams | **No** |
| Radio outages | When a charger or site loses its connection. Uses the `FaultRolls` seed without drawing from it | Yes |

**Saves.** A `StationCheckpoint` ([`StationCheckpoint::VERSION`](../crates/kwt-engine/src/headless/station/checkpoint.rs)) stores state by charger, pad and driver name, never by entity. Restoring builds a new Station from the same layout, checks the layout hash and overwrites the state. It needs at least one completed tick. There is no migration from older versions.

**A save contains only engine state.** Hosts must save and reattach their own resources.

### Continuous time

- **Real time.** The [network clock](../crates/kwt-server/src/clock.rs) anchors all stations and adapters to one UTC second. Each step is 1/30 s. Elapsed time is converted from total steps at each boundary, so fractions never accumulate. A checkpoint restores the same UTC origin and completed tick.
- **Late ticks.** The host passes Unix milliseconds to `ticks_due` and runs bounded catch-up batches. An early wake or a backward correction can't rewind the simulation. The [host guide](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run) covers deadlines, offset changes and accelerated replay.
- **Local midnight.** [`Periods::advance`](../crates/kwt-engine/src/period.rs) closes the utility meter before the first tick of the new day. The driver keeps the accrued price and energy. When the receipt arrives, the engine settles the carried kWh in each earlier period exactly once. Local session starts are rebased, so first-come order survives midnight and offset changes. Queues, hardware and technician work stay live.
- **Campaign.** The solo game keeps [`GameClock`](../crates/kwt-engine/src/clock.rs), pause, speed, the final fractional interval, wind-down and the day-end report.

### Run a standalone station

The [station example](../crates/kwt-engine/examples/station.rs) runs two simulated minutes without the game crate. Build [`headless::Station`](../crates/kwt-engine/src/headless/station.rs) with `Maps::Bundled` or a maps directory, a site ID, a [layout](../crates/kwt-engine/src/headless/layout.rs), a local start in seconds and a seed. Each `step()` advances one interval. Queue arrivals with `script()` before a step, or supply a driver schedule. Stop supplying arrivals and keep stepping to drain the station.

`Maps::Bundled` uses the same embedded TMX and TSX on native and Wasm. A missing or invalid explicit maps directory is an error. Both readers hash the resources as Tiled loads them. The checkpoint records that layout revision, including the transformer, capacity and charger order, and restore rejects a changed source.

Call [`Station::checkpoint()`](../crates/kwt-engine/src/headless/station/checkpoint.rs) after a completed step, before the next inputs. Store it with a lossless codec. For JSON, enable `serde_json`'s `float_roundtrip` feature to keep fractional meter balances. `Station::restore` builds a fresh world, rebinds visits, queues, controls and repair requests by stable IDs, and resumes the random streams. The host must restore its own resources before stepping.

The [engine tests](../crates/kwt-engine/tests/simulation/headless.rs) build every layout, run Express through departure and settle a visit across a midnight price change.

## Network and site ownership

A Network or Company coordinates commitments across sites. Each site world owns its own physics.

| Concern | Shared by the network | Owned by each site |
| --- | --- | --- |
| Sites | Directory, permanent IDs, membership, configuration revisions | Layout, equipment, local entities, electrical topology, operating state |
| Time | One timeline and interval boundaries | Local calendar, opening hours, tariff windows, weather, demand, random streams |
| Chargers and drivers | ID mapping, policy defaults, reporting | Charger state, arrivals, queue, contact, power, energy, visits, receipts, satisfaction |
| Money | Company ledger, cash and totals | Site counters, meter registers, utility periods, pending costs |
| Fleets | [Contract terms](../crates/kwt-engine/src/fleet.rs), bookings, penalties | Assigned vehicle, agreed rate, service and outcome |
| Repairs | Work orders, approval, roster, travel and bookings | Fault occurrence, local repair request, bay access, work, parts and release |

The solo campaign keeps all properties in one Bevy world. Dispatch, charging, billing and protocol observations follow the viewed site. Each server world has exactly one site.

## A driver's visit

```mermaid
stateDiagram-v2
    [*] --> Arriving
    Arriving --> Queued: Parked in a waiting space
    Queued --> Arriving: A bay opens
    Arriving --> Charging: Plug seated and allowed
    Arriving --> Frustrated: Charger faulty or in repair
    Frustrated --> Charging: Charger recovers
    Frustrated --> Arriving: Moves to another charger
    Charging --> Complete: Energy delivered, or time budget spent
    Complete --> Leaving: Plug stowed
    Charging --> WaitingForCharger: First fault or restart ends the charge
    WaitingForCharger --> Arriving: One free compatible alternative
    WaitingForCharger --> LeftAngry: No alternative or out of patience
    Charging --> LeftAngry: Second fault, stop, 2 min without useful power or far too slow, or out of patience
    Queued --> LeftAngry: Out of patience
    Frustrated --> LeftAngry: Out of patience
    Leaving --> [*]
    LeftAngry --> [*]
```

`WaitingForCharger` also covers drivers parked at a charger that is missing, incompatible or unable to deliver.

**Arriving.** At most one car enters per tick, with up to 20 cars on a Station site. Generated traffic adds at most one car per second, all sedans, crossovers or SUVs. Daily demand is 40 for Express and Edison, 12 for First Street and 96 for EightBay, adjusted by hour, weather and traffic level.

**Choosing a charger.** A driver takes a reserved or requested charger if its bay is free. Otherwise they take the free compatible charger with the highest rated power. If none is free, they use a waiting space. If that is full too, they drive through, and these lost customers are not counted as missed.

**Plugging in.** In a Station this takes 9.53 seconds from parking. `Connections::start` is the only way into `Charging`. It checks the reservation, then the plug, then any outside permission, such as a CSMS.

**Patience.** A driver waits 75 seconds to 20 minutes, depending on their type. Heat and cold make it shorter. Patience does not fall while a driver waits for authorization, so use the server's admission timeout there.

**Charging speed.** Each car has a battery that accepts full power up to a point, then tapers to 5% when full. The calculation is exact for any step size. The last interval draws only the energy still needed: a 150 kW offer over 60 seconds with 0.5 kWh left averages 30 kW (`session_demand` in [`charging.rs`](../crates/kwt-engine/src/charging.rs)).

**Who pays when a visit ends early:**

| Ending | Energy already delivered |
| --- | --- |
| Finished, or time budget spent | Billed |
| Gave up on slow charging | Billed, but not counted as a completed session |
| Remote or operator stop | Billed, but not counted as a completed session |
| Charger fault, restart, out of patience, or 120 seconds without useful power | Billed once for the energy delivered on that outlet. No completed session credit |

A [pause or a 0 kW limit](NETWORK_INTERFACE.md) counts toward the same 120 game seconds below `MIN_USEFUL_KW` (0.1 kW, in [`session.rs`](../crates/kwt-engine/src/session.rs)). Useful power resets the timer, and a car is never timed out in the step that completes its charge. When the driver gives up, the outlet closes the meter at the rates in effect during delivery. A driver who received no energy owes nothing. After a fault, a [second charger](CHARGER_FAULTS.md#recovery-matrix) bills only its share.

### Visits and settlement

A **visit** follows the vehicle. An **outlet transaction** covers energy at one charger under one transaction ID. A **settlement** records the billable result. One visit can span several transactions: 12 kWh on charger A, then 18 kWh on B, raises A's register by 12 kWh and B's by 18 kWh, and the driver pays once for 30 kWh at the prices in effect. Protocol adapters use outlet deltas even when the final receipt holds the driver's total. Neither a protocol stop nor a dashboard total can post a second sale.

## Driver plans and car voltage

Built in [`plan.rs`](../crates/kwt-engine/src/driver/plan.rs) for `realistic` traffic in connected play. Custom, scripted and host-booked visits, and solo play, have no plan.

**Voltage.** Every vehicle is a real model from one [table](../crates/kwt-engine/src/driver/model.rs), with a 400 V or 800 V pack. Its fastest DC rate is the smaller of its published peak and voltage × cable current. Every DC cabinet is assumed to reach 1000 V. AC charging does not depend on pack voltage.

**Time budget.** A driver arrives with a target charge and a number of minutes, and leaves at whichever comes first.

| What happens | Driver | Bill | Counted as |
| --- | --- | --- | --- |
| Target reached | Leaves happy | Full | Sale |
| Time runs out | Leaves with what they have | Energy received | Sale |
| Two minutes at under half the charger's usual pace, when that would leave them with under 75% of the energy they could expect | Gives up, angry | Energy received | Interrupted |
| Two minutes below 0.1 kW, or a fault | Leaves angry | Energy received on that outlet | Failed |

Neither normal tapering nor a low-power charger counts as slow. A CSMS that shares power keeps both cars on a short supply: on Edison, 180 kVA cannot run two 150 kW chargers, so without sharing the second car gives up.

## Maps and driving

A site is a [`SiteGrid`](../crates/kwt-engine/src/grid.rs): a grid of 4 m cells holding roads, bays, waiting spaces and equipment. Station grids are read from Tiled maps compiled into the engine. [AUTHORING.md](levels/AUTHORING.md) covers editing them.

- **Routes** come from the `bevy_northstar` library, which plans around parked cars. The engine adds cost to some cells to keep traffic flowing one way.
- **Right of way** is the engine's own. Each tick takes one snapshot of every car and its next 10 cells, then limits how far each may move. Long vehicles get extra room for their tail and turns.
- **Deadlocks** are broken after 0.55 seconds by sending one car back.
- **Failed routes** are retried every 0.5 seconds. After 5 seconds the car is removed where it stands.

Cars move cell to cell in four directions. There is no steering or body-to-body collision. Cars top out at 11.25 m/s.

**When editing a map:**

- What a tile means is hard-coded by number in [`map.rs`](../crates/kwt-engine/src/grid/map.rs). An unknown tile becomes grass, with only a warning.
- Lane rules for `ParkingLot` use fixed offsets from the road, so moving the road changes traffic.
- Validation checks that a road touches the entrance, **not** that each bay can be reached. An unreachable bay shows up as cars vanishing after 5 seconds.

### Headless movement and handling

The shared simulation owns positions, occupancy, readiness and completion. Clients add meshes, steering, suspension, animation and sound. A camera change can't alter the pace of handling.

- **Drive.** [`schedule::vehicles`](../crates/kwt-engine/src/schedule.rs) and the [traffic systems](../crates/kwt-engine/src/traffic.rs) keep footprints, lane choice, braking, junction conflicts, reversing and rerouting. A reservation can't park a vehicle or free an occupied bay. A departing vehicle stays in the simulation until it reaches the exit.
- **Connect and disconnect.** The [3D rig](../v2/live/handling/latch.rs) and the [headless passenger](../crates/kwt-engine/src/headless/passenger.rs) call the same [latch controller](../crates/kwt-engine/src/handling.rs). A short charge still needs time to step away. An interrupted approach returns from the depth it reached. A stuck lead waits for a release. The 2D game keeps instant handling.

## Power

Each tick, [`dispatch`](../crates/kwt-engine/src/dispatch.rs) decides how much power every car gets.

**First, what each car asks for:** the lowest of the car's limit, the charger's capacity, any outside limit, what the battery will accept now, and the energy still needed.

**Then, what the site can give,** in order of who started charging first:

| Step | Limit | Notes |
| --- | --- | --- |
| 1 | Charger's branch circuit | 48 A for Level 2. 207 A for a 150 kW DC unit |
| 2 | Site main, per phase | Contracted kVA ÷ 3 |
| 3 | Transformer, reduced when hot | DC chargers only. Level 2 bypasses it |
| 4 | Utility service, reduced by grid events | Solar and battery add to this |
| 5 | Import limit in kW, from the utility or operator | The lower one applies. Solar and battery add to this |

**The engine enforces limits. It doesn't manage load.** To share power between cars, a CSMS sets a limit on each charger over OCPP, and the engine applies it before this table. First come, first served only decides who gets cut when the requests still exceed what the site can give.

Solar and battery can offset only the last two. They can't push more power through a wire or transformer.

**Conversion losses.** DC chargers are 88%, 92% or 96% efficient by tier. **A healthy 150 kW Standard unit delivers 138 kW**, because the rating is effectively its input. A service pulse adds to transformer load and the utility bill, but the driver pays only for energy delivered to the car.

### Worked example

Two sedans charge at noon on Edison: 180 kVA service and two 150 kW Standard chargers. These figures are calculated by hand from the constants in the code.

| | Car A, first | Car B, second |
| --- | --- | --- |
| Wants | 138 kW (157.9 kVA from the grid) | 138 kW (157.9 kVA) |
| Grid capacity left | 180 kVA | 22.1 kVA |
| **Gets** | **138 kW** | **19.3 kW** |

The site imports 171 kW to deliver 157.3 kW. If that lasts 15 minutes:

| | Amount |
| --- | --- |
| Sales: 39.33 kWh at $0.45 | $17.70 |
| Energy cost: 42.75 kWh at $0.28 | −$11.97 |
| Demand charge for the day: 171 kW × $15 ÷ 30 | −$85.50 |

One short busy spell costs far more in demand charges than it earns.

### Transformer heat

Temperature heads towards a level set by the square of the load. With load shedding on, power is reduced above 75 °C, down to half by 90 °C and a quarter beyond it. Above 90 °C a fire countdown starts, reaching ignition after 30 seconds or less.

- **Station** turns load shedding on by default.
- **Network** turns it off, and has no fires. A hot transformer there has no effect.
- **Company** turns it on with an upgrade, and adds fires.

### Batteries

Batteries follow fixed modes, such as peak shaving or charging overnight. They never plan ahead. New ones start empty, and 10% is always held back. Peak shaving drains the battery early each day, because its target starts at zero. A battery respects the site's import limit when it charges from the grid, and can cover what that limit takes away from cars. Selling one keeps the stored energy that still fits.

## Money

| | Priced when | Settled |
| --- | --- | --- |
| **Sales to drivers** | Energy crosses the meter, at that moment's price | When the visit ends |
| **Utility bill** | Every tick, split exactly at tariff changes | At local midnight |

- **Prices** can be flat ($0.45 by default), linked to time of use, cost plus a margin, or raised when busy.
- **The default tariff** is $0.12/kWh, or $0.28 from 09:00 to 21:00, in [`tariff.rs`](../crates/kwt-engine/src/metering/tariff.rs).
- **Demand charges** use the day's highest 15-minute average, billed at one thirtieth of the monthly rate. Each day stands alone.
- **The energy balance** should always come to zero: what comes in equals what goes out, is stored or is lost. Tests check this, but a running Station doesn't.

Staff, maintenance and amenity costs aren't part of a Station. The solo game and Company add them.

## Faults and repairs

| Fault | Cleared by | Typical cause |
| --- | --- | --- |
| Communication, payment, firmware | Reboot, or automatically with a service contract | Wear. A worn DC lead adds communication faults |
| Ground fault, cable damage | Technician | Wear, or a worn-out cable |
| Stuck connector | Technician | Jam when a charge ends |
| Cable theft | Technician | Solo game only |

**Occurring and being noticed are separate.** A fault cuts power at once. It is noticed after 10 seconds with a service contract, after 60 seconds with restaurant staff on site, or when the next driver arrives. Otherwise it can go unseen.

**A repair** goes through travel, walking, work and leaving. Parts are paid for when the technician sets off. Labour is paid for every attempt, and 5–30% of attempts fail depending on maintenance spending. Walking isn't billed. Each repair is tied to one exact fault, so an old approval can't apply to a new one.

**Radio coverage** decides whether a charger is [online, weak or offline](RF.md). An offline charger keeps charging, but a service contract can't see its faults and remote reboots don't reach it. Its [OCPP connection](RF.md#what-ocpp-sees) is closed until the link returns.

**A Station never sends a technician itself.** The host must do it.

### Charger incidents

The state check and cooldown run before fault injection. Detection, driver ejection and downtime run in that order, before dispatch. Detection uses elapsed time across midnight. A reported software fault still waits for the contract delay before automatic repair. A physically trapped driver keeps the bay after paying until the lead is released. The [fault tests](../crates/kwt-engine/tests/simulation/station_faults.rs) use explicit draws in a plain Bevy world.

### Technician visits

The engine models one technician. [`RepairRequestRegistry`](../crates/kwt-engine/src/technician/requests.rs) matches the site, charger and fault occurrence. The game supplies the [campaign rate card](../crates/kwt-company/src/resources/technician.rs). A Network keeps future bookings outside the local queue, advances travel between sites once, and rechecks the incident before placing the technician on the property.

Both hosts use [`Crew`](../crates/kwt-engine/src/technician/crew.rs) to check the worker's site, charger, phase and bay. The headless worker walks from the entrance. The engine checks customer access, connector state and service holds before billable time starts. [Billing](../crates/kwt-engine/src/technician/billing.rs) charges parts once per request and labour per attempt. [Approved service calls](../crates/kwt-engine/src/technician/service.rs) keep the installation details and price cap. A charger can't be sold while the technician is still on site.

A second worker needs [equipment locks](../src/systems/garage/settlement/isolation.rs) that tell individual technicians apart. Today `Worker::Technician` names a role.

## Known issues

| What happens | Why | Suggested fix |
| --- | --- | --- |
| **Fault and traffic randomness use the same sequence,** and sites sharing a seed repeat each other | `ScriptRandom` and `FaultRolls` are seeded without the site ID | Mix in the site ID and a stream number. This changes every seeded run, so do it once, on its own |
| Drivers without a plan, including all solo play, never mind slow charging | Solo play has no `ChargePlan` | Give them plans too, after rebalancing solo |
| Drivers at a charger with all its power modules offline don't move to another | `recover` skips units with no fault that can't deliver | Let them look for a free compatible alternative |
| Raising power density above 1 can exceed a car's own requested limit | Density is applied after that limit | Apply the car's limit last. In real life the car decides |
| Automatic dispatch can't retry a failed order the host filed under its own ID or priority, or rebook work that ran out of shift | [`operations.rs`](../crates/kwt-server/src/operations.rs) in `kwt-server` | Track retries by fault, not by order |
| Energy that leaves with a sold battery has no line in the energy balance | That day shows a difference equal to the stored energy removed | Add a balance line for it |

**Open choice:** should peak shaving remember yesterday's peak? It starts from zero each midnight, so the battery can be empty before the evening peak. Compare a few rules over several days before changing it.

## What the engine doesn't model

- **Electrical:** voltage drop and phase imbalance are shown but have no effect. Breakers limit power but never trip. Export is unlimited. Lighting and shops use no power.
- **Charging:** power changes instantly, with no ramp, handshake or minimum current. Battery temperature isn't modelled.
- **Sharing:** there is no equal split or guaranteed minimum, by design. Load management belongs to the charger limits and the CSMS, over OCPP.
- **Drivers:** in a Station, price, reputation and reliability don't affect demand.
- **Weather:** it doesn't affect driving or transformer temperature. Every Station that starts at midnight has the same weather types on its first day: sunny, sunny, then overcast.
- **Scale:** one technician per Station, and one per Network across all its sites.

## Performance

See the [benchmark results](../tools/network/README.md#hundreds-of-native-sites). A Station can't fast-forward. Running faster than real time means calling `step()` more often. Memory and save size grow slowly over time, because closed daily meters and repair requests are kept forever.

## Accepting a custom site

This is the engine half of putting a [real site in a running Company](README.md#not-there-yet).

**What's in the way:** `Station::new` accepts only a `Layout`, one of four presets. That choice also sets the climate, lane rules, default demand, layout hash and how a save is restored.

**What helps:** [`Plan`](../crates/kwt-engine/src/headless/layout.rs) already holds a finished grid, equipment list, capacity and hash. `Station::new` just has no way to accept one.

1. **Add `Station::from_plan`.** It takes a `Plan` and a small profile: name, climate, lane style and daily arrivals. Keep `new` as a shortcut for presets.
2. **Replace the stored `Layout`** in `StationSite` with either a preset or a custom definition, and route every use through it.
3. **Validate properly.** Check sizes, pads and capacity, and prove there is a route from the entrance to every bay and back out.
4. **Hash the definition** itself, so host and game can confirm they have the same site.
5. **Save the definition** in the checkpoint, and raise its version.
6. **Test it** by running Express as a custom site and matching the preset tick for tick.

After that, the server configuration, Company and connected game each need changes, because they assume a preset too. Raise the server checkpoint and Company interface versions at the same time.

**Leave map generation until later.** The code that turns a charger list into a map is in the [game](../v2/live/preview/site/layout.rs). Accept a finished grid first, then move that code into the engine.

## Where to change things

| To change | Start in |
| --- | --- |
| Order of a tick | [`schedule.rs`](../crates/kwt-engine/src/schedule.rs) |
| Who gets power | [`dispatch.rs`](../crates/kwt-engine/src/dispatch.rs), [`dispatch/limits.rs`](../crates/kwt-engine/src/dispatch/limits.rs) |
| Circuit sizes | [`dispatch/panel.rs`](../crates/kwt-engine/src/dispatch/panel.rs) |
| Charging curves | [`charging.rs`](../crates/kwt-engine/src/charging.rs), [`driver/battery.rs`](../crates/kwt-engine/src/driver/battery.rs) |
| Outside limits and permission | [`control.rs`](../crates/kwt-engine/src/control.rs) |
| Station demand | [`headless/demand.rs`](../crates/kwt-engine/src/headless/demand.rs) |
| Charger choice and queues | [`lifecycle/`](../crates/kwt-engine/src/lifecycle/) |
| Driving and right of way | [`traffic.rs`](../crates/kwt-engine/src/traffic.rs), [`navigation/lanes.rs`](../crates/kwt-engine/src/navigation/lanes.rs) |
| Prices and bills | [`pricing.rs`](../crates/kwt-engine/src/pricing.rs), [`metering.rs`](../crates/kwt-engine/src/metering.rs) |
| Fault odds | [`faults/wear.rs`](../crates/kwt-engine/src/faults/wear.rs) |
| Repairs | [`technician/`](../crates/kwt-engine/src/technician/) |
| Presets and map loading | [`headless/layout.rs`](../crates/kwt-engine/src/headless/layout.rs), [`grid/map.rs`](../crates/kwt-engine/src/grid/map.rs) |

**Two build details.** Plain `cargo test -p kwt-engine` skips the Station tests. Use `--features northstar`. Also, `Charger<O>` is a different type for each host's `O`. A system written with the wrong one compiles and silently matches nothing.

## Regression checks

Commands are in [AGENTS.md](../AGENTS.md) and [small verification loops](ARCHITECTURE.md#small-verification-loops). These fixtures guard the engine's contract:

| Fixture | Guards |
| --- | --- |
| [Dirtworks day](../src/systems/utility_billing/dirtworks_day.rs) | The financial regression: a full day of MCS charging, solar, storage, brownouts and utility billing, with a balanced ledger and one close |
| [Energy traces](../tests/gameplay/energy_trace_test.rs) | Final intervals, interruptions, service limits and pricing on small prepared visits. An interrupted 100 kWh request closes at 16 kWh and $7.20 with no second sale |
| [Station energy](../crates/kwt-engine/tests/simulation/station_energy.rs) | Intervals in a plain Bevy world, including service pulses |
| [Refits](../crates/kwt-engine/tests/simulation/refit.rs) and [technician](../crates/kwt-engine/tests/simulation/technician.rs) | Routes after equipment changes, sales during repairs, failed-repair retries and saves after a sale |
| [Network parity](../crates/kwt-server/src/tests.rs) | Each outlet's state, lead, power, revenue and receipts every tick for two minutes per layout |
| [Campaign parity](../src/systems/station/parity.rs) | Driver movement and outlet states against a separately clocked Station |

Refits, outside limits, reservations and custom traffic are tested mostly through `kwt-server`. A test that combines building, selling, breaking, repairing, saving and restoring under traffic is still missing.
