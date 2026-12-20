# Charger faults and recovery

What breaks on a charger, how it recovers today and how it should recover. **Today** was read from the source at `0730758`, not measured in play. **Suggested** is a proposal and none of it is built.

## Shared rules

1. **Bill the energy already delivered, once,** however a charge ends. Today a fault, two minutes at zero power or running out of patience bills nothing, while a breaker trip, a reset or a driver giving up on slow power does bill.
2. **Recover in order:** the charger retries by itself, then a soft restart, a hard restart and a person on site. Move on when a step fails or the fault soon returns.
3. **"Offline" means no network connection,** and nothing else.
4. **The behavior lives in the engine,** so solo and connected play match.

## Recovery matrix

| Fault | Current car today | Current car, suggested | New cars, suggested | Recovery today | Recovery, suggested |
| --- | --- | --- | --- | --- | --- |
| Car communication | Stops, unbilled | Stops, billed, then retries once | Yes, until two different cars fail | Any restart | Auto retry → replug → soft → hard → technician |
| Payment terminal | Stops, unbilled | Finishes | Yes by app or RFID, not by card | Any restart | Terminal restarts itself → soft → hard → technician |
| Firmware | Stops, unbilled | Stops, billed | No | Any restart, though the game offers a hard one | Restarts itself once → hard → technician. A soft restart doesn't clear it |
| Ground fault | Stops, unbilled | Stops, billed | No | Hero or technician, $200 and 15 min | Unplug and self-test once → hero or technician |
| Cable damage | Stops, unbilled | Stops, billed | Only on the other cable | Hero, Garage or technician, $350 to $1,200 and 20 min | The same |
| Cable theft | None connected | None connected | Only on the other cable | Hero, Garage or technician, $300 to $8,000 and 20 min | The same |
| Stuck connector | Paid, then held | The same, with idle fees paused | No | Hero or technician, 6 min | Driver tries again → hero or technician |
| Power module tripped | Slower | Slower | Yes, at reduced power | Solo Garage only | Cool and reset → replace. Also in connected play |
| Power module hot | Slower | Slower | Yes, at reduced power | Cools, but not at full load | Cools by itself → clean the filter → replace |
| All modules off | Waits, then leaves unbilled | Stops, billed | No | Garage | Switch a module on, or replace |
| Network offline | Finishes | Finishes | No | Reconnects by itself | The same. A software fault can also be cleared on site |
| Breaker open | Stops, billed | The same | No | Close it | The same, then the charger starts up |
| Disabled | Solo has no general control | Finishes first | No | Enable, which can fail | Enable, which always works |

Today a software fault on an offline charger can't be cleared by anyone until the connection returns.

## Who can fix what

| Problem | Remotely | Hero today | Hero, suggested | Technician |
| --- | --- | --- | --- | --- |
| Software fault | Restart, free | No | Restarts it at the cabinet | No |
| Software fault while offline | No | No | Restarts it at the cabinet | No |
| Stuck plug | No | Frees it, free | The same | Yes, hourly rate |
| Ground fault, damaged or stolen cable | No | Yes, parts only, with the cart and the right spare | The same | Yes, parts and hourly rate |
| Thief or hacker | No | Stops them while on guard there | The same | No |

The hero does one job at a time and has to walk there. Remote restarts always work today, so there is no reason to send the hero for a software fault. With restarts that can fail, an on-site restart becomes the next step before a technician.

## Frequency

A representative First Street site has four 50 kW chargers and four Level 2 units. At default maintenance the formula gives it about 10 random faults on day 1, and up to 19 a day by day 5. The 50 kW units cause about three quarters of them.

Real chargers have roughly 0.5 to 1.5 outages a year each, plus an estimated 4 to 20 short faults that clear with a restart. Most of that range is inferred. No field data was found that splits it by power level.

Suggested random faults per charger per game day, new, at default maintenance. Every suggested number is a design choice.

| Model | Today | Suggested | Suggested per year |
| --- | --- | --- | --- |
| Level 2 | 0.6 | 0.05 | 18 |
| 50 kW (budget build) | 1.9 | 0.12 | 44 |
| 100 kW | 0.6 | 0.10 | 37 |
| 150 kW | 0.6 | 0.12 | 44 |
| 350 kW (premium build) | 0.18 | 0.10 | 37 |
| 1 MW (premium build) | 0.18 | 0.15 | 55 |

The same site would see about 0.7 random faults a day when new and 0.8 over a first week with ageing, so one or two every other day. This is the agreed target.

This is well above real life on purpose. A solo day lasts 60 real seconds at Normal and 30 at Fast, so real rates would leave most days empty. Connected play runs in real time and needs its own lower rate, near the real one.

## First Street, day by day

| Day | What happens | What it teaches |
| --- | --- | --- |
| 1 | The tutorial restart, then the one guaranteed ground fault. No other random faults and no forced thief | A restart is free, a repair costs money |
| 2 to 3 | One or two faults in total, mostly software. The first fault nobody reports | Unseen faults lose customers, so monitoring is worth buying |
| 4 to 7 | A fault about every other day, a repair or two in the week, worn cables and the first thief | Maintenance, spares and security |
| 8 and later | Ageing raises the rate up to 1.5 times. New models bring their own faults | Replace, maintain or upgrade |

Every fault is an independent random roll. Some days bring none and some bring several, and nothing evens that out.

Recovery has to last long enough to see. One game minute is 0.04 real seconds at Normal, so restarts use the same clock as on-site hero work.

| Suggested mix | Firmware | Payment | Power module | Cable and cooling | Ground |
| --- | --- | --- | --- | --- | --- |
| Level 2 | 45% | 30% | None | 20% | 5% |
| 50 to 150 kW | 40% | 25% | 15% | 15% | 5% |
| 350 kW | 35% | 20% | 22% | 18% | 5% |
| 1 MW | 30% | 10% | 25% | 30% | 5% |

These depend on use, so they need their own rates:

| Event | Today | Suggested |
| --- | --- | --- |
| Car communication | 18% of random faults | About 2% of visits. Most clear on the automatic retry without an alert |
| Stuck connector | 2% of charges, 3% on 50 kW, up to 4 times that when worn | About 1 in 500 charges, still rising with wear |
| Cable theft attempts | 0.09 to 0.54 a day unprotected, and one forced on day 1 | About one a month at an easy site, up to one a week at the hardest |

The forced theft can repeat because the day counter returns to 1 after day 30. Ageing raises random faults up to 3 times today, and only a hardware repair resets it. Suggested: cap it at 1.5 times.

## Add-ons

| Add-on | Effect today | Suggested |
| --- | --- | --- |
| Maintenance | 2 times the faults at $0, 1.43 at the $10 default, 0.3 from $30. Also slows ageing and cable wear | 1.5 times at $0, 1 at $10, 0.6 from $30 |
| Build quality | Sets the whole rate | A multiplier on top of the model's own rate |
| Solar canopy | 15% fewer faults | Keep |
| Restaurant | 15% fewer faults each, stacking. Staff notice faults in 60 s | Keep the noticing. Drop the lower fault rate |
| O&M Detect ($5,000) | Finds faults in 10 s and always fixes software faults, about 71% of random ones | Runs real restarts, which take time and can fail |
| O&M Optimize ($25,000 in total) | Also sends a technician, with 25% shorter work | Keep |
| RF booster | Fewer lost connections, no effect on faults | Keep |
| Swivel guide | Less cable wear, so fewer jams | Keep |
| Security system | 75% fewer thieves, and theft succeeds 40% less often | Keep |
| Anti-theft cable | Theft succeeds 60% less often | Keep |
| Cyber Firewall and SOC | No effect on cable cuts, though the text says they block attacks | Correct the text |
| Warranty | Lowers repair cost only | Keep |
| Ant perk | 30% shorter repair work. The text promises 30% less downtime | Correct the text |

The estimated uptime figure is a fixed number per upgrade. It should come from real downtime.

## What people see

| Situation | Today | Suggested |
| --- | --- | --- |
| Any fault | "Charger 3 offline" | The fault's name, whether the car was lost, the next step and its cost |
| Lost connection | No alert or badge | "No connection, still charging" |
| Tripped or hot module | Garage and panel text only | "Reduced power, N of M kW" |
| Automatic repair | Almost no trace | A line in the activity log |
| OCPP 1.6 | Car communication is sent as Faulted, payment as an RFID reader failure, and cable damage as a lock failure | A warning for the first two. Cable damage as `OtherError` with a ChargeX code |
| OCPP 2.0.1 | Faulted without a reason | Add the reason in a `NotifyEvent` |
| OCPI | Out of order for any fault | Only when the charger can't be used |

## Offline or faulted

These are separate conditions. A charger can have either, both or neither.

| | Network offline | Faulted | Both |
| --- | --- | --- | --- |
| Current car | Finishes and is billed | Stops and is billed, except for a payment fault | As for the fault |
| New cars today | Solo lets them start. Connected play starts only tokens the charger can approve itself | No | No |
| New cars, suggested | No | As in the recovery matrix | No |
| Remote restart | Can't arrive | Yes | Can't arrive |
| Hero restart, suggested | Not needed. It doesn't bring the network back | Yes | Yes |
| OCPP connection | Closed | Open | Closed |
| What the CSMS sees | No connection, and no reason | `Faulted`, with an error code in 1.6 only | No connection. The fault is reported on return if it is still there |
| OCPI status | `UNKNOWN` | `OUTOFORDER` | `UNKNOWN` |

While offline, the station:

- stores transaction starts, stops and meter readings with their original times, and sends them in order on return;
- drops heartbeats and status changes, then reports only its current status on return. A fault that came and went while offline is never reported;
- doesn't send a new `BootNotification` unless it restarted.

**Suggested changes:**

- Refuse new cars while offline, including tokens on the local list or in the cache.
- Show "No connection" and the fault's name as separate messages. Stop calling a faulted charger offline.
- Send the fault's reason in OCPP 2.0.1 with `NotifyEvent`.

### How often

Disconnects come from the [radio model](RF.md#outages), not the fault roll, and a disconnect is not a fault.

| Event | Rate today | Length |
| --- | --- | --- |
| Random faults, eight-charger site | About 10 a day. Planned: 0.7 a day, or 5 a week | Until fixed |
| Whole site loses the internet | 15% of days, or 1 a week. 38% at the marina, quarry depot and ski resort | 10 to 110 game minutes |
| One charger drops, 13 dB signal or better | Under 1 in 100 days | About 25 game minutes |
| One charger drops, 10 dB | 1 every 6 days | About 33 game minutes |
| One charger drops, 8 dB | 0.8 a day | About 40 game minutes |
| One charger drops, 6 dB | 2.5 a day | About 53 game minutes |

The single-charger rows come from a separate simulation of the same formula at a constant signal. In play the signal changes as vehicles park and leave. Nobody has measured the total on First Street yet.

**Suggested:** keep the site rate. Aim for no more than two single-charger drops a week across an ordinary eight-charger site, and measure that before building. A charger with a poor signal should still drop more, because a booster or better placement fixes it.

## Decisions

1. **Frequency:** one or two random faults every other day for an eight-charger site in solo, and near real rates in connected play. Every fault is an independent roll.
2. **Hero restart:** the hero can restart a charger at the cabinet for a software fault, online or offline.
3. **Remote restart failures:** rare. About 1 in 20, soft or hard.
4. **Restart time:** about 2 real seconds at Normal speed in solo. Connected play keeps 1 minute soft and 3 minutes hard.
5. **After a fault:** the driver tries one other free charger. They leave if none is free or the second one fails too.
6. **Cable replacement:** quick, 20 game minutes, with no next-day wait. A missing spare has to be restocked first, as today.
7. **Offline:** no new driver can start. The current car finishes.
8. **Second technician visit:** the player always approves it.

## Sources

- Field tests: [California Energy Commission, 2026](https://www.energy.ca.gov/sites/default/files/2026-11/CEC-600-2026-034.pdf) and [Bay Area, 2022](https://arxiv.org/abs/2203.16372)
- Fault causes: [Idaho National Laboratory, 2025](https://inl.gov/content/uploads/2023/07/EV-EVSE-Fault-Analysis-Report-Final-8-27-25.pdf)
- Maintenance periods: [UCLA thesis, 2022](https://escholarship.org/uc/item/95q188m3)
- Cable theft: [Insurance Journal, 2024](https://www.insurancejournal.com/news/national/2024/09/30/794931.htm)
