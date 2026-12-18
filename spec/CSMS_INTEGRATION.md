# Add “Play in Kilowatt Tycoon” to a location

Your app or browser extension reads one location. A click opens that location in the deployed 3D game, already playing at real-time speed. The player can explore, change traffic, manage chargers and send the hero to the panel. Everything they do stays in a temporary game.

[Try the mock list](VIEWER_LOCAL.md#try-the-mock-first) or [package the game inside a Chrome extension](BROWSER_PLUGIN.md#run-the-game-offline). For v1, use the [snapshot schema](../v2/site-import/contract/v1/snapshot.schema.json), [messages](../v2/site-import/contract/v1/messages.schema.json), [TypeScript types](../v2/site-import/contract/v1/index.d.ts) and [fixtures](../v2/site-import/contract/v1/fixtures/).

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
  game = mountSite(frame, 'https://tycoon.example/', () => readLocation(locationId), event => {
    if (event.type === 'kwt:started') {
      console.info(event.cabinets, event.occupied_bays, event.faulted_cabinets, event.warnings)
    }
    if (event.type === 'kwt:error') console.error(event.code, event.field)
  })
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

Send one EVSE per usable charging position. Each installed EVSE needs at least one connector with a positive `max_electric_power` in **watts**. Identifiers are strings and compare case-insensitively. The map keys `DC-01` and `dc-01` collide. For a production trial, send only these display fields. Keep credentials, tokens, customer details and payment data on your side. Use a game origin you trust.

## 2. Start with someone charging

Wrap the Location in `{ location, sessions }`. Set the EVSE status to `CHARGING`. Here is a complete example you can use in the callback above as `() => readSite(locationId)`. The meter reading and battery values are synthetic.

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

This gives you a **350 kW** charger with a **120 kW** station limit and an **85 kW** initial vehicle request. At 85 kW the vehicle gains about 1.42 kWh per active minute. The game can reduce actual draw as conditions change.

| Optional field | What to send |
| --- | --- |
| `sessions` | [OCPI Session](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_sessions.asciidoc) fields. Match operator, location, EVSE and connector. Supply at most one `ACTIVE` session per EVSE. `kwh` is energy delivered so far. State of charge is a percentage. |
| `measurements[session.id]` | A normalized `{ power_kw, measured_at, source }`. Use this when you have an API reading. Choose this or `meters` per session. |
| `faults[evse.uid]` | A [fault type and optional connector ID](#show-a-station-or-connector-fault). |
| `meters[session.id]` | One fresh [OCPP 2.0.1 MeterValue](https://openchargealliance.org/my-oca/ocpp/) for this visit. Use the actual sample timestamp. |
| `vehicles[session.id]` | A vehicle type such as `"bus"` or the object shown above. Battery capacity is in kWh and the target is a percentage. |
| `limits_kw[evse.uid]` | Current cabinet limit in **kW**. Zero holds power at zero. Omit the entry for no extra cap. It remains in effect for subsequent visits in this game. |
| `traffic` | `"off"`, `"low"` (default), `"medium"` or `"high"`. Changes future arrivals and drive-bys. The player can change it during play. |
| `layout` | [Choose a map](BROWSER_PLUGIN.md#pick-the-map), for example `"fleet-depot"`. Omit to infer it. |
| `hero`, `pads`, `transformer_kva` | Optional [game settings](BROWSER_VIEWER.md#layout-and-equipment). Leave these out for automatic placement. |

### Use an API reading or an OCPP meter

When you have kW from a CSMS query, send `measurements` in place of `meters`. Here is the normalized shape for `s1`.

```json
{
  "measurements": {
    "s1": { "power_kw": 85, "measured_at": "2026-12-17T20:30:00Z", "source": "instantaneous" }
  }
}
```

Use the source timestamp, including the time zone. The date above is illustrative. Only a matching instantaneous reading aged 0–60 seconds inclusive and taken at or after any supplied session start can cap the visit. `averaged` and `estimated` retain provenance in the startup report. The game estimates demand in those cases. A last time-series bucket can be an average. Omit the entry when you do not know its meaning. Use numeric values, preserve zero and divide session energy in Wh by 1,000 to get kWh.

For raw OCPP, join the transaction to the session on your side. Include exactly one unphased `Power.Active.Import` sample with explicit `location: 'Outlet'` and unit `W` or `kW`. The importer applies `10 ** multiplier` (integer, default 0) and divides watts by 1,000. It ignores samples in the future, older than 60 seconds or preceding a supplied session start. Keep a measured zero. Omit unknown readings so the game can estimate demand. [OCPI `POWER`](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_cdrs.asciidoc) is a period average. Neither that average nor an energy register gives the instantaneous reading.

### Show a station or connector fault

Set the affected EVSE status to `OUTOFORDER`. Add `faults` next to `location`. In this example DC-81 has a damaged second lead and DC-82 needs a firmware reboot. Omit `connector_id` for a station-wide issue.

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
| `ground_fault` | An offline cabinet requiring service |
| `cable_damage` | A severed lead with exposed wires at both ends. The plug remains at the bay with the loose cable attached. |
| `cable_theft` | A cut stub on the cabinet. The plug and the rest of that lead are missing. |
| `stuck_connector` | A parked vehicle held at zero power until the latch is released |

The ID must match a connector on that EVSE. The game has one active fault per cabinet. Pick the issue to show if your source has several. A connector fault blocks the cabinet, including its other lead. For a station with multiple EVSEs, list each affected UID. A supplied fault takes priority over a contradictory charging status. An unresolved active session produces a warning. An offline status of `OUTOFORDER`, `OUT_OF_ORDER` or `FAULTED` without a diagnosis creates a simulated cable fault, flagged as `SIMULATED_FAULT`. See [the fault fixture](../v2/site-import/contract/v1/fixtures/valid-faults.json).

**Try a cut and replacement.** Open Riverside Service Plaza in the demo and choose **Garage** on the Bay 02 alert or press **J**. Look for the exposed wires on **B · NACS · Cut**. The other lead stays intact. For a hands-on repair choose **Repair as Mallard**, then **Bring cart to bay 02**. Press **G** for hints. To send a technician instead, press **T** on the quote. The repaired bay can charge again. Reloading recreates the cut if the next snapshot still reports it.

Check that DC-81 reports `fault.connector_id: "2"` and `fault.game_lead: "B"` in `kwt:started`. Send the source connector ID, since the game assigns A and B. To compare a cut with a theft, pass [this two-charger snapshot](../v2/site-import/contract/v1/fixtures/valid-cables.json) to the same callback.

## 3. Check the result and refresh

Use `kwt:accepted` for loading progress. Wait for `kwt:started` to show success. Its `positions` tell you which connector and game lead were used, which vehicle was restored, the source and type of a fault and any measured power. Show `warnings` with the result. A `kwt:error` supplies a code and affected field. See the [message sequence and failure handling](BROWSER_VIEWER.md#browser-handoff).

The game asks once per load. Reloading the frame calls your callback again. To restart from your app, call `play(locationId)` again. To switch locations, pass another ID. Each starts a **new game** with fresh data. A running game never applies background updates or writes back to the CSMS.

For a browser extension, your content script can add the button and iframe to an existing locations list. Read the data using your existing approved API access. The game needs no CSMS credentials or direct API access. The page must permit [embedding the game](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/frame-src). If it cannot, use the [local list and read-only adapter](VIEWER_LOCAL.md).

See the [working mock list](../v2/site-import/demo/app.mjs), [sample fleet](../v2/site-import/demo/network.mjs) and [iframe messages](BROWSER_VIEWER.md#browser-handoff).
