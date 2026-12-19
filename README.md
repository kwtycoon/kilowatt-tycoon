# Kilowatt Tycoon

**Run a profitable charging network in a world where everything breaks.**

A tycoon game and full-stack EV charging network simulator. Place chargers, balance a three-phase power grid, dispatch technicians, triage faults, negotiate demand charges, and keep drivers happy across multiple sites. Under the hood the simulation speaks real protocols -- OCPP 1.6J, OCPI 2.3.0, and OpenADR 3.0 -- so every session produces realistic datasets you can export and analyze.

Built with [Bevy](https://bevyengine.org/) 0.17+ in Rust. Runs native (macOS, Windows, Linux) and in the browser via WASM.

**Working on v2?** Use the [v2 release tracker](spec/V2_RELEASE_PLAN.md) to claim a task, check dependencies and record test results.

**Play in 3D** with `cargo v2` on desktop or [`trunk serve` in the browser](#wasm). Pick an [operator](v2/art/operators/README.md), place your first charger and open First Street Station. Use the station menu to rent new locations. Press **O** to meet your operator, **C** to tour the neighborhood, **F** to follow a customer, **P** to trace power and **F8** to hide the interface. **F6** switches to the overhead view in the same run. Both views share Bevy’s simulation, routing, power dispatch and ledger. The [v2 guide](v2/README.md) covers menus, controls, playtests and recordings. Regular `cargo run` starts in 2D.

**Inspect a connector** with **I** while following a charging visit or after selecting a dispenser. In **Pinout**, select a contact to match the cable socket with the vehicle pin. Scrub through the [cutaway](v2/README.md#connectors-and-wear) or try **Wear test** on a sample. Each installed lead ages separately. Operations flags worn leads for preventive replacement before they jam or need a technician.

## Why This Exists

**Play it as a game.** Kilowatt Tycoon is a management sim where depth comes from interacting systems, not tutorials. Chargers fault, transformers overheat, cables get stolen, drivers lose patience, and weather swings demand -- all at the same time. You are constantly spinning plates, triaging problems, and making imperfect decisions under pressure.

**Explore the EV charging ecosystem.** The game models what it actually takes to operate a Charging Point Operator (CPO): grid capacity limits in kVA, transformer thermal derating, phase-load balancing, TOU and demand-charge billing, four pricing strategies, solar and battery storage dispatch, and the operational chaos of support tickets, remote reboots, and technician routing. Protocol messages (OCPP boot notifications, OCPI charge detail records, OpenADR demand-response events) mirror the flows you would see in a production charging network.

**Generate datasets.** Every charger streams OCPP 1.6J messages to per-charger NDJSON logs or a WebSocket endpoint. OCPI 2.3.0 locations, sessions, CDRs, and tariffs are emitted alongside OpenADR 3.0 DER telemetry and event signals. Export to CSV from the in-game protocol feed, or pipe the logs into the bundled DuckDB analytics pipeline.

**Play a site from a CSMS.** After the [WASM setup](#wasm), run `npm --prefix v2 run viewer:mock` and choose a [location](http://127.0.0.1:8794/). The normal game opens with that site's chargers, connected vehicles and available power limits. Change traffic or walk the hero to the panel. [Add a Play button](spec/CSMS_INTEGRATION.md) or [try a read-only API](spec/VIEWER_LOCAL.md).

**Run the network pilot** with `tools/network/run.sh --demo` on macOS or Linux. Sign in to the [local console](http://127.0.0.1:8765) with the contents of the printed `operator.key` file. Two headless Bevy sites run in real time. Omit `--demo` for persistent local control. See [setup and protocol coverage](tools/network/README.md) for OCPP 2.0.1 and 1.6J, OpenADR 3.1.0 and OCPI 2.3.0.

## Quick Start

### Rust

Start by installing the `Rust` toolchain locally if you don't already have it.

One way is to use the [standalone installers](https://forge.rust-lang.org/infra/other-installation-methods.html#standalone-installers)

**Requirements:** Rust 1.85+ (2024 edition)

### Native

```bash
# Run the game
cargo run

# Run in release mode (faster)
cargo run --release

# Run game tests
cargo test

# Test the shared station simulation and native server independently
cargo test --locked -p kwt-engine
cargo test --locked -p kwt-server

# Replay two minutes at ten sites without launching the game
cargo run --locked -p kwt-server -- replay 10 120 0

# Check the shared engine and 3D client without a window or audio
cargo v2-check

# Try local changes in a muted 3D session using the same build settings
cargo v2-dev

# Open the same game on an in-process network of all built-in stations
cargo v2-dev --network-demo

# Updated/generate assets
python3 tools/build_assets.py
```

Run the quick commands from the repository root. Start with `cargo v2-check schedule` when changing plugin setup or frame order. The [architecture guide](spec/ARCHITECTURE.md#small-verification-loops) pairs each area with focused tests and a live playthrough.

Run `cargo v2 --mute`, choose an operator and select **Service shift** on the welcome card to start a new company with an on-site repair. In an existing game, open **Manage → Garage** or press **J**. To rehearse without changing your company, use `cargo v2 --garage --mute` or [local Garage practice](http://127.0.0.1:8080/?garage=1&mute=1#play). The [Garage guide](v2/README.md#garage) walks through the first work order.

Use `cargo v2 --mute` or `KW_MUTE=1 cargo run` to launch without speaker output. Native verification, captures and Codex runs are silent by default.

### WASM

Build the browser and private host releases together with `make web` from the repository root after the setup below. Use `make web-game` or `make web-host` to rebuild only one.

| Artifact | Use |
| --- | --- |
| `target/kwt-game-web.tar.gz` | Serve the regular game, including art and UI. Use `?network` for a host-supplied company. |
| `target/kwt-web-release.json` | Check the paired game, Company, OCPP, OCPI, checkpoint and map versions and verify both archive hashes. |
| `target/kwt-host.tar.gz` | Import the private host package with its JavaScript bindings, TypeScript declarations and Wasm binary. Keep this package separate from the public web root. |

Both archives have unpacked siblings in `target/`. Run `node target/kwt-host/smoke.mjs` to try OCPP 1.6J and 2.0.1 with OCPI 2.3.0. The [integration guide](spec/PROTOCOL_INTEGRATION.md) shows how to load the bindings, run the company, forward protocol messages and restore a network.

Run these commands from the repository root. The first three are one-time setup. Use Node.js 22.12+ for web asset processing.

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.21.14 --locked
npm ci --prefix v2
trunk serve
```

Open [the local game](http://127.0.0.1:8080/) in a WebGL 2 browser with hardware acceleration enabled. **Play Now** launches the full game in 3D. Use **Camera → Switch to 2D** or **F6** to change views without restarting. Choose **Play in 2D** on the landing page for a lighter launch that skips the 3D assets.

The web build bundles startup assets and generates lower-detail models in Trunk’s staging directory. A Rust-only checkout can still serve the full-size art. See the [V2 performance budget and profiler](v2/PERFORMANCE.md) for release measurements.

For a silent browser session, open [`?mute=1#play`](http://127.0.0.1:8080/?mute=1#play). WebDriver sessions open silently by default.

Direct links work with [`#play`](http://127.0.0.1:8080/#play) for 3D and [`?view=2d#play`](http://127.0.0.1:8080/?view=2d#play) for classic mode. For deployment, run `trunk build --release` and serve the entire `dist/` directory over HTTP, including `assets/` and `v2/`.

For a portable archive of that release, run `npm --prefix v2 run game:bundle`. Extract `target/kwt-game-web.tar.gz` at the web root. The same game supports [connected play](spec/CONNECTED_PLAY.md) with `?network`. The embedding page supplies live observations and handles commands. The [game control inventory](spec/controls/README.md) maps the menus, actions, notifications and remaining differences between solo and connected play.

The landing page waits for **Play** to start the engine. The 3D picker shows portraits while the station loads. **Rotate models** requests all three full models. Going straight into a company loads only your chosen operator. Keep both the original binaries and their `.gz` siblings from [the staging script](tools/stage_web_assets.sh) when deploying. The loader streams the compressed engine and falls back to the original if needed.

### Returning to your company

Choose **Continue company** to reopen your last station in build mode. Both views use the same local company. Build changes save automatically, **Menu → Save now** lets you confirm them, and **Start day** saves the opening layout. Leave during service and you'll replay that shift from the beginning. At closing, wait for **Saved on this device** on the report. You can then quit or choose **Company menu**. The next morning is ready and time away costs nothing.

Look for a booking or repair goal on the report. On your next visit, take the job or skip it. Fully charge a group on time to earn a stand and regular customers. For a separate three-day run, choose **Weekly challenge**. The best result stays on this device. The previous four weeks are available for practice.

Browser saves belong to this browser profile and site address. Clearing the site's data removes them. Native builds use the local application data folder. See [saves, recovery and challenge rules](spec/RETURN_VISITS.md) for locations, backup instructions and test commands.

### Nerd curtain

In either browser view, press **F2** or tap **Nerds** on the right edge. The tab moves to the left while you inspect a charger. Build a charger, open the station and watch the messages arrive. Times use the simulated UTC clock.

Select a number above the chart to plot it, then click or tap a point to open the message behind that reading. To investigate a spike, select **Peak** or focus the chart and press **Enter**. The display pauses on the original message, even if it’s several pages back.

| Protocol | What to explore |
| --- | --- |
| OCPP 1.6J | **Chargers** shows each charge point’s latest status and reading. Inspect a transaction to see its meter samples, paired replies and errors. |
| OpenADR 3.0 | **Signals** shows the latest prices, grid requests and reports for each site. Choose **Signal history** to chart the grid rate, retail price, carbon intensity or meter readings. Add solar and storage to see generation, dispatch and battery charge. |
| OCPI 2.3.0 | **Sessions** shows one row per visit. Open a charge detail record to see the published tariff, average rate and final bill. Trace the visit to inspect authorization and running totals. An interrupted visit can show delivered energy with no charge. |

Open an OCPI receipt or an OCPP `StopTransaction` to compare the bill’s energy with the change in the charger’s meter, to the nearest Wh. A match requires the same charger, driver token and start time. Select **OCPP · Txn** for the meter readings or the **OpenADR** site peak for grid reports during that visit. Site demand includes other vehicles, solar and storage.

Each site numbers its own chargers. The network keeps the original IDs at the first site and prefixes later ones with the site number. For example, `chg_01` and `s2-chg_01` identify two different chargers. The port registry records sales and keeps the original commissioning date across reboots.

Press **/** to search decoded fields and raw payloads. Filter by source, message type or **Issues**. Open an OCPI incident to see the site and check its chargers for OCPP faults. Opening a record or scrolling back holds the display while the simulation continues. **Resume** catches up, **←** and **→** step between records, and **Esc** backs out. Press **F2** to return to the game.

Each protocol retains a rolling history in this browser tab, roughly 16 MiB per protocol. **Export** saves all retained messages as CSV or the matching rows as CSV or JSONL, including both halves of paired calls. OCPP also offers the port registry. A new game or reload clears the history.

### Charging overview with kwwhat

Open **F2 → OCPP → kwwhat** to analyze all retained OCPP messages. The game keeps running. The report holds a snapshot so you can move between the numbers and their source messages. **Resume** returns to live data.

- Select a site to compare visit success, minute-weighted uptime, energy delivered and the share of rated capacity used. An active visit stays out of the completed totals.
- Filter visits by end date or outcome. Select a visit to inspect its transaction and follow the links to the OCPI receipt and OpenADR grid readings. **Return to kwwhat overview** restores your filters.
- Select an interruption to see the fault or the last message before a communications gap. Choose a port to open its status history.
- **Inputs · ZIP** exports the entire snapshot as four CSVs for the [upstream kwwhat demo](https://github.com/appspace/kwwhat/tree/main/demo). You can also use **OCPP → Export → kwwhat inputs · ZIP** directly.

Analysis runs in the browser. The first report downloads DuckDB-Wasm and its JSON extension. ZIP export loads a compression library. The game sends no logs to these providers. See [kwwhat tools](tools/kwwhat/README.md) for offline checks, definitions and upstream refresh instructions.

### Level editing

Grab a copy of [Tiled](https://github.com/mapeditor/tiled/releases/tag/v1.11.2) and install it locally.

Open the tiled project in the root of the `/asset` directory, or create a new one as you see fit!

## Levels

Four sites with escalating difficulty -- from a free parking lot in a US suburb to a scooter charging hub in Ho Chi Minh City. See the [Levels Overview](spec/levels/levels.md) for screenshots and summaries of each.

| # | Site | Difficulty | Capacity | Details |
|---|------|------------|----------|---------|
| 1 | First Street Station | Easy | 1,500 kVA | [design doc](spec/levels/01_first_street.md) |
| 2 | Quick Charge Express | Medium | 500 kVA | [design doc](spec/levels/02_quick_charge_express.md) |
| 3 | Central Fleet Plaza | Hard | 3,000 kVA | [design doc](spec/levels/03_central_fleet_plaza.md) |
| 4 | Scooter Alley | Expert | 800 kVA | [design doc](spec/levels/04_scooter_alley.md) |

## Project Structure

```
src/
├── components/     # ECS components (Charger, Driver, Ticket, etc.)
├── systems/        # Game logic (charging, movement, power dispatch)
├── resources/      # Global state (GameClock, MultiSiteManager)
├── ui/             # User interface
└── states/         # Game state machine

assets/             # Sprites, icons, tiles (SVG + PNG)
spec/               # Design documentation
```

## Documentation

| Document | Description |
|----------|-------------|
| [GDD_COMPLETE.md](spec/GDD_COMPLETE.md) | Full game design document |
| [ARCHITECTURE.md](spec/ARCHITECTURE.md) | Technical architecture, plugins, systems |
| [SPEC_GRID_POWER.md](spec/SPEC_GRID_POWER.md) | Electrical simulation and power economics |
| [SPEC_DEMAND_CHARGES.md](spec/SPEC_DEMAND_CHARGES.md) | Demand charge mechanics and UX |
| [SPEC_OPERATIONS.md](spec/SPEC_OPERATIONS.md) | Remote actions, tickets, technicians |
| [SPEC_SYSTEMS.md](spec/SPEC_SYSTEMS.md) | Emotions, traffic, pathfinding |
| [SPEC_SANDBOX_MVP.md](spec/SPEC_SANDBOX_MVP.md) | MVP session design and sandbox parameters |
| [ECOSYSTEM.md](spec/ECOSYSTEM.md) | Site types and world systems |
| [STYLE_GUIDE.md](spec/STYLE_GUIDE.md) | Art style guide |

## Contributing

Anyone and everyone is welcome to contribute! Please review the [CONTRIBUTING.md](./CONTRIBUTING.md) document for more details. The best way to get started is to find an open issue, and then start hacking on implementing it. Letting other folks know that you are working on it, and sharing progress is a great approach. Open pull requests early and often, and please use GitHub's draft pull request feature.

## License

GNU General Public License version 3 (GPL-3.0-only)

The in-game music recordings have [separate terms and credits](assets/sounds/README.md). Station effects are synthesized in Rust. The [audio tools](tools/audio/README.md) are optional. No API key is needed to build or play.
