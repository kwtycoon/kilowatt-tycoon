# Add “Play in Kilowatt Tycoon” to a location

Your app or browser extension reads one location. A click opens that location in the deployed 3D game, already playing at real-time speed. The player can explore, change traffic, manage chargers and send the hero to the panel. Everything they do stays in a temporary game.

Building an extension? The [browser plugin spec](BROWSER_PLUGIN.md) covers permissions, the worker and [which map to choose](BROWSER_PLUGIN.md#pick-the-map).

## 1. Open a location

Copy [client.mjs](../v2/site-import/client.mjs) into your app or extension. Use the URL of the **normal Kilowatt Tycoon deployment**. Mount one iframe from your location button.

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
  game = mountSite(frame, 'https://tycoon.example/', () => readLocation(locationId))
}
```

Use a container such as `<div id="game"></div>`. Call `game.close()` to leave. Your `readLocation` can return an object or a promise. To try the button before connecting your API, return this [Location](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc) subset.

```js
function readLocation(id) {
  return {
    country_code: 'CA', party_id: 'ABC', id: String(id), name: 'North Depot',
    evses: [{
      uid: 'DC-01', status: 'AVAILABLE',
      connectors: [{ id: '1', standard: 'IEC_62196_T1_COMBO',
        power_type: 'DC', max_electric_power: 350000 }]
    }]
  }
}
```

Each EVSE becomes one cabinet. Include every connector. Use string identifiers and **watts** for `max_electric_power`. For a production trial, send only these display fields. Keep credentials, tokens, customer details and payment data on your side. Use a game origin you trust.

## 2. Start with someone charging

Return `{ location, sessions }` instead of a bare Location. Set the EVSE status to `CHARGING`. Here is a complete example you can use in the callback above as `() => readSite(locationId)`. The meter reading and battery values are synthetic.

```js
function readSite(id) {
  const location = readLocation(id)
  location.evses[0].status = 'CHARGING'
  const timestamp = new Date().toISOString()
  const session = {
    country_code: location.country_code, party_id: location.party_id,
    id: 's1', status: 'ACTIVE', location_id: location.id,
    evse_uid: 'DC-01', connector_id: '1', kwh: 12,
    charging_periods: [{ start_date_time: timestamp,
      dimensions: [{ type: 'STATE_OF_CHARGE', volume: 40 }] }]
  }
  return {
    location, sessions: [session],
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

This gives you a **350 kW** charger with a **120 kW** station limit and an **85 kW** initial vehicle request. At 85 kW the vehicle gains about 1.42 kWh per active minute. The game can reduce actual draw as conditions change.

| Optional field | What to send |
| --- | --- |
| `sessions` | [OCPI Session](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_sessions.asciidoc) fields. Match operator, location, EVSE and connector. Supply at most one `ACTIVE` session per EVSE. `kwh` is energy delivered so far. State of charge is a percentage. |
| `meters[session.id]` | One fresh [OCPP 2.0.1 MeterValue](https://openchargealliance.org/my-oca/ocpp/) for this visit. Use the actual sample timestamp. |
| `vehicles[session.id]` | A vehicle type such as `"bus"` or the object shown above. Battery capacity is in kWh and the target is a percentage. |
| `limits_kw[evse.uid]` | Current cabinet limit in **kW**. Zero holds power at zero. Omit the entry for no extra cap. It remains in effect for subsequent visits in this game. |
| `traffic` | `"off"`, `"low"` (default), `"medium"` or `"high"`. Changes future arrivals and drive-bys. The player can change it during play. |
| `layout` | [Choose a map](BROWSER_PLUGIN.md#pick-the-map), for example `"fleet-depot"`. Omit to infer it. |
| `hero`, `pads`, `transformer_kva` | Optional [game settings](BROWSER_VIEWER.md#layout-and-equipment). Leave these out for automatic placement. |

**Meter check.** Join the transaction to the session on your side. Include exactly one unphased `Power.Active.Import` sample with explicit `location: 'Outlet'` and unit `W` or `kW`. The importer applies `10 ** multiplier` (integer, default 0) and divides watts by 1,000. It ignores samples in the future, older than 60 seconds or preceding a supplied session start. Keep a measured zero. Omit unknown readings so the game can estimate demand. [OCPI `POWER`](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_cdrs.asciidoc) is a period average. Neither that average nor an energy register gives the instantaneous reading.

## 3. Get the latest state

The game asks once per load. Reloading the frame calls your callback again. To restart from your app, call `play(locationId)` again. To switch locations, pass another ID. Each starts a **new game** with fresh data. A running game never applies background updates or writes back to the CSMS.

For a browser extension, your content script can add the button and iframe to an existing locations list. Read the data using your existing approved API access. The game needs no CSMS credentials or direct API access. The page must permit [embedding the game](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/frame-src). If it cannot, use the [local list and read-only adapter](VIEWER_LOCAL.md).

See the [working mock list](../v2/site-import/demo/app.mjs), [sample fleet](../v2/site-import/demo/network.mjs) and [iframe messages](BROWSER_VIEWER.md#browser-handoff).
