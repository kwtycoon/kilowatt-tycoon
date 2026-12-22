# Kilowatt Tycoon specs

Start here. Find your role below, then read only the guides listed for it.

**Design pillars.** The player runs a charging network, not a city. Depth comes from systems that interact, and every choice has a cost. Equipment fails as a matter of course, and uptime takes investment and attention.

## Which piece do I use

**Every running world has exactly one owner**: the program that advances its clock and decides what happens. Everything else starts a world, watches one or sends it requests.

| I want to | Use | Who owns the world | Guide |
| --- | --- | --- | --- |
| Play the game | Solo game | The game, saved on the device | [Quick start](../README.md#quick-start) |
| Open one of my real sites in the game | Site handoff: an iframe, extension or local viewer | The game, after a one-time copy that is never saved | [Site import](../v2/site-import/INTEGRATION.md) |
| Run a live network that people watch and operate | Connected game with a Company | Your host program | [CONNECTED_PLAY.md](CONNECTED_PLAY.md) |
| Connect a live simulation to a CSMS, an eMSP or a utility | `@kwt/host` or `kwt-company` with the protocol adapters | Your host program | [PROTOCOL_INTEGRATION.md](PROTOCOL_INTEGRATION.md) |
| The same, without writing a host | The live network host, `examples/online.mjs` | The host, saved in its state folder | [Network tools](../tools/network/README.md#run-a-live-network-on-your-own-servers) |
| Simulate without graphics | The Rust libraries or the `kwt-server` command | Your program | [Embed in Rust](../tools/network/README.md#embed-the-simulation-in-rust) |

"Embedding" means two unrelated things. To **show** a site, put the game in an iframe with [`mountSite`](../v2/site-import/client.mjs): one snapshot goes in and the browser simulates. To **run** the simulation in your backend, use [`Host`, `serve` and `ProtocolGroup`](EMBEDDING.md): state flows both ways continuously. Connected play has no iframe interface. Its connection script runs in the same page as the game.

### The libraries

Each layer contains the one below it. Own one layer and advance only that one.

| Library | Adds | Own it when |
| --- | --- | --- |
| [`kwt-engine`](../crates/kwt-engine/src/lib.rs) · `headless::Station` | Physics for one site: traffic, queues, connectors, power, meters and repairs | You need a single-site experiment |
| [`kwt-server`](../crates/kwt-server/src/lib.rs) · `Network` | Many sites on one clock, permanent IDs, checked commands, an event journal and checkpoints | Nobody will open the simulation in the game |
| [`kwt-company`](../crates/kwt-company/src/lib.rs) · `Company` | Money, construction, upgrades, pricing, a hero per site and player commands | Anyone might attach the game. The game rejects Network-only data |

[`kwt-ocpp`](../crates/kwt-ocpp/src/lib.rs) (OCPP 1.6J and 2.0.1), [`kwt-ocpi`](../crates/kwt-ocpi/src/lib.rs) (OCPI 2.3.0) and [`kwt-openadr`](../crates/kwt-openadr/src/lib.rs) (OpenADR 3.1) depend only on `kwt-server` and work with a Network or a Company. They build and read messages but never open a connection. Your host carries them. The [SDK](../tools/network/sdk/sdk.d.mts) exposes all three adapters through `createStation`, `createCpo` and `createVen`.

The solo game uses the same engine rules and company types inside its own Bevy world. It has no Company or Network at runtime. Its chargers run the same OCPP and OCPI adapters, and the game plays the other side. The traffic is for viewing in the **F2** panel. Native builds also write OCPP to `ocpp_datastream/`, and `OCPP_ENDPOINT=ws://…` (or `?ocpp_endpoint=ws://…` in the browser) streams a copy to your listener. Anything the listener sends back is ignored, so a CSMS cannot control a solo game.

| Mode | Start it with |
| --- | --- |
| Solo, native | `cargo v2` (or `cargo run -- --2d`). **F6** switches 3D and 2D |
| Solo, browser | `#play`, or `?view=2d#play` |
| Imported site | `#embed=<host origin>` or `#site=<JSON>`, browser only |
| Connected | `?network`, on a page with a connection script. It wins over a site handoff in the same URL |
| Connected demo, native | `cargo v2-dev --network-demo`, a local demonstration. Desktop builds cannot join a remote company |

## Contracts

None of these negotiate. Versions match, or the connection, message or file is refused. Read the current numbers from the code, or at runtime from `JSON.parse(release_manifest())`.

| Contract | Between | Version |
| --- | --- | --- |
| Site snapshot and messages | Your page and the game iframe | `contract_version` in [`contract/v1`](../v2/site-import/contract/v1/) |
| Company interface | Host and connected game, page functions, `PlayerHost`, adapter operations | [`Company::INTERFACE_VERSION`](../crates/kwt-company/src/company.rs) and the [schema](embedding.schema.json) |
| Map check | Host and connected game | A hash per layout in [`layout.rs`](../crates/kwt-engine/src/headless/layout.rs) |
| Release pair | Game archive and host archive | `format` in [`release.mjs`](../tools/network/release.mjs) |
| OCPP-J, OCPI | Adapters and their peers | [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md) |
| Saved Company, player sessions, Network, Station | Host storage | `CHECKPOINT_VERSION` in [company.rs](../crates/kwt-company/src/company.rs), [sessions.rs](../crates/kwt-company/src/player/sessions.rs), [kwt-server](../crates/kwt-server/src/checkpoint.rs) and `VERSION` in [the station](../crates/kwt-engine/src/headless/station/checkpoint.rs) |
| Saved OCPP, OCPI, OpenADR state | Host storage | `CHECKPOINT_VERSION` in [kwt-ocpp](../crates/kwt-ocpp/src/checkpoint.rs), [kwt-ocpi](../crates/kwt-ocpi/src/lib.rs) and [kwt-openadr](../crates/kwt-openadr/src/ven.rs) |
| Solo save | The device | `COMPANY_VERSION` in [storage.rs](../src/save/storage.rs). A host can't load it |

There is no migration. To change the Company interface, follow [changing the embedding contract](../tools/network/README.md#changing-the-embedding-contract). To change the snapshot, see [site import](../v2/site-import/README.md#build-the-web-game-and-offline-kit). Raising a saved-state version stops existing saves from loading.

## Not there yet

- **A real site in a running Company.** The handoff copies a real site into a temporary solo game. A Company site is one of the [layout presets](EMBEDDING.md#campaign-locations-and-installed-layouts), which a player can then rebuild. The [OCPI adapter](../v2/site-import/adapters/pilot.mjs) copies a site of the live network host into a solo game once per launch. Not planned.
- **Deferred** in the [release plan](V2_RELEASE_PLAN.md#deferred-work): qualifying OpenADR against an independent VTN (PROTO-007), OCPP 2.1 (PROTO-006), more layouts in connected play (NET-008), remote and hosted multiplayer (NET-009), npm and crates.io packages (SDK-004).

## Guides by reader

**Integrators** (host package and protocols)

- [PROTOCOL_INTEGRATION.md](PROTOCOL_INTEGRATION.md): packages, compatibility, the Company clock, OCPP, OCPI, checkpoints and recovery. Ships in `@kwt/host` as its README.
- [EMBEDDING.md](EMBEDDING.md): entry points, named values and layouts in Node, Rust and [Java](../sdk/java/README.md).
- [PROTOCOL_SUPPORT.md](PROTOCOL_SUPPORT.md): every OCPP action and OCPI module, with test coverage.
- [NETWORK_INTERFACE.md](NETWORK_INTERFACE.md): who decides what, IDs, commands and the event journal.
- [CONNECTED_PLAY.md](CONNECTED_PLAY.md): the connected game and its page functions.
- [Site import](../v2/site-import/INTEGRATION.md): the one-time site handoff, extension and local adapter. [Code map and tests](../v2/site-import/README.md).
- [Network tools](../tools/network/README.md): the live network host, native scale runs and verification.

**Contributors** (how the game and engine are built)

- [ARCHITECTURE.md](ARCHITECTURE.md): owners, schedule, save boundary and [small verification loops](ARCHITECTURE.md#small-verification-loops).
- [ENGINE.md](ENGINE.md): inside `kwt-engine`: the tick, visits, power, money, faults and known issues.
- [MOBILE.md](MOBILE.md): touch input, UI scale and the low graphics setting. Browser tests are in [tests/e2e](../tests/e2e/README.md).
- [Locations](levels/README.md) and [map authoring](levels/AUTHORING.md).

**Game rules** (current simulation and gameplay)

- [GAMEPLAY.md](GAMEPLAY.md): drivers, traffic, weather, demand charges, fleet contracts and hackers.
- [FAULTS_LATER.md](FAULTS_LATER.md): fault handling work left for later.
- [CHARGER_FAULTS.md](CHARGER_FAULTS.md), [BREAKER_PANELS.md](BREAKER_PANELS.md), [RF.md](RF.md) and [RETURN_VISITS.md](RETURN_VISITS.md).
- [garage/cabinet.svg](garage/cabinet.svg): the cabinet diagram used by [GARAGE.md](../GARAGE.md).
- [PROTOCOL_FEED.md](PROTOCOL_FEED.md): the player's **F2** protocol panel.

**Controls** (test-enforced inventory)

- [controls/README.md](controls/README.md), with [HUD_PARITY.md](HUD_PARITY.md) and [HUD_EVIDENCE.md](HUD_EVIDENCE.md).

**Release**

- [RELEASING.md](RELEASING.md) covers version changes, package checks, deployment and rollback.
- [V2_RELEASE_PLAN.md](V2_RELEASE_PLAN.md): tasks, claims, evidence and the platform matrix.
- [evidence/](evidence/): dated captures the release plan cites ([first-street](evidence/first-street.md), [hud-review](evidence/hud-review.md), [tablet](evidence/tablet.md), [perf-002](evidence/perf-002/README.md)).
- [The v2 site](../tools/cloudflare/README.md): deployment, rollback and the leaderboard.
