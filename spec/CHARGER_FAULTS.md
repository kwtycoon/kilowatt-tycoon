# Charger faults and recovery

What breaks on a charger, how it recovers and what is still planned. **Before** was read from the source at `0730758`, not measured in play. **Now** is what is built on the v2 branch. **Open** marks a suggestion that is not built yet.

> **Parallel work · 2026-12-21** · Codex (charger faults) is taking [ENG-003](V2_RELEASE_PLAN.md#eng-003-finish-charger-recovery) here, including recovery, tuning, First Street, power modules and browser checks. Please leave those changes to this session. I’m also handling the shared Company action and will regenerate the embedding schema once the rack controls are in. The earlier billing and Dispatch checks are under [ENG-002](V2_RELEASE_PLAN.md#eng-002-settle-partial-charges-when-drivers-give-up) and [NET-006](V2_RELEASE_PLAN.md#net-006-complete-fault-response).

## Shared rules

1. **Bill the energy already delivered, once,** however a charge ends. Faults, restarts, breaker trips, resets and the loss of every power module close the meter. So do exhausted patience and two game minutes below 0.1 kW. Each charger bills only the energy it delivered, at the retail rates in effect during delivery or the agreed fleet price. A partial sale earns no completed session credit. A driver who got no energy owes nothing.
2. **Recover in order:** the charger retries by itself, then a soft restart, a hard restart and a person on site. Built: remote restarts can fail, and the hero can restart on site. Open: the charger's own retry and self-test.
3. **"Offline" means no network connection,** and nothing else. Built: a faulted charger shows "Out of service" or the fault's name, never "offline".
4. **The behavior lives in the engine,** so solo and connected play match.

## Recovery matrix

| Fault | Current car before | Current car now | New cars now | Recovery now | Open |
| --- | --- | --- | --- | --- | --- |
| Car communication | Stops, unbilled | Stops, billed, then tries one other charger | No | Any restart, remote or hero | Automatic retry and replug before the alert. New cars until two different cars fail |
| Payment terminal | Stops, unbilled | Finishes | No | Any restart, remote or hero | The terminal restarts itself. New cars by app or RFID |
| Firmware | Stops, unbilled | Stops, billed, then tries one other charger | No | Any restart, remote or hero. The game offers a hard one | Restarts itself once. A soft restart should not clear it |
| Ground fault | Stops, unbilled | Stops, billed, then tries one other charger | No | Hero or technician, $200 and 15 min | Unplug and self-test once |
| Cable damage | Stops, unbilled | Stops, billed, then tries one other charger | Only on the other cable | Hero, Garage or technician, $350 to $1,200 and 20 min | None |
| Cable theft | None connected | None connected | Only on the other cable | Hero, Garage or technician, $300 to $8,000 and 20 min | None |
| Stuck connector | Paid, then held | Paid, then held | No | Hero or technician, 6 min | Idle fees paused. The driver tries again first |
| Power module tripped | Slower | Slower | Yes, at reduced power | Solo Garage only | Cool and reset, then replace. Also in connected play |
| Power module hot | Slower | Slower | Yes, at reduced power | Cools, but not at full load | Clean the filter, then replace |
| All modules off | Waits, then leaves unbilled | Stops and pays for energy received | No | Garage | None |
| Network offline | Finishes | Finishes and is billed | No | Reconnects by itself. A software fault can be cleared by the hero on site | None |
| Breaker open | Stops, billed | The same | No | Close it | None |
| Restarting | Not timed | Stops, billed, then tries one other charger | No | Ends by itself | None |
| Disabled | Solo has no general control | The same | No | Enable, which can fail | Finish the current car first. Enable always works |

A driver whose charge a fault or restart ends tries one other free compatible charger and drives or walks to it. They leave, unserved, if none is free or the second one fails too.

## Who can fix what

| Problem | Remotely | Hero | Technician |
| --- | --- | --- | --- |
| Software fault | Soft or hard restart, free, fails about 1 in 20 | Restarts it at the cabinet, free, about 2 s of work. Always works | No |
| Software fault while offline | No | Restarts it at the cabinet. It doesn't bring the network back | No |
| Stuck plug | No | Frees it, free | Yes, hourly rate |
| Ground fault, damaged or stolen cable | No | Yes, parts only, with the cart and the right spare | Yes, parts and hourly rate |
| Thief or hacker | No | Stops them while on guard there | No |

A failed remote restart leaves the fault and still starts the cooldown. The player is told "Restart failed. Try again or send <hero>".

A restart takes time. In solo it lasts about 2 real seconds at Normal speed, on the same clock as hero work: twice as fast at Fast and frozen while paused. In connected play a soft restart lasts 60 game seconds and a hard one 180, and it is the same power cycle as an OCPP `Reset`. While restarting the charger takes no car and reports as unavailable.

The first technician visit is billed even if the repair fails. A return visit requires the player's approval, including with O&M Optimize. In connected play, **Send again** uses Dispatch for the same charger and incident. A [Company test](../crates/kwt-company/src/company/tests.rs) confirms that the job waits across a restore, duplicate approval is rejected and parts are billed only once. The connected prompt still lacks an estimate for the return visit.

## Frequency

A representative First Street site has four 50 kW chargers and four Level 2 units. Before, the formula gave it about 10 random faults on day 1 and up to 19 a day by day 5.

Real chargers have roughly 0.5 to 1.5 outages a year each, plus an estimated 4 to 20 short faults that clear with a restart. Most of that range is inferred. No field data was found that splits it by power level.

Random faults per charger per game day, new, at default maintenance. Every number is a design choice. Each model has its own rate in `crates/kwt-engine/src/faults/rates.rs`, and build quality multiplies it: Value 1.2, Standard 1, Premium 0.7.

| Model | Before | Now | Now per year |
| --- | --- | --- | --- |
| Level 2 | 0.6 | 0.05 | 18 |
| 50 kW (budget build) | 1.9 | 0.12 | 44 |
| 100 kW | 0.6 | 0.10 | 37 |
| 150 kW | 0.6 | 0.12 | 44 |
| 350 kW (premium build) | 0.18 | 0.10 | 37 |
| 1 MW (premium build) | 0.18 | 0.15 | 55 |

The same site sees about 0.7 random faults a day when new and 0.8 over a first week with ageing, so one or two every other day. This is the agreed target.

This is well above real life on purpose. A solo day lasts 60 real seconds at Normal and 30 at Fast, so real rates would leave most days empty. Open: connected play runs in real time and needs its own lower rate, near the real one. That rate is not built.

## First Street, day by day

| Day | What happens | What it teaches |
| --- | --- | --- |
| 1 | The tutorial restart, then the one guaranteed ground fault. No other random faults and no forced thief | A restart is free, a repair costs money |
| 2 to 3 | One or two faults in total, mostly software. The first fault nobody reports | Unseen faults lose customers, so monitoring is worth buying |
| 4 to 7 | A fault about every other day, a repair or two in the week, worn cables and the first thief | Maintenance, spares and security |
| 8 and later | Ageing raises the rate up to 1.5 times. New models bring their own faults | Replace, maintain or upgrade |

The rates above give this pacing. Open: day 1 still rolls random faults and still forces a thief.

Every fault is an independent random roll. Some days bring none and some bring several, and nothing evens that out.

Built: the fault mix per model.

| Mix | Firmware | Payment | Power module | Cable and cooling | Ground |
| --- | --- | --- | --- | --- | --- |
| Level 2 | 45% | 30% | None | 20% | 5% |
| 50 to 150 kW | 40% | 25% | 15% | 15% | 5% |
| 350 kW | 35% | 20% | 22% | 18% | 5% |
| 1 MW | 30% | 10% | 25% | 30% | 5% |

Power module faults are not rolled from this mix yet. Their share goes to the other parts.

These depend on use, so they need their own rates. None of these is built:

| Event | Now | Open |
| --- | --- | --- |
| Car communication | Its own roll next to the random faults | About 2% of visits. Most clear on the automatic retry without an alert |
| Stuck connector | 2% of charges, 3% on 50 kW, up to 4 times that when worn | About 1 in 500 charges, still rising with wear |
| Cable theft attempts | 0.09 to 0.54 a day unprotected, and one forced on day 1 | About one a month at an easy site, up to one a week at the hardest |

The forced theft can repeat because the day counter returns to 1 after day 30. Built: ageing raises random faults up to 1.5 times over about a week, and a hardware repair resets it. A hero restart doesn't.

## Add-ons

| Add-on | Before | Now | Open |
| --- | --- | --- | --- |
| Maintenance | 2 times the faults at $0, 1.43 at the $10 default, 0.3 from $30 | 1.5 times at $0, 1 at $10, 0.6 from $30. Also slows ageing and cable wear | None |
| Build quality | Set the whole rate | A multiplier on top of the model's own rate | None |
| Solar canopy | 15% fewer faults | The same | None |
| Restaurant | 15% fewer faults each, stacking. Staff notice faults in 60 s | Staff notice faults in 60 s. No lower fault rate | None |
| O&M Detect ($5,000) | Finds faults in 10 s and always fixes software faults | The same | Run real restarts, which take time and can fail |
| O&M Optimize ($25,000 in total) | Also sends a technician, with 25% shorter work | The same. A failed visit waits for approval | None |
| RF booster | Fewer lost connections, no effect on faults | The same | None |
| Swivel guide | Less cable wear, so fewer jams | The same | None |
| Security system | 75% fewer thieves, and theft succeeds 40% less often | The same | None |
| Anti-theft cable | Theft succeeds 60% less often | The same | None |
| Cyber Firewall and SOC | No effect on cable cuts, though the text said they block attacks | The text says they stop remote hacks, and that cable cuts need security | None |
| Warranty | Lowers repair cost only | The same | None |
| Ant perk | 30% shorter repair work. The text promised 30% less downtime | The text says repair work 30% faster | None |

Open: the estimated uptime figure is still a fixed number per upgrade. It should come from real downtime.

## What people see

| Situation | Before | Now |
| --- | --- | --- |
| Any fault | "Charger 3 offline" | "Charger 3 · Ground Fault", what happened to the car ("Car finishing" or "Charge ended, $X billed") and the next step: restart, send the hero or a technician |
| Lost connection, one charger | No alert or badge | A calm "No connection" badge and inspector text. No pop-up |
| Whole site loses the internet | No alert | "Site offline: no new cars can start", then "Site back online" |
| Restart | Instant | "Restarting... N s" on the charger and in the inspector, then the fault clears quietly or "Restart failed" |
| Software fault while offline | Nothing to do | The inspector offers "Send <hero> to restart" instead of the remote restart |
| Failed technician visit | Retried by itself with Optimize | Send again requires approval. The connected prompt has no cost estimate yet |
| Tripped or hot module | Garage and panel text only | The same. Open: "Reduced power, N of M kW" |
| Automatic repair | Almost no trace | The same. Open: a line in the activity log |
| OCPP 1.6 | Car communication sent as Faulted, payment as an RFID reader failure, cable damage as a lock failure | See the codes below |
| OCPP 2.0.1 | `Faulted` without a reason | `Faulted` plus a `NotifyEvent` with the reason, raised and cleared |
| OCPI | `OUTOFORDER` for any fault | `OUTOFORDER` only when the charger can't be used. `INOPERATIVE` while restarting |

The 3D game and connected play show all of this. The 2D game shows the notices but was not brought fully up to date.

OCPP 1.6 `StatusNotification` codes now sent:

| Fault | errorCode | Vendor code |
| --- | --- | --- |
| Car communication | `EVCommunicationError` | |
| Payment terminal | `ReaderFailure`. Status stays `Charging` while a car finishes, then `Faulted` | |
| Firmware | `InternalError` | |
| Ground fault | `GroundFailure` | |
| Cable damage | `OtherError` | ChargeX `CX001` |
| Stuck connector | `ConnectorLockFailure` | |
| Cable theft | `OtherError` | ChargeX `CX026` |

A restarting charger reports `Unavailable`. The vendorId is `https://chargex.inl.gov`. Open: the OCPP 2.0.1 component and variable names in the `NotifyEvent` pass the schema but have not been checked against a real CSMS. See [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md).

## Offline or faulted

These are separate conditions. A charger can have either, both or neither.

| | Network offline | Faulted | Both |
| --- | --- | --- | --- |
| Current car | Finishes and is billed | Stops and is billed, except for a payment fault | As for the fault |
| New cars | No, including tokens on the local list or in the cache | No | No |
| Remote restart | Can't arrive | Yes | Can't arrive |
| Hero restart | Not needed. It doesn't bring the network back | Yes, for a software fault | Yes, for a software fault |
| OCPP connection | Closed | Open | Closed |
| What the CSMS sees | No connection, and no reason | `Faulted` with an error code in 1.6, and a `NotifyEvent` in 2.0.1 | No connection. The fault is reported on return if it is still there |
| OCPI status | `UNKNOWN` | `OUTOFORDER`, or `CHARGING` while a car finishes on a payment fault | `UNKNOWN` |

While offline, the station:

- stores transaction starts, stops and meter readings with their original times, and sends them in order on return;
- drops heartbeats and status changes, then reports only its current status on return. A fault that came and went while offline is never reported;
- refuses every new driver, including tokens on its local list or in its cache;
- doesn't send a new `BootNotification` unless it restarted. A hero restart on site is not a reboot and sends none.

### How often

Disconnects come from the [radio model](RF.md#outages), not the fault roll, and a disconnect is not a fault.

| Event | Rate | Length |
| --- | --- | --- |
| Random faults, eight-charger site | About 0.7 a day, or 5 a week | Until fixed |
| Whole site loses the internet | 15% of days, or 1 a week. 38% at the marina, quarry depot and ski resort | 10 to 110 game minutes |
| One charger drops, 13 dB signal or better | Under 1 in 100 days | About 25 game minutes |
| One charger drops, 10 dB | 1 every 6 days | About 33 game minutes |
| One charger drops, 8 dB | 0.8 a day | About 40 game minutes |
| One charger drops, 6 dB | 2.5 a day | About 53 game minutes |

The single-charger rows come from a separate simulation of the same formula at a constant signal. In play the signal changes as vehicles park and leave. **Measured:** on First Street with eight chargers, every bay stays at 24 dB or better with a vehicle in it, so a year of scans gives no single-charger drops and an internet outage on 15% of days. A day of real traffic gave the same lowest signal. No tuning was needed, and this meets the aim of no more than two single-charger drops a week. An amenity building between a charger and the mast can still bring that bay down to about 5 dB and 20 drops a week, until it is moved or a booster is added. See [RF.md](RF.md#outages).

## Decisions

1. **Frequency:** one or two random faults every other day for an eight-charger site in solo. Every fault is an independent roll. Built. Near real rates in connected play is open.
2. **Hero restart:** the hero can restart a charger at the cabinet for a software fault, online or offline. Built.
3. **Remote restart failures:** rare. About 1 in 20, soft or hard. Built.
4. **Restart time:** about 2 real seconds at Normal speed in solo. Connected play keeps 1 minute soft and 3 minutes hard. Built.
5. **After a fault:** the driver tries one other free charger. They leave if none is free or the second one fails too. Built.
6. **Cable replacement:** quick, 20 game minutes, with no next-day wait. A missing spare has to be restocked first. Built, unchanged.
7. **Offline:** no new driver can start. The current car finishes. Built.
8. **Second technician visit:** the player always approves it. Built.
9. **Disconnects:** keep the site rate, and no more than about two single-charger drops a week on an ordinary site. Measured and met.

## Sources

- Field tests: [California Energy Commission, 2026](https://www.energy.ca.gov/sites/default/files/2026-11/CEC-600-2026-034.pdf) and [Bay Area, 2022](https://arxiv.org/abs/2203.16372)
- Fault causes: [Idaho National Laboratory, 2025](https://inl.gov/content/uploads/2023/07/EV-EVSE-Fault-Analysis-Report-Final-8-27-25.pdf)
- Maintenance periods: [UCLA thesis, 2022](https://escholarship.org/uc/item/95q188m3)
- Cable theft: [Insurance Journal, 2024](https://www.insurancejournal.com/news/national/2024/09/30/794931.htm)
