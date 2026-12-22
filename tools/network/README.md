# Kilowatt Tycoon network tools

Run simulated charging sites in real time, on your own servers and protocols. [Start a live network](#run-a-live-network-on-your-own-servers) or embed the simulation in your own program.

## Integrate the game company

For Java 17 and later, [install the Maven SDK](../../sdk/java/README.md). The JVM runs the WASI company directly.

For a JavaScript or TypeScript integration run `npm ci --prefix v2` and `make web-host` at the repository root. The [Company guide](../../spec/PROTOCOL_INTEGRATION.md) covers the private Wasm package, OCPP 1.6J and 2.0.1, OCPI 2.3.0 and recovery of in-flight commands. [`online.mjs`](#run-a-live-network-on-your-own-servers) is a complete host to start from.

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
sdk/java/check.sh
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

For real-time service supply the host's Unix milliseconds to `Network::live` or `Company::live`. Use `with_epoch` for an explicit start. See [the shared clock](../../spec/PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run). Execute authorized commands at tick boundaries and advance the owner with `step()` at 30 ticks per simulated second. Use `snapshot_for` at join and `snapshot_since` with each subscriber's last delivered event cursor for updates. Save `checkpoint()` after a completed tick and restore it with the same owner type. Only the current network checkpoint version, `Network::CHECKPOINT_VERSION` in [checkpoint.rs](../../crates/kwt-server/src/checkpoint.rs), is accepted. It stores the UTC epoch, local offsets, demand settings, identities and event history. The host owns scheduling, durable storage, transport, credentials and session routing. The standalone network example and no-modules company bindings are test fixtures. Use the ES module from `make web-host` in an integration. With the v2 development dependencies installed, run `sh tools/network/test-package.sh` to verify the archive, exports, checksums and TypeScript declarations in a clean consumer.

[The engine](../../crates/kwt-engine/src/headless/layout.rs) embeds the two source TMX maps and their shared TSX in both native and Wasm builds. Native hosts can opt into external files with `KWT_MAPS`. The example constructs every member of `Layout::ALL`, generated alongside the enum. When adding a layout, include each new source by its logical path and extend the expected layout and outlet counts in the runner. A missing bundled source fails the build. Invalid dependencies and incompatible revisions return errors.

For the normal 3D game, see [connected play](../../spec/CONNECTED_PLAY.md) for the page bindings, game bundle and two-tab test.

## Run a live network on your own servers

[`online.mjs`](../../examples/connected/online.mjs) keeps two sites running in real time and connects them to your CSMS over OCPP, to a utility over OpenADR and to a roaming partner over OCPI. The game is its console. Everything uses the same Rust adapters as the game.

Install the [web build tools](../../README.md#wasm) first. Run these commands from the repository root. The production build packages the game and private host together.

```sh
npm ci --prefix v2 && make web
export KWT_CSMS_URL=wss://csms.example/ocpp   # ws:// only works on this machine
export KWT_CSMS_BEARER=…                      # optional
export KWT_OCPI_TOKEN=…                       # optional, turns on the OCPI endpoint
export KWT_VTN_URL=https://vtn.example KWT_VTN_TOKEN=… KWT_PROGRAM_ID=…   # optional
node target/kwt-host/examples/online.mjs target/kwt-game-web
```

Open the printed address and click **Open station** in two tabs to share control. Without any of the variables the network runs on its own.

* **OCPP.** Register the chargers at your CSMS first. Their names are `SIM-<site>-<number>`, so `SIM-1-1` and `SIM-1-2` at Quick Charge Express and `SIM-2-1` to `SIM-2-3` at First Street. A charger bought in the game gets the next number. `--protocol ocpp1.6` selects 1.6J instead of 2.0.1. With a CSMS, a driver waits for its authorization. A charger without power or a [radio link](../../spec/RF.md#what-ocpp-sees) closes its connection, stores its transactions and sends them when it is back. See [what the adapter supports](../../spec/PROTOCOL_SUPPORT.md).
* **OCPI 2.3.0.** A read-only CPO on `http://127.0.0.1:8766/ocpi/versions`. Send `Authorization: Token <base64 of the token>`. For remote starts, reservations and pushed updates [connect an eMSP](../../spec/PROTOCOL_INTEGRATION.md#connect-an-emsp) to the same `ProtocolGroup`.
* **OpenADR 3.1.0.** The network registers one VEN, `SIM`, with a resource per site, `express` and `firststreet`. Sites that share a layout add their number, such as `express-1`. It asks for events every ten seconds. An `IMPORT_CAPACITY_LIMIT` event in `KW` or `W` that names a resource limits that site's import, and the site reports its demand and energy. The last known limits stay in force while the VTN can't be reached.

`--sites file.json` takes other [sites](../../spec/PROTOCOL_INTEGRATION.md), `--code` another three-character network code, and `--log` prints every message. The network saves itself to `target/kwt-online` every ten seconds and continues from there. `--state` selects another directory. Keep it private, because it contains player tokens. A saved network only opens in the release that wrote it, with the same code, OCPP version and kinds of server.

Both servers listen on this machine only and the game has no sign-in. Add your own before anyone else can reach them. The [test](test-online.mjs) runs the installed package against a CSMS and a VTN on real sockets, with a utility limit, a restart and a power cut. The [interop tests](interop/README.md) use independent peers.

## Hundreds of native sites

Run the [native host](../../crates/kwt-server/src/scale.rs) directly from the repository root. This starts 250 independent First Street worlds with eight 50 kW chargers each. The example uses local admission and no protocol peers, renderer, web server or database.

```sh
cargo run --locked --release -p kwt-server -- scale 250 270
```

The arguments are site count and duration in seconds. Omit the duration to continue until Ctrl+C. Append `--unpaced` after a positive duration for a faster correctness run. Each site sends eight drivers two seconds apart every five minutes. Starting offsets vary by up to two seconds. Each visit requests 1.5 kWh. Cars still drive in, park, fit the connector, pay and drive out.

Watch `totals.powered` for actual delivery and `totals.receipts` and `totals.exits` for settlement and departure. The first JSON line includes startup and the first step. Subsequent lines report once per simulated second. Each timed step advances **every** site at 30 Hz. The runner reports work and peak step time per second, cumulative missed deadlines and worst lag, and current lag. It keeps late steps. On an M2 Pro, 250 sites (2,000 chargers) ran with a 7.7 ms mean step and no missed deadlines, and 500 sites with a 13.4 ms mean step and 6 missed deadlines. Those runs used an older build and had no sockets, persistence or rendering.

### Native subscriptions

For programmatic control, the existing private `pump` pipe accepts one JSON object per line. It advances only when the owning process supplies steps. For example, start 250 sites, view site 250, cap site 1 while it is off screen, then switch to site 1.

```jsonl
{"eight_bay_sites":250,"watch":[250]}
{"from":0,"to":2100,"commands":[]}
{"from":2100,"to":2101,"commands":[{"type":"site","site":1,"input":{"kind":"limit","outlet":0,"kw":3,"until":2130}}]}
{"from":2101,"to":2129,"watch":[1],"commands":[]}
```

For mixed layouts, send `{"sites":[...],"watch":[...]}` with the usual [site configurations](../../crates/kwt-server/src/lib.rs). Omit `watch` on subsequent steps to keep the selection or use `[]` for no site detail. The host sends maps on selection changes, ordered by the returned IDs. Each reply includes network totals, shared operations and detailed snapshots for the selected sites. Intermediate events are transient. A protocol adapter that needs all events must consume each relevant tick. The pilot sends an object with a shared RFC 3339 `epoch` and the two sites. It receives full two-site responses.

Add `"checkpoint": true` to a step to get an opaque checkpoint string with the reply. It covers sites outside the watch list. Start a fresh process with `{"restore":"<checkpoint>"}` to get the usual metadata plus the full `restored` state. The next step must start at that tick.

Run the [subscription test](test_scale.py) at scale after building the example. It checks a command, expiration, delivery at every charger and the final meter, postings and exits. It uses three sites by default and runs in [release verification](verify-release.sh), not in CI.

```sh
KWT_BINARY=target/release/kwt-server KWT_SCALE_SITES=250 python3 -m unittest tools/network/test_scale.py
```

## Verify

```sh
cargo test --locked -p kwt-engine -p kwt-server -p kwt-ocpp -p kwt-ocpi -p kwt-openadr
cargo test --locked --lib -- dirtworks_full_day
target/release/kwt-server bench 1 110 0
python3 tools/network/benchmark.py target/network-trials
sh tools/network/test-package.sh
```

The long [benchmark](benchmark.py) takes about 66 minutes. It alternates one and ten Quick Charge Express worlds in separate processes, warms up for 60 seconds and then measures 600 seconds at 30 Hz, and reports step-time percentiles, missed deadlines, CPU and memory.

## Verify connected play

Build a matching pair from the checkout root with the [web prerequisites](../../README.md#wasm). The [production runner](check_game.py) checks the entry point, binding and archive digests, serves the game on loopback and installs the private host offline. Set `CARGO_TARGET_DIR` to use a different build directory.

```sh
npm ci --prefix v2
npm --prefix v2 exec -- playwright install chromium firefox
make web
sh tools/network/test-package.sh
python3 tools/network/check_game.py --browser chromium --smoke
# Installed HTTP host, connected game and HUD checks on one pair
python3 tools/network/check_game.py --browser chromium --connected
# Bridge recovery and breaker controls
python3 tools/network/check_game.py --browser chromium --group network
# Everything, with both the Wasm and the native loopback host
cargo build --locked -p kwt-company --example game_host
python3 tools/network/check_game.py --native-host target/debug/examples/game_host
```

Omit `--browser` to run Chromium and Firefox on the same pair. Each connected case opens the [embedding page](../../examples/connected/connect.js) against the installed host. The fixture controls the clock and can delay replies, replay stale requests or restore the company, while players act through the regular HUD. `--group` runs one CI group, such as `entry`, `catalog`, `upgrades`, `readings`, `service`, `repairs` or `feedback`. The [evidence index](../../spec/HUD_EVIDENCE.md) maps each HUD check to its group. Run the longer groups separately or use `--connected` for the complete installed suite.

| Test | Covers |
| --- | --- |
| [Smoke](../../v2/tests/solo-3d.mjs) and [two tabs](../../v2/tests/embedded-3d.mjs) | Manage in solo and on the example page: a price change, an observer refusal, a dropped reply with one result on retry, and a handoff. With `--native-host`, the same on a Rust company with sites 23 and 41. |
| [Two-tab scenario](../../v2/tests/network-3d.mjs) | Explicit stepping and mid-charge recovery. [Explore](../../v2/tests/explore-3d.mjs) and [Frostpeak](../../v2/tests/frostpeak-3d.mjs) run in the full suite. |
| [Installed power](../../v2/tests/installed-power-3d.mjs) | A handoff during a paused charge, an open breaker, a dropped reply and a host restore. Both players see one interrupted sale. Cycling the main keeps the open branch and the other site online. |
| [Charging](../../v2/tests/charging-3d.mjs) | A decline, then another driver's admission, pause, restart, resume and stop, with the meter on both tabs and an old Stop replayed after the next car arrives. |
| [Pricing](../../v2/tests/pricing-3d.mjs) | A charge across 09:00 while operator, host and import limits change. Both tabs reconcile energy, sale and cash. |
| [Grid](../../v2/tests/grid-3d.mjs) | Solar forecasts, battery storage, utility limits and site imports through a handoff and a restart. |
| [Service](../../v2/tests/service-3d.mjs) | Watch, a handoff during a jam, conflicting responders, cooling and a second visit to finish a repair. |
| [Reboots](../../v2/tests/reboots-3d.mjs) | Soft and hard reboots, stale requests and a returning observer checking a single repair invoice. |
| [Field](../../v2/tests/field-3d.mjs) | Steering the hero, losing control, moving the parts cart and restocking it. |
| [Stale actions](../../v2/tests/stale-3d.mjs) | A power offer that expires at midnight and a delayed receipt for an earlier repair. |
| [Two-tab harness](../../v2/tests/company-page.mjs) | Meters, fees and receipts at exact ticks, and a paused session that keeps its contact and limits until resumed or stopped. |

On Linux without a display the runner starts Xvfb with Mesa. On Ubuntu install `xvfb`, `xauth` and `libgl1-mesa-dri`. Software rendering checks behavior. Measure frame budgets on hardware. Logs and HUD captures go to `target/browser-tests/<browser>/`, with traces and tab screenshots on failure. Firefox under Xvfb skips continuous trace screenshots, which can pass a gigabyte in one scenario. Use a fresh output directory for each evidence run.

For shorter checks, the [Wasm scripts](#run-the-network-without-a-filesystem) build separate test guests. The network fixture uses the Company guest and Trunk's default `dist/`. Set `KWT_GAME_DIST` and `KWT_HOST_ARCHIVE` to test a staged game and an installed archive.

```sh
cargo test --locked -p kwt-server --lib
cargo v2-check network::tests
cargo v2-check live::schedule_test
sh tools/network/test-wasm.sh
sh tools/network/test-company.sh
trunk build --locked
npm --prefix v2 run test:network
npm --prefix v2 run test:charging
```

### Review the same station across roles

Run `python3 tools/network/check_game.py --group hud-review` for each browser. The [comparison](../../v2/tests/hud-review-3d.mjs) uses the [First Street fixture](../../v2/tests/first-street.mjs) at both screen sizes, with mouse and touch, no drivers and no purchases after setup. Open `browser-tests/<browser>/hud/review/index.html` under the build directory. The [main branch jobs](../../.github/workflows/ci.yml) keep these reports even when they pass.

To compare with an approved run, keep its `browser-tests` directory and set `KWT_HUD_BASELINES` to it. The comparison needs the same browser engine, scale and screen list, and matching graphics and fonts. On any changed pixel it saves the expected and actual images and a highlighted difference, then fails. The runner never updates a reference. To compare two saved artifacts without running the game, pass each browser's `hud/review` directory and a new output directory to the [offline comparison](../../v2/tools/compare-hud.mjs). It refuses an existing output directory.

```sh
node v2/tools/compare-hud.mjs reference/hud/review current/hud/review comparison
```

### Extended trial

The [extended trial](../../v2/tests/soak-3d.mjs) runs only when selected: `python3 tools/network/check_game.py --browser chromium --soak` for two hours, or `--soak 5` for a five-minute dry run. Every five minutes it switches stations, dispatches one technician, reconciles four sales and restores the host. The full run expects 96 receipts, 192 kWh, $88.32 gross including connector release fees, and 24 invoices of $201.04. It writes `browser-tests/chromium/soak.jsonl` under the build directory with the host digest, browser, frame intervals, memory and checkpoint sizes. Keep it with the manifest and record the GPU and driver.
