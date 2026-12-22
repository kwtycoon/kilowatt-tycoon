# Charger faults and recovery

The [engine](../crates/kwt-engine/src/faults.rs) owns the fault, meter, cooling and recovery rules. The [release tracker](V2_RELEASE_PLAN.md#eng-003-finish-charger-recovery) records verification for solo play and an installed Company host.

Every per-kind fact is defined once. The [fault table](../crates/kwt-engine/src/faults/spec.rs) gives each `FaultType` its player wording, reliability penalty, self-test odds, whether it stops charging or accepts tokens, and how it is fixed: restart, hard restart, on-site release, or repair with its part, time and base parts cost. The [OCPP fault table](../crates/kwt-ocpp/src/faults.rs) gives its 1.6 and 2.0.1 codes, and those of a hardware reason. Engine, protocols, Company and both games read these tables. Hosts read both through `readFaultCatalog()`. The tables below describe them. Where they differ, the code is right.

## Shared rules

1. **Bill the energy already delivered, once,** however a charge ends. Faults, restarts, breaker trips, resets and the loss of every power module close the meter. So do exhausted patience and two game minutes below 0.1 kW. Each charger bills only the energy it delivered, at the retail rates in effect during delivery or the agreed fleet price. A partial sale earns no completed session credit. A driver who got no energy owes nothing.
2. **Try local recovery first.** Random payment and firmware faults get one five-second self-test with a 50% chance of success. Ground faults get one 30% attempt after the plug comes out. Scripted faults skip the roll so tutorial and host scenarios remain reproducible.
3. **Keep network status separate.** A charger can be online and out of service. It can also finish an existing sale while disconnected.
4. **Keep a working path available.** A driver interrupted by a fault or restart tries one other compatible free charger. They leave unserved if there is none or the second attempt fails. A stop or an opened breaker during a payment fault sends them home, because the fault did not end the charge.

## Recovery matrix

| Condition | Current visit | New visits | Recovery |
| --- | --- | --- | --- |
| Car communication | Retry before metering, then unplug and reconnect. Each attempt clears 80% of the remaining failures. | Blocked while the fault is active | Soft restart, then hard, or a hero at the cabinet |
| Payment terminal | Finishes | Authorized app or token starts only | Self-test, then soft or hard restart or hero |
| Firmware | Ends and bills energy delivered | Blocked | Self-test, then hard restart or hero |
| Ground fault | Ends and bills energy delivered | Blocked | Test after unplugging, then hero or technician. Base parts $200, work 15 min |
| Cable damage | Ends and bills energy delivered | Blocked on this cabinet | Hero, Garage or technician. Parts $350 to $1,200, work 20 min |
| Cable theft | No car attached | Blocked on this cabinet | Hero, Garage or technician. Parts $300 to $8,000, work 20 min |
| Stuck connector | Energy settled, no idle fee while trapped | Blocked | Driver retries release, then hero or technician. A visit for another fault frees the plug too |
| Hot or tripped module | Continues on remaining capacity | Allowed while power remains | Cool, reset, clean the filter or service worn modules |
| All modules off | Ends and bills energy delivered | Blocked | Restore at least one module. Hosts read the reason as `power_modules_off` beside the fault kind |
| Network offline | Finishes and is billed | Blocked | Link reconnects independently |
| Breaker open | Ends and bills energy delivered | Blocked | Close the breaker |
| Restarting | Ends and bills energy delivered | Blocked | Wait for the power cycle to finish |
| Disabled | Current car finishes | Blocked | Enable has no failure roll or cooldown |

### Cooling and available power

The [power rack](../crates/kwt-engine/src/rack.rs) measures module heat on a scale of 0 to 1. Load, wear and filter airflow drive heating and cooling. Output is limited at 85% heat. A worn module can trip at 93% when a backup path exists. Independent module failures can also take out the last path. A tripped module can reset at or below 80%. Full thermal output returns at or below 55%, allowing a clean module to recover even under steady demand. A clean module under full load tends toward 50%.

The inspector compares available kW with the healthy rack capacity. Solo players can work in Garage. Connected controllers can reset cooled trips for free or approve a filter or module job at the displayed ceiling. The host rejects stale revisions and changed quotes. A reset does not repair wear. The [transformer](../crates/kwt-engine/src/power.rs) uses degrees Celsius, with warnings at 75 °C and critical heat at 90 °C.

## Who can fix what

| Problem | Remotely | Hero | Technician |
| --- | --- | --- | --- |
| Software fault | Soft or hard restart, free, fails about 1 in 20 | Restarts it at the cabinet, free, about 2 s of work. Always works | No |
| Software fault while offline | No | Restarts it at the cabinet. It doesn't bring the network back | No |
| Stuck plug | No | Frees it, free | Yes, hourly rate |
| Ground fault, damaged or stolen cable | No | Yes, parts only, with the cart and the right spare | Yes, parts and hourly rate |
| Thief or hacker | No | Stops them while on guard there | No |

Only a soft or hard reboot starts a timed restart. A hardware fault that needs on-site service blocks the request and sends no new `BootNotification`. Enabling, disabling or releasing a connector cannot clear a software fault. A restart earns repair reputation only when it clears the fault.

A failed remote restart leaves the fault and still starts the cooldown. The player is told "Restart failed. Try again or send <hero>".

A restart takes time. In solo it lasts about 2 real seconds at Normal speed, on the same clock as hero work: twice as fast at Fast and frozen while paused. In connected play a soft restart lasts 60 game seconds and a hard one 180, and it is the same power cycle as an OCPP `Reset`. While restarting the charger takes no car and reports as unavailable.

O&M Detect waits for the link, an idle cabinet and any cooldown. It tries a soft restart and escalates a failure to a single hard restart. Firmware goes straight to hard. Automatic recovery is recorded quietly in activity.

The first technician visit is billed even if the repair fails. A return visit always requires approval, including with O&M Optimize. **Send again** shows the estimated labor of the next visit, with its travel and warranty cover, in solo and connected play. In connected play it submits the incident, revision and estimate together. The [Company](../crates/kwt-company/src/company/service.rs) rejects stale or repeated approvals. Parts are paid once. In connected play the technician stays away while the hero is on the way to a fault or working on it, and turns back without an invoice if the fault clears during the trip. The same order and approval state survive restore.

## Frequency

The [model rates](../crates/kwt-engine/src/faults/rates.rs) are gameplay targets before self-tests and recovery. The table includes the standard build tier for each model. Age, maintenance and canopy protection apply separately. Connected software and hardware targets are annual design choices. They are not per-model field measurements.

| Model and build | Solo per day | Connected software per year | Connected hardware per year |
| --- | ---: | ---: | ---: |
| Level 2 Standard | 0.05 | 5 | 0.60 |
| 50 kW Value | 0.12 | 8.4 | 1.02 |
| 100 kW Standard | 0.10 | 8 | 1.00 |
| 150 kW Standard | 0.12 | 10 | 1.10 |
| 350 kW Premium | 0.098 | 8.4 | 0.98 |
| 1 MW Premium | 0.147 | 12.6 | 1.26 |

Four 50 kW and four Level 2 chargers at default maintenance average 0.68 random incidents per accelerated solo day after the opening day. The same connected installation starts at about 60 incidents per year, including brief interruptions. The [live network example](../examples/connected/online.mjs) enables random faults on both default sites. Hosts can turn them off for scripted runs with `random_faults: false`.

## First Street, day by day

| Day | What happens | What it teaches |
| --- | --- | --- |
| 1 | Tutorial restart and one guaranteed ground fault. Random faults, accidental jams and theft are suppressed | A restart is free, a repair can cost money |
| 2 to 3 | Independent fault rolls begin. Theft is still suppressed | Monitoring helps find unreported faults |
| 4 onward | Theft attempts become possible. Wear and maintenance affect reliability | Keep spares, maintain equipment and protect cables |

The opening rules use the campaign day, so a new month does not restart the tutorial or grace period. The following mix applies to solo. Connected play uses its annual software and hardware rates, retaining relative weights within each group.

| Mix | Firmware | Payment | Power module | Cable and cooling | Ground |
| --- | --- | --- | --- | --- | --- |
| Level 2 | 45% | 30% | None | 20% | 5% |
| 50 to 150 kW | 40% | 25% | 15% | 15% | 5% |
| 350 kW | 35% | 20% | 22% | 18% | 5% |
| 1 MW | 30% | 10% | 25% | 30% | 5% |

Module incidents trip an installed drawer. Visit-specific failures and security events use separate rolls.

| Event | Baseline |
| --- | --- |
| Car communication | About 2% of visits before retry, rising with cable wear |
| Stuck connector | About 1 in 500 releases after the automatic retry for a new standard cable. Wear and build quality change the odds |
| Solo theft attempts | About one per 30, 21, 14, 10 or 7 days by challenge before security, weighted toward night |

Age increases incident rates toward 1.5 times the new rate. Hardware repair resets the age counter. Restarting software leaves it unchanged.

## Add-ons

| Add-on | Before | Now | Open |
| --- | --- | --- | --- |
| Maintenance | 2 times the faults at $0, 1.43 at the $10 default, 0.3 from $30 | 1.5 times at $0, 1 at $10, 0.6 from $30. Also slows ageing and cable wear | None |
| Build quality | Set the whole rate | A multiplier on top of the model's own rate | None |
| Solar canopy | 15% fewer faults | The same | None |
| Restaurant | 15% fewer faults each, stacking. Staff notice faults in 60 s | Staff notice faults in 60 s. No lower fault rate | None |
| O&M Detect ($5,000) | Finds faults in 10 s and always fixes software faults | Finds faults in 10 s and schedules timed restarts that can fail | None |
| O&M Optimize ($25,000 in total) | Also sends a technician, with 25% shorter work | The same. A failed visit waits for approval | None |
| RF booster | Fewer lost connections, no effect on faults | The same | None |
| Swivel guide | Less cable wear, so fewer jams | The same | None |
| Security system | 75% fewer thieves, and theft succeeds 40% less often | The same | None |
| Anti-theft cable | Theft succeeds 60% less often | The same | None |
| Cyber Firewall and SOC | No effect on cable cuts, though the text said they block attacks | The text says they stop remote hacks, and that cable cuts need security | None |
| Warranty | Lowers repair cost only | The same | None |
| Ant perk | 30% shorter repair work. The text promised 30% less downtime | The text says repair work 30% faster | None |

The upgrade screen still estimates uptime with a fixed number per upgrade. A follow-up can derive it from measured downtime.

## What people see

| Situation | Before | Now |
| --- | --- | --- |
| Any fault | "Charger 3 offline" | "Charger 3 · Ground Fault", what happened to the car ("Car finishing" or "Charge ended, $X billed") and the next step: restart, send the hero or a technician |
| Lost connection, one charger | No alert or badge | A calm "No connection" badge and inspector text. No pop-up |
| Whole site loses the internet | No alert | "Site offline: no new cars can start", then "Site back online" |
| Restart | Instant | "Restarting... N s" on the charger and in the inspector, then the fault clears quietly or "Restart failed" |
| Software fault while offline | Nothing to do | The inspector offers "Send <hero> to restart" instead of the remote restart |
| Failed technician visit | Retried by itself with Optimize | Send again shows estimated return labor. The player must approve it |
| Tripped or hot module | Garage and panel text only | Reduced power with available and healthy kW, cooling guidance and eligible service actions |
| Automatic repair | Almost no trace | Quiet recovery entry in activity |
| OCPP 1.6 | Car communication sent as Faulted, payment as an RFID reader failure, cable damage and theft as `OtherError` | See the codes below |
| OCPP 2.0.1 | `Faulted` without a reason | `Faulted` plus a `NotifyEvent` with the reason, raised and cleared |
| OCPI | `OUTOFORDER` for any fault | `OUTOFORDER` only when the charger can't be used. `INOPERATIVE` while restarting |

The 3D inspector and shared panels carry the recovery controls. The 2D view has the notices and less detail.

OCPP 1.6 `StatusNotification` codes now sent:

| Fault | errorCode | Vendor code |
| --- | --- | --- |
| Car communication | `EVCommunicationError` | |
| Payment terminal | `ReaderFailure`. Status stays `Charging` while a car finishes, then `Available` for authorized starts | |
| Firmware | `InternalError` | |
| Ground fault | `GroundFailure` | ChargeX `CX002` |
| Cable damage | `OtherError` | ChargeX `CX001` |
| Stuck connector | `ConnectorLockFailure` | |
| Cable theft | `OtherError` | ChargeX `CX026` |
| All power modules off | `OtherError` with the reason as `info`, also during a payment fault | |

A charge ended by a fault closes in OCPP 2.0.1 with the trigger `AbnormalCondition` and the reason `GroundFault` or `Other`. OCPP 1.6 has only `Other`.

A restarting charger reports `Unavailable`. The vendorId is `https://chargex.inl.gov`. The OCPP 2.0.1 component and variable names in `NotifyEvent` pass schema validation. Their interpretation by a live CSMS still needs verification. See [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md).

## Offline or faulted

These are separate conditions. A charger can have either, both or neither.

| | Network offline | Faulted | Both |
| --- | --- | --- | --- |
| Current car | Finishes and is billed | Stops and is billed, except for a payment fault | As for the fault |
| New cars | No, including locally cached tokens | Only a usable path, including authorized app or token starts | No |
| Remote restart | Can't arrive | Software faults only | Can't arrive |
| Hero restart | Not needed. It doesn't bring the network back | Yes, for a software fault | Yes, for a software fault |
| OCPP connection | Closed | Open | Closed |
| What the CSMS sees | No connection, and no reason | `Faulted` with an error code in 1.6, and a `NotifyEvent` in 2.0.1 | No connection. The fault is reported on return if it is still there |
| OCPI status | `UNKNOWN` | `OUTOFORDER` when unusable. A reader failure can still allow `CHARGING` or `AVAILABLE` | `UNKNOWN` |

While offline, the station follows these rules.

- stores transaction starts, stops and meter readings with their original times, and sends them in order on return.
- drops heartbeats and status changes, then reports only its current status on return. A fault that came and went while offline is never reported.
- refuses every new driver, including tokens on its local list or in its cache.
- doesn't send a new `BootNotification` unless it restarted. A hero restart on site is not a reboot and sends none.

### How often

Disconnects come from the [radio model](RF.md#outages), not the fault roll, and a disconnect is not a fault.

| Event | Rate | Length |
| --- | --- | --- |
| Random faults, eight-charger solo site | About 0.7 a day, or 5 a week | Until fixed |
| Whole site loses the internet | 5% of days per mast. 12% at the marina, quarry depot and ski resort. All masts must be down at once. | 10 to 110 game minutes |
| One charger drops, 13 dB signal or better | Under 1 in 100 days | About 25 game minutes |
| One charger drops, 10 dB | 1 every 6 days | About 33 game minutes |
| One charger drops, 8 dB | 0.8 a day | About 40 game minutes |
| One charger drops, 6 dB | 2.5 a day | About 53 game minutes |

The single-charger rows come from a separate simulation of the same formula at a constant signal. In play the signal changes as vehicles park and leave. **Measured:** on First Street with eight chargers, every bay stays at 24 dB or better with a vehicle in it, so a year of scans gives no single-charger drops. The separate internet outage rate is about one day in twenty with one mast. A day of real traffic gave the same lowest signal. An amenity building between a charger and the mast can still bring that bay down to about 5 dB and 20 drops a week, until it is moved or a booster is added. See [RF.md](RF.md#outages).

## Decisions

1. **Frequency:** one or two random faults every other day for an eight-charger site in solo. Every fault is an independent roll. Connected play uses separate annual rates.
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
