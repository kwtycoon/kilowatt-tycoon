# Gameplay rules

Player-facing rules of the solo game that the [engine](ENGINE.md) doesn't cover. Faults and repairs are in [CHARGER_FAULTS.md](CHARGER_FAULTS.md), circuits in [BREAKER_PANELS.md](BREAKER_PANELS.md), radio in [RF.md](RF.md) and returning drivers in [RETURN_VISITS.md](RETURN_VISITS.md). The game runs day by day with no win or lose condition. A player can go into debt or lose reputation without the game ending.

## Drivers and emotions

Drivers show a mood and a short speech bubble at key moments: arriving, judging the price, finding or waiting for a charger, starting, nearly finishing and finishing a charge, a broken charger, no power, switching chargers and leaving. The moods are very happy, happy, neutral, skeptical, frustrated and angry. Technicians have their own bubbles for arriving, starting, finishing or failing a repair and moving on.

Bubbles last a fixed number of **real seconds**, not game seconds, so they stay readable at any speed. When a driver leaves angry, the game keeps the reason (too busy, didn't work, too expensive, no power, waited too long or charger broken) and shows it in the HUD to explain lost customers. The reasons are `EmotionReason` in [emotion.rs](../src/components/emotion.rs).

**What a driver knows.** Before plugging in, a driver sees only what a public charging app would show over OCPI: status, connector type, AC or DC and advertised power. They pick the free compatible charger with the highest rated power, even if it is worn or derated. Once plugged in, they see their own charging rate. At the site, they can see empty bays and error screens, so a frustrated driver or one whose charge ended in a fault looks for another free charger before giving up. The [engine](ENGINE.md#a-drivers-visit) has the timers.

## Traffic

Roads are two tiles wide, with entry and exit on the lower lane for right-hand traffic. The second lane lets a car pass one that has stopped. A new car spawns only when the entry and the road tiles next to it are clear.

Passing traffic drives along the road without stopping, using all vehicle types. One car is added every 1.2 seconds, three times as often at Scooter Alley, and all pass left to right. One in five slows down to 65% speed to look at the station. The code is in [ambient_traffic.rs](../src/systems/ambient_traffic.rs).

## Weather and news

Weather changes every eight game hours. The multipliers are in [weather.rs](../crates/kwt-engine/src/weather.rs):

| Weather | Solar | Charger health | Demand | Patience loss |
| --- | ---: | ---: | ---: | ---: |
| Sunny | 1.0 | 1.0 | 1.0 | 1.0 |
| Overcast | 0.6 | 1.0 | 1.0 | 1.0 |
| Rainy | 0.3 | 0.98 | 0.8 | 0.9 |
| Heatwave | 1.2 | 0.85 | 0.9 | 1.5 |
| Cold | 0.9 | 0.95 | 0.85 | 1.2 |

Solar output follows a bell curve from sunrise to sunset, scaled by the weather. Every eight game hours there is a 30% chance of a news headline in the top ticker, which multiplies demand by 0.7 to 1.3 until the next roll. The headlines are in [strategy.rs](../crates/kwt-company/src/resources/strategy.rs).

## Demand charges

The utility bills the day's highest 15-minute average draw at one thirtieth of the monthly rate (see [Money](ENGINE.md#money)). Scooter Alley uses a 30-minute window and $25/kW. Batteries in peak-shaving mode hold the draw down.

The game warns once the day's demand charge reaches $500 and at least 15% of the day's revenue. It warns again for the same site only after 60 real seconds and a further 10% rise. The thresholds are in [strategy.rs](../crates/kwt-company/src/resources/strategy.rs), and the warning itself is the only demand toast the game raises.

## Fleet contracts

A fleet operator sends a fixed number of vehicles in set time windows, mostly off-peak. The player earns a daily retainer plus a discounted rate per kWh. A vehicle that leaves angry, or whose visit closes with no energy, is one miss. Each miss costs cash and reputation, and misses add up across days. At the limit, the contract ends with a one-time fine and no further retainers.

| Contract | Site | Vehicles a day | Windows | Rate | Retainer | Per miss | Ends after |
| --- | --- | ---: | --- | ---: | ---: | --- | --- |
| [Metro Transit Authority](../assets/data/fleets/metro_transit.fleet.json) | Central Fleet Plaza | 8 buses | 5–7 AM (4), 10 PM–midnight (4) | $0.25 | $8,000 | $500, 5 reputation | 10 misses, $1,000 fine |
| [GrabFood Saigon](../assets/data/fleets/grabfood_saigon.fleet.json) | Scooter Alley | 25 scooters | 5–7 AM (10), 2–4 PM (8), 10 PM–midnight (7) | $0.10 | $2,000 | $40, 2 reputation | 15 misses, $500 fine |

- **Offers** appear at the matching site once reputation is 80 or higher. The dialog shows the windows, prices, retainer and penalties. Accept, or decline for the day. Declining one company leaves the other's offer open.
- **Service.** Fleet vehicles use normal routing, charging and payment. For a window ending at midnight they can approach early to allow for the route, but charging waits until the window opens.
- **Days.** Daily counts reset each day. Total misses, termination and the acceptance day persist. Active contracts keep paying retainers on days spent at another station. The daily report has a **Fleet contracts** tab.
- **Ledger.** Retainers go to `FleetContract` at day end. Penalties go to `FleetPenalty` as they happen.
- **OCPI.** A fleet visit is an ordinary session that references its own tariff. The tariff ID is `KWT-FLEET-<site>-<8 hex digits>` for a priced contract and `KWT-FREE-<site>-<8 hex digits>` for a free one. The hex digits encode the price, so a price change gives a new ID. A rate with a pricing mode uses that mode's ID instead, such as `KWT-FLAT-<site>-…`. A host with a network code prefixes it. See [`Config::tariff_id`](../crates/kwt-ocpi/src/identity.rs). OCPP has no prices, so nothing differs there.

The contract terms are [`fleet.rs`](../crates/kwt-engine/src/fleet.rs) in the engine. The game manages offers in [`src/resources/fleet.rs`](../src/resources/fleet.rs).

## Hackers

Hackers are a second kind of intruder, alongside cable thieves. One walks in from a map edge, works at its target, then runs. Only one is active at a time, and none spawn while paused or during the tutorial. The code is in [hacker.rs](../src/systems/hacker.rs).

**Chance.** 0.005 per game hour per site, three times higher from 10 PM to 5 AM, scaled by the site's challenge level: 0.25× at levels 0–1, 0.6× at 2, 1× at 3, 1.25× at 4 and 1.5× above.

**Attacks.** If the site has a transformer, one attack in three (or every attack, if no charger can be reached) targets it. Otherwise the hacker picks a charger and either slashes the price or cuts its cable, with equal odds.

| Attack | Time at target | Effect |
| --- | --- | --- |
| Transformer overload | 15–45 game minutes | For 30 game minutes, power density is forced to 250% and load shedding is off. The transformer heats towards a fire |
| Price slash | 15–45 game minutes | For 15 game minutes, every sale costs $0.01/kWh. This reaches CDRs too, through `pricing.hacker_price_override` |
| Cable cut | 15 minutes | Physical damage: a `CableDamage` fault on one charger, which needs a technician |

Hack timers run on their own clock: 45× real time at normal speed and 90× at fast, so a 30-minute effect lasts about 40 or 20 real seconds. While an overload or price slash is active, the matching panel (power management or pricing) is locked with a coloured overlay. The player's own settings are kept and come back when the effect ends. Day end removes every hacker and cancels every effect.

**Defences** are site upgrades:

| Upgrade | Cost | Attack succeeds | Also |
| --- | ---: | ---: | --- |
| None | | 100% | |
| Cyber Firewall | $12,000 | 50% | A blocked attack shows "FIREWALLED", "ACCESS DENIED" or "CABLE PROTECTED" |
| Agentic SOC (needs the firewall) | $35,000 | 2% | Ends an active effect after 5 game minutes, marked "AUTO-BLOCKED" |

The protocol traces each attack leaves are listed in [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md#attack-signatures).
