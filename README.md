# Kilowatt Tycoon

**Run a profitable charging network in a world where everything breaks.**

A tycoon game and full-stack EV charging network simulator. Place chargers, balance a three-phase power grid, dispatch technicians, triage faults, negotiate demand charges, and keep drivers happy across multiple sites. Under the hood the simulation speaks real protocols -- OCPP 1.6J, OCPI 2.3.0, and OpenADR 3.0 -- so every session produces realistic datasets you can export and analyze.

Built with [Bevy](https://bevyengine.org/) 0.17+ in Rust. Runs native (macOS, Windows, Linux) and in the browser via WASM.

**Play the native game in 3D** with `cargo v2`. Pick an [operator](v2/art/operators/README.md), place your first charger and open First Street Station. Use **Sites** to expand across all four maps. Press **O** to meet your operator, **C** to tour the neighborhood, **F** to follow a customer, **P** to trace power and **F8** to hide the interface. **F6** switches to the overhead view in the same run. Both views share Bevy’s simulation, routing, power dispatch and ledger. The [v2 guide](v2/README.md) covers menus, controls, playtests and recordings. Regular `cargo run` starts in 2D.

**Inspect a connector** with **I** while following a charging visit or after selecting a dispenser. In **Pinout**, select a contact to match the cable socket with the vehicle pin. Scrub through the [cutaway](v2/README.md#connectors-and-wear) or try **Wear test** on a sample. Each installed lead ages separately. Operations flags worn leads for preventive replacement before they jam or need a technician.

## Why This Exists

**Play it as a game.** Kilowatt Tycoon is a management sim where depth comes from interacting systems, not tutorials. Chargers fault, transformers overheat, cables get stolen, drivers lose patience, and weather swings demand -- all at the same time. You are constantly spinning plates, triaging problems, and making imperfect decisions under pressure.

**Explore the EV charging ecosystem.** The game models what it actually takes to operate a Charging Point Operator (CPO): grid capacity limits in kVA, transformer thermal derating, phase-load balancing, TOU and demand-charge billing, four pricing strategies, solar and battery storage dispatch, and the operational chaos of support tickets, remote reboots, and technician routing. Protocol messages (OCPP boot notifications, OCPI charge detail records, OpenADR demand-response events) mirror the flows you would see in a production charging network.

**Generate datasets.** Every charger streams OCPP 1.6J messages to per-charger NDJSON logs or a WebSocket endpoint. OCPI 2.3.0 locations, sessions, CDRs, and tariffs are emitted alongside OpenADR 3.0 DER telemetry and event signals. Export to CSV from the in-game protocol feed, or pipe the logs into the bundled DuckDB analytics pipeline.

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

# Run tests
cargo test

# Updated/generate assets
python3 tools/build_assets.py
```

### WASM

Test the game locally in the browser:

```bash
trunk serve
```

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
