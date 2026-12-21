# Embedding API

**To connect the game, create one Company per network.** It owns the stations, clock, gameplay and ledger. Each browser tab gets an individual grant and a view of that company. An application that only needs a physical simulation can use a lower layer.

| What the application needs | Public entry point | Working example |
| --- | --- | --- |
| One headless station | `kwt_engine::headless::Station` with the `northstar` feature | [Run a shift](../crates/kwt-engine/examples/station.rs) |
| Multiple stations, commands and event history | `kwt_server::Network` | [Change a limit and restore](../crates/kwt-server/examples/multi_site.rs) |
| Playable company in Rust | `kwt_company::Company` and `kwt_company::player::PlayerSessions` | [Native browser host](CONNECTED_PLAY.md#connect-to-a-native-rust-company) |
| Playable company in Node | `Host.live` and `serve` from `@kwt/host/node` | [Attach an existing company](PROTOCOL_INTEGRATION.md#attach-the-game-to-an-existing-company) |
| An existing backend with its own runtime | `serve` and `PlayerHost` from `@kwt/host/serve` | [Async transport](PROTOCOL_INTEGRATION.md#serve-the-page-with-a-different-backend) |
| Worker or another Wasm runtime | `initSync` and `createCompany` from `@kwt/host` | [Initialize the guest](PROTOCOL_INTEGRATION.md#start-a-company) |
| Charging management and roaming | `kwt_ocpp::Station` and `kwt_ocpi::Cpo` in Rust, `createStation` and `createCpo` in Wasm | [Rust](../examples/protocol_host.rs) · [Node](../examples/connected/protocol-host.mjs) · [Supported operations](PROTOCOL_SUPPORT.md) |

## Start the regular browser game from Node

After [web setup](../README.md#wasm), run `make web`. From the checkout root install the private archive in a separate application directory.

```sh
npm install --prefix ./target/embed --offline --ignore-scripts --no-audit --no-fund ./target/kwt-host.tar.gz
```

Save this as `target/embed/main.mjs` and run `node target/embed/main.mjs` from the checkout root.

```js
import { Host, Layout, serve, TrafficProfile } from '@kwt/host/node'

const host = Host.live({
  networkId: 'my-network',
  sites: [
    { site: 23, layout: Layout.Express, seed: 42, traffic_profile: TrafficProfile.Accelerated },
    { site: 41, layout: Layout.Edison, seed: 37, traffic_profile: TrafficProfile.Accelerated },
  ],
})
const server = await serve('./target/kwt-game-web', { host })
const timer = setInterval(() => host.wake(Date.now()), 100)
console.log('http://127.0.0.1:' + server.address().port + '/?network')
process.once('SIGINT', () => server.close())
server.once('close', () => {
  clearInterval(timer)
  host.company.free()
})
```

Open the printed link twice. The first tab controls the company. The second can inspect any site and request control. If your application already advances the company, omit the timer. This loopback example admits local users and keeps state in memory. Supply authentication and durable storage for deployment.

## Named values and message contracts

Import named values from the same entry point as the functions. Each frozen object also supplies its TypeScript type. A host that only needs the vocabulary can import `@kwt/host/contract` without initializing Wasm or Node. Keep network IDs, visit IDs, configuration values, URLs and display text in application data.

| Choice | Rust | JavaScript and TypeScript | Wire value |
| --- | --- | --- | --- |
| Site layout | `Layout::Express` | `Layout.Express` | `"Express"` |
| Demand | `TrafficProfile::Accelerated` | `TrafficProfile.Accelerated` | `"accelerated"` |
| Request control | `ControlRequest::Request` | `ControlRequest.Request` | `"request"` |
| Await physical completion | `CommandStatus::Pending` | `CommandStatus.Pending` | `"pending"` |
| OCPP subprotocol | `kwt_ocpp::Version::V201` | `OcppVersion.V201` | `"ocpp2.0.1"` |
| Station boot | `kwt_ocpp::v201::Action::BootNotification` | `OcppAction.BootNotification` | `"BootNotification"` |
| OCPI inventory | `kwt_ocpi::module::LOCATIONS` | `OcpiModule.Locations` | `"locations"` |
| Session stop | `kwt_ocpi::CommandKind::StopSession` | `OcpiCommand.StopSession` | `"STOP_SESSION"` |
| OCPI success | `kwt_ocpi::status::SUCCESS` | `OcpiStatus.Success` | `1000` |

The [JSON Schema](embedding.schema.json) ships as `@kwt/host/schema.json`. Its root is `PollRequest`. Reuse `#/definitions/SiteConfig`, `#/definitions/GameCommand`, `#/definitions/Operation` and `#/definitions/PollResponse` for other messages. The `x-kwt` extension lists the interface, tick rate, batch limit, OCPP actions per version and OCPI endpoints. The schema describes message structure. Rust checks live ownership, installation revisions, increasing request IDs and physical constraints at execution time.

A site needs `site` and `layout`. Omit `arrivals_until` for continuous traffic. Use `TrafficProfile.Realistic` or `TrafficProfile.Accelerated` for presets, or a structured `{ custom: { arrivals_per_day: 120 } }` value. The object API rejects non-finite values and unsafe integers before converting to JSON. A deliberate `kw: null` clears a limit.

## Control charger power

A trusted host can use the same installation IDs as the game and OCPP adapters. `setBreaker` and `setMainBreaker` take a live Company and return the command outcome. Use the ID from `readEquipment(company)` for the selected installation.

```js
import {
  CommandStatus, operate, OperationKind, readEquipment, ResetMode, setBreaker, setMainBreaker,
} from '@kwt/host/node'

const { id: charger } = readEquipment(company)[0]
if (setBreaker(company, charger, true).status !== CommandStatus.Applied) throw new Error('Breaker refused')
setMainBreaker(company, charger.location, false)

export const cycle = (company, charger) =>
  operate(company, { kind: OperationKind.PowerCycle, charger, mode: ResetMode.Immediate })
```

Pass `true` to open and `false` to close. Closing the main leaves open branches off. An open handle blocks automatic restart. Check the outcome against `CommandStatus` and follow the [physical transitions](NETWORK_INTERFACE.md#consume-a-consistent-stream). Connected players use `PlayerInputKind.Breaker` or `PlayerInputKind.MainBreaker` with their current control grant. Only a trusted host can request a timed cycle.

The SDK exports `RESTART_TICKS`, `OCPP_MAX_STACK_LEVEL` and `OCPP_MAX_PROFILES` from the same contract. See [power and the socket](PROTOCOL_INTEGRATION.md#power-and-the-socket) for what the host does with the OCPP connection, and [power loss and resets](PROTOCOL_INTEGRATION.md#power-loss-and-resets) for resets and dynamic load management.

## Campaign locations and installed layouts

A **location** identifies the authored property. A **layout** selects installed equipment and power settings. The host assigns each instance a numeric `site` ID. Two sites can use the same layout. `OcpiModule.Locations` is the name of the OCPI endpoint that lists live locations.

Import `CampaignLocation` and `LOCATION_INFO` from `@kwt/host/contract`, `@kwt/host` or `@kwt/host/node`. A picker can list every property without starting Wasm.

```js
import { CampaignLocation, LOCATION_INFO } from '@kwt/host/contract'

const property = LOCATION_INFO[CampaignLocation.QuickChargeExpress]
console.log(property.name, property.layouts) // QuickCharge Express, ['Express', 'Edison']

const options = Object.values(CampaignLocation).map(id => ({
  id, label: LOCATION_INFO[id].name, disabled: LOCATION_INFO[id].layouts.length === 0,
}))
```

| `CampaignLocation` member | Available `Layout` presets |
| --- | --- |
| `FirstStreetStation` | `FirstStreet`, `EightBay` |
| `QuickChargeExpress` | `Express`, `Edison` |
| `CentralFleetPlaza`, `ScooterAlley`, `BreakwaterMarina`, `DirtworksDepot`, `FrostpeakResort`, `CanalStreet` | Campaign only. Each has an empty `layouts` list. |

The presets install this equipment ([`Layout::load`](../crates/kwt-engine/src/headless/layout.rs)):

| `Layout` | Chargers | Grid limit |
| --- | --- | --- |
| `Express` | 2 × 150 kW DC | 500 kVA |
| `Edison` | 2 × 150 kW DC, one with mixed connectors and one NACS | 180 kVA |
| `FirstStreet` | 3 × Level 2 AC, one NACS | 60 kVA |
| `EightBay` | 8 × 50 kW DC | 500 kVA |

A site is configured, not imported. There is no field for a site name, charger list or current sessions, and sites can't be added after the Company is created. A player in control can build, sell and upgrade equipment within the existing parking bays.

For example, `{ site: 23, layout: Layout.Edison }` and `{ site: 41, layout: Layout.Express }` run two instances of QuickCharge Express with different equipment. In Rust, use `kwt_server::{CampaignLocation, Layout}` or the same exports through `kwt_company::server`. Iterate `CampaignLocation::ALL`, use `location.name()` and `location.layouts()` to populate a picker, and call `Layout::Edison.location()` to look up its property.

## Attach charging protocols in Node

This standalone TypeScript example configures the current cabinets, sets a ceiling before the first tick and reads the OCPI inventory. `ProtocolGroup.attach` creates one station per installed cabinet and one CPO. For an eMSP alone, omit `ocpp` and supply `ocpi.emsp` with its country and party ID. To let the eMSP decide admission alongside OCPP, choose `admission: 'ocpi'` and use supervised sites. See [Connect an eMSP](PROTOCOL_INTEGRATION.md#connect-an-emsp) for token import, remote starts and driver preferences. The embedding application connects peers and drives the [clock and protocol loop](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run).

```ts
import {
  CommandStatus, createCompany, Layout, OcpiModule, readOcpiPage,
  OcppVersion, operate, OperationKind, ProtocolGroup, readEquipment, type SiteConfig,
} from '@kwt/host/node'

const sites: SiteConfig[] = [{ site: 1, layout: Layout.Express }]
const company = createCompany({ networkId: 'depot', sites })
const group = ProtocolGroup.attach(company, {
  ocpp: OcppVersion.V201,
  ocpi: { network_code: 'DEP', emsp: { country_code: 'DE', party_id: 'ABC' } },
})
try {
  const [cabinet] = readEquipment(company)
  if (!cabinet) throw new Error('No installed cabinet')
  const limit = operate(company, { kind: OperationKind.Limit, charger: cabinet.id, kw: 17.25 })
  if (limit.status !== CommandStatus.Applied) throw new Error(limit.reason ?? limit.status)
  group.sync()
  const { items } = readOcpiPage(group.cpo, OcpiModule.Locations)
  console.log(items.map(location => location.id))
} finally {
  group.free()
}
```

`operate` is a trusted operator entry point. A player's `host.poll` uses the grant and accepts only a `GameCommand` or `ControlRequest`. A decision can be applied, pending or rejected. For a pending operation, wait for the relevant physical event. A rejection carries a reason for display. Branch on `CommandStatus`, since the wording can change.

To add the game to the same simulation, pass `new Host(group.company)` to `serve`. On successful attachment the group owns the company and adapters. Free the group once after shutting down clients and timers. If attachment throws, the caller still owns the company. For different OCPP versions on one network, use `createStation` for each cabinet and pass the stations and `createCpo(company)` to the group constructor. Reconcile the station list after installation changes.

## Embed directly in Rust

Use `kwt-company` with its default features. This development revision is available from Git. Keep the libraries, host and game on the [same revision](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades). Use a tested release tag when one is available.

```toml
[dependencies]
kwt-company = { git = "https://github.com/kwtycoon/kilowatt-tycoon", rev = "0a894e672249c1718f0c0cc51be2c1265442d714" }
```

This deterministic example joins one authenticated connection and advances one second. A live server supplies Unix milliseconds and schedules the steps independently of requests.

```rust
use kwt_company::{
    Company,
    player::{PlayerSessions, PollRequest},
    server::{CampaignLocation, Config, HZ, Layout, NetworkId},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = 1_800_000_000_000;
    let layout = Layout::Express;
    assert_eq!(layout.location(), CampaignLocation::QuickChargeExpress);
    let sites = vec![Config::accelerated(23, layout)];
    let mut company = Company::live(NetworkId::new("my-network")?, start, sites)?;
    let mut players = PlayerSessions::new(&company);
    let token = "test-connection"; // Issue a unique token for each authenticated tab.
    players.join(token, start)?;
    let opening = players.poll(&mut company, token, start, PollRequest::default())?;
    assert!(opening.control.yours);

    let view = PollRequest {
        tick: Some(company.tick()),
        cursor: Some(company.network().event_cursor()),
        batch: None,
    };
    let now = start + 1_000;
    for _ in 0..company.ticks_due(now).min(HZ) {
        company.step();
    }
    let update = players.poll(&mut company, token, now, view)?;
    assert_eq!(update.resync, Some(false));
    assert_eq!(company.tick(), HZ);
    players.leave(token);
    Ok(())
}
```

## Connect your own transport

Check `networkCompatibility()` against `Company::compatibility()` or the corresponding fields in `release_manifest()` before granting access. The built-in policy assumes all connections can see all sites and are eligible for control. Use a [custom handler](CONNECTED_PLAY.md#handle-a-batch-in-rust) for narrower permissions.

| Operation | Rust | Node |
| --- | --- | --- |
| Join a tab | `players.join(token, now_ms)?` | `host.join(now)` returns a token |
| Get the first frame | `players.poll(&mut company, token, now_ms, PollRequest::default())?` | `host.poll(token, now, {})` |
| Read updates and submit input | `players.poll(&mut company, token, now_ms, request)?` | `host.poll(token, now, { tick, cursor, batch })` |
| Disconnect | `players.leave(token)` | `host.leave(token)` |
| Save without adapters | Store `company.checkpoint()?` and `players.checkpoint(&company)?` together | `host.checkpoint()` |
| Resume | `Company::restore` then `PlayerSessions::restore` | `Host.restore(record)` |

Send the last displayed tick and event cursor plus the decoded result of `networkTakeIntents()`. Apply any `snapshot` and `resync` flag with `networkSnapshot`, the grant with `networkControl` and each private reply with `networkOutcome`. A pending command requires an observed physical result. Retry lost responses with the same connection, request numbers, revision and intents. The [page script](../examples/connected/connect.js) demonstrates this loop.

For OCPP and OCPI, attach adapters to **the same company**. Route only authenticated peer messages to them. Synchronize after stepping, keep each charger's OCPP socket open [only while it is reachable](PROTOCOL_INTEGRATION.md#lost-radio-links), check each requested action and store all records atomically. In Node use `group.checkpoint(host.playerState())` and [restore the group](PROTOCOL_INTEGRATION.md#save-and-resume). Keep the adapters, credentials, player tokens and saved group private. Only the public game files and page script belong on the browser origin.
