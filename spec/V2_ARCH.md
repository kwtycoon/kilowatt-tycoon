# How the v2 pieces fit together

Kilowatt Tycoon v2 is one game that can run in three ways, plus a set of simulation libraries you can run without the game. This guide explains which piece to use, how to get a charging site into the game, how to run a live simulation that speaks real charging protocols, and which contracts hold the pieces together.

It describes the code at `ca44fbd` (2026-12-20). The guides it links to have the full detail. For the game's internals, read [ARCHITECTURE.md](ARCHITECTURE.md).

## Start here

**Every running world has exactly one owner**: the program that advances its clock and decides what happens. Everything else either starts a world, watches one or sends it requests. Most integration choices come down to who owns the world.

| I want to | Use | Who owns the world | How long it lives |
| --- | --- | --- | --- |
| Play the game | [Solo game](#solo-game) | The game | Saved on the device |
| Open one of my real sites in the game | [Site handoff](#push-a-charging-site-into-the-game) | The game, after a one-time copy | Until the tab closes |
| Run a live network that people can watch and operate | [Connected game](#connected-game) with a Company | Your host program | As long as you keep its checkpoints |
| Connect a live simulation to a real charging backend | [Company with protocol adapters](#run-a-living-simulation-on-real-protocols) | Your host program | As long as you keep its checkpoints |
| Connect a CSMS, a roaming partner or a utility | [Live network host](#quickest-route-the-live-network-host) | The host | Saved in its state folder |
| Simulate without graphics | [Rust libraries](#simulation-libraries) or the `kwt-server` command | Your program | Up to you |

**The main gap today:** the site handoff and the live simulation do not meet. You can open a real site in a temporary solo game, and you can run a live network on real protocols, but you cannot push a real site into a running live network. See [Joining the two](#joining-the-two-a-real-site-in-a-living-simulation).

### Terms

| Term | Meaning here |
| --- | --- |
| **Company** | The complete shared game world: one or more sites, money, staff, prices and one clock. A Rust type, also compiled to WebAssembly (Wasm). |
| **Network** | The sites and their clock, without the game's money and progression. A Company contains one. |
| **Host** | Your program. It owns a Company, advances it and handles connections, sign-in and storage. |
| **CSMS** | Charging station management system. The backend that chargers connect to, over OCPP. |
| **CPO / eMSP** | The company running the chargers, and the company whose app or card the driver uses. They talk over OCPI. |
| **VTN / VEN** | The utility-side server and the site-side client in OpenADR. |

## The components

```mermaid
flowchart TB
    subgraph clients["Game clients (one codebase)"]
        Solo["Solo game<br/>native or browser"]
        Import["Imported site<br/>browser"]
        Connected["Connected game<br/>browser, ?network"]
    end

    subgraph host["Your host program"]
        Sessions["Player sessions<br/>who may control"]
        Company["kwt-company<br/>Company"]
        OCPP["kwt-ocpp<br/>one Station per cabinet"]
        OCPI["kwt-ocpi<br/>one Cpo per network"]
    end

    Source["Your site data<br/>CSMS, API or extension"] -->|"snapshot v1, once"| Import
    Connected <-->|"interface 10"| Sessions
    Sessions --> Company
    Company -->|events| OCPP
    Company -->|events| OCPI
    OCPP -->|requested operations| Company
    OCPI -->|requested operations| Company
    OCPP <-->|"OCPP 1.6J or 2.0.1"| CSMS["CSMS"]
    OCPI <-->|"OCPI 2.3.0"| EMSP["eMSP"]
    Company --> Server["kwt-server<br/>Network"] --> Engine["kwt-engine<br/>one station world per site"]
    Solo --> Engine
    Import --> Engine
    Company -->|events| ADR["kwt-openadr"]
    ADR -->|import limits| Company
    ADR <-->|"OpenADR 3.1"| VTN["Utility"]
```

Your host carries the messages on the CSMS, eMSP and utility arrows. The adapters build and interpret those messages but never open a connection.

### Simulation libraries

Each layer contains the one below it. **Own one layer and advance only that one.**

| Library | What it adds | Own this layer when |
| --- | --- | --- |
| [`kwt-engine`](../crates/kwt-engine/src/lib.rs) · `headless::Station` | Physics for one site: traffic, queues, connectors, power, meters and repairs | You need a single-site experiment with no IDs, commands or event history |
| [`kwt-server`](../crates/kwt-server/src/lib.rs) · `Network` | Many sites on one clock, permanent IDs, checked commands, an event journal and checkpoints | You need a station or protocol simulation that nobody will open in the game |
| [`kwt-company`](../crates/kwt-company/src/lib.rs) · `Company` | Money, construction, upgrades, pricing, a hero per site and player commands | **Anyone might attach the game.** The game rejects Network-only data |

[`kwt-ocpp`](../crates/kwt-ocpp/src/lib.rs) and [`kwt-ocpi`](../crates/kwt-ocpi/src/lib.rs) sit beside these and depend only on `kwt-server`. They work with either a Network or a Company.

[`kwt-openadr`](../crates/kwt-openadr/src/lib.rs) is a third adapter in the same place. It speaks OpenADR 3.1. Its [`Ven`](../crates/kwt-openadr/src/ven.rs) registers sites with a VTN, turns `IMPORT_CAPACITY_LIMIT` events into the utility import limit and reports the measured import. Your program sends the HTTP requests. It is a Rust library only and isn't in the `@kwt/host` package yet. Its [`publish`](../crates/kwt-openadr/src/publish.rs) module writes the solo game's energy messages.

The solo game uses the same engine rules and company data types, but runs them inside its own world. It has no Company or Network at runtime.

### Packages you deploy

`make web` builds a matched pair. Keep the two together, because the host refuses a game built from a different contract.

| Output | Contents | Where it goes |
| --- | --- | --- |
| `target/kwt-game-web.tar.gz` | The browser game, for solo, imported and connected play | Your public web server |
| `target/kwt-host.tar.gz` | `@kwt/host`: Company, OCPP and OCPI compiled to Wasm, with Node helpers and examples | Your private server. Never put it in the game's web root |
| `target/kwt-web-release.json` | Versions and checksums for the pair | Keep it with both archives |

`@kwt/host` is not on npm. Install it from the archive. CI also attaches a tested pair to each non-pull-request run for 14 days.

### The v2 site

When every check has passed on a push to `v2`, the last job in [CI](../.github/workflows/ci.yml) publishes that build to [v2.kwtycoon.com](https://v2.kwtycoon.com) and [v2.kilowatttycoon.com](https://v2.kilowatttycoon.com). The site is solo play only, with no host behind it.

One Cloudflare Worker, described in [`wrangler.jsonc`](../tools/cloudflare/wrangler.jsonc), holds everything:

| Part | Served from |
| --- | --- |
| The game | Static assets, up to 25 MiB a file. The [Worker](../tools/cloudflare/worker.mjs) answers for a larger file from its compressed copy |
| `/api/leaderboard` | A [SQLite Durable Object](../tools/cloudflare/leaderboard.mjs), shared by both addresses |

The job runs the Worker with the tested files on the CI machine first, deploys with Wrangler, and then compares what both addresses serve with those files. A newer push cancels the run before it, so only the last of a quick series goes live.

- **Undo a release:** in Cloudflare, open the `kwtycoon` Worker, then Deployments and Rollback. This doesn't work across a change of save format, because an older game refuses newer saves.
- **Remove a score:** open the Durable Object named `v2` in Data Studio and delete the row.
- **Add an address:** add a custom domain to the Worker in Cloudflare, and list it in the job's last step.
- **Access:** CI needs the secrets `CF_ACCOUNT_ID` and `CF_API_TOKEN`. The token needs only the Workers Editor role on the `kwtycoon` Worker.

Saves belong to the address they were made on, so a company started on one address isn't on the others. `?quality=full` shows the usual mallard, because the full one is over 25 MiB even when compressed.

The deployed page names its leaderboard in `data-leaderboard`. Any other copy of the build has none and never posts scores. A native build can set `KWT_LEADERBOARD_URL`.

## The game clients

There is one game program. At startup it picks an owner and cannot change it later.

| Mode | Start it with | Owner | Saves |
| --- | --- | --- | --- |
| Solo, native | `cargo v2` (or `cargo run -- --2d`) | The game | Yes |
| Solo, browser | `#play`, or `?view=2d#play` | The game | Yes, in the browser |
| Imported site | Browser only: `#embed=<host origin>` or `#site=<JSON>` | The game | No |
| Connected, browser | `?network`, on a page with a connection script | Your host | On the host |
| Connected demo, native | `cargo v2-dev --network-demo` | A Company in the same process | No |

If a URL has both `?network` and a site handoff, `?network` wins and the site is ignored.

### Solo game

The solo game runs everything locally. Press **F6** to switch between 3D and 2D.

**Its protocol traffic is for viewing, not control.** The chargers run the same `kwt-ocpp` and `kwt-ocpi` adapters as a connected game. The game plays the other side of every exchange:

- **OCPP 1.6J** appears in the **F2** panel. Native builds also write it to `ocpp_datastream/`. Set `OCPP_ENDPOINT=ws://…`, or add `?ocpp_endpoint=ws://…` in the browser, to stream a copy to your own listener. Anything the listener sends back is ignored.
- **OCPI 2.3.0 and OpenADR 3.1** are generated for the F2 panel only.

A CSMS therefore cannot control a solo game. Use a [Company](#run-a-living-simulation-on-real-protocols) for that.

### Connected game

With `?network`, the browser game becomes a display and controller for a Company running in your host. It runs no simulation, saves or solo protocol feeds of its own.

The game itself never opens a connection. A script on the page passes data between the game and your host using [eight functions](CONNECTED_PLAY.md#page-integration). The repository's [example script](../examples/connected/connect.js) polls over HTTP about ten times a second. You can replace it with your own transport.

What to expect:

- **One controller.** The first tab controls the whole company. Other tabs watch and can request control. The limit is 16 tabs, and idle tabs expire after two minutes.
- **Everyone sees every site.** Per-site permissions need your own host policy.
- **Four site layouts.** `Express`, `Edison`, `FirstStreet` and `EightBay`, with two to eight chargers each.
- **3D only,** with no pause or speed control, because the host owns the clock.
- **Some solo features are missing.** These include renting properties, hands-on workshop jobs, theft and security. See the [v2.0 scope](V2_RELEASE_PLAN.md#connected-scope-for-v20).

Desktop builds cannot join a remote company. `--network-demo` is a local demonstration only.

### Embedded: two different things

"Embedding" can mean either of these. They share no messages or code path.

| | Embed the **game** to show a site | Embed the **simulation** in your backend |
| --- | --- | --- |
| What you include | An iframe pointing at the game | `@kwt/host` in Node or a Wasm worker, or `kwt-company` in Rust |
| Who simulates | The browser | Your backend |
| Data flow | One snapshot in, one result out | Continuous, both ways |
| Helper | [`mountSite`](../v2/site-import/client.mjs) | [`Host`, `serve`, `ProtocolGroup`](EMBEDDING.md) |
| Guide | [CSMS_INTEGRATION.md](CSMS_INTEGRATION.md) | [EMBEDDING.md](EMBEDDING.md) |

Connected play has no ready-made iframe interface. The connection script must run in the same page as the game.

## Push a charging site into the game

There are four routes. Only the first two carry your real site data.

| Route | Best for | Real equipment and sessions | Live afterwards |
| --- | --- | --- | --- |
| [1. Site handoff](#route-1-hand-over-a-snapshot) | A **Play** button in your own app | Yes | No |
| [2. Extension or local viewer](#route-2-extension-or-local-viewer) | Apps you can't change, demos and private APIs | Yes | No |
| [3. Company site preset](#route-3-choose-a-company-preset) | Live networks and protocol work | No, one of four presets | Yes |
| [4. New map](#route-4-draw-a-new-map) | Permanent game content | Layout only, drawn by hand | Depends on the mode |

### Route 1: hand over a snapshot

Your page opens the game in an iframe and answers one request with the site's current state.

```mermaid
sequenceDiagram
    participant H as Your page
    participant G as Game iframe
    H->>G: Load game URL with #embed=your origin
    G->>H: kwt:ready (request_id)
    H->>G: kwt:open (site snapshot)
    G->>H: kwt:accepted (layout, cabinets)
    Note over G: Loads the engine and builds the site
    G->>H: kwt:started (positions, warnings)
    Note over H,G: Or kwt:error (code, field). Nothing follows either one.
```

Copy [`client.mjs`](../v2/site-import/client.mjs) into your app:

```js
import { mountSite } from './client.mjs'

const frame = document.createElement('iframe')
document.querySelector('#game').replaceChildren(frame)

const game = mountSite(frame, 'https://your-game.example/', async () => ({
  contract_version: 1,
  traffic: 'low',
  location: {
    country_code: 'CA', party_id: 'ABC', id: '123', name: 'North Depot',
    evses: [{
      uid: 'DC-01', status: 'CHARGING',
      connectors: [{ id: '1', standard: 'IEC_62196_T1_COMBO', power_type: 'DC', max_electric_power: 350000 }],
    }],
  },
  sessions: [{
    country_code: 'CA', party_id: 'ABC', id: 's1', location_id: '123',
    evse_uid: 'DC-01', connector_id: '1', status: 'ACTIVE', kwh: 12,
  }],
  measurements: { s1: { power_kw: 85, measured_at: new Date().toISOString(), source: 'instantaneous' } },
  limits_kw: { 'DC-01': 120 },
}), event => {
  if (event.type === 'kwt:started') console.log(event.positions, event.warnings)
  if (event.type === 'kwt:error') console.error(event.code, event.field)
})
// game.close() removes the game. Mount it again for fresh data.
```

`location` follows the OCPI 2.3.0 Location object. A bare Location with nothing else also works.

**Watch the units.** Connector ratings are in **watts**. Limits and readings are in **kW**. Session energy and battery size are in **kWh**.

**What the game decides.** It picks one of eight maps, unless you set `layout`. First Street, QuickCharge, Fleet Plaza and Canal Street grow to fit your charger count, and are tested up to 33. The other four have fixed limits: Scooter Alley 36, Marina 12, Frostpeak 10 and Dirtworks 6. Unfamiliar plug types are drawn as the closest model and reported as a warning.

**What to plan for:**

- **It is a one-time copy.** Later changes in your system don't reach the game, and nothing the player does comes back. To refresh, mount it again.
- **It is never saved.** Reloading starts again from a new snapshot.
- **Add your own timeout.** If a browser policy blocks the iframe, `mountSite` reports nothing.
- **Check data before sending it** with `validateSnapshot` from [`v2/site-import/index.mjs`](../v2/site-import/index.mjs). It returns the chosen layout and warnings, or throws an error with a `code` and `field`.

The [snapshot guide](CSMS_INTEGRATION.md) covers faults, meters and vehicles. The [viewer reference](BROWSER_VIEWER.md) covers messages and layouts.

### Route 2: extension or local viewer

Both use the same snapshot as route 1.

- **Chrome extension:** packages the whole game for offline use and adds the button to a site you already use. See [BROWSER_PLUGIN.md](BROWSER_PLUGIN.md).
- **Local viewer:** lists your sites on your own machine, using a small read-only module you write for your API. See [VIEWER_LOCAL.md](VIEWER_LOCAL.md).

Try it with sample data:

```sh
npm ci --prefix v2
npm --prefix v2 run viewer:mock    # open http://127.0.0.1:8794/
```

### Route 3: choose a Company preset

A Company site is configured, not imported. You choose a layout and its behaviour:

```js
{ site: 23, layout: Layout.Express, seed: 42, supervised: true, traffic_profile: TrafficProfile.Accelerated }
```

| Layout | Map | Chargers | Grid limit |
| --- | --- | --- | --- |
| `Express` | QuickCharge Express | 2 × 150 kW DC | 500 kVA |
| `Edison` | QuickCharge Express | 2 × 150 kW DC, one with mixed connectors and one NACS | 180 kVA |
| `FirstStreet` | First Street | 3 × Level 2 AC | 60 kVA |
| `EightBay` | First Street | 8 × 50 kW DC | 500 kVA |

A player in control can then build, sell and upgrade equipment within the existing parking bays. There is no field for a site name, charger list or current sessions, and sites can't be added after the Company is created.

### Route 4: draw a new map

Maps are drawn in Tiled and compiled into the game. They can't be uploaded.

- **For the solo campaign and site handoff:** draw the map, then register it in the Rust site tables and the handoff's layout list.
- **For connected play:** also add a `Layout` to the engine, with its transformer, chargers and traffic, and remove several places that assume only the two current maps. Then rebuild the host and game together, because the game checks that both have the same map.

[HOWTO.md](levels/HOWTO.md) covers drawing a map. Its code checklist is out of date and doesn't cover connected play. Start from [`site.rs`](../crates/kwt-engine/src/site.rs), [`multi_site.rs`](../crates/kwt-company/src/resources/multi_site.rs), [`layouts.json`](../assets/js/site/layouts.json) and [`layout.rs`](../crates/kwt-engine/src/headless/layout.rs).

## Run a living simulation on real protocols

A living simulation is a Company that keeps running in your host. Simulated drivers arrive and plug in, and real systems see and control the chargers as if they were physical.

| | [Live network host](#quickest-route-the-live-network-host) | [Company with adapters](#full-route-a-company-with-adapters) |
| --- | --- | --- |
| Connects to a real CSMS without extra code | **Yes** | No, you write the connection |
| OCPP | 1.6J and 2.0.1, [the same adapter](PROTOCOL_SUPPORT.md) | 1.6J and 2.0.1 |
| OCPI 2.3.0 | Read-only | Sessions, receipts, tariffs, commands and charging profiles |
| OpenADR 3.1.0 | Import limits and reports | Import limits and reports |
| Sites | Any number, from the four layouts | Any number, from the four layouts |
| Opens in the connected game | **Yes** | **Yes** |

The host is an example built from the same parts. Copy it when you need your own sign-in, storage or partner connection.

### Quickest route: the live network host

Install the [web build tools](../README.md#wasm) and register the chargers `SIM-1-1`, `SIM-1-2`, `SIM-2-1`, `SIM-2-2` and `SIM-2-3` at your CSMS. From the repository root, build the game and host together and start the network.

```sh
npm ci --prefix v2 && make web
export KWT_CSMS_URL=wss://csms.example/ocpp    # ws:// is allowed only on this machine
export KWT_CSMS_BEARER=…                       # optional, the only sign-in method supported
node target/kwt-host/examples/online.mjs target/kwt-game-web
```

Set `KWT_OCPI_TOKEN` for the OCPI endpoint, and `KWT_VTN_URL`, `KWT_VTN_TOKEN` and `KWT_PROGRAM_ID` for a utility server. See [its guide](../tools/network/README.md#run-a-live-network-on-your-own-servers).

### Full route: a Company with adapters

Each simulated cabinet becomes an OCPP station, and the whole network becomes one OCPI CPO. `ProtocolGroup` creates them and keeps them in step with the Company.

**The adapters never open a connection or change equipment themselves.** They turn simulation events into messages, and turn incoming messages into requested operations. Your host decides whether to allow each one.

```mermaid
sequenceDiagram
    participant D as Simulated driver
    participant C as Company
    participant A as OCPP station
    participant H as Your host
    participant S as CSMS
    D->>C: Plugs in
    C->>A: Event: authorization requested
    A->>H: Authorize, then start message
    H->>S: Sends over WebSocket
    S->>H: Accepted
    H->>A: Passes the reply in
    A->>H: Requested operation: authorize
    H->>C: Allowed, so run it
    C->>D: Power flows
    C->>A: Meter events
    A->>S: Meter messages, sent by the host
    S->>A: Charging limit, delivered by the host
    A->>H: Requested operation: constraint
    H->>C: Allowed, so run it
    Note over C: The lowest active limit wins
```

This is a minimal Node host for a CSMS on the same machine. It expects each charger at `/ocpp/OCPP-DEM-<site>-<serial>`.

```js
import { createCompany, Layout, ProtocolGroup, TICK_HZ, TrafficProfile } from '@kwt/host/node'

const version = 'ocpp2.0.1' // or 'ocpp1.6'
const company = createCompany({
  networkId: 'demo',
  sites: [{
    site: 1, layout: Layout.Edison, seed: 42,
    supervised: true, admission_timeout_ticks: 900, // the CSMS has 30 seconds to approve
    traffic_profile: TrafficProfile.Accelerated,
  }],
})
const group = ProtocolGroup.attach(company, { ocpp: version, ocpi: { network_code: 'DEM', push: false } })
const sockets = new Map()

function connect(station) {
  const { location, serial } = JSON.parse(station.identity()).charger
  const socket = new WebSocket(`ws://127.0.0.1:9000/ocpp/OCPP-DEM-${location}-${serial}`, version)
  const current = () => sockets.get(station) === socket
  sockets.set(station, socket)
  socket.onopen = () => {
    if (!current()) return
    station.connected()
    // Repeat a call that lost its answer with the last connection.
    const call = station.in_flight()
    if (call) socket.send(call)
    service()
  }
  socket.onmessage = ({ data }) => { if (current()) { station.receive(data); service() } }
  socket.onclose = () => { if (current()) disconnect(station) }
}

function disconnect(station) {
  const socket = sockets.get(station)
  sockets.delete(station)
  station.disconnected()
  socket.close()
}

function service() {
  for (let round = 0; round < 16; round++) {
    let work = 0
    group.sync()
    for (const endpoint of group.endpoints) {
      for (const request of group.take(endpoint)) {
        const allowed = true // replace with your own permission check
        if (request.outcome === undefined) group.execute(endpoint, request.id, allowed)
        group.complete(endpoint, request.id)
        work++
      }
    }
    for (const [station, socket] of sockets) {
      for (const text of station.take_outbound()) socket.send(text)
      // A charger without power or a radio link loses its connection.
      if (!station.reachable()) disconnect(station)
      // Firmware, certificates and similar requests are yours to answer.
      for (const text of station.take_host_requests()) {
        station.host_unavailable(JSON.parse(text)[1])
        work++
      }
    }
    if (!work) return
  }
}

// Opens the first connections, and replaces lost ones.
function open() {
  for (const station of group.stations) {
    if (station.reachable() && !sockets.has(station)) connect(station)
  }
}

open()
setInterval(open, 5000)
setInterval(() => {
  for (let n = TICK_HZ; n > 0 && company.ticks_due(Date.now()) > 0n; n--) {
    company.step(1)
    service()
  }
}, 33)
```

**You still need to write** sign-in and TLS, reply timeouts, error handling, a real permission check and [checkpoints](PROTOCOL_INTEGRATION.md#save-and-resume). For OCPI you also need an HTTPS server, the credentials exchange and a delivery loop with retries. The [interoperability tests](../tools/network/interop/README.md) contain working OCPP and OCPI connections to learn from. They are test code, tied to one machine and fixed tokens.

**Things that surprise people:**

- **A remote start can't create a car.** It approves a driver who is already plugged in and waiting, on a site with `supervised: true`.
- **Driver tokens are generated.** They look like `VID:<vehicle>`. Have the CSMS accept them, or choose the token with `bind_token`.
- **Attach the adapters before the first vehicle arrives,** or restore them from a checkpoint.
- **An unanswered message blocks that charger's next one.** There is no built-in timeout.
- **Chargers go offline.** A charger that [loses its radio link](RF.md#what-ocpp-sees) needs a new connection afterwards. It stores its transactions until then, so keep synchronizing it every tick.
- **Use live time with a real CSMS.** `createCompany` does this by default. A fixed `epoch` sends messages dated in the past or future.
- **"Accepted" isn't "done".** A command can be `applied`, `pending` or `rejected`. For `pending`, wait for the matching event.

**What has been tested.** The [M2 trace](../tools/network/interop/README.md#m2-trace) records passing runs against two independent open-source systems on one machine: EVerest's `ocpp-csms` for both OCPP versions, and `ocpi-kit` for OCPI. No commercial CSMS or eMSP has been recorded, and these runs aren't part of CI.

## Use the pieces together

### Let people watch and operate the protocol simulation

Give the game and the adapters the same Company. Players and the CSMS then act on the same chargers.

```js
import { Host, serve } from '@kwt/host/node'

const host = new Host(group.company)        // the group from the example above
const server = await serve('./game', { host }) // the unpacked kwt-game-web archive
console.log(`http://127.0.0.1:${server.address().port}/?network`)
```

Keep your existing timer. `serve` doesn't advance a company you pass in. It accepts connections only from the same machine, with no sign-in, so put your own service in front of it before you deploy.

When players and protocols disagree:

- **Limits:** the player, OCPP and OCPI each set their own limit, and the lowest applies.
- **Starts and stops:** every request names an exact visit or session. One that arrives too late is rejected.
- **Trust:** players can send only game commands, through `host.poll`. `company.operate` is for your own code. Never expose it to a browser.

### Joining the two: a real site in a living simulation

This isn't supported yet. The closest options today are:

1. **Show the real site as it is now:** use the [site handoff](#route-1-hand-over-a-snapshot). It is accurate, but not live.
2. **Run something similar, live:** choose the nearest [preset](#route-3-choose-a-company-preset), then use Build commands, limits and tariffs to approximate the site. It is live, but not your layout or name.
3. **Copy a live site into a solo game:** the [OCPI adapter](../v2/site-import/adapters/pilot.mjs) reads a site of the live network host, once per launch.

**A suggested way to close the gap** (a proposal, not planned work): let a Company site accept an equipment list as well as a preset. The site handoff already turns an OCPI Location into chargers and a map that grows to fit. That logic lives in the [game](../v2/live/preview/site/layout.rs), so it would need to move into `kwt-engine`, where both the host and the game could build the same site. The result would also need to be part of the layout check and the checkpoint. Mirroring live sessions from a real site would be a second, larger step, because today the simulation always decides what its vehicles do.

## The contracts

A contract here is any format that two separately built pieces must agree on. None of them negotiate: versions match or the connection, message or file is refused.

### Between your systems and the game

| Contract | Connects | Version | Defined in | If it doesn't match |
| --- | --- | --- | --- | --- |
| Site snapshot and messages | Your page and the game iframe | `contract_version` **1** | [`v2/site-import/contract/v1`](../v2/site-import/contract/v1/) | `kwt:error` with `UNSUPPORTED_VERSION` |
| Company interface: commands, results and snapshots | Host and connected game | **10** | [`company.rs`](../crates/kwt-company/src/company.rs), [`embedding.schema.json`](embedding.schema.json) | The example host answers HTTP 409, and the game refuses the snapshot |
| Map check | Host and connected game | A hash of each layout | [`layout.rs`](../crates/kwt-engine/src/headless/layout.rs) | Same as above |
| Page functions (`networkSnapshot` and seven others) | Page script and connected game | Covered by interface 10 | [`web.rs`](../v2/live/network/web.rs) | The function throws an error |
| `PlayerHost`: `compatibility`, `join`, `poll`, `leave` | The example web server and any backend | Covered by interface 10 | [`serve.d.mts`](../examples/connected/serve.d.mts) | `serve` refuses to start |
| Release pair | Game archive and host archive | `format` **1** | [`release.mjs`](../tools/network/release.mjs) | `make verify-release` fails |

The connected game's snapshot isn't described in the published JSON Schema. Pass it through unchanged rather than building your own.

### Between the simulation and protocols

| Contract | Connects | Version | Defined in |
| --- | --- | --- | --- |
| OCPP-J messages | Station adapter and CSMS | **1.6J** or **2.0.1**, chosen per station | [`kwt-ocpp`](../crates/kwt-ocpp/src/wire.rs), [support table](PROTOCOL_SUPPORT.md) |
| OCPI requests | CPO adapter and eMSP | **2.3.0** | [`kwt-ocpi`](../crates/kwt-ocpi/src/wire.rs), [support table](PROTOCOL_SUPPORT.md) |
| Requested operations and results | Adapters and your host | Covered by interface 10 | [`adapter.rs`](../crates/kwt-server/src/adapter.rs), [`command.rs`](../crates/kwt-server/src/command.rs) |
| Event journal | Network and anything following it | Latest 4,096 events, by cursor | [`events.rs`](../crates/kwt-server/src/events.rs) |
| Pump | `kwt-server pump` | **4** | [`pump.rs`](../crates/kwt-server/src/pump.rs) |

A busy network can fill the journal in seconds. If a reader falls too far behind, it must take a fresh snapshot. Adapters can't skip events, so sync them on every tick.

### Saved state

| Record | Version | Notes |
| --- | --- | --- |
| Company | **3** | Contains Network **8** and Station **5** |
| Player sessions | **1** | Contains private connection tokens |
| OCPP station | **3** | One per cabinet |
| OCPI CPO | **5** | One per network |
| Solo game save | **4** | A separate format. A host can't load it |

**There is no migration.** Each version loads only its own records, and a `ProtocolGroup` record loads only in the exact build that wrote it. Keep the old build if you need the old state. Save the Company, sessions and adapters together, from the same tick. A Company must run for at least one tick before it can be saved.

### Change a contract

1. **Company interface:** edit the Rust type. If old clients would break, raise `INTERFACE_VERSION`. Regenerate the schema with `KWT_WRITE_SCHEMA=1 cargo test --locked --features host-schema --test host_contract`, then rebuild with `make web`.
2. **Site snapshot:** edit the v1 schemas, then run `npm --prefix v2 run contract`. A breaking change needs a new version folder.
3. **Saved state:** raise that record's version constant. Existing saves will stop loading.

CI checks the generated schemas, both OCPP catalogues, the installed host package, restarts and the connected game. It **doesn't** run the independent protocol partners or the site handoff's own browser tests ([`game-3d.mjs`](../v2/site-import/tests/game-3d.mjs) and [`extension.mjs`](../v2/site-import/tests/extension.mjs)). Run those yourself after changing either area.

## What isn't there yet

| Missing | Status |
| --- | --- |
| Real site data in a running Company | Not planned |
| Ready-made CSMS or eMSP connection for a Company | Not planned. Example code exists in the tests |
| OpenADR in the `@kwt/host` package | [Deferred](V2_RELEASE_PLAN.md#deferred-work) (PROTO-007). Rust hosts can use [`kwt-openadr`](../crates/kwt-openadr/src/ven.rs) |
| OCPP 2.1 | Deferred (PROTO-006) |
| More than four layouts in connected play | Deferred (NET-008) |
| Desktop game joining a remote company, hosted multiplayer | Deferred (NET-009) |
| `@kwt/host` on npm, libraries on crates.io | Deferred (SDK-004) |

## Where to read more

| Topic | Guide |
| --- | --- |
| Choosing an embedding entry point | [EMBEDDING.md](EMBEDDING.md) |
| Company, clock, OCPP, OCPI and checkpoints | [PROTOCOL_INTEGRATION.md](PROTOCOL_INTEGRATION.md) |
| Connected game and page functions | [CONNECTED_PLAY.md](CONNECTED_PLAY.md) |
| IDs, commands and events | [NETWORK_INTERFACE.md](NETWORK_INTERFACE.md) |
| Supported OCPP actions and OCPI modules | [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md) |
| Site snapshot | [CSMS_INTEGRATION.md](CSMS_INTEGRATION.md), [BROWSER_VIEWER.md](BROWSER_VIEWER.md) |
| Live network host | [tools/network/README.md](../tools/network/README.md) |
| Release status | [V2_RELEASE_PLAN.md](V2_RELEASE_PLAN.md) |

Read these with care:

- [CSMS_INTEGRATION.md](CSMS_INTEGRATION.md) covers the one-time site handoff, not a live CSMS connection.
- [NETWORK_SIMULATOR.md](NETWORK_SIMULATOR.md), [SIMULATION_ENGINE.md](SIMULATION_ENGINE.md) and [CONTROL_AUTHORITIES.md](CONTROL_AUTHORITIES.md) mix current behaviour with earlier plans, mostly about the Python pilot that the live network host replaced.
- [ARCHITECTURE_REVIEW.md](ARCHITECTURE_REVIEW.md) is a dated review and quotes older interface numbers.
- [EMBEDDING.md](EMBEDDING.md) pins its Rust example to a commit that uses interface 5. Use the revision your game was built from.
