# Embedding API

**To connect the game, create one Company per network.** It owns the stations, clock, gameplay and ledger. Each browser tab gets an individual grant and a view of that company. An application that only needs a physical simulation can use a lower layer.

| What the application needs | Public entry point | Working example |
| --- | --- | --- |
| One headless station | `kwt_engine::headless::Station` with the `northstar` feature | [Run a shift](../crates/kwt-engine/examples/station.rs) |
| Multiple stations, commands and event history | `kwt_server::Network` | [Change a limit and restore](../crates/kwt-server/examples/multi_site.rs) |
| Playable company in Rust | `kwt_company::Company` and `kwt_company::player::PlayerSessions` | [Native browser host](CONNECTED_PLAY.md#connect-to-a-native-rust-company) |
| Playable company in Node | `GameCompany`, `Host` and `serve` from `@kwt/host/node` | [Attach an existing company](PROTOCOL_INTEGRATION.md#attach-the-game-to-an-existing-company) |
| An existing backend with its own runtime | `serve` and `PlayerHost` from `@kwt/host/serve` | [Async transport](PROTOCOL_INTEGRATION.md#serve-the-page-with-a-different-backend) |
| Worker or another Wasm runtime | `initSync` and `GameCompany` from `@kwt/host` | [Initialize the guest](PROTOCOL_INTEGRATION.md#start-a-company) |
| Charging management and roaming | `kwt_ocpp::Station` and `kwt_ocpi::Cpo` in Rust, `OcppStation` and `OcpiCpo` in Wasm | [Rust](../examples/protocol_host.rs) · [Node](../examples/connected/protocol-host.mjs) · [Supported operations](PROTOCOL_SUPPORT.md) |

## Start the regular browser game from Node

After [web setup](../README.md#wasm), run `make web`. From the checkout root install the private archive in a separate application directory.

```sh
npm install --prefix ./target/embed --offline --ignore-scripts --no-audit --no-fund ./target/kwt-host.tar.gz
```

Save this as `target/embed/main.mjs` and run `node target/embed/main.mjs` from the checkout root.

```js
import { GameCompany, Host, serve } from '@kwt/host/node'

const company = GameCompany.live('my-network', Date.now(), JSON.stringify([
  { site: 23, layout: 'Express', seed: 42, traffic_profile: 'accelerated' },
  { site: 41, layout: 'Edison',  seed: 37, traffic_profile: 'accelerated' },
]))
const host = new Host(company)
const server = await serve('./target/kwt-game-web', { host })
const timer = setInterval(() => host.wake(Date.now()), 100)
console.log('http://127.0.0.1:' + server.address().port + '/?network')
process.once('SIGINT', () => server.close())
server.once('close', () => {
  clearInterval(timer)
  company.free()
})
```

Open the printed link twice. The first tab controls the company. The second can inspect any site and request control. If your application already advances the company, omit the timer. This loopback example admits local users and keeps state in memory. Supply authentication and durable storage for deployment.

## Embed directly in Rust

Use `kwt-company` with its default features. This development revision is available from Git. Keep the libraries, host and game on the [same revision](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades). Use a tested release tag when one is available.

```toml
[dependencies]
kwt-company = { git = "https://github.com/kwtycoon/kilowatt-tycoon", rev = "652d5d3ca6feaa1edb3fa0c5884e5b124b136703" }
```

This deterministic example joins one authenticated connection and advances one second. A live server supplies Unix milliseconds and schedules the steps independently of requests.

```rust
use kwt_company::{
    Company,
    player::{PlayerSessions, PollRequest},
    server::{Config, HZ, Layout, NetworkId},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = 1_800_000_000_000;
    let sites = vec![Config::accelerated(23, Layout::Express)];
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
    assert_eq!(company.tick(), 30);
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

For OCPP and OCPI, attach adapters to **the same company**. Route only authenticated peer messages to them. Synchronize after stepping, check each requested action and store all records atomically. In Node use `group.checkpoint(host.playerState())` and [restore the group](PROTOCOL_INTEGRATION.md#save-and-resume). Keep the adapters, credentials, player tokens and saved group private. Only the public game files and page script belong on the browser origin.
