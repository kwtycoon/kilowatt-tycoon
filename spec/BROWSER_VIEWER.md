# Play a site from a browser

**A location is a starting position for the game.** The host supplies one snapshot. Kilowatt Tycoon opens the full 3D game on Day 1. The player can watch, walk, edit, speed up time or shut down a row. The CSMS or network simulator continues independently.

For an ongoing shared network, open [connected play](CONNECTED_PLAY.md) with `?network`. The host keeps the simulation running and sends updates to the same 3D game. The one-time import below stays available through `#site` and `#embed`.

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

Use the [parent helper](../v2/site-import/client.mjs) and [v1 schema](../v2/site-import/contract/v1/messages.schema.json). Each iframe load gets a fresh `request_id`. Every message carries `type`, `contract_version: 1` and that same ID. The helper passes game messages to the optional fourth argument of `mountSite`.

| Direction | Message | Meaning |
| --- | --- | --- |
| Game → host | `kwt:ready` | The frame is ready for one read. |
| Host → game | `kwt:open` | Echo both fields and include `site`, a [Location or wrapped snapshot](CSMS_INTEGRATION.md#2-start-with-someone-charging). Send `site: null` if the read fails. |
| Game → host | `kwt:accepted` | Validation succeeded. `layout` and `cabinets` describe the plan. |
| Game → host | `kwt:started` | The engine entered play, drew the station and accounted for the imported entities. Includes `layout`, `cabinets`, `occupied_bays`, `restored_sessions`, `faulted_cabinets`, `positions` and `warnings`. |
| Game → host | `kwt:error` | Terminal failure before or after acceptance. Includes a stable `code` and `field`, a JSON Pointer or an empty string for launch-wide failures. |

The game compares each original slot with a [receipt from Bevy](../v2/live/preview/site/sessions.rs) after spawning the charger and its driver. A missing cabinet, vehicle, mated lead or requested fault fails the launch. Each successful position includes the EVSE UID, actual pad, source connectors, selected connector ID, rendered leads, game vehicle, status, fault, watts of capacity, limit in kW and the original measurement. `instantaneous_kw` is null for missing, stale or non-instantaneous data. Gameplay can draw less. `occupied_bays` counts parked vehicles, including zero-draw and synthetic visits. `restored_sessions` counts only matched active sessions with a restored vehicle.

**Retry behavior** — `SOURCE_TIMEOUT` means no matching reply arrived within 30 seconds. `SOURCE_UNAVAILABLE` means the host read failed. For `NO_CONNECTORS`, `AMBIGUOUS_SESSION`, `UNKNOWN_CONNECTOR` or `INVALID_FAULT` correct the indicated input. For `LAYOUT_CAPACITY` or `PLACEMENT_FAILED` select an adaptive layout or remove invalid pad bindings. For `GRAPHICS_UNAVAILABLE` check WebGL 2 and WebAssembly support. If the iframe itself is blocked the game cannot reply, so offer a host-side timeout and close action.

**Compatibility** — Update both ends together for v1. The helper rejects missing or unsupported handshake versions before reading any data. A bare Location and a wrapped snapshot with no inner version both use v1. A supplied version must be 1. Ignore extra response fields and display unrecognized warning codes. Breaking changes need a new version.

The helper sets the iframe hash using `new URLSearchParams({ embed: window.location.origin })`. The [receiver](../assets/js/site/opening.js) and host check both the exact source window and origin on [postMessage](https://developer.mozilla.org/en-US/docs/Web/API/Window/postMessage). The receiver ignores stale request IDs and removes its listener on the first matching handoff. The host owns authorization. Keep credentials and snapshots out of the URL.

For a small **public fixture** you can also set `url.hash = new URLSearchParams({ site: JSON.stringify(site) })`. This starts from the same data on every refresh. The loader rejects a fragment longer than 131,072 characters. Browser history and anyone with the link can see its contents. Use the iframe for real integrations.

## Layout and equipment

The [site importer](../v2/live/preview/site.rs) uses the game's [Tiled loader](../crates/kwt-engine/src/grid/map.rs) and [grid](../crates/kwt-engine/src/grid.rs). You can supply a layout or let the launcher choose from the location, vehicle types and connectors. The table lists the campaign maps and their fixed capacities.

| Layout | Map | Authored bays |
| --- | --- | ---: |
| `first-street` | [First Street Station](../assets/maps/01_first_street.tmx) | 8 |
| `quick-charge` | [Quick Charge Express](../assets/maps/02_quick_charge_express.tmx) | 2 |
| `fleet-depot` | [Central Fleet Plaza](../assets/maps/03_central_fleet_plaza.tmx) | 24 |
| `scooter-alley` | [Scooter Alley](../assets/maps/04_scooter_alley.tmx) | 36 |
| `marina` | [Breakwater Marina](../assets/maps/05_breakwater_marina.tmx) | 12 |
| `dirtworks` | [Dirtworks Depot](../assets/maps/06_dirtworks_depot.tmx) | 6 |
| `frostpeak` | [Frostpeak Resort](../assets/maps/07_frostpeak_resort.tmx) | 10 |
| `curbside` | [Canal Street](../assets/maps/08_canal_street.tmx) | 4 |

The [layout catalog](../assets/js/site/layouts.json) sets the practice charger count separately. Canal Street starts with two posts in Explore. For an imported street, the game lays out opposing curbs to fit the supplied inventory. Extending the street leaves the campaign map unchanged.

* With an explicit layout or `pads`, the importer preserves EVSE order after skipping `REMOVED`. Otherwise it sorts by UID. The grid resolves ordered charger tile coordinates `[x, y]` to parking bays. An invalid pad fails startup.
* The highest connector rating sets cabinet watts. A matched lead can cap the opening visit at its lower rating. The game selects a compatible AC, DC, NACS, mixed or MCS style. The DC stages size a transformer bank. AC has its own path. Use `transformer_kva` for a specific initial transformer size and `hero` for `Mallard`, `Ant` or `Raccoon`.
* When an adaptive lot expands, the game sizes its utility service up to the largest supported main breaker (3,990 kVA at 480 V). The installed transformer bank can exceed that limit. The game still enforces the service limit when vehicles charge together.
* `CHARGING` starts a visit. `OCCUPIED`, `SUSPENDED` and `FINISHED` start parked with zero draw. The same zero-power departure rules apply as the day advances. An `AVAILABLE` EVSE with an active session becomes charging with positive fresh power or occupied otherwise. The report includes `STATUS_CONFLICT`. A missing session on an occupied bay produces `SYNTHETIC_VISIT`.
* `OUTOFORDER` and its aliases use the [fault contract](CSMS_INTEGRATION.md#show-a-station-or-connector-fault). A stuck connector holds a driver until release. Other faults and disabled states take priority over active sessions. Unresolved sessions are flagged. `INOPERATIVE`, `UNAVAILABLE`, `UNKNOWN`, `RESERVED`, `BLOCKED` and `PLANNED` are disabled.

### What the game approximates

* Model one independent vehicle position per EVSE. The game has one power channel and one current repair per cabinet. It cannot simulate a shared cabinet feeding multiple satellites. For four equal shares of a 600 kW source, a conservative game setup uses four 150 kW limits. Idle positions do not redistribute capacity.
* `CONNECTOR_APPROXIMATION` flags substitution or a different lead count. Type 2, CCS2, CHAdeMO and other unsupported plugs use existing models. `SHARED_RATING` means later visits use the common cabinet rating. `FAULT_AFFECTS_CABINET` flags a connector fault blocking sibling leads.
* Vehicle hints are optional. Missing and incompatible hints yield `VEHICLE_ASSUMED` and `VEHICLE_SUBSTITUTED`. No make or VIN lookup runs. Missing battery inputs use game defaults. `SIMULATED_POWER` marks a charging request with unknown instantaneous power. `STALE_POWER`, `NON_INSTANTANEOUS_POWER` and `METER_IGNORED` explain skipped measurements.

## Physics and controls

The [direct opening](../v2/live/preview.rs) skips the campaign picker, disables company saving and starts at 08:00. After the usual grid sync, [session restoration](../v2/live/preview/site/sessions.rs) connects each driver to the actual charger entity, marks the occupied bay for pathfinding and removes the pending import. The ordinary charging, release and departure systems take over.

The [vehicle battery](../crates/kwt-engine/src/driver/battery.rs) resumes with delivered energy and a target. A valid sample caps the current visit's request. A separate `limits_kw` entry sets the cabinet's `OutletControl.ceiling_kw`, including a zero limit. The [game inspector](../v2/live/inspect.rs) distinguishes the rating, limit and draw. Battery acceptance, station health, site constraints and breaker state still apply. No future meter samples are invented. Missing power is unknown on the host list, while gameplay can estimate a new request.

[Real time](../src/resources/game_clock.rs) advances one simulated second per active second. Pause stops progress. The ordinary **1x** and **2x** game speeds compress a day into 60 and 30 active seconds respectively. Service interaction returns to the previous speed. Background browser throttling can slow simulation, and there is no wall-clock catch-up.

The **Traffic** button changes future random customers and passing vehicles at this site. Off, Low, Medium and High use 0%, 5%, 25% and 100% of the campaign arrival rate. Weather, location and upgrades still apply. Existing visitors, scheduled jobs and driving speed are unchanged. Imported sites default to Low. Normal campaigns retain their usual cadence.

For a shared authoritative server with live control and observers, see the separate [network simulator design](NETWORK_SIMULATOR.md).
