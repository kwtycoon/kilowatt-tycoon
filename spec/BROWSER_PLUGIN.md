# Browser plugin for a CSMS locations list

Add **Play in Kilowatt Tycoon** to a location in an existing SaaS app. A click opens that site in a large iframe with the ordinary 3D game, hero and controls. The game starts in real time with the current chargers, vehicles and sessions. The user can change traffic, walk around, operate the station or speed up the day. Only the game changes.

The plugin belongs to the SaaS integrator. Kilowatt Tycoon supplies the [host helper](../v2/site-import/client.mjs), [snapshot contract](CSMS_INTEGRATION.md), [layout catalog](../assets/js/site/layouts.json) and [working mock list](../v2/site-import/demo/). Use one authorized location. You can run everything locally.

## Run the game offline

1. Unzip `kwt-site-import-v1.zip`. Go to `chrome://extensions`, turn on **Developer mode**, choose **Load unpacked** and select the `extension/` folder containing `manifest.json`. In the source checkout the same folder is `target/kwt-extension/`.
2. Click the extension action to open the synthetic locations list. Open **Riverside Service Plaza**. Choose **Garage** on the Bay 02 alert to see the [cut on cable B and replace it](CSMS_INTEGRATION.md#show-a-station-or-connector-fault). DC-82 has a separate firmware fault. Open the count in the toolbar to see the starting conditions.
3. Switch to **Lakeshore Depot**. Restart or reload to read the current demo state. The demo has no SaaS permissions, external game requests or analytics. Chrome needs WebGL 2 and WebAssembly. The package includes the complete playable game, local protocol feed and optimized art. The optional network-based analysis tools and duplicate high-resolution art are excluded.

For your own plugin, copy **`extension/game/`** intact into its root. Use **`chrome.runtime.getURL('game/index.html')`**. Bundle the module at `sdk/index.mjs` into your code. Its declarations, two JSON schemas, valid and invalid examples and browser validator come in the same ZIP. The regular hosted game accepts the same contract. [Build and test from source](../v2/site-import/README.md).

## Pick the map

Send the optional **`layout`** next to the OCPI `location`. It is a game setting. The SaaS can keep using its existing location type, tags or fleet metadata. For example, a private depot can always use the same map, even when every bay is empty.

```js
return {
  location, sessions,
  layout: 'fleet-depot',
  traffic: 'low',
  hero: 'Mallard',
  limits_kw: { 'DC-01': 120 }
}
```

The **layout** chooses the scene. The **EVSE inventory** supplies the equipment count. One EVSE with two connectors supplies one cabinet. Twenty installed EVSEs in the example above give the player twenty cabinets. The game reads connector standard, power type and nameplate watts to select each cabinet. The separate **traffic** field controls future arrivals.

| If the site is a… | Send `layout` | Placement |
| --- | --- | --- |
| General parking lot or mixed AC and DC site | `first-street` | Adaptive |
| Fast charging plaza | `quick-charge` | Adaptive |
| Private bus, truck or delivery depot | `fleet-depot` | Adaptive |
| Street with curbside chargers | `curbside` | Adaptive |
| Scooter or motorcycle station | `scooter-alley` | Up to 36 |
| Marina or camper stop | `marina` | Up to 12 |
| Quarry with heavy machines | `dirtworks` | Up to 6 |
| Mountain resort with snowmobiles | `frostpeak` | Up to 10 |

Adaptive layouts can add positions to the game's private copy of a map. The catalog's `sample` field on these maps describes the example size. An explicit fixed layout rejects an oversized inventory. When automatic selection would overflow a fixed map, the game falls back to an adaptive layout and reports `LAYOUT_FALLBACK`. Count the EVSEs after skipping `REMOVED` entries. Do not quietly drop the excess. Offer the operator an adaptive map if needed.

Try both paths in the [local mock](VIEWER_LOCAL.md#try-the-mock-first). [Lakeshore Depot](http://127.0.0.1:8794/?site=depot) supplies `layout: 'fleet-depot'`. [Canal Street](http://127.0.0.1:8794/?site=canal) omits the layout and supplies `location.parking_type: 'ON_STREET'`.

### Keep the same location on the same map

Prefer an explicit per-location choice, followed by a mapping from your own site types or known fleet. For ReliON, map your `lot_type` and `environment_type` values on the host. Otherwise omit `layout`. Store overrides using the tenant and the full [OCPI location identity](https://github.com/ocpi/ocpi/blob/2.3.0/release/core/mod_locations.asciidoc). This sample uses imaginary identifiers and SaaS tags.

```js
const choices = new Map([
  [JSON.stringify(['tenant-7', 'CA', 'ABC', '123']), 'fleet-depot']
])
const types = new Map([
  ['BUS_DEPOT', 'fleet-depot'],
  ['PUBLIC_HUB', 'quick-charge'],
  ['STREET', 'curbside']
])

function mapFor(tenant, location, type) {
  const key = JSON.stringify([tenant, location.country_code, location.party_id, location.id])
  return choices.get(key) ?? types.get(type)
}
```

With no explicit layout, [the game applies these rules](../assets/js/site/projection.js) in order. Vehicle hints come from active charging sessions. They can disappear on refresh, so pin a layout for a known site.

1. `parking_type: 'ON_STREET'` selects `curbside`.
2. A specialty map requires at least one vehicle hint and all known active hints in one family. Boats and camper vans use `marina`, snowmobiles use `frostpeak`, quarry machines use `dirtworks` and scooters or motorcycles use `scooter-alley`. A mixed car and motorcycle fleet continues to the next rule.
3. A published site (`publish: true`) with DC charging and either a semi or an MCS lead selects `quick-charge`.
4. A bus, semi or tractor selects `fleet-depot`.
5. A nonempty all-DC inventory selects `quick-charge`. Everything else uses `first-street`.

**Cabinet positions.** With an explicit layout, send EVSEs in a stable physical order on each read. With neither layout nor pads, the game sorts by UID. To pin individual cabinets, send `pads` as ordered charger tile coordinates, for example `pads: [[2, 1], [4, 1]]` on Quick Charge Express. The first non-removed EVSE occupies the first pad. An invalid occupied slot returns `PLACEMENT_FAILED` with the pad index and prevents a successful start. Omit `pads` for automatic placement. No coordinates, Bevy entities or save file are required.

## Connect the extension

For a Chromium Manifest V3 trial, use a [content script](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts) on your locations page. Add one button per row with the stable source ID. Keep a single dialog and replace its iframe on a location change. Handle list rerenders without duplicating buttons.

This manifest assumes separate app and API hosts. Replace both example domains and the locations path. The [extension CSP](https://developer.chrome.com/docs/extensions/reference/manifest/content-security-policy) allows local WebAssembly. Only the frame entry page needs to be [web accessible](https://developer.chrome.com/docs/extensions/reference/manifest/web-accessible-resources) to your app. Package all game code and assets locally.

```json
{
  "manifest_version": 3,
  "name": "Play a charging site",
  "version": "0.1",
  "content_scripts": [{
    "matches": ["https://app.example/locations*"],
    "js": ["locations.js"]
  }],
  "background": { "service_worker": "worker.js" },
  "host_permissions": ["https://api.example/*"],
  "web_accessible_resources": [{
    "resources": ["game/index.html"],
    "matches": ["https://app.example/*"]
  }],
  "content_security_policy": {
    "extension_pages": "script-src 'self' 'wasm-unsafe-eval'; object-src 'self'"
  }
}
```

Bundle the SDK into the content script. The [client](../v2/site-import/client.mjs) and [validator](../assets/js/site/opening.js) are shared with the mock and game. Call this function from the added button. The game URL is fixed by the plugin. `container` is the element inside your dialog.

```js
import { mountSite, validateSnapshot } from './sdk/index.mjs'

let mounted
function play(container, id) {
  mounted?.close()
  const frame = document.createElement('iframe')
  frame.title = 'Kilowatt Tycoon'
  frame.allowFullscreen = true
  frame.style.cssText = 'width:100%;height:85vh;border:0'
  container.replaceChildren(frame)
  const gameURL = chrome.runtime.getURL('game/index.html')
  mounted = mountSite(frame, gameURL, async () => {
    const result = await chrome.runtime.sendMessage({ type: 'read-site', id })
    if (!result?.site) throw Error('Could not read this location')
    try {
      validateSnapshot(result.site)
    } catch (error) {
      console.error(error.code, error.field)
      throw error
    }
    return result.site
  }, event => {
    if (event.type === 'kwt:started') {
      console.info(event.layout, event.cabinets, event.occupied_bays, event.restored_sessions)
      for (const item of event.positions) {
        if (item.fault) console.info(item.uid, item.fault.type, item.fault.game_lead)
      }
    }
    if (event.type === 'kwt:error') console.error(event.code, event.field)
  })
}

function closeGame() {
  mounted?.close()
  mounted = undefined
}
```

Implement `read-site` in the extension service worker.

* Validate the sender, top-level frame, allowed app origin, tenant and location. Take only a location ID from the page. Build the allowed API paths in the worker and enforce access through the existing API.
* Use a read-only credential for the intended API account. [Limit host permissions](https://developer.chrome.com/docs/extensions/develop/concepts/network-requests) to the required origins. Keep separate credentials in the worker or a trusted backend. If using [session-scoped extension storage](https://developer.chrome.com/docs/extensions/reference/api/storage#property-session), add the `storage` permission. Never persist site snapshots. Keep dev, prod and prod EU origins, tenant bindings and credentials separate. Do not bundle a shared production secret or pass credentials through the page.
* Fetch the location and all active sessions for that location. Join the current OCPP measurement only when the transaction is known. Strip customer details, VINs, RFID tokens, payment data, private notes, credentials and unrelated fields before replying. Assign temporary session IDs if needed. Use the [example snapshot and meter rules](CSMS_INTEGRATION.md#2-start-with-someone-charging). Send plain objects for `meters` or `measurements`, `vehicles`, `limits_kw` and [`faults`](CSMS_INTEGRATION.md#show-a-station-or-connector-fault).
* Reply with `{ site }`, or a generic failure without the API response body. For asynchronous `sendResponse`, [keep the message channel open](https://developer.chrome.com/docs/extensions/develop/concepts/messaging) by returning `true`. Give the worker a timeout shorter than the game's 30-second handshake.

Use [v1 of the contract](../v2/site-import/contract/v1/snapshot.schema.json) with the supplied helper. `validateSnapshot` throws an error with `code` and `field` or returns planned counts and early warnings. Send the original sanitized snapshot. A local callback failure gets a generic `SOURCE_UNAVAILABLE` in the iframe. Handle specific validation details in the plugin. When the game receives a snapshot, it repeats validation and reports its own errors.

The helper handles the [iframe messages](BROWSER_VIEWER.md#browser-handoff). It checks the game origin and the source window. The receiving game checks the parent's origin and window. The iframe has no access to the API credential. The host and the selected game deployment must be trusted to handle the displayed data. If the SaaS [restricts frames](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/frame-src), use the [local adapter](VIEWER_LOCAL.md) without changing browser security settings.

## Refresh, close and retry

Each iframe load requests one fresh snapshot. **Restart from latest** remounts the selected location. On close or SPA navigation call `closeGame()`. The helper ignores late results after close. To reopen after a full SaaS page reload, the plugin can retain the selected location ID for that tab and revalidate the operator's access. Leave credentials and snapshots out of the URL. A running game accepts no further changes from the source and sends no write commands back.

## Acceptance checks

1. Start the [mock list](VIEWER_LOCAL.md#try-the-mock-first). Open Lakeshore Depot with traffic Off. Check for 20 cabinets, 19 occupied bays and one hero. DC-01 starts at 85 kW with a 120 kW limit on a 350 kW cabinet.
2. Pick a different row. Check that exactly one game remains. Restart and verify a new API read. A change in the first site must never update the second.
3. Give an empty depot an explicit `fleet-depot` layout. Add a bus and refresh. Verify that the map stays fixed and the selected cabinet gains a vehicle.
4. Try a read failure, an unknown layout and an oversized fixed map. Show an actionable retry or map choice. No previous site's data should be displayed under another site's name.
5. Check that the API receives only authorized reads. Change game traffic or switch off a breaker. Verify no write, remote stop or reset reaches the CSMS.
6. Open [Riverside](http://127.0.0.1:8794/?site=service&traffic=off). Confirm `faulted_cabinets` is 2 and DC-81 reports connector `2`, lead `B` and source `supplied`. Test the [stuck-connector fixture](../v2/site-import/contract/v1/fixtures/valid-faults.json) for a trapped vehicle.
