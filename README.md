# Kilowatt Tycoon

[**Play in your browser**](https://kwtycoon.com/) · [3D preview](https://kwtycoon.github.io/v2/) · [Run locally](#quick-start) · [Architecture](#architecture) · [Integration guide](spec/PROTOCOL_INTEGRATION.md)

[![Kilowatt Tycoon. Electricity is your business now. Cars charging at QuickCharge Express at dusk.](assets/ui/landing/social.jpg)](https://kwtycoon.com/)

**Build an EV charging business, one parking space at a time.** A bus needs a full battery before its morning route. The driver in bay three can't unplug. You could switch on another fast charger, but a 15-minute spike in demand could wipe out the morning’s profit.

In **Kilowatt Tycoon** you set prices, buy equipment and decide which problems deserve a technician. You can also walk over, open the cabinet and fix it yourself. The same simulation follows a driver from arrival to payment, down to the wear on the connector and the energy on the meter.

## Your first shift

1. Pick **Antonia Watts**, **Mallard McCharge** or **Doc Volt Raccoon**. At First Street Station, choose **Build → Chargers → Level 2**, place a post on a marked pad and press **Esc**.
2. **Start day** and press **F** to follow a customer. Select the charger and press **I** to inspect the plug. Open **Energy** to see what that session costs the station.
3. When something breaks, send your hero or hire a technician. To start with a fault, choose **Service shift** on the welcome screen. The [Garage guide](v2/README.md#garage) walks through a repair.
4. At closing, compare revenue with the power bill. Take a booking, upgrade the site or rent another property from the station menu.

**F6** switches between 3D and overhead views in the same company. **F9** toggles sound. See the [player guide](v2/README.md) for camera controls, hero movement and shortcuts.

### Eight places to run

| Everyday sites | Specialty sites |
| --- | --- |
| [<img src="v2/live/locations/first-street.jpg" align="left" width="192" alt="Town parking lot">](assets/maps/01_first_street.tmx) **First Street Station**<br>8 bays · Find the right price for shoppers. | [<img src="v2/live/locations/scooter.jpg" align="left" width="192" alt="Two-wheeler charging docks">](assets/maps/04_scooter_alley.tmx) **Scooter Alley**<br>36 bays · Handle the delivery rush. |
| [<img src="v2/live/locations/quickcharge.jpg" align="left" width="192" alt="Riverside service station">](assets/maps/02_quick_charge_express.tmx) **QuickCharge Express**<br>2 bays · Clear the roadside queue. | [<img src="v2/live/locations/marina.jpg" align="left" width="192" alt="Slips at the marina">](v2/MARINA.md) **Breakwater Marina**<br>12 bays · Share power between boats and RVs. |
| [<img src="v2/live/locations/fleet.jpg" align="left" width="192" alt="Electric fleet depot">](assets/maps/03_central_fleet_plaza.tmx) **Central Fleet Plaza**<br>24 bays · Keep the fleet on schedule. | [<img src="v2/live/locations/dirtworks.jpg" align="left" width="192" alt="Haul truck in the quarry">](v2/DIRTWORKS.md) **Dirtworks Depot**<br>6 bays · Charge the haul trucks. |
| [<img src="v2/live/locations/curbside.jpg" align="left" width="192" alt="Ottawa street beside the canal">](assets/maps/08_canal_street.tmx) **Canal Street**<br>4 bays · Share 100 kVA across both curbs. | [<img src="v2/live/locations/frostpeak.jpg" align="left" width="192" alt="Snow-covered ski lodge">](v2/FROSTPEAK.md) **Frostpeak Resort**<br>10 bays · Serve cars and snowmobiles. |

These are [campaign properties](spec/levels/README.md). **Explore sites** lets you try a location without spending company cash. The [practice layouts](spec/levels/README.md#explore-sites) can start smaller.

### Returning to your company

Build changes save locally. **Start day** saves the opening layout, so leaving mid-shift replays that day from the start. At closing, wait for **Saved on this device**. Choose **Continue company** to return. Browser saves belong to the current site and browser profile. See [saves and recovery](spec/RETURN_VISITS.md) before clearing site data.

## Architecture

Kilowatt Tycoon is written in Rust with [Bevy](https://bevyengine.org/). The game, the headless simulator and the protocol adapters share the same station rules. An occupied bay can draw zero power. The driver might still be plugging in, the charger might be waiting for authorization, or the site might have hit its power limit. Each client can inspect the same visit to see what happened.

### Other ways to use the simulation

The [embedding API](spec/EMBEDDING.md) includes runnable Rust, Java, Node and TypeScript examples. Use [named values](spec/EMBEDDING.md#named-values-and-message-contracts) for layouts, commands and protocol versions. The [location catalog](spec/EMBEDDING.md#campaign-locations-and-installed-layouts) shows which properties support embedded play. The [JSON Schema](spec/embedding.schema.json) ships with the host.

| Goal | Try it |
| --- | --- |
| **Explore a site from a charging station management system (CSMS)** | Add [Play in Kilowatt Tycoon](v2/site-import/INTEGRATION.md) to a location. A snapshot opens a temporary game with that site's equipment, vehicles and limits. Changes stay in the game. After [web setup](#wasm), run `npm --prefix v2 run viewer:mock` in a second terminal and [pick a site](http://127.0.0.1:8794/). |
| **Simulate traffic without graphics** | Run `cargo run --locked -p kwt-server -- scale 10 120 --unpaced` for two simulated minutes across ten sites. Track arrivals, power and energy in the JSON output. Use the [network interface](spec/NETWORK_INTERFACE.md) to issue commands and inspect events. |
| **Embed in Java** | [Install the local Maven SDK](sdk/java/README.md). Implement a controller with Java 17 records, run the Wasm company in the JVM or attach the browser game. |
| **Build a charging controller in Rust** | [Control one charging session](spec/EMBEDDING.md#first-rust-controller) in your application. Authorize a driver, cap power at 20 kW and check the meter. |
| **Embed a station, network or company in Rust** | The [standalone examples](tools/network/README.md#embed-the-simulation-in-rust) include their maps and run headlessly. [Connect the browser game to a native Rust company](spec/CONNECTED_PLAY.md#connect-to-a-native-rust-company) or [attach it to a Node application](spec/PROTOCOL_INTEGRATION.md#attach-the-game-to-an-existing-company). |
| **Share a live network** | Try `cargo v2-dev --network-demo` locally. In a [connected game](spec/CONNECTED_PLAY.md), one player controls the network. Other viewers can follow different vehicles, sites or meters at the same time. |
| **Test a CSMS or roaming integration** | Run a [live network](tools/network/README.md#run-a-live-network-on-your-own-servers) or embed the [private Wasm package](spec/PROTOCOL_INTEGRATION.md). Connect simulated chargers to a CSMS over OCPP and expose locations, tariffs, sessions and receipts to a roaming partner over OCPI. |

### One simulation per network

In solo play, the game runs the simulation locally. In connected play, an embedding page opens the same game with `?network`. Each tab sends requests and displays confirmed state. The host runs the clock, checks permissions and keeps credentials and saves private. Camera and selection stay local to each tab.

[![Example deployment. Browser tabs, a CSMS and a roaming partner exchange requests and confirmed state through a private host. The company owns one network with a station simulation per site.](artwork/connected-play.svg)](artwork/connected-play.svg)

Run the simulation and protocol adapters in your own application using native Rust or WebAssembly. Your host provides transport, authentication, scheduling and storage.

- [**kwt-company**](crates/kwt-company/src/company.rs) owns construction, prices, upgrades, finances and a hero at each site. It wraps [**kwt-server**](crates/kwt-server), which advances the network at 30 ticks per second and orders commands and events.
- [**kwt-engine**](crates/kwt-engine) runs one simulation world per site. It moves vehicles, handles connectors and repairs, distributes power and records meter readings. A headless run can use the network directly.
- [**kwt-ocpp**](crates/kwt-ocpp) represents one charger cabinet per endpoint using OCPP 1.6J or 2.0.1. [**kwt-ocpi**](crates/kwt-ocpi) represents the charge point operator across the network using OCPI 2.3.0. Both adapters use the same company state.

Suppose a roaming partner requests `STOP_SESSION`. An immediate `ACCEPTED` puts the request in the queue. The host checks authorization and passes the command to the simulation. The eventual outcome comes from the station. The game, the CSMS and the roaming partner can all observe the result. For recovery, [save the company, adapters and pending work together](spec/PROTOCOL_INTEGRATION.md) at the same tick.

### Nerd curtain

In a solo browser game, press **F2** or open **Nerds**. Pick an OCPI receipt, compare it with the OCPP meter readings and check the site's OpenADR grid signals during the same visit. Export the retained messages as CSV or JSONL, or open **OCPP → kwwhat** for a charging report. The [protocol feed guide](spec/PROTOCOL_FEED.md) covers tracing, filtering and exports.

## Quick start

Use Rust 1.97.1 or newer (2024 edition). Keep [Cargo.lock](Cargo.lock) and the npm lockfiles in sync with the source. Use `--locked` for reproducible Cargo builds.

The game, engine and server share [Bevy 0.20.1](https://github.com/bevyengine/bevy/releases/tag/v0.20.1) and [workspace dependencies](Cargo.toml) from crates.io. Only the game enables Northstar rendering. For browser builds, the engine enables the JavaScript backend for randomness, and Tiled reads external tilesets asynchronously. Our maps use no Zstandard compression, so the Tiled defaults stay off. See [mobile input](spec/MOBILE.md#3-ui-scale-and-pointer-coordinates) for UI compatibility details.

### Native

Install [stable Rust](https://rustup.rs/). Run `rustc --version` from inside the checkout. A directory override in a previous clone does not carry over. If your stable toolchain is older than the minimum above, run `rustup update stable`.

On Ubuntu, install the compiler and libraries for audio, input, X11 and Wayland before your first build.

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libudev-dev libasound2-dev \
  libxkbcommon-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libwayland-dev
```

From the repository root, run `cargo run --locked` for 3D or `cargo run --locked -- --2d` for the classic overhead game. The `cargo v2` alias also launches in 3D. Use `cargo v2-dev` for a muted development build. To practice a repair in isolation, run `cargo v2 --garage --mute`.

To verify a fresh checkout, run `cargo build --locked`, launch the game and close it after the operator picker appears. Run `cargo test --locked --workspace --all-features` and check that `git status --porcelain` is empty.

### WASM

Use the same Rust toolchain and Node.js 22.12 or newer. CI uses Node 24. Trunk 0.21.14 reads the project's [web configuration](Trunk.toml). Install the JavaScript tools from the committed lockfile.

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --version "=0.21.14" --locked
npm ci --prefix v2
trunk serve --locked
```

Open [3D](http://127.0.0.1:8080/?mute=1#play) in a browser with WebGL 2 and hardware acceleration. On a high-resolution tablet, try [3D at 1× resolution](http://127.0.0.1:8080/?quality=low&mute=1#play) to reduce graphics load. [Start in 2D](http://127.0.0.1:8080/?view=2d&mute=1#play) to skip the 3D downloads.

For quick browser edits, `make web-dev` serves the original models, keeps the startup packs and skips model simplification and gzip. Expect larger transfers. Use `trunk serve --locked` to check both model qualities and compressed downloads.

Run `make web` to build a matching pair of releases. Use `make web-game` or `make web-host` for just one. Both use the pinned tools from `npm ci --prefix v2`. The installed host has no runtime npm dependencies.

| Output | Where it goes |
| --- | --- |
| `target/kwt-game-web.tar.gz` | Public web root. Serve the entire extracted tree, including models and compressed files. |
| `target/kwt-host.tar.gz` | Private host. Includes Wasm, JavaScript bindings and TypeScript declarations. Run `node target/kwt-host/smoke.mjs` to try the adapters locally. |
| `target/kwt-web-release.json` | Release manifest with archive hashes, interface versions, checkpoint formats and layout revisions. |

After `make web`, run `node target/kwt-host/examples/serve.mjs` and open the printed link in two tabs. The [local embedding example](spec/CONNECTED_PLAY.md#try-the-installed-host) gives both tabs the regular 3D game, a shared company clock and separate controls. Run `node target/kwt-host/examples/protocol-host.mjs` for an offline adapter restart.

Run `node target/kwt-host/examples/dispatch.mjs` to [dispatch a driver](spec/PROTOCOL_INTEGRATION.md#add-drivers-faults-and-the-technician), start charging, fail the payment reader and recover the charger. The example checks one receipt per visit using local OCPP 1.6 and 2.0.1 replies.

For your own Node application, [attach the game to an existing company](spec/PROTOCOL_INTEGRATION.md#attach-the-game-to-an-existing-company) with `@kwt/host/node`. The game can share one simulation with [OCPP and OCPI peers](tools/network/interop/README.md).

## Work on the game

**Working on v2?** Use the [v2 release tracker](spec/V2_RELEASE_PLAN.md) to claim a task, check dependencies and record test results. Follow the [contract workflow](tools/network/README.md#changing-the-embedding-contract) for API changes. The [release guide](spec/RELEASING.md) covers versions, verification, deployment and rollback.

| From the repository root | Command |
| --- | --- |
| Check the engine, server and company without graphics | `cargo sim-check` |
| Run the three simulation libraries' unit tests | `cargo sim-test` |
| Run game library and 3D client unit tests | `cargo v2-check` |
| Run gameplay integration tests | `cargo test --locked --test gameplay` |
| Play a muted game without saving | `KW_NO_SAVE=1 cargo v2-dev` |
| Build the desktop game | `cargo build --locked` |
| Start a disposable 3D sample | `cargo v2-showcase` |
| Check all workspace features | `cargo test --locked --workspace --all-features` |
| Verify headless consumers with their own Cargo projects | `python3 tools/network/test_rust_consumers.py` |
| Check models and the site import contract | `npm test --prefix v2` |
| Build the browser game for local testing | `trunk build --locked` |
| Install the separate Playwright tools | `npm ci --prefix tests/e2e` |
| Package the matching game and private host | `make web` |
| Run the [phone and tablet projects](tests/e2e/README.md#ci-integration) on the packaged game | `python3 tools/network/check_game.py --mobile` |
| Test offline installation of the host archive | `sh tools/network/test-package.sh` |
| Verify a [release pair and peer report](tools/network/interop/README.md#verify-a-release-pair) | `make verify-release` |

The [Cargo shortcuts](.cargo/config.toml) cover local iteration. `npm run game:bundle --prefix v2` uses the same packaging script as `make web-game`. The host packaging script checks its dependency tree and uses the wasm-bindgen CLI version recorded in Cargo.lock.

- **Test a change.** Filter by name with `cargo sim-test weather::` or `cargo v2-check camera_controller`. Include station and network integration tests with `cargo sim-test --tests`. See [which target to run](spec/ARCHITECTURE.md#small-verification-loops) and the [agent guidance](AGENTS.md).
- **Edit a level.** Open [the Tiled project](assets/kw.tiled-project) in [Tiled](https://www.mapeditor.org/) and choose a [campaign map](assets/maps). See [breaker panels](spec/BREAKER_PANELS.md), [charger faults](spec/CHARGER_FAULTS.md), [driver behaviour](spec/GAMEPLAY.md) and [map authoring](spec/levels/AUTHORING.md).
- **Contribute.** Read [CONTRIBUTING.md](CONTRIBUTING.md), the [connected controls inventory](spec/controls/README.md) and the [web performance notes](v2/PERFORMANCE.md).

## License

Copyright © 2026 Relion Inc. Relion licenses its original game code, workspace crates, tools, host, artwork and locally synthesized audio under the [GNU General Public License version 3 only](LICENSE) (`GPL-3.0-only`).

Relion Inc. may also offer work it owns or has permission to relicense under separate terms, including proprietary terms. Existing GPL grants remain in effect under their terms.

The [15 Eleven Music recordings](assets/sounds/README.md#reuse) and [third-party materials](NOTICE.md) are outside this grant. Their own terms apply. No audio service account or API key is required to build or play.
