# Play a site from a browser

**A location is a starting position for the game.** The host supplies one snapshot. Kilowatt Tycoon opens the full 3D game on Day 1. The player can watch, walk, edit, speed up time or shut down a row. The CSMS or network simulator continues independently.

Start with the [browser plugin spec](BROWSER_PLUGIN.md), [CSMS recipe](CSMS_INTEGRATION.md), [local trial](VIEWER_LOCAL.md) or [code map](../v2/site-import/README.md).

## Ownership

| When | Owner | What happens |
| --- | --- | --- |
| Browsing locations | CSMS, read-only adapter or mock | The list can show changing occupancy and power. |
| Clicking Play | Host or extension | Read the selected site once. Join meter readings and vehicle hints to the correct sessions. |
| Loading | Game launcher and v2 | Project the public fields into a temporary company. Rent the map, place equipment and resume visits. |
| Playing | Shared game engine and Bevy world | Run power, traffic, motion, payments, faults, repairs, hero, HUD and local feeds. No network commands go back to the host. |
| Refresh, restart or switch | Host | Read a fresh snapshot and create another temporary game. The previous run ends. |

The input composes [OCPI Locations](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc), [Sessions](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_sessions.asciidoc) and optional OCPP meter data. It is a subset of their fields with a few game settings. The host owns credentials, pagination, provider-specific identifiers and the OCPP transaction to OCPI session join. The game owns its internal entity IDs, coordinates and independent clock. Neither party needs to create a game save.

## Browser handoff

1. Open the normal game URL in an iframe. Set its hash with `new URLSearchParams({ embed: window.location.origin })`. Keep the snapshot out of the URL.
2. The frame sends `{ type: 'kwt:ready' }` to the specified parent origin. The host verifies the exact game origin and frame window.
3. The host reads current data and sends `{ type: 'kwt:open', site }` to that frame at the exact game origin. `site` is a bare Location or the [snapshot object](CSMS_INTEGRATION.md#2-start-with-someone-charging).
4. The frame verifies the parent window and origin, accepts one message and removes the listener. It times out after 30 seconds. A malformed opening fails before normal gameplay starts. Loading the frame again repeats the handshake.

[The parent helper](../v2/site-import/client.mjs) and [receiver](../assets/js/site/opening.js) implement this [postMessage exchange](https://developer.mozilla.org/en-US/docs/Web/API/Window/postMessage). Origin checks bind a message to its window. Authorization to read a site belongs to the host. Send only the fields the player needs. The deployment has to allow framing by the host and the parent must permit the game origin.

For a small **public fixture** you can also set `url.hash = new URLSearchParams({ site: JSON.stringify(site) })`. This starts from the same data on every refresh. The loader rejects a fragment longer than 131,072 characters. Browser history and anyone with the link can see its contents. Use the iframe for real integrations.

## Layout and equipment

The [site importer](../v2/live/preview/site.rs) uses the game's [Tiled loader](../src/data/tiled_loader.rs) and [grid](../src/resources/site_grid.rs). You can supply a layout or let the launcher choose from the location, vehicle types and connectors. These are the authored maps used by the examples.

| Layout | Map | Authored bays |
| --- | --- | ---: |
| `first-street` | [First Street Station](../assets/maps/01_first_street.tmx) | 8 |
| `quick-charge` | [Quick Charge Express](../assets/maps/02_quick_charge_express.tmx) | 2 |
| `fleet-depot` | [Central Fleet Plaza](../assets/maps/03_central_fleet_plaza.tmx) | 24 |
| `scooter-alley` | [Scooter Alley](../assets/maps/04_scooter_alley.tmx) | 36 |
| `marina` | [Breakwater Marina](../assets/maps/05_breakwater_marina.tmx) | 12 |
| `dirtworks` | [Dirtworks Depot](../assets/maps/06_dirtworks_depot.tmx) | 6 |
| `frostpeak` | [Frostpeak Resort](../assets/maps/07_frostpeak_resort.tmx) | 10 |

The [layout catalog](../assets/js/site/layouts.json) also includes `curbside` for on-street charging. Adaptive layouts extend the private copy of the grid for additional cabinets.

* **Placement.** The launcher skips `REMOVED` entries. It sorts by EVSE UID for automatic placement and keeps the supplied order with explicit layouts or pads. Optional `pads` entries are charger tile coordinates `[x, y]` in that order. The grid resolves the associated parking bay. Invalid bindings leave a gap. Choose a layout that fits the fleet. A site exceeding the available compatible bays cannot be reproduced in full.
* **Cabinets.** Each EVSE shares one power stage across its leads. Choose the closest existing AC, DC, NACS, mixed or MCS game model. The highest connector `max_electric_power` sets the rating in watts. Keep that rating when the game grid changes. Equipment styles and unsupported connectors are approximations. Display the EVSE UID and retain the game's normal charger index.
* **Transformer.** Use the game's DC input kVA and installed models to size a bank of in-game transformers. Direct AC has its own path. Optional `transformer_kva` requests a specific total at startup. This is game balance logic.
* **Sessions.** `CHARGING` opens a parked visit, even with partial session information. Use the matching active session's connector, delivered kWh, latest reported state of charge and optional vehicle information. Missing values use game defaults. `AVAILABLE` is empty. `OUTOFORDER` receives a repairable in-game cable fault. Other non-operating statuses disable the cabinet.
* **Vehicles.** Type hints are keyed by session ID. Examples include `crossover`, `pickup`, `bus`, `semi`, `tractor`, `motorcycle`, `speedboat`, `camper_van`, `snowmobile` and `haul_truck`. Unsupported or incompatible vehicles fall back to a compatible game model. Use `hero` to pick `Mallard`, `Ant` or `Raccoon`.

## Physics and controls

The [direct opening](../v2/live/preview.rs) skips the campaign picker, disables company saving and starts at 08:00. After the usual grid sync, [session restoration](../v2/live/preview/site/sessions.rs) connects each driver to the actual charger entity, marks the occupied bay for pathfinding and removes the pending import. The ordinary charging, release and departure systems take over.

The [vehicle battery](../crates/kwt-engine/src/driver/battery.rs) resumes with delivered energy and a target. A valid sample caps the current visit's request. A separate `limits_kw` entry sets the cabinet's `OutletControl.ceiling_kw`, including a zero limit. The [game inspector](../v2/live/inspect.rs) distinguishes the rating, limit and draw. Battery acceptance, station health, site constraints and breaker state still apply. No future meter samples are invented. Missing power is unknown on the host list, while gameplay can estimate a new request.

[Real time](../src/resources/game_clock.rs) advances one simulated second per active second. Pause stops progress. The ordinary **1x** and **2x** game speeds compress a day into 60 and 30 active seconds respectively. Service interaction returns to the previous speed. Background browser throttling can slow simulation, and there is no wall-clock catch-up.

The **Traffic** button changes future random customers and passing vehicles at this site. Off, Low, Medium and High use 0%, 5%, 25% and 100% of the campaign arrival rate. Weather, location and upgrades still apply. Existing visitors, scheduled jobs and driving speed are unchanged. Imported sites default to Low. Normal campaigns retain their usual cadence.

For a shared authoritative server with live control and observers, see the separate [network simulator design](NETWORK_SIMULATOR.md).
