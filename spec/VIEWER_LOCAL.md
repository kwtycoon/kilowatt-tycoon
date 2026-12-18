# Try your own location without changing your SaaS

Already have a deployed game and a browser extension? Use the [iframe recipe](CSMS_INTEGRATION.md). For a local trial you can run a locations list and the ordinary web game on your computer. The optional Node adapter calls your API with separate read-only credentials. Your SaaS needs no new route or CORS policy.

## Try the mock first

To try the [unpacked Chrome extension](BROWSER_PLUGIN.md#run-the-game-offline), load `target/kwt-extension` in Chrome. It includes the demo data and runs offline.

For the two-origin web version, complete the [WASM setup](../README.md#wasm), skipping `trunk serve`. Run the following from the repository root.

```sh
npm --prefix v2 ci
npm --prefix v2 run viewer:mock
```

Open [Locations](http://127.0.0.1:8794/) and choose a traffic level. Low is the default. **Play** opens one site. **Restart from latest** reads the location again and discards the current run. Returning to the list closes the game. The list updates while it is open.

[Riverside Service Plaza](http://127.0.0.1:8794/?site=service&traffic=off) has a firmware fault on DC-82 and cable B damaged on DC-81. Check the import counts at the top of the iframe and choose **Garage** to work on the damaged cable.

For a quick test, [open Lakeshore Depot with traffic off](http://127.0.0.1:8794/?site=depot&traffic=off). It starts with 20 cabinets and 19 occupied bays in a fresh tab. Select DC-01 to see the 350 kW cabinet with a 120 kW limit and an initial request of 85 kW. Press **J** to open the garage. For the in-game breaker test, pick **Repair as Mallard**, **Bring cart to bay 11**, **Stop bookings**, **Place barriers** and **Go to panel**. Once Mallard arrives, choose **Open panel door**, **Main · All bays**, **Switch off all bays** and **Lot view**. The chargers stop together and the vehicles take time to leave.

Stop the mock with Ctrl+C before changing sources. By default the game uses `127.0.0.1:8795`. Set `KWT_GAME_PORT` and `KWT_MOCK_PORT` to use other ports. To reuse an existing Trunk build, set `KWT_VIEWER_ENGINE` to its absolute output directory.

## Connect your read-only API

Save a module such as `$HOME/kwt-source.mjs`. Replace the sample site, paths and response mapping. This example assumes bearer authentication, one JSON location and a complete JSON array of sessions. Fetch all pages inside `read` if your API paginates.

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

Map the responses to the [same Location and Session fields](CSMS_INTEGRATION.md#2-start-with-someone-charging). The country, party and location ID must match the configured site. Use string IDs. The module runs in Node. Keep its credentials out of the frontend, URL and logs.

Set `CSMS_ORIGIN` to your HTTPS API origin and `CSMS_READ_TOKEN` to a scoped read-only credential in the process environment. Run the adapter.

```sh
npm --prefix v2 run viewer -- "$HOME/kwt-source.mjs"
```

Open [North Depot](http://127.0.0.1:8790/?site=123). Replace `123` with the URL-encoded entry from `sites[].id`. For a single site this link skips the complete list. The local service reads only configured locations and binds to loopback. Use it on a trusted machine. Other processes on the same machine may be able to read the displayed data.

The list polls every five seconds by default. The game reads once per launch. If a read fails, the list shows **Unavailable** until a successful read. A failed game launch can be retried with **Restart from latest**.

## Add live power

The Node adapter accepts optional `Map` objects. The [local server](../v2/site-import/host/server.mjs) filters them before constructing the plain objects used by the iframe.

```js
const meters = new Map([[session.id, meterValue]])
const vehicles = new Map([[session.id, { type: 'bus', capacity_kwh: 420, target_soc: 88 }]])
const limits_kw = new Map([['DC-01', 120]])
return { location, sessions, meters, vehicles, limits_kw }
```

Use the latest [OCPP 2.0.1](https://openchargealliance.org/my-oca/ocpp/) outlet reading for the exact visit. Correlate the OCPP transaction with the OCPI session using your source’s mapping. A station-wide reading cannot identify a visit. Skip uncertain matches. The [meter rules and example](CSMS_INTEGRATION.md#2-start-with-someone-charging) apply here too.

When the API supplies power in kW, `measurements` takes a Map keyed by session ID with `{ power_kw, measured_at, source }` values. Use one format per session. `faults` takes a Map keyed by EVSE UID with `{ type, connector_id? }` values. See the [fault examples](CSMS_INTEGRATION.md#show-a-station-or-connector-fault).

Set `traffic` on the site entry in `sites` to start with `'off'`, `'low'`, `'medium'` or `'high'`. Optional `bays` is an ordered list of EVSE UIDs to reserve slots across reads. Optional `pads` maps those slots to game charger tiles. See [layout and equipment](BROWSER_VIEWER.md#layout-and-equipment).

## Connect the native network pilot

Start the [network pilot](../tools/network/README.md#start-locally) with `tools/network/run.sh --demo`. In a second terminal, use the parent directory of the printed `operator.key` path. The [pilot adapter](../v2/site-import/adapters/pilot.mjs) uses `ocpi.key` and `viewer.key` to read the OCPI objects and optional meter feed.

```sh
KWT_PILOT_DIR="/path/to/demo" npm --prefix v2 run viewer -- site-import/adapters/pilot.mjs
```

Open [Quick Charge Express](http://127.0.0.1:8790/?site=express) or [First Street](http://127.0.0.1:8790/?site=first-street). Inspect the active visit, then restart to take another reading from the pilot. The game has its own clock and F2 feed.
