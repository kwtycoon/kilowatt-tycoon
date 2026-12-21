# Play a charging site in Kilowatt Tycoon

Add **Play in Kilowatt Tycoon** to a location in your app, CSMS or browser extension. A click reads that location once and opens it in the regular 3D game on Day 1, already playing in real time. The player can watch, walk, edit, change traffic, speed up time or send the hero to the panel. Everything stays in a temporary game.

- **It is a one-time copy.** Later changes in your system don't reach the game, and nothing the player does comes back. Mount the game again to refresh. It is never saved, so a reload starts from a new snapshot.
- **Watch the units.** Connector ratings are in watts. Limits and readings are in kW. Session energy and battery size are in kWh. `location` is an [OCPI 2.3.0 Location](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc), and a bare Location also works.
- **Add your own timeout.** If a browser policy blocks the iframe, the game can't reply.
- **Check data before sending it** with `validateSnapshot` from the SDK. It returns the planned counts and warnings, or throws an error with a `code` and `field`.

For an ongoing shared network, use [connected play](../../spec/CONNECTED_PLAY.md) with `?network` instead. The host keeps the simulation running and sends updates to the same game.

The v1 contract is the [snapshot schema](contract/v1/snapshot.schema.json), the [message schema](contract/v1/messages.schema.json), the [TypeScript types](contract/v1/index.d.ts) and the [fixtures](contract/v1/fixtures/). The [parent helper](client.mjs) and the [receiver](../../assets/js/site/opening.js) share one validator.

## Try the demo

**Offline extension.** Unzip `kwt-site-import-v1.zip` (in the source checkout, `target/kwt-extension/`). Go to `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked** and select the `extension/` folder. Click the extension action to open the synthetic locations list. Chrome needs WebGL 2 and WebAssembly. The demo has no SaaS permissions, external game requests or analytics.

**Two-origin web mock.** After the [WASM setup](../../README.md#wasm), run this from the repository root.

```sh
npm --prefix v2 ci
npm --prefix v2 run viewer:mock
```

Open [Locations](http://127.0.0.1:8794/) and choose a traffic level. **Play** opens one site, **Restart from latest** reads it again, and returning to the list closes the game. The game is served at `127.0.0.1:8795`. Set `KWT_GAME_PORT` and `KWT_MOCK_PORT` for other ports, or `KWT_VIEWER_ENGINE` to the absolute path of an existing Trunk build.

- **[Riverside Service Plaza](http://127.0.0.1:8794/?site=service&traffic=off)** has cable B cut on DC-81 and a firmware fault on DC-82. Choose **Garage** on the Bay 02 alert or press **J** to see the exposed wires. Choose **Repair as Mallard**, then **Bring cart to bay 02**, and press **G** for hints, or press **T** on the quote to call a technician.
- **[Lakeshore Depot](http://127.0.0.1:8794/?site=depot&traffic=off)** has 20 cabinets and 19 occupied bays. DC-01 is a 350 kW cabinet with a 120 kW limit and an 85 kW opening request. For the breaker, pick **Repair as Mallard**, **Bring cart to bay 11**, **Stop bookings**, **Place barriers** and **Go to panel**, then **Open panel door**, **Main · All bays**, **Switch off all bays** and **Lot view**. The chargers stop together and the vehicles take time to leave.
- **[Canal Street](http://127.0.0.1:8794/?site=canal)** omits `layout` and sends `parking_type: 'ON_STREET'`.

Click the counts above the game to see the import report.

## Open a location

Copy [client.mjs](client.mjs) into your app, or bundle the kit's `sdk/index.mjs`. Use the URL of the normal Kilowatt Tycoon deployment and mount one iframe from your location button.

```js
import { mountSite } from './client.mjs'

let game
export function play(locationId) {
  game?.close()
  const frame = document.createElement('iframe')
  frame.title = 'Kilowatt Tycoon'
  frame.allowFullscreen = true
  frame.style.cssText = 'width:100%;height:85vh;border:0'
  document.querySelector('#game').replaceChildren(frame)
  game = mountSite(frame, 'https://tycoon.example/', () => readSite(locationId), event => {
    if (event.type === 'kwt:started') {
      console.info(event.cabinets, event.occupied_bays, event.faulted_cabinets, event.warnings)
    }
    if (event.type === 'kwt:error') console.error(event.code, event.field)
  })
}
```

The callback can return an object or a promise. Call `game.close()` on close or SPA navigation. The helper ignores late results after close. To restart or switch, call `play` again: each load reads a fresh snapshot and starts a new game.

## Start with someone charging

Send one EVSE per usable charging position. Each installed EVSE needs at least one connector with a positive `max_electric_power` in watts. Identifiers are strings and compare case-insensitively, so `DC-01` and `dc-01` collide. Send only display fields. Keep credentials, tokens, VINs, RFID tokens, customer details and payment data on your side.

This example is a 350 kW charger with a 120 kW limit and an 85 kW vehicle request. The meter and battery values are synthetic.

```js
function readSite(id) {
  const timestamp = new Date().toISOString()
  const location = {
    country_code: 'CA', party_id: 'ABC', id: String(id), name: 'North Depot',
    evses: [{
      uid: 'DC-01', status: 'CHARGING',
      connectors: [{ id: '1', standard: 'IEC_62196_T1_COMBO',
        power_type: 'DC', max_electric_power: 350000 }]
    }]
  }
  const session = {
    country_code: 'CA', party_id: 'ABC', id: 's1', status: 'ACTIVE', location_id: location.id,
    evse_uid: 'DC-01', connector_id: '1', kwh: 12,
    charging_periods: [{ start_date_time: timestamp,
      dimensions: [{ type: 'STATE_OF_CHARGE', volume: 40 }] }]
  }
  return {
    contract_version: 1, location, sessions: [session],
    meters: { s1: { timestamp, sampledValue: [{
      measurand: 'Power.Active.Import', location: 'Outlet',
      value: 85000, unitOfMeasure: { unit: 'W' }
    }] } },
    vehicles: { s1: { type: 'crossover', capacity_kwh: 80, target_soc: 85 } },
    limits_kw: { 'DC-01': 120 },
    traffic: 'low'
  }
}
```

| Optional field | What to send |
| --- | --- |
| `sessions` | [OCPI Session](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_sessions.asciidoc) fields. Match operator, location, EVSE and connector. At most one `ACTIVE` session per EVSE. `kwh` is energy delivered so far. State of charge is a percentage. |
| `measurements[session.id]` | `{ power_kw, measured_at, source }` from your API. Use this or `meters` per session. |
| `meters[session.id]` | One fresh [OCPP 2.0.1 MeterValue](https://openchargealliance.org/my-oca/ocpp/) for this visit, with the actual sample timestamp. |
| `vehicles[session.id]` | A vehicle type such as `"bus"`, or `{ type, capacity_kwh, target_soc }`. |
| `limits_kw[evse.uid]` | Cabinet limit in kW. Zero holds power at zero. It stays in effect for later visits in this game. |
| `faults[evse.uid]` | A [fault](#show-a-station-or-connector-fault). |
| `traffic` | `"off"`, `"low"` (default), `"medium"` or `"high"`. The player can change it. |
| `layout` | [A map](#pick-the-map). Omit it to let the game choose. |
| `hero`, `pads`, `transformer_kva` | `Mallard`, `Ant` or `Raccoon`, [pinned pads](#pick-the-map) and an initial transformer size. |

### Use an API reading or an OCPP meter

Only an instantaneous reading aged 0 to 60 seconds, taken at or after any supplied session start, caps the visit. Otherwise the game estimates demand and the report says why (`STALE_POWER`, `NON_INSTANTANEOUS_POWER`, `METER_IGNORED`, `SIMULATED_POWER`).

- **`measurements`**: `source` is `instantaneous`, `averaged` or `estimated`. Use the source timestamp with its time zone. A last time-series bucket can be an average; omit the entry if you don't know.
- **`meters`**: join the OCPP transaction to the session on your side. Include exactly one unphased `Power.Active.Import` sample with `location: 'Outlet'` and unit `W` or `kW`. The importer applies `10 ** multiplier`. A station-wide reading can't identify a visit, so skip uncertain matches.
- Keep a measured zero. [OCPI `POWER`](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_cdrs.asciidoc) and energy registers are not instantaneous readings.

### Show a station or connector fault

Set the EVSE status to `OUTOFORDER` and add `faults`. Omit `connector_id` for a station-wide issue.

```json
{
  "faults": {
    "DC-81": { "type": "cable_damage", "connector_id": "2" },
    "DC-82": { "type": "firmware_fault" }
  }
}
```

| `type` | What the player sees |
| --- | --- |
| `communication_error`, `payment_error`, `firmware_fault` | A warning and remote recovery actions |
| `ground_fault` | An offline cabinet that needs service |
| `cable_damage` | A severed lead with exposed wires. The plug stays at the bay with the loose cable. |
| `cable_theft` | A cut stub on the cabinet. The plug and the rest of the lead are gone. |
| `stuck_connector` | A parked vehicle held at zero power until the latch is released |

The connector ID must exist on that EVSE. The game assigns leads A and B, so send the source ID and read `fault.game_lead` back. A cabinet has one active fault, and a connector fault blocks its other lead too. A supplied fault wins over a contradictory charging status. `OUTOFORDER`, `OUT_OF_ORDER` or `FAULTED` without a diagnosis becomes a simulated cable fault (`SIMULATED_FAULT`). See the [fault fixture](contract/v1/fixtures/valid-faults.json) and the [cut and theft fixture](contract/v1/fixtures/valid-cables.json).

## Pick the map

`layout` is a game setting next to the OCPI `location`. The layout chooses the scene, and the EVSE inventory supplies the cabinets. The [layout catalog](../../assets/js/site/layouts.json) lists them.

| If the site is a… | `layout` | Map | Bays |
| --- | --- | --- | --- |
| Parking lot or mixed AC and DC site | `first-street` | [First Street Station](../../assets/maps/01_first_street.tmx) | Adaptive |
| Fast charging plaza | `quick-charge` | [QuickCharge Express](../../assets/maps/02_quick_charge_express.tmx) | Adaptive |
| Bus, truck or delivery depot | `fleet-depot` | [Central Fleet Plaza](../../assets/maps/03_central_fleet_plaza.tmx) | Adaptive |
| Street with curbside chargers | `curbside` | [Canal Street](../../assets/maps/08_canal_street.tmx) | Adaptive |
| Scooter or motorcycle station | `scooter-alley` | [Scooter Alley](../../assets/maps/04_scooter_alley.tmx) | 36 |
| Marina or camper stop | `marina` | [Breakwater Marina](../../assets/maps/05_breakwater_marina.tmx) | 12 |
| Quarry with heavy machines | `dirtworks` | [Dirtworks Depot](../../assets/maps/06_dirtworks_depot.tmx) | 6 |
| Mountain resort with snowmobiles | `frostpeak` | [Frostpeak Resort](../../assets/maps/07_frostpeak_resort.tmx) | 10 |

Adaptive maps grow the game's private copy to fit the inventory; the campaign map is unchanged. An explicit fixed layout rejects an oversized inventory with `LAYOUT_CAPACITY`. If automatic selection would overflow a fixed map, the game falls back to an adaptive one and reports `LAYOUT_FALLBACK`. Count EVSEs after skipping `REMOVED`.

Without `layout`, [the launcher](../../assets/js/site/projection.js) applies these rules in order. Vehicle hints come from active sessions and can vanish on refresh, so pin a layout for a known site, keyed by your tenant and the OCPI location identity.

1. `parking_type: 'ON_STREET'` selects `curbside`.
2. If every vehicle hint is in one specialty family, use that map: boats and camper vans `marina`, snowmobiles `frostpeak`, quarry machines `dirtworks`, scooters and motorcycles `scooter-alley`.
3. A published site (`publish: true`) with DC and a semi or an MCS lead selects `quick-charge`.
4. A bus, semi or tractor selects `fleet-depot`.
5. An all-DC inventory selects `quick-charge`. Everything else uses `first-street`.

**Cabinet positions.** With `layout` or `pads`, EVSEs keep their order after skipping `REMOVED`; otherwise they are sorted by UID. Send a stable physical order. `pads` pins cabinets to charger tiles, for example `[[2, 1], [4, 1]]` on QuickCharge Express. An invalid pad fails with `PLACEMENT_FAILED` and its index.

**Equipment.** The [site importer](../live/preview/site.rs) uses the game's [Tiled loader](../../crates/kwt-engine/src/grid/map.rs).

- The highest connector rating sets cabinet watts. A matched lead can cap the opening visit at its lower rating. The game picks a compatible AC, DC, NACS, mixed or MCS style. DC stages size a transformer bank.
- When an adaptive lot grows, the utility service is sized up to the largest main breaker (3,990 kVA at 480 V). The transformer bank can exceed that, but the service limit still applies when vehicles charge together.
- `CHARGING` starts a visit. `OCCUPIED`, `SUSPENDED` and `FINISHED` start parked at zero draw. An `AVAILABLE` EVSE with an active session charges if there is fresh positive power and is occupied otherwise (`STATUS_CONFLICT`). An occupied bay with no session gets `SYNTHETIC_VISIT`.
- `INOPERATIVE`, `UNAVAILABLE`, `UNKNOWN`, `RESERVED`, `BLOCKED` and `PLANNED` are disabled.

**What the game approximates.** One vehicle position per EVSE, with one power channel and one repair per cabinet. It can't model a shared cabinet feeding several satellites: for four equal shares of 600 kW, send four 150 kW limits. `CONNECTOR_APPROXIMATION` flags a substituted plug model (Type 2, CCS2, CHAdeMO) or a different lead count. `SHARED_RATING` means later visits use the common rating. `FAULT_AFFECTS_CABINET` flags a connector fault blocking sibling leads. Missing or incompatible vehicle hints give `VEHICLE_ASSUMED` and `VEHICLE_SUBSTITUTED`. There is no make or VIN lookup.

## Messages and errors

Each iframe load gets a fresh `request_id`. Every message carries `type`, `contract_version: 1` and that ID. The helper passes game messages to the fourth argument of `mountSite`.

```mermaid
sequenceDiagram
    participant H as Your page
    participant G as Game iframe
    H->>G: Load game URL with #embed=your origin
    G->>H: kwt:ready (request_id)
    H->>G: kwt:open (site snapshot)
    G->>H: kwt:accepted (layout, cabinets)
    G->>H: kwt:started (positions, warnings)
    Note over H,G: Or kwt:error (code, field). Nothing follows either one.
```

| Message | Meaning |
| --- | --- |
| `kwt:ready` | The frame is ready for one read. |
| `kwt:open` | Host reply with `site`. Send `site: null` if the read fails. |
| `kwt:accepted` | Validation succeeded. `layout` and `cabinets` describe the plan. |
| `kwt:started` | The game is playing. Includes `layout`, `cabinets`, `occupied_bays`, `restored_sessions`, `faulted_cabinets`, `positions` and `warnings`. |
| `kwt:error` | Terminal failure, with a stable `code` and a JSON Pointer `field` (empty for launch-wide failures). |

The game checks each slot against a [receipt from Bevy](../live/preview/site/sessions.rs). A missing cabinet, vehicle, mated lead or requested fault fails the launch. Each position names the EVSE UID, pad, source and selected connector, leads, vehicle, status, fault, rated watts, limit and the original measurement. `instantaneous_kw` is null for missing, stale or non-instantaneous data. `occupied_bays` counts parked vehicles, including zero-draw and synthetic visits. `restored_sessions` counts only matched active sessions.

**Retry.** `SOURCE_TIMEOUT` means no reply within 30 seconds. `SOURCE_UNAVAILABLE` means your read failed; a local callback error is reported to the game only as this code, so handle details in your page. For `NO_CONNECTORS`, `AMBIGUOUS_SESSION`, `UNKNOWN_CONNECTOR` or `INVALID_FAULT`, fix the indicated input. For `LAYOUT_CAPACITY` or `PLACEMENT_FAILED`, offer an adaptive layout or drop the pads. For `GRAPHICS_UNAVAILABLE`, check WebGL 2 and WebAssembly. Display unrecognized warning codes.

**Compatibility.** Update both ends together for v1. The helper rejects a missing or unsupported handshake version before reading data. A bare Location or a snapshot without `contract_version` is v1; a supplied version must be 1. Ignore extra response fields. Breaking changes need a new version.

**Security.** The helper sets the iframe hash to `#embed=<your origin>`. Both sides check the exact source window and origin on [postMessage](https://developer.mozilla.org/en-US/docs/Web/API/Window/postMessage), and the receiver ignores stale request IDs. The host owns authorization, and the game needs no credentials. Trust the game deployment you embed. Keep credentials and snapshots out of URLs. For a small public fixture you can instead set `#site=<JSON>`; anyone with the link sees it, and fragments over 128 KiB fail with `LINK_TOO_LARGE`.

## Browser extension

Use a Manifest V3 [content script](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts) on your locations page. Add one button per row, keep one dialog, replace its iframe on a location change and don't duplicate buttons when the list rerenders. Copy the kit's `extension/game/` intact into your extension as `game/`. Only `game/index.html` needs to be web accessible.

```json
{
  "manifest_version": 3,
  "name": "Play a charging site",
  "version": "0.1",
  "content_scripts": [{ "matches": ["https://app.example/locations*"], "js": ["locations.js"] }],
  "background": { "service_worker": "worker.js" },
  "host_permissions": ["https://api.example/*"],
  "web_accessible_resources": [{ "resources": ["game/index.html"], "matches": ["https://app.example/*"] }],
  "content_security_policy": {
    "extension_pages": "script-src 'self' 'wasm-unsafe-eval'; object-src 'self'"
  }
}
```

In the content script, mount with `chrome.runtime.getURL('game/index.html')` and read through the worker.

```js
import { mountSite, validateSnapshot } from './sdk/index.mjs'

mounted = mountSite(frame, chrome.runtime.getURL('game/index.html'), async () => {
  const result = await chrome.runtime.sendMessage({ type: 'read-site', id })
  if (!result?.site) throw Error('Could not read this location')
  validateSnapshot(result.site) // throws { code, field }
  return result.site
}, onEvent)
```

The `read-site` handler in the service worker:

- Validates the sender, top-level frame, app origin, tenant and location. Take only a location ID from the page and build the API paths in the worker.
- Uses a read-only credential with [host permissions](https://developer.chrome.com/docs/extensions/develop/concepts/network-requests) limited to the needed origins. Keep dev and prod origins, tenants and credentials separate. Never bundle a shared production secret, pass credentials through the page or persist snapshots.
- Fetches the location and all its active sessions, joins the OCPP reading when the transaction is known, and strips everything else.
- Replies with `{ site }`, or a generic failure without the API body. Return `true` to [keep the channel open](https://developer.chrome.com/docs/extensions/develop/concepts/messaging) for an async reply, and time out before the game's 30 seconds.

If the SaaS [restricts frames](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/frame-src), use the local adapter below.

## Local adapter for your own API

The Node adapter serves a locations list and the game on your machine and calls your API with separate read-only credentials. Your SaaS needs no new route or CORS policy. Save a module such as `$HOME/kwt-source.mjs`:

```js
export const label = 'Operations'
export const sites = [{
  country_code: 'CA', party_id: 'ABC', id: '123',
  name: 'North Depot', layout: 'quick-charge'
}]

const { CSMS_ORIGIN, CSMS_READ_TOKEN } = process.env
if (!CSMS_ORIGIN || !CSMS_READ_TOKEN) throw Error('Set CSMS_ORIGIN and CSMS_READ_TOKEN')

async function get(path, signal) {
  const response = await fetch(new URL(path, CSMS_ORIGIN), {
    signal, redirect: 'error',
    headers: { Authorization: 'Bearer ' + CSMS_READ_TOKEN }
  })
  if (!response.ok) throw response
  return response.json()
}

export async function read(site, signal) {
  const path = '/locations/' + encodeURIComponent(site.id)
  const [location, sessions] = await Promise.all([
    get(path, signal),
    get(path + '/sessions?status=ACTIVE', signal)
  ])
  return { location, sessions }
}
```

```sh
npm --prefix v2 run viewer -- "$HOME/kwt-source.mjs"
```

Open [North Depot](http://127.0.0.1:8790/?site=123). The service binds to loopback and reads only configured sites. The list polls every five seconds and shows **Unavailable** until a read succeeds. Fetch all pages inside `read` if your API paginates.

`read` can also return `meters`, `measurements`, `vehicles`, `limits_kw` and `faults` as `Map` objects keyed like the snapshot fields; the [local server](host/server.mjs) filters them. A `sites` entry can set `traffic`, `bays` (an ordered list of EVSE UIDs that keeps slots stable across reads) and `pads`.

**A live network.** Start the [network host](../../tools/network/README.md#run-a-live-network-on-your-own-servers) with `KWT_OCPI_TOKEN`, then run `KWT_OCPI_TOKEN=… npm --prefix v2 run viewer -- site-import/adapters/pilot.mjs`. The [adapter](adapters/pilot.mjs) reads the host's OCPI objects. Open [Quick Charge Express](http://127.0.0.1:8790/?site=SIM-LOC-site-1) or [First Street](http://127.0.0.1:8790/?site=SIM-LOC-site-2).

## In the game

The [direct opening](../live/preview.rs) skips the campaign picker, disables saving and starts at 08:00. [Session restoration](../live/preview/site/sessions.rs) connects each driver to its charger, then the ordinary charging and departure systems take over. The [battery](../../crates/kwt-engine/src/driver/battery.rs) resumes with delivered energy and a target. A valid sample caps the current visit's request, and `limits_kw` sets the cabinet ceiling. Battery acceptance, station health, site limits and breakers still apply. No future samples are invented.

Time runs one simulated second per second. **1x** and **2x** compress a day into 60 and 30 seconds. Background tabs can slow the game, with no catch-up. **Traffic** Off, Low, Medium and High use 0%, 5%, 25% and 100% of the campaign arrival rate for customers and drive-bys. Imported sites default to Low.

## Before you ship

1. Open a large depot with traffic Off. Check cabinets, occupied bays, one hero, and a limited cabinet's rating, limit and draw.
2. Switch rows. Exactly one game remains, restart makes a new API read, and one site's data never appears under another's name.
3. Pin a layout on an empty site, add a vehicle and refresh. The map stays the same.
4. Try a read failure, an unknown layout and an oversized fixed map. Each shows a retry or a map choice.
5. Change traffic or open a breaker in the game. No write, remote stop or reset reaches your CSMS.
6. Send a connector fault. `kwt:started` reports its connector, game lead and source.
