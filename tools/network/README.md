# Kilowatt Tycoon network pilot

Run two simulated charging sites in real time. The owner process keeps both sites running when everyone signs out. Each browser can follow a different vehicle or change sites independently.

## Integrate the game company

For a new integration run `npm ci --prefix v2` and `make web-host` at the repository root. The [Company guide](../../spec/PROTOCOL_INTEGRATION.md) covers the private Wasm package, OCPP 1.6J and 2.0.1, OCPI 2.3.0 and recovery of in-flight commands. The Python pilot below remains a local demonstration with its own transport.

For a repeatable experiment, run `node target/kwt-host/examples/scenario.mjs > outcomes.json` after `make web-host`. The [two-site scenario](../../spec/PROTOCOL_INTEGRATION.md#compare-repair-decisions) checks a restore and compares two technician dispatch policies with the same traffic and faults.

### Changing the embedding contract

Use [Rust http](https://docs.rs/http/latest/http/method/struct.Method.html) as the model for named protocol values, [AWS SDK v3](https://github.com/aws/aws-sdk-js-v3/blob/main/clients/client-s3/src/models/enums.ts) for a value and a TypeScript type sharing one name, and [Stripe](https://github.com/stripe/openapi) for publishing the machine-readable source used to generate client code.

1. Change the Rust message or action catalogue. Use an enum for a closed choice, a tagged variant for a choice with fields, and data for an application-specific ID, URL, timestamp or explanation. Keep units in names such as `kw`, `energy_wh`, `nowMs` and `repair_cost_cents`. Keep exact spellings in wire fixtures.
2. Derive `JsonSchema` under the optional `schema` feature. Register independent inputs and outputs in [the contract test](../../tests/host_contract.rs). Inputs follow deserialization defaults. Replies follow serialization, including omitted and nullable fields. Keep operator privileges out of the player types.
3. Regenerate the [schema](../../spec/embedding.schema.json) and inspect the diff. Follow the [interface and checkpoint rules](../../spec/PROTOCOL_INTEGRATION.md#compatibility-and-upgrades) when changing the wire. The host [packager](contract.mjs) generates frozen constants and declarations from that file. Keep a positive and a misspelled or invalid case in [the installed type check](test-contract.ts) and exercise the [runtime](test-contract.mjs).

```sh
KWT_WRITE_SCHEMA=1 cargo test --locked --no-default-features --features host-schema --test host_contract
git diff -- spec/embedding.schema.json
make web-host
sh tools/network/test-package.sh
```

Normal `cargo test --locked --workspace --all-features` checks the schema without updating it. Build and type-check the host after `npm ci --prefix v2`. Consumers need only the archive.

## Embed the simulation in Rust

Use Rust 1.97.1 or newer. Run the [single-station example](../../crates/kwt-engine/examples/station.rs) for fixed stepping and metering or the [two-site example](../../crates/kwt-server/examples/multi_site.rs) for a shared clock, charger commands, subscriptions and mid-charge recovery. The [company host](../../crates/kwt-company/examples/company_host.rs) adds a price change, a repair and an occupied visit across UTC midnight. It compares restored and uninterrupted runs. The [protocol host](../../examples/protocol_host.rs) supervises admission through OCPP 2.0.1, restores an active visit, applies a 17.25 kW player limit and stops it through OCPI 2.3.0. It checks the callback, the OCPP end event, the physical receipt, the CDR and company revenue. The example supplies local replies. Use [the independent test](interop/README.md) for real WebSocket and HTTPS peers.

```sh
cargo run --locked -p kwt-engine --features northstar --example station
cargo run --locked -p kwt-server --example controller
cargo run --locked -p kwt-server --example multi_site
cargo run --locked -p kwt-company --example company_host
cargo build --locked -p kwt-company --example game_host
cargo run --locked --no-default-features --features host-protocols --example protocol_host
python3 tools/network/test_rust_consumers.py
```

The last command creates fresh Cargo projects outside the workspace, builds each with its own public dependencies and runs the binaries from a separate directory. Pass `--rev HEAD` to test the current commit or `--tag <local-release-tag>` to test a local release tag with Git dependencies. Both read the examples and all Kilowatt libraries from the same revision. It leaves the workspace lockfile alone.

The [native game host](../../crates/kwt-company/examples/game_host.rs) owns two live sites and a 30 Hz clock. [Start its local bridge](../../spec/CONNECTED_PLAY.md#connect-to-a-native-rust-company) to play from two tabs. The command above only builds this example because it reads private requests from standard input.

For a Rust server connected to the regular browser game, [use `kwt_company::player::PlayerSessions`](../../spec/CONNECTED_PLAY.md#handle-a-batch-in-rust) to supply grants, incremental frames, handoff, retry and restart. The protocol example checks the same request from two connections and restores the controller’s lost reply. The API takes a host-issued connection ID and time and needs no transport or runtime dependency.

For a new application, copy the example into `src/main.rs` and add the matching dependency. Substitute a tested Git tag for `<tag>` when a release is available.

```toml
[dependencies]
kwt-engine = { git = "https://github.com/kwtycoon/kilowatt-tycoon", tag = "<tag>", features = ["northstar"] }
# The server enables northstar.
kwt-server = { git = "https://github.com/kwtycoon/kilowatt-tycoon", tag = "<tag>" }
# The company host enables the server and re-exports it as kwt_company::server.
kwt-company = { git = "https://github.com/kwtycoon/kilowatt-tycoon", tag = "<tag>" }
# The protocol_host example uses kwt-company and the next three dependencies.
kwt-ocpp = { git = "https://github.com/kwtycoon/kilowatt-tycoon", tag = "<tag>" }
kwt-ocpi = { git = "https://github.com/kwtycoon/kilowatt-tycoon", tag = "<tag>" }
serde_json = "1"
# The game_host example also derives its private message type.
serde = { version = "1", features = ["derive"] }
```

`Maps::Bundled` uses the built-in assets. Pass the same map source to the engine when restoring. A server exposes the equipment directory at tick zero. The first scheduled step installs the hardware and enables physical commands and checkpointing. Switch the observed site by filtering `snapshot_for`. Only the host advances the shared clock. See the [network interface](../../spec/NETWORK_INTERFACE.md) for command outcomes and event cursors.

Use the default features of [kwt-company](../../crates/kwt-company/src/lib.rs) to run a full campaign. Construct a `Company` with a fixed epoch for repeatable runs or use `Company::live` and `ticks_due` for wall time. Bind a `GameCommand` to the observed installation and cabinet before calling `execute_game`. The host grants permission and deduplicates retries. A pending dispatch completes as the same clock advances. Observe a `Snapshot` or save a private `Company::checkpoint` and resume with `Company::restore`. Keep the checkpoint and adapter state together.

The default `host` feature includes the authority. With default features disabled, a solo client can use the campaign resources and build rules alone. The optional `client` feature adds Bevy colors. Neither enables rendering. The existing `kilowatt_tycoon::network::Company` path re-exports the same type when the root `company` feature is enabled.

## Run the network without a filesystem

The [Wasm example](../../crates/kwt-server/examples/wasm_network.rs) is a small library consumer of `kwt-server`. Build and run it from the checkout root with Node 24 and Rust. Install the CLI version matching the workspace lockfile.

```sh
rustup target add wasm32-unknown-unknown
version=$(cargo tree --locked --target wasm32-unknown-unknown -p wasm-bindgen --depth 0 | awk 'NR == 1 {sub(/^v/, "", $2); print $2}')
cargo install --locked wasm-bindgen-cli --version "=$version"
sh tools/network/test-wasm.sh
sh tools/network/test-company.sh
```

The [company runner](company.mjs) exercises the game's purchase, Hero, tariff and power controls. It also compares two four-site companies through midnight, repeatedly restoring one while the other runs continuously. The checks cover pending approvals, unequal charger loads, expired limits, event replay and a single settlement per session.

Both consumers use the [network command and event interface](../../spec/NETWORK_INTERFACE.md). The examples take a JavaScript `BigInt` cursor in `events_since`. The company guest accepts player commands through `apply` and `execute`. Keep `operate` private to the trusted host.

The [runner](wasm.mjs) reads the linked module and its generated bindings. The guest has no filesystem, DOM, fetch or timers. It runs all four layouts, issues one supervised admission, caps Express at 60 kW and checks delivered Wh against the meter each tick. The test discards the world and restores the serialized checkpoint in fresh Wasm instances during charging and after settlement. Pass `wasm-dev` to the script for a faster development build.

For real-time service supply the host's Unix milliseconds to `Network::live` or `Company::live`. Use `with_epoch` for an explicit start. See [the shared clock](../../spec/PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run). Execute authorized commands at tick boundaries and advance the owner with `step()` at 30 ticks per simulated second. Use `snapshot_for` at join and `snapshot_since` with each subscriber's last delivered event cursor for updates. Save `checkpoint()` after a completed tick and restore it with the same owner type. Only network checkpoint 8 is accepted. It stores the UTC epoch, local offsets, demand settings, identities and event history. The host owns scheduling, durable storage, transport, credentials and session routing. The standalone network example and no-modules company bindings are test fixtures. Use the ES module from `make web-host` in an integration. With the v2 development dependencies installed, run `sh tools/network/test-package.sh` to verify the archive, exports, checksums and TypeScript declarations in a clean consumer.

[The engine](../../crates/kwt-engine/src/headless/layout.rs) embeds the two source TMX maps and their shared TSX in both native and Wasm builds. Native hosts can opt into external files with `KWT_MAPS`. The example constructs every member of `Layout::ALL`, generated alongside the enum. When adding a layout, include each new source by its logical path and extend the expected layout and outlet counts in the runner. A missing bundled source fails the build. Invalid dependencies and incompatible revisions return errors.

For the normal 3D game, see [connected play](../../spec/CONNECTED_PLAY.md) for the page bindings, game bundle and two-tab test.

## Start locally

Use a source checkout with the native game build prerequisites, Python 3.11+ and a POSIX shell on macOS or Linux. To see all three protocols immediately, run

```sh
tools/network/run.sh --demo
```

Open [the console](http://127.0.0.1:8765) and sign in with the contents of the printed `operator.key` file. This disposable network runs local OCPP 2.0.1 and OpenADR test peers in managed mode. It ignores configured partner endpoints. The sibling `ocpi.key` holds its temporary OCPI test token. Press **F2** and search for `000100000001`. At about 35 seconds the utility limits Edison to 50 kW and the CSMS caps DC-01 at 20 kW. Both limits clear 30 seconds later. The exercise repeats with each five-minute arrival wave when DC-01 is active. Ctrl+C removes the demo state.

To play either lot in the full game, follow the [local snapshot recipe](../../spec/VIEWER_LOCAL.md#connect-the-native-network-pilot). The adapter reads the demo's OCPI objects and OCPP meter readings using the read-only keys in the same directory.

For a persistent local network with operator control, run

```sh
tools/network/run.sh
```

The first run of either command builds `kwt-server` in release mode and creates a virtual environment in `target/kwt-network-venv`. For the persistent network, sign in with the contents of `~/.kwt-network/operator.key`. Try the viewer key in a second browser profile. Use `--state path/to/another-directory` for a fresh network and `--port 0` to choose a free port. The printed URL is local. Keep the state directory private and out of source control.

* **Edison** has two DC cabinets, a 180 kVA service and a 500 kVA transformer. DC-01 has a CCS1 and a NACS lead. DC-02 has two NACS leads. Each cabinet serves one car at a time.
* **Santa Clarita** has three 11.5 kW AC cabinets on a 60 kVA service. AC-01 and AC-03 use J1772. AC-02 uses NACS. The five cabinets have seven physical leads in total.
* New networks default to realistic demand. Expect gaps, morning and evening peaks and slower overnight traffic. DC requests target 20–60 kWh over 10–45 minutes. AC requests target 10–50 kWh over 1–8 hours. See [traffic settings](../../spec/PROTOCOL_INTEGRATION.md#configure-demand) for per-site configuration.
* The disposable `--demo` selects accelerated traffic. To select it for a new persistent run use `tools/network/run.sh --traffic-profile accelerated`. In that profile, two drivers arrive at each site in the first two seconds and every five minutes thereafter. Watch the first vehicles drive, park and fit their plugs. Once both DC vehicles draw power, select DC-01 and apply 20 kW. DC-02 can use the freed capacity. The other site continues at 23 kW.
* Try **Jam latch** during charging. Once the driver needs to unplug, file the incident, then authorize a dispatch. A visit includes inter-site travel, a walk, physical clearance checks, work and a return walk. The first trip takes 30 real minutes before the walk. The technician can fail a repair, requiring a new approval.

Ctrl+C stops the process. Launch again with the same configuration and state directory to recover. The campaign has its own saves, startup, clock, renderer and synthetic feeds. This pilot never opens a campaign save or posts to the leaderboard.

## Hundreds of native sites

Run the [native host](../../crates/kwt-server/src/scale.rs) directly from the repository root. This starts 250 independent First Street worlds with eight 50 kW chargers each. The example uses local admission and no protocol peers, renderer, web server or database.

```sh
cargo run --locked --release -p kwt-server -- scale 250 270
```

The arguments are site count and duration in seconds. Omit the duration to continue until Ctrl+C. Append `--unpaced` after a positive duration for a faster correctness run. Each site sends eight drivers two seconds apart every five minutes. Starting offsets vary by up to two seconds. Each visit requests 1.5 kWh. Cars still drive in, park, fit the connector, pay and drive out.

Watch `totals.powered` for actual delivery and `totals.receipts` and `totals.exits` for settlement and departure. The first JSON line includes startup and the first step. Subsequent lines report once per simulated second. Each timed step advances **every** site at 30 Hz. The runner reports work and peak step time per second, cumulative missed deadlines and worst lag, and current lag. It keeps late steps. See [measured capacity](../../spec/NETWORK_BENCHMARK.md#native-networks) for tested sizes and limitations.

### Native subscriptions

For programmatic control, the existing private `pump` pipe accepts one JSON object per line. It advances only when the owning process supplies steps. For example, start 250 sites, view site 250, cap site 1 while it is off screen, then switch to site 1.

```jsonl
{"eight_bay_sites":250,"watch":[250]}
{"from":0,"to":2100,"commands":[]}
{"from":2100,"to":2101,"commands":[{"type":"site","site":1,"input":{"kind":"limit","outlet":0,"kw":3,"until":2130}}]}
{"from":2101,"to":2129,"watch":[1],"commands":[]}
```

For mixed layouts, send `{"sites":[...],"watch":[...]}` with the usual [site configurations](../../crates/kwt-server/src/lib.rs). Omit `watch` on subsequent steps to keep the selection or use `[]` for no site detail. The host sends maps on selection changes, ordered by the returned IDs. Each reply includes network totals, shared operations and detailed snapshots for the selected sites. Intermediate events are transient. A protocol adapter that needs all events must consume each relevant tick. The pilot sends an object with a shared RFC 3339 `epoch` and the two sites. It receives full two-site responses.

Run the [subscription test](test_scale.py) at scale after building the example. It checks a command, expiration, delivery at every charger and the final meter, postings and exits. CI uses three sites by default.

```sh
KWT_BINARY=target/release/kwt-server KWT_SCALE_SITES=250 python3 -m unittest tools/network/test_scale.py
```

## Follow a driver

Select a charger to see its active test token. Press **F2** or open the Nerd curtain to inspect traffic for the enabled protocols. Search for the vehicle ID, select a start or receipt, then follow the links between OCPP and OCPI. Opening a message freezes the display. **Resume** catches up. **Export** keeps simulated driver tokens in CSV and JSONL. The host continues running while the display is paused.

The pilot follows the game’s vehicle identity convention. For example, OCPP sends `VID:000100000001` in `idTag` or `idToken.idToken`, while the OCPI Session and CDR carry `000100000001` as `cdr_token.uid`. A CSMS remote start uses its supplied driver token verbatim for that attempt. The monitor also checks the station and physical attempt ID, so delayed starts and repeat visits remain distinct. Use synthetic driver IDs with test peers. The feed excludes role keys, backend authentication headers and partner credentials.

## Authority

| Mode | Admission | Power and availability |
| --- | --- | --- |
| `local` (default) | Local after contact | Operator controls station limits, availability and interruption. No OCPP sockets. |
| `hybrid` | Local token, then accepted OCPP start | The CSMS owns limits and stops. Only AC-03 delegates availability. |
| `managed` | Successful online authorization and accepted start | The CSMS also controls availability and reset on all stations. |

Retail prices and field service have separate owners. A configured utility can impose a site import limit in every mode. Hardware, driver readiness and the vehicle's acceptance curve still apply. Zero power is a valid limit.

The server binds to loopback. It generates distinct `admin.key`, `operator.key`, `dispatcher.key` and `viewer.key` files with mode 0600 unless supplied through `KWT_ADMIN_KEY`, `KWT_OPERATOR_KEY`, `KWT_DISPATCHER_KEY` and `KWT_VIEWER_KEY`. Viewer sessions are read-only. Dispatchers file and schedule repairs. Operators also control local equipment, prices and fleet bookings. Admins can additionally import inventory, reconcile an uncertain start and drain the network. API clients use `Authorization: Bearer <role key>`. The console uses an eight-hour HttpOnly session cookie. Keep CSMS, OCPI and VTN tokens on the server.

## OCPP

Use an authorized test CSMS. Provision `DC-01`, `DC-02`, `AC-01`, `AC-02` and `AC-03`. Set `KWT_CSMS_URL` to its WebSocket base URL and optionally supply `KWT_CSMS_BEARER`. The host appends the cabinet ID and negotiates the configured subprotocol with one connection per station. Use `wss://` for remote endpoints. Plain WebSockets are restricted to localhost.

```sh
tools/network/run.sh --state "$HOME/.kwt-csms" --mode managed --protocol ocpp2.0.1
```

[OCPP 2.0.1](https://openchargealliance.org/my-oca/ocpp/) is the default for connected stations. Use `--protocol ocpp1.6` to exercise the 1.6J adapter. The two adapters share a [transaction lifecycle](stations.py). The [2.0.1 adapter](ocpp201.py) uses EVSE 1, one-based physical connectors, station-generated transaction IDs and ordered Started, Updated and Ended TransactionEvents. The 1.6J adapter uses StartTransaction, MeterValues, StopTransaction and the CSMS-issued integer. Both register, honor heartbeats, publish status, report actual meter readings and handle remote stop.

* Normally a seated driver initiates a start. Add `--remote-start` to wait up to 30 seconds for RequestStartTransaction or RemoteStartTransaction. A request must target a compatible, seated driver. No operation can create a car, skip contact or force a start through a fault.
* SetChargingProfile accepts currently effective, absolute station maxima in watts. Stack levels range from 0 through 200, with up to 64 profiles. The highest active level wins. Clearing or expiring it restores the next active limit. Use EVSE 0 and ChargingStationMaxProfile for 2.0.1 or connector 0 and ChargePointMaxProfile for 1.6J. A single period starts at zero. ClearChargingProfile removes a matching limit. Ampere schedules, forecasts and multi-period, recurring or transaction-specific profiles are outside this pilot.
* Withdrawal during use takes effect after release. Operators can open a charger breaker or the station main even during delivery. A managed reset supports 1.6J Hard and Soft or 2.0.1 Immediate and OnIdle. A station power cycle reconnects the socket and registers again. A reset cannot close an open breaker. A charger that loses its radio link drops the socket and returns without registering again. Offline confirmed visits retain unexpired limits and buffer up to 32 readings. When they're full, the pilot flags a gap, drops every other reading and samples half as often until it has sent them. The final register is always kept.
* An unanswered start stays unpowered. If the radio link was lost, the station repeats it under the same message ID once the link returns. Otherwise consult the CSMS, then use `POST /api/reconcile` with `station`, `start_call` from the snapshot and `transaction` set to the confirmed backend ID or `null` if the peer has no transaction. An accepted orphan is closed with zero delivery. A stop retry retains the original message ID and final Wh.

## OCPI

For remote starts, reservations, live authorization and charging profiles, use the [connected Company CPO](../../spec/PROTOCOL_INTEGRATION.md#connect-an-emsp). Run `sh tools/network/interop/run.sh --emsp-only` after building the host to try the [independent eMSP scenarios](interop/README.md#emsp-regressions). The Python pilot below provides a separate read-only endpoint.

Set `KWT_OCPI_TOKEN` to enable the [OCPI 2.3.0](https://evroaming.org/ocpi/) read-only CPO endpoints. Pre-provision a test eMSP (`US/SIM`) and CPO (`US/KWT`). For incoming requests, send `Authorization: Token <base64 of the token>`. Only enable this publisher for a sandbox that Kilowatt Tycoon represents to the partner.

```sh
auth=$(printf %s "$KWT_OCPI_TOKEN" | base64)
curl --fail -H "Authorization: Token $auth" http://127.0.0.1:8765/ocpi/versions
curl --fail -H "Authorization: Token $auth" 'http://127.0.0.1:8765/ocpi/2.3.0/locations?limit=1'
```

Discovery exposes GET-only credentials, Locations, Tariffs, Sessions and CDRs. The test CPO publishes one full Location per site, with nested EVSE and connector reads. Follow the `Link` header. List filters use inclusive `date_from` and exclusive `date_to` in UTC. Simulated locations are unpublished. The pilot uses synthetic whitelist tokens, illustrative coordinates and nameplate ratings, USD energy tariffs without tax and metered charging periods. A physical settlement supplies the CDR cost. Dynamic credential exchange, push delivery and asynchronous OCPI commands are outside this read-only profile.

For inbound synchronization, set `KWT_IMPORT_URL` to the authorized partner's Locations collection, `KWT_IMPORT_TOKEN` to its raw token and optionally `KWT_IMPORT_TARIFFS_URL` to its same-origin Tariffs collection. As admin use **Sync OCPI inventory** or `POST /api/import` with `{}`. Each collection has its own durable page checkpoint. Redirects and cross-origin next links are refused. Read the returned `rows` and optional `tariffs`. Unknown hardware stays unresolved. The staged rows preserve local assumptions and never open sockets, retire missing assets, change a simulated price or publish back to the partner.

## OpenADR

Set `KWT_VTN_URL` to an [OpenADR 3.1.0](https://github.com/grid-coordination/openadr3-specification/blob/main/3.1.0/openadr3.yaml) API base, `KWT_VTN_TOKEN` to a provisioned bearer token and `KWT_PROGRAM_ID` to an accessible program. The [VEN](openadr.py) finds or registers `kwt-network` and the resources `express` and `first-street`. Grant those target strings on the VTN. HTTP partner URLs require TLS off loopback.

The VEN polls every two seconds. It recognizes explicit, targeted `IMPORT_CAPACITY_LIMIT` event intervals with KW or W descriptors, time-zone-qualified starts and positive PT durations up to 24 hours. Overlaps use the lowest applicable limit. Cancellation or expiry removes just the utility constraint. Reports include average DEMAND in kW and integrated USAGE in kWh at the utility meter every 30 simulated seconds and on a window change. Unsupported targets and units cannot broaden the limit. This profile uses provisioned credentials and polling. It omits token renewal, MQTT, subscriptions, randomized starts and general report negotiations. Report gaps and unconfirmed sends appear in the feed. The report buffer is in memory.

## Commands and service

`GET /api/snapshot?after=0` returns the current state, revision, tick, UTC anchor, lag and a bounded sequence of events. Replace local state on `refresh`. `GET /api/maps` provides static geometry. A browser never advances the clock. POST JSON to `/api/command`. A command has an operation ID scoped to the role within this network. A repeated identical command returns the prior result. Reusing the ID for a different body fails. A 202 means pending, so retry with the original ID. An applied decision can take time to produce a physical result.

Use site IDs 1 and 2 and zero-based outlet indices. Read the actual `incidents` entry from the site first. Example requests for AC-03 are shown with illustrative IDs and a window in elapsed ticks.

```json
{"revision":1,"op":"request-81","command":{"type":"order","id":"job-81","site":2,"outlet":2,"incident":1,"priority":5}}
```

```json
{"revision":1,"op":"approve-81","command":{"type":"dispatch","id":"job-81","revision":1,"window":[0,108000]}}
```

Use the current order revision to change a future window. A null window cancels before departure. Partners can supply `window_utc` with two ISO 8601 instants instead. Dispatchers can poll `GET /api/service?after=0` for up to 100 durable events and resume after the last sequence. The dispatcher never repairs equipment directly. One worker accepts a single visit at a time. Scheduling reserves travel and estimated work in trapped-driver, priority and age order. The pilot uses UTC days for the shift and regular fleet contract period. If the ETA misses the window or the estimated repair would run past midnight UTC, the order enters `Reschedule`. Submit a new window with the latest revision when the next shift begins.

A one-off `fleet` command takes `id`, eligible site IDs in `eligible`, `due` tick, `kwh` and `price`. The lowest eligible ID wins. A recurring `contract` accepts a passenger [fleet definition](../../crates/kwt-engine/src/fleet.rs) in `definition` and a vehicle energy target in `kwh`. The pilot supports sedans and up to 96 scheduled vehicles per contract day. Cash entries for sales, daily retainers, utility costs and repair attempts have separate identities. Use `{"type":"drain"}` as an admin command to stop further scripted arrivals and close after vehicles, active service and pending station transactions clear. A stuck connector must still be repaired.

## Recovery and limits

[The owner](runtime.py) holds a local exclusive lock. It writes a compressed [network checkpoint](../../crates/kwt-server/src/checkpoint.rs) on the first completed step and every 900 ticks (30 simulated seconds) thereafter. The checkpoint covers all sites, company accounts, fleet commitments and technician work. SQLite commits the checkpoint and its digest in the same transaction as that tick's inputs, command results, adapter changes and state fingerprint.

On restart the owner verifies the digest against the scenario and backend binding, restores the network and checks its state fingerprint. It replays only subsequent accepted inputs with adapters detached, then verifies the last committed tick before reconnecting. Startup requires a matching native checkpoint and at most 899 ticks of subsequent journal entries. If either part is missing or stale, keep the database intact and start a fresh run in a different state directory. The journal retains command IDs and results so retries still work across checkpoints.

Station checkpoint v5 stores the weather, forecast and independent weather clock alongside a revision derived from the loaded map, its dependencies and installed equipment. Relocating unchanged files is safe. A changed layout or checkpoint version requires the original compatible build or a fresh run. A corrupt or incompatible checkpoint stops startup and leaves the database in place. Changing mode, endpoint binding or host schema requires a fresh state directory. The owner follows the saved UTC epoch after downtime, processing all overdue steps in bounded batches. A backward host clock correction waits for the next deadline. Deadlines, meters and outgoing protocol timestamps use the completed tick. External peers may time out while the owner is offline. Event history and completed records currently need retention policies. A blocked process can stall both sites.

The game and [native host](../../crates/kwt-server/src) use the [same engine](../../spec/SIMULATION_ENGINE.md#crate-boundaries) for metering, dispatch, charging, connector transitions, traffic and technician visits. Each site uses a windowless engine station with fixed passenger walking times. The native server owns company accounts, bookings, external controls and the worker calendar. The binary includes the built-in maps. To use different files, set `KWT_MAPS` to the directory containing the TMX maps with a sibling `tilesets` directory. Changed resources invalidate checkpoints made with the previous revision. The console draws a separate interpolated map. The [browser handoff](../../spec/BROWSER_VIEWER.md) starts a temporary game seeded from the selected site. This is a single-network, local pilot. Hosted tenancy, production authentication, independent partner qualification and synchronization over a deployed connection remain [separate gates](../../spec/NETWORK_SIMULATOR.md#delivery-gates).

## Verify

After the first launch, use the following commands from the repository root.

```sh
cargo test --locked -p kwt-engine
cargo test --locked -p kwt-server
cargo test --locked --workspace --features v2,headless --lib
cargo test --locked --features v2,headless --lib -- campaign_clock_and_elapsed_host_agree dirtworks_full_day
cargo run --locked --features headless --example dirtworks
target/release/kwt-server bench 1 110 0
python3 tools/network/benchmark.py target/network-trials
py=target/kwt-network-venv/bin/python
KWT_BINARY=target/release/kwt-server "$py" -m unittest discover -s tools/network
"$py" tools/network/loopback.py target/release/kwt-server ocpp2.0.1
"$py" tools/network/loopback.py target/release/kwt-server ocpp1.6
"$py" tools/network/combined.py
```

The long benchmark takes about 66 minutes. Each socket exercise runs at 1× for several minutes using disposable localhost peers. The combined test checks all three protocols on one managed network and compares driver IDs and final Wh against the OCPI records. The optional `KWT_OPENADR_SCHEMA` test setting points to a local copy of the linked YAML and requires PyYAML. See [the measurements](../../spec/NETWORK_BENCHMARK.md) for the workload and the distinction between native and connected results.
