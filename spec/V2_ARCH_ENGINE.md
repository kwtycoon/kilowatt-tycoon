# Inside `kwt-engine`

`kwt-engine` is the set of rules that decide what happens at a charging site: how cars drive, who gets a charger, how much power flows, what breaks and what it costs. The solo game and the servers share these rules.

This is the deep dive behind [V2_ARCH.md](V2_ARCH.md), which covers the clients, hosts and contracts. It describes the code at `6030ac0` (2026-12-20) and was written by reading the source. Suspected bugs are marked as such, because none were reproduced by running them.

## The short version

- **It is a rule library, not a program.** A host supplies the site, policy, demand and clock.
- **There are two ways to use it.** [`headless::Station`](../crates/kwt-engine/src/headless/station.rs) is a ready-made world for one site, used by the servers. The solo game plugs the same rules into its own world.
- **One integer drives a Station:** the tick, 30 per second. Every clock is calculated from it, and the engine never reads real time.
- **Power is first come, first served.** When supply is short, later cars get what is left, which can be nothing.
- **Sites come from four built-in layouts.** You can change equipment later, but not supply your own map. See [Accepting a custom site](#accepting-a-custom-site).
- **Since fixed:** buying or selling equipment in a running Station broke all new vehicle routes. See [Suspected bugs](#suspected-bugs).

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

The order lives in [`schedule.rs`](../crates/kwt-engine/src/schedule.rs). Both hosts use the same 21 phases. A Station fills 11 of them.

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

**Saves.** A `StationCheckpoint` (version 5) stores state by charger, pad and driver name, never by entity. Restoring builds a new Station from the same layout, checks the layout hash and overwrites the state. It needs at least one completed tick. There is no migration from older versions.

**A save contains only engine state.** Hosts must save and reattach their own resources.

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

A further state, `WaitingForCharger`, covers drivers parked at a charger that is missing, incompatible or unable to deliver.

**Arriving.** At most one car enters per tick, with up to 20 cars on a Station site. Generated traffic adds at most one car per second, all sedans, crossovers or SUVs. Daily demand is 40 for Express and Edison, 12 for First Street and 96 for EightBay, adjusted by hour, weather and traffic level.

**Choosing a charger.** A driver takes a reserved or requested charger if its bay is free. Otherwise they take the free compatible charger with the highest rated power. If none is free, they use a waiting space. If that is full too, they drive through, and these lost customers are not counted as missed.

**Plugging in.** In a Station this takes 9.53 seconds from parking. `Connections::start` is the only way into `Charging`. It checks the reservation, then the plug, then any outside permission, such as a CSMS.

**Patience.** A driver waits 75 seconds to 20 minutes, depending on their type. Heat and cold make it shorter. Patience does not fall while a driver waits for authorization, so use the server's admission timeout there.

**Charging speed.** Each car has a battery that accepts full power up to a point, then tapers to 5% when full. The calculation is exact for any step size. Both come from the [vehicle table](../crates/kwt-engine/src/driver/model.rs) of real models. Each is also 400 V or 800 V, which caps its DC power at voltage × cable current.

**Time budget.** Those same drivers have a target charge and a limited number of minutes, kept in a [`ChargePlan`](../crates/kwt-engine/src/driver/plan.rs). They leave at whichever comes first. They give up after two minutes on a charger delivering far below its rating, unless they will still get most of the energy they expected. Custom, scripted and host-booked visits, and solo play, have no plan. See [V2_ENGINE_FIXES.md](V2_ENGINE_FIXES.md#driver-plans-and-car-voltage).

**Who pays when a visit ends early:**

| Ending | Energy already delivered |
| --- | --- |
| Finished, or time budget spent | Billed |
| Gave up on slow charging | Billed, but not counted as a completed session |
| Remote or operator stop | Billed, but not counted as a completed session |
| Charger fault, restart, out of patience, or 120 seconds without useful power | Billed once for the energy delivered on that outlet. No completed session credit |

A [pause or a 0 kW limit](NETWORK_INTERFACE.md) counts toward the same 120 game seconds below 0.1 kW. Useful power resets the timer. When the driver gives up, the outlet closes the meter at the rates in effect during delivery. A driver who received no energy owes nothing. After a fault, a [second charger](CHARGER_FAULTS.md#recovery-matrix) bills only its share.

## Maps and driving

A site is a [`SiteGrid`](../crates/kwt-engine/src/grid.rs): a grid of 4 m cells holding roads, bays, waiting spaces and equipment. Station grids are read from Tiled maps compiled into the engine.

- **Routes** come from the `bevy_northstar` library, which plans around parked cars. The engine adds cost to some cells to keep traffic flowing one way.
- **Right of way** is the engine's own. Each tick takes one snapshot of every car and its next 10 cells, then limits how far each may move. Long vehicles get extra room for their tail and turns.
- **Deadlocks** are broken after 0.55 seconds by sending one car back.
- **Failed routes** are retried every 0.5 seconds. After 5 seconds the car is removed where it stands.

Cars move cell to cell in four directions. There is no steering or body-to-body collision. Cars top out at 11.25 m/s.

**When editing a map:**

- What a tile means is hard-coded by number in [`map.rs`](../crates/kwt-engine/src/grid/map.rs). An unknown tile becomes grass, with only a warning.
- Lane rules for `ParkingLot` use fixed offsets from the road, so moving the road changes traffic.
- Validation checks that a road touches the entrance, **not** that each bay can be reached. An unreachable bay shows up as cars vanishing after 5 seconds.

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

**Conversion losses.** DC chargers are 88%, 92% or 96% efficient by tier. **A healthy 150 kW Standard unit delivers 138 kW**, because the rating is effectively its input.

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

Who uses which part matters:

- **Station** turns load shedding on by default.
- **Network** turns it off, and has no fires. A hot transformer there has no effect.
- **Company** turns it on with an upgrade, and adds fires.

### Batteries

Batteries follow fixed modes, such as peak shaving or charging overnight. They never plan ahead. New ones start empty, and 10% is always held back. Peak shaving drains the battery early each day, because its target starts at zero.

## Money

| | Priced when | Settled |
| --- | --- | --- |
| **Sales to drivers** | Energy crosses the meter, at that moment's price | When the visit ends |
| **Utility bill** | Every tick, split exactly at tariff changes | At local midnight |

- **Prices** can be flat ($0.45 by default), linked to time of use, cost plus a margin, or raised when busy.
- **The default tariff** is $0.12/kWh, or $0.28 from 09:00 to 21:00.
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

## Suspected bugs

These were found by reading the source at `6030ac0`. The seven engine fixes in [V2_ENGINE_FIXES.md](V2_ENGINE_FIXES.md) have since been applied and tested. That page also lists what is still open.

| # | What happens | Why | Suggested fix |
| --- | --- | --- | --- |
| 1 | **After equipment is bought or sold in connected play, new arrivals and departures can't find a route.** Cars vanish after 5 seconds. Restoring a save clears it | [`refit_with`](../crates/kwt-engine/src/headless/station/installation.rs) updates the navigation grid but never calls `build()`. The route planner returns nothing until it is called. The solo game does call it | Call `nav.build()` after `sync_grid_nav`, then test a full visit after a refit |
| 2 | **A failed repair is recorded as cancelled and never retried automatically.** The charger can stay broken | The request becomes `NeedsRetry`, but `reconcile` reopens it before the [Network](../crates/kwt-server/src/network.rs) reads it, and the Network treats any other status as cancelled | Record the repair outcome when the work ends |
| 3 | **A battery refill can exceed the site's import limit,** while cars get nothing | [`storage.rs`](../crates/kwt-engine/src/dispatch/storage.rs) sees the service limit but not the import limit | Pass the import limit to storage |
| 4 | **A save may not restore after selling a charger that was once repaired** | The save keeps closed repair requests, and restoring fails if their charger is gone | Drop or detach closed requests |
| 5 | **Fault and traffic randomness use the same sequence,** and sites sharing a seed repeat each other | Both streams use the same seed without the site ID | Mix in the site ID and a stream number. This changes existing seeded runs |
| 6 | Drivers without a plan, including all solo play, never mind slow charging | The power ratio is read from a component nothing creates | Give them plans too, after rebalancing solo |
| 7 | Drivers at a charger with all its power modules offline don't move to another | `recover` skips units with no fault that can't deliver | Let them look for an alternative |
| 8 | Raising power density above 1 can exceed a car's own requested limit | Density is applied after that limit | Apply the car's limit last |
| 9 | **Selling a just-repaired charger while the technician is walking out can stop every site** | Nothing blocks the sale, and the server then settles the job using the charger's old position | Refuse the sale until the technician leaves |

Numbers 1, 2, 4 and 9 matter most, because ordinary building and repairs in connected play can trigger them.

## What the engine doesn't model

- **Electrical:** voltage drop and phase imbalance are shown but have no effect. Breakers limit power but never trip. Export is unlimited. Lighting and shops use no power.
- **Charging:** power changes instantly, with no ramp, handshake or minimum current. Battery temperature isn't modelled.
- **Sharing:** there is no equal split or guaranteed minimum, by design. Load management belongs to the charger limits and the CSMS, over OCPP.
- **Drivers:** in a Station, price, reputation and reliability don't affect demand.
- **Weather:** it doesn't affect driving or transformer temperature. Every Station that starts at midnight has the same weather types on its first day: sunny, sunny, then overcast.
- **Scale:** one technician per Station, and one per Network across all its sites.

## Performance

I didn't measure anything. These are the repository's own [benchmark results](NETWORK_BENCHMARK.md) from an M2 Pro, taken on older builds:

- **Ten Express sites:** the slowest 1% of steps took up to 2.13 ms, against a budget of 33.33 ms.
- **250 sites with 2,000 chargers:** 7.73 ms per step on average, with no missed deadlines in 90 seconds.
- **500 sites with 4,000 chargers:** 13.39 ms on average, with 6 missed deadlines in 210 seconds.

A Station can't fast-forward. Running faster than real time means calling `step()` more often. Memory and save size grow slowly over time, because closed daily meters and repair requests are kept forever.

## Accepting a custom site

This is the engine half of [pushing a real site into a live simulation](V2_ARCH.md#joining-the-two-a-real-site-in-a-living-simulation).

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

**Suspected bug 1 had to be fixed first,** because custom sites will rely on changing equipment. It now is.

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

**Two build details.** `headless`, traffic and navigation exist only with the `northstar` feature, so plain `cargo test -p kwt-engine` skips the Station tests. Use `--features northstar`. Also, `Charger<O>` is a different type for each host's `O`. A system written with the wrong one compiles and silently matches nothing.

**Test gaps.** Refits, outside limits, reservations and custom traffic are tested only through `kwt-server`, not in the engine. The refit tests stop within 3 seconds or have no traffic, so they missed suspected bug 1. [refit.rs](../crates/kwt-engine/tests/simulation/refit.rs) now covers it.

**Older guides to read with care.** [SPEC_GRID_POWER.md](SPEC_GRID_POWER.md) describes voltage, imbalance and heat rules the engine doesn't have. [SIMULATION_ENGINE.md](SIMULATION_ENGINE.md) describes much of the finished extraction as future work. [BREAKER_PANELS.md](BREAKER_PANELS.md) is accurate.
