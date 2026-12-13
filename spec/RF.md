# Radio links and charger connectivity

Every charger is online, weak or offline. An offline charger keeps charging and selling. Until its link returns, it has no OCPP connection, it can't report a fault and you can't reboot it remotely.

The [engine](../crates/kwt-engine/src/rf.rs) models three links separately:

| Link | Carries | Breaks when | Code |
| --- | --- | --- | --- |
| Charger to site | The OCPP connection, fault reports and remote commands, over the site's 2.4 GHz Wi-Fi | The signal no longer stands out from the noise | [`rf.rs`](../crates/kwt-engine/src/rf.rs), [`path.rs`](../crates/kwt-engine/src/rf/path.rs) |
| Site to internet | The same traffic for every charger, over mobile data | The mobile connection of every mast is down at once | [`outage.rs`](../crates/kwt-engine/src/rf/outage.rs) |
| Charger to car | The charging session, over the lead itself | Noise from the charger leaks into a worn lead | [`cable.rs`](../crates/kwt-engine/src/rf/cable.rs) |

## What it changes in play

| State | When | Effect |
| --- | --- | --- |
| Online | Signal more than 10 dB above the noise | Everything works |
| Weak | 10 dB or less, still connected | Everything works, but the link can drop at any time |
| Offline | The link has dropped, or the site has no internet | Charging and sales continue. The OCPP connection closes. Automatic fault detection, automatic repair and remote reboots stop. A charger repaired by hand can still be switched back on |

- **Faults on an offline charger** are still noticed by restaurant staff and by the next driver. A software fault then waits for the link, because only a reboot clears it. A technician can repair a hardware fault as usual.
- **Parked vehicles block the signal.** A bus or a semi beside a charger costs up to 20 dB. So do buildings and battery containers. Most transformers are lower and cost less.
- **An RF booster** is a second Wi-Fi mast with its own mobile connection. It can bypass an obstacle. New sessions can start as long as the charger has Wi-Fi and at least one mast has internet.
- **Random outages** start after the first day in the solo game, so they can't interrupt the tutorial's reboot. A parked truck still can until it leaves. A headless `Station` has them only while `FaultRolls` is set. Without it, only a poor signal takes a charger offline.
- **Stuck plugs** no longer depend on the radio. They come from heat and wear in the latch. Quiet sites see more of them than before, because good reception used to lower the odds.

## What OCPP sees

The charger's WebSocket closes as soon as its link drops, and a new one opens when the link returns. The charger never lost power, so it doesn't register again.

| Message | While offline | When the link returns |
| --- | --- | --- |
| Transaction starts, stops and meter readings | Stored with the time they happened | Sent first, in order. OCPP 2.0.1 marks them with `offline: true` |
| A message still waiting for its answer | Put back at the front | Sent again with the same ID |
| Status changes | Dropped | The current status follows the stored messages |
| Heartbeats | Dropped | They resume |
| Commands from the CSMS | Can't arrive | The CSMS has to send them again |

- **Long outages:** a charger stores up to 120 readings. When they're full, it drops every other one and takes half as many until it has sent them, so the whole outage stays covered. It never drops a start or a stop. OCPP 2.0.1 allows this, and OCPP 1.6 doesn't mention it.
- **New drivers:** no new driver starts at an offline charger, in solo or connected play. Drivers pick another charger, and the station refuses a token even if it is on its local list or in its cache. The car already charging finishes and is billed.
- **Power cuts** during an outage count as a restart, so the charger registers again.
- **A reset** scheduled for after a visit waits until the link returns.
- **Selling an offline charger:** in the solo game it sends its stored messages as it goes, unless it never had a link. In a [connected game](PROTOCOL_INTEGRATION.md#lost-radio-links) they are lost, so wait for the link first.

The solo game's [F2 viewer](PROTOCOL_FEED.md) shows the same behaviour, because its chargers run the same OCPP station. A charger without power has no connection either.

**OCPI** shows an offline charger as `UNKNOWN` and publishes its current status when the link returns. Until then the operator refuses commands, reservations and charging profiles for it, and holds back the session's running updates. The final session and its charge detail record still go out at once. The operator also refuses commands for a charger without power.

## Restoring connectivity

- **Site offline** means every internet connection at this site is down. Current sessions finish. New starts and remote commands wait for automatic reconnection. The current card replaces the previous status for that site. Both events stay in history.
- **View RF booster** opens **Build → Security & RF** without selecting a tool or spending money. If the site has no backup, the shortcut remains available on the recovery card. A second mast anywhere on the lot supplies independent internet.
- The top bar and site list count an idle charger without a connection as offline. An active session stays in the charging count.
- **Wi-Fi lost** or **Weak Wi-Fi** concerns one charger. A parked vehicle may move away. For a recurring problem, place the booster near that charger with a clear path past buildings and vehicles. A radio outage alone needs no paid repair.
- **Placement** costs $25,000. Each of the eight maps has a valid location. Use a highlighted pavement tile or unlocked grass or bare ground. Keep entrances, exits, roads, waiting spaces, parking and charger pads clear. Selling the mast restores the original surface and its lock.

## Reading the meter

Open **Manage → Operations** to find the charger with the weakest link at the current station. In 3D, selecting the charger counts in the top bar also opens Operations. On an empty lot, Operations samples the centre at cabinet height.

- The number is received signal power in **dBm**. A reading of −45 dBm is stronger than −65 dBm.
- The bars and colour show the signal-to-interference-plus-noise ratio (SINR): how far the signal rises above everything else, in **dB**.
- Under **Build → Security & RF**, select the $25,000 booster and point at a legal tile. Compare the weakest SINR and the number of chargers above 20 dB before and after. The forecast uses the vehicles parked right now and leaves live coverage unchanged.
- In a solo portrait, press **C** twice to see Doc's handheld. It follows his wrist, so it can differ from Operations.

| SINR | Bars | Backlight |
| --- | ---: | --- |
| ≤ 0 dB | 0 | Red |
| > 0 to 10 dB | 1 | Red |
| > 10 to 20 dB | 2 | Amber |
| > 20 to 30 dB | 3 | Green |
| > 30 dB | 4 | Green |

## Signal and noise

Distances are three-dimensional and in metres. One tile is 4 m. Masts stand 5 m above the lot and charger radios 1.3 m. Distances below 1 m count as 1 m. The charger uses its strongest mast.

```text
loss_dB(d)  = 20 log10(4πd / λ)                  λ = 299792458 m/s / 2.4 GHz
signal_dBm  = max over masts (EIRP_dBm − loss_dB(d) − blocked_dB)

T_receiver  = 290 K × (10^(7/10) − 1)            7 dB noise figure
N_mW        = 1000 × k_B × (T_ambient + T_receiver) × 20 MHz
noise_dBm   = 10 log10(N_mW + background_mW + Σ amenity_mW(1 m) × 10^(−blocked_dB/10) / d²)

SINR_dB     = signal_dBm − noise_dBm
```

Charging power doesn't appear here. Converter noise is strong only up to about 10 MHz, far below the 2.4 GHz band. It disturbs the charging lead instead.

## Obstacles

Each obstacle is a flat-topped box. Only paths that cross the whole box count.

| Obstacle | Length | Width | Height |
| --- | ---: | ---: | ---: |
| Compact, sedan, crossover | 4.0 m | 1.9 m | 1.5 m |
| SUV, pickup | 4.0 m | 2.0 m | 1.8 m |
| Tractor | 4.0 m | 2.2 m | 2.6 m |
| Camper van | 6.0 m | 2.2 m | 2.6 m |
| Bus, fire engine | 7.7 m | 2.6 m | 3.2 m |
| Semi | 9.3 m | 2.6 m | 4.0 m |
| Quarry vehicles | 9.0 m | 3.5 m | 3.5 m |
| Transformer, 100 to 2,500 kVA | 1.9 to 6.0 m | 3.4 m | 2.2 to 2.95 m |
| Battery container | 6.0 m | 3.5 m | 2.9 m |
| Amenity building | Its footprint | and roof overhang | 4.255 m |

A vehicle at a charger faces it, as in the 3D game. Scooters, motorcycles, snowmobiles and boats sit below the radios. Moving vehicles don't count, because they cross a link for only a second or two.

The loss over a box follows the two-edge method in [ITU-R P.526-16, §4.3](https://www.itu.int/dms_pubrec/itu-r/rec/p/R-REC-P.526-16-202511-I%21%21PDF-E.pdf#page=20). For an edge at height h above the straight line between the radios, with horizontal distances a and b to its ends:

```text
v     = h √((2/λ) × (1/a + 1/b))
J(v)  = 0                                             for v ≤ −0.78
J(v)  = 6.9 + 20 log10(√((v − 0.1)² + 1) + v − 0.1)   otherwise
loss  = J(higher edge) + J(other edge, seen from the higher one) − Tc
```

Tc is the part the two edges share (equations 41 to 43). An edge below the straight line adds nothing. Only the largest obstacle on each path counts, and no loss exceeds 20 dB, because reflections still reach a receiver behind a truck. Up to that limit, the result stays within 1.6 dB of the exact two-edge integral over 3,200 random paths across single vehicles, cabinets and buildings. It can be 2.1 dB off where the second edge only just touches the line.

## Outages

**One charger.** Its signal drifts around the calculated level with a standard deviation of 3 dB, moving smoothly from one hourly value to the next. The link drops while the SINR is below 2 dB.

| Calculated SINR | 10 dB | 8 dB | 6 dB | 4 dB | 2 dB | 0 dB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Time offline | 0.4% | 2.3% | 9% | 25% | 50% | 75% |
| Drops a week | 1.2 | 5.7 | 17 | 34 | 42 | 34 |

Below 2 dB the drops merge into longer outages, so there are fewer of them. A link of 12 dB drops about once in seven weeks, and one above 18 dB never does.

First Street with eight chargers and a vehicle in every bay keeps each charger at 24 dB or more, so no charger drops on its own there. Real traffic over a day gave the same lowest reading. A charger drops often only when something stands between it and a mast: an amenity building in the way can bring a bay down to about 5 dB and 20 drops a week. Move the building or add a booster.

**The whole site.** Each mast can lose mobile service once per game day for 10 to 110 game minutes. The daily chance is 5% at five locations and 12% at Breakwater Marina, Dirtworks Depot and Frostpeak Resort. With one mast, that averages one outage every 20 or 8.3 game days respectively. With more than one, only overlapping outages interrupt the site.

Every outage is read from a fixed place in a seeded random stream, addressed by site, tile and time. Scanning twice or restoring a `Station` checkpoint gives the same answer, and nothing extra is saved. The solo game draws a new seed each time it starts.

## The charging lead

CCS and NACS leads carry the charging session as a power-line signal on the pilot wire, beside conductors full of converter noise. The margin is what is left over:

```text
margin_dB = isolation + 10 − 6 − 20        isolation = 22 − 10 × wear
```

A new lead has 6 dB to spare and a worn-out one is 4 dB short. Communication faults stay at one third of their full weight until the margin is used up at 60% wear. They then rise to full weight at −4 dB. AC leads have no such link. Megawatt leads use a twisted pair that resists the noise.

## What is measured and what is tuned

| Value | Used here | Basis |
| --- | --- | --- |
| Free-space loss | [ITU-R P.525](https://www.itu.int/rec/R-REC-P.525-5-202411-I/en) | Standard |
| Signal drift | 3 dB, from hour to hour | Tuned, and checked against the aim of no more than two single-charger drops a week on an ordinary eight-charger site. The same size as the spread between links in [3GPP TR 37.885](https://www.3gpp.org/ftp/Specs/archive/37_series/37.885/37885-f30.zip), which also models vehicle blockage separately |
| Lowest usable SINR | 2 dB | [Planning chart](https://community.cisco.com/kxiwq67737/attachments/kxiwq67737/discussions-wireless/109359/1/revolution-wi-fi-mcs-to-snr-single-page.pdf) for the slowest 802.11n rate |
| Largest obstacle loss | 20 dB | [Measured behind trucks](https://vbn.aau.dk/ws/files/407602953/PID6661939_accepted.pdf) from a 5 m mast at 3.5 GHz: 6.9, 14.9 and 20.7 dB at the 50th, 90th and 99th percentile |
| Days with a long mobile outage per mast | 5% or 12% | Tuned for the short game day and multi-site play. The [seeded check](../crates/kwt-engine/src/rf/outage.rs) samples 4,000 days at each rate and measures simultaneous outages with a second mast. |
| Lead isolation | 22 dB new, 12 dB worn out | Commonest and worst lead [measured on DC chargers](https://repo.uni-hannover.de/server/api/core/bitstreams/93f16deb-5659-47ba-8c27-57ecd3e4c53a/content), which also gives the 26 dB of isolation needed (20 dB plus 6 dB of lead loss) and the 4 dB from first errors to a lost link. That wear moves a lead from one to the other is assumed |
| Converter noise band | Up to about 10 MHz | [Measured on DC chargers](https://repo.uni-hannover.de/server/api/core/bitstreams/51c762b4-2218-43c8-9540-6a82936a426c/content) |
| Megawatt leads | No power-line noise faults | [About 40 dB more immune](https://www.ise.fraunhofer.de/content/dam/ise/de/documents/news/whitepaper_megawatt_charging_system.pdf) |
| Chargers keep working offline | Yes | Required by [23 CFR 680.114(e)](https://www.law.cornell.edu/cfr/text/23/680.114) for federally funded US sites. Other operators choose |
| Transmit power | +12 dBm at the entrance, +16 dBm per booster | Tuned. Within the 20 dBm European limit |
| Background noise | −92 dBm at night, −89 dBm from 06:00 to 21:00, −86 dBm from 07:00 to 09:00 and 17:00 to 19:00 | Tuned |
| Amenity noise at 1 m | Wi-Fi restrooms −61 dBm, snack lounge −59 dBm, restaurant −57 dBm | Tuned. Rest lounges are quiet |
| Converter headroom | 10 dB below its noise limit | Tuned |
| Communication share of a sound lead | One third | Tuned. It matches the earlier model's average over the eight campaign maps under load. Quiet sites used to sit below that and now see more of these faults |

Left out: reflections, antenna patterns, data rates, shared airtime, rain, trees, solar canopies and loss through walls. The model doesn't cover radio safety limits.

## Where it runs

`RadioSources::scan` rebuilds everything before faults are detected, in both the [headless station](../crates/kwt-engine/src/headless/station.rs) and the [solo game](../src/systems/charger.rs). It stores each charger's state in `Charger::link`, which the [fault checks](../crates/kwt-engine/src/faults.rs) and [remote commands](../crates/kwt-engine/src/faults/remote.rs) read. Connected hosts get it as `offline` on each outlet and as a `charger_link_changed` event, which the [OCPP adapter](PROTOCOL_INTEGRATION.md#lost-radio-links) follows. [Operations](../src/ui/sidebar/operations_panel.rs) and [Doc's handheld](../v2/live/operators/meter.rs) use the same readings. Solo saves leave the scan out and rebuild it after loading.

## Reference cases

A 16 × 12 lot at 75 °F and midnight, with the entrance at (0, 6) and a receiver 48 m away at (12, 6). Noise is −89.9 dBm throughout.

| In the bay beside the charger | Loss | Signal | SINR | State |
| --- | ---: | ---: | ---: | --- |
| Nothing | 0 dB | −61.7 dBm | 28.2 dB | Online |
| Sedan | 7.2 dB | −68.9 dBm | 21.0 dB | Online |
| SUV | 15.3 dB | −77.0 dBm | 12.9 dB | Online |
| Bus or semi | 20 dB | −81.7 dBm | 8.2 dB | Weak |
| Bus, with a booster 4 m beyond the charger | 0 dB | −38.8 dBm | 51.1 dB | Online |

## Checks

```sh
cargo test --locked -p kwt-engine --features northstar rf::     # formulas, obstacles, outages, drop rates, leads
cargo test --locked -p kwt-engine --features northstar --test simulation -- radio::   # a station that goes offline and returns
cargo v2-check radio_scan                                       # solo game, several lots
cargo v2-check wrist_displays                                   # Doc's handheld
```

`v2/tools/verify-live.sh management` checks the Operations reading and the placement preview in the 3D game.
