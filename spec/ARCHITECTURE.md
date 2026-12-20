# Kilowatt Tycoon architecture

## Design philosophy

**Reuse what exists. Compose the pieces.** When adding a capability, first ask who already owns each fact, rule and interaction. Build the smallest adapter that lets those owners work together.

* **Keep one owner for each decision.** The game and native simulator share the engine's rules. Viewing a remote network must leave its clock and controls with the server. Starting a game from a snapshot creates a new company with its own clock and decisions.
* **Adopt existing standards at the level that fits.** Start with a protocol where it is already deployed. Otherwise reuse its objects, field names, identifiers, units and meanings. A partner can supply the useful fields through its existing API. Implementing a subset does not establish protocol compliance.
* **Separate integration from presentation.** Keep credentials, provider-specific joins and transport in adapters. The game chooses the camera, representative vehicle art and bay placement. Add a shared field only when an actual use case needs it. Record its owner and meaning.
* **Prove reuse incrementally.** Connect one real producer and one consumer, exercise failures and compare against the original path before extracting more. Leave the game playable at each step.

The [browser handoff](BROWSER_VIEWER.md) composes OCPI Locations and Sessions, optional OCPP measurements and the existing v2 game. The host supplies opening conditions once. The same Bevy world handles everything that follows. The [CSMS guide](CSMS_INTEGRATION.md) walks through the integration.

## Where the game runs

The desktop and browser games use one Bevy world. [The executable](../src/main.rs) installs [ChargeOpsPlugin](../src/lib.rs) for the simulation and shared UI. The 3D build adds [LivePlugin](../v2/live/mod.rs). Switching views with F6 keeps the company, entities, work orders and clock.

Start with the code that owns the decision. A player can reach the same operation from the classic sidebar, a 3D control, a shortcut or a saved company.

| Change | Shared state and rules | 3D entry points |
| --- | --- | --- |
| Start a shift, open a menu, continue tomorrow | [Playing lifecycle](../src/states/playing.rs), [day report](../src/states/day_end/), [checkpoints](../src/save.rs) | [Deck](../v2/live/deck.rs), [menu](../v2/live/menu.rs), [summary](../v2/live/summary.rs) |
| Add a lot or change traffic | [TMX loader](../crates/kwt-engine/src/grid/map.rs), [site grid](../crates/kwt-engine/src/grid.rs), [root and route ownership](../src/systems/site_roots.rs), [vehicles](../src/systems/northstar_movement.rs) | [Terrain](../v2/live/terrain.rs), [traffic](../v2/live/traffic.rs) |
| Price, place or sell equipment | [Catalog](../crates/kwt-company/src/resources/build_state.rs), [build transactions](../crates/kwt-company/src/systems/build_input/transaction.rs), [sales](../crates/kwt-engine/src/grid/sale.rs) | [Build preview](../v2/live/input.rs), [equipment](../v2/live/equipment.rs), [service opening](../v2/live/garage/shift.rs) |
| Change an upgrade, promotion or prerequisite | [Station upgrades](../crates/kwt-company/src/resources/site_upgrades.rs), [purchase controls](../src/ui/sidebar/upgrades_panel.rs) | [Comparison cards](../v2/live/upgrades/catalog.rs), [gallery](../v2/live/upgrades/panel.rs) |
| Change rental prices or location controls | [Listings and ownership](../crates/kwt-company/src/resources/multi_site.rs), [rent confirmation](../src/ui/sidebar/rent_panel.rs), [property tabs](../src/ui/site_tabs.rs) | [Locations sheet](../v2/live/locations.rs) |
| Change actual kW, energy or receipts | [Dispatch](../src/systems/power_dispatch.rs), [sessions](../src/systems/driver.rs), [utility billing](../src/systems/utility_billing.rs), [ledger](../crates/kwt-company/src/resources/ledger.rs) | [Energy view](../v2/live/energy.rs), [power map](../v2/live/power_map.rs) |
| Change a fault, authorization, repair or price | [Requests](../crates/kwt-company/src/resources/repair_requests.rs), [dispatch](../src/systems/technician/dispatch.rs), [technician](../src/systems/technician.rs), [hero](../src/systems/technician/hero.rs), [Garage settlement](../src/systems/garage/settlement.rs) | [Operator orders](../v2/live/host/orders.rs), [plug handling](../v2/live/handling.rs), [Garage](../v2/live/garage.rs) |
| Change save data or repeat visits | [Snapshot](../src/save/snapshot.rs), [storage](../src/save/storage.rs), [regulars](../src/returns.rs), [weekly challenge](../src/weekly.rs) | [Welcome](../v2/live/welcome.rs), [regulars](../v2/live/regulars.rs) |

The [Quick Charge Express sample](../v2/README.md#quick-charge-express-sample) runs in the live game. Its [3D geometry](../v2/bevy/) is imported by [LivePlugin](../v2/live/mod.rs).

The [company library](../crates/kwt-company/src/lib.rs) owns campaign data, quotes, settlement and the full network authority. The client re-exports shared resources and owns loaded assets, session validation, projections and local feedback. A host uses the [Rust examples](../tools/network/README.md#embed-the-simulation-in-rust) or the [Wasm bindings](../examples/wasm_company.rs). Run `cargo test --locked -p kwt-company` when changing these rules.

## Small verification loops

Pick the test target before filtering by name. An unqualified `cargo test <name>` can compile every integration executable first. Check the count in the result, especially for feature-gated tests. If you already know which test you need, run it directly. [Cargo check](https://doc.rust-lang.org/cargo/commands/cargo-check.html) skips the final executable and can have its own cold start.

| What changed | Fast feedback from the repository root | When to go wider |
| --- | --- | --- |
| Engine rules | `cargo test --locked -p kwt-engine --lib charging::` | For a running station use `cargo test --locked -p kwt-engine --features northstar --test simulation -- driver_plans::`. |
| Network or campaign | `cargo test --locked -p kwt-server --lib operations::` or `cargo test --locked -p kwt-company --lib demand::` | Exercise the network with `cargo test --locked -p kwt-server --test network -- traffic::`. Include affected callers if a shared type, operation or save changed. |
| Several simulation layers | `cargo sim-check` for compiler errors or `cargo sim-test weather::` for behavior | `cargo sim-test --tests` includes integration tests. These commands keep one engine, server and company dependency graph without graphics. |
| Protocol adapters | `cargo test --locked -p kwt-ocpp --test roundtrip`, `cargo test --locked -p kwt-openadr --test ven` or `cargo test --locked -p kwt-ocpi --test integration` | Check [host contracts](../tools/network/README.md#changing-the-embedding-contract) for public API changes. |
| Game systems or classic UI in `src/` | `cargo test --locked --lib camera_controller` | `cargo test --locked --test gameplay -- marina_test::` selects a module in the shared gameplay executable. Drop the filter to run all groups. |
| Desktop entry point or `v2/live/` | `cargo check --locked --bin kilowatt_tycoon` or `cargo test --locked --bin kilowatt_tycoon parts_instructions` | `cargo v2-check` runs both client unit-test targets. Check the changed interaction in play. |
| Control declarations or evidence links | `cargo test --locked --test control_inventory` | This [test-only package](../tests/inventory/Cargo.toml) reads the source and catalog. Run the linked behavior checks separately. |
| Local browser behavior | `make web-dev` | `trunk serve --locked` exercises both art qualities and gzip. Use the paired release for installed-host checks. |

Keep using the same package selection during an edit session. Switching packages can [change dependency features](https://doc.rust-lang.org/cargo/reference/features.html#feature-unification). In the simulation tests a private company change rebuilds the company, a server change can rebuild the server and company, and an engine change can rebuild all three. Moving to the game adds the Bevy renderer. Put related cases in the existing [integration test targets](https://doc.rust-lang.org/cargo/reference/cargo-targets.html#integration-tests) to share a link step. Each module name works as a filter.

Keep the existing Cargo target directory. Separate captures with `KW_VERIFY_DIR` and saves with `KW_SAVE_DIR`. For multiple package outputs in the same checkout, use the same absolute [`CARGO_BUILD_BUILD_DIR`](https://doc.rust-lang.org/cargo/reference/build-cache.html) across builds while changing `CARGO_TARGET_DIR`. This shares intermediate files. Each output still owns its staged web assets and archives. Check `cargo build --locked --timings` or add `--timings` to the slow test command to see what Cargo rebuilt.

The [Cargo shortcuts](../.cargo/config.toml), native playtests and plain Cargo commands use the same [development settings](../Cargo.toml). Local builds keep file and line information in workspace backtraces. Use `CARGO_PROFILE_DEV_DEBUG=2 cargo build --locked` for full workspace debug info. That choice incurs a rebuild. Profile frame rates in a release build.

The normal desktop build and the full workspace tests share the renderer. `cargo run-native` opts into [Bevy dynamic linking](https://bevy.org/learn/quick-start/getting-started/setup/#enable-fast-compiles-optional) separately. Switching to it mid-session can compile a second copy of much of Bevy. For faster feedback on game logic, select the owning test target above before switching linkers.

Use `cargo v2-dev` for muted play with your normal native company. For a disposable playthrough use `KW_NO_SAVE=1 cargo v2-dev`. To test persistence without touching that company, set `KW_SAVE_DIR` to a separate folder for both launches. The [return check](../v2/tools/verify-live.sh) creates and cleans up its own test folder. Browser saves belong to the origin, so use the same hostname and port when testing a reload.

Use `v2/tools/verify-live.sh --list` to find a rendered check. For routine verification, `v2/tools/verify-live.sh --logs-only smoke upgrades` renders and reads back frames while skipping image encoding and storage. Omit `--logs-only` to inspect screenshots. Set `KW_VERIFY_DIR` to a fresh folder per run for isolated output.

Register each new scenario once in the runner's standard or variant list. Attach [save_still](../v2/live/verify.rs) to the screenshot request. Keep checks and completion callbacks on `ScreenshotCaptured` so they run in both modes. A file write failure fails an image-producing run.

| Change | First check | Follow-up |
| --- | --- | --- |
| Plugin registration or update order | `cargo v2-check schedule` | `v2/tools/verify-live.sh smoke` |
| Operator setup, pause, continue, backup recovery | `cargo v2-check -- states::playing setup_isolates save::` | `v2/tools/verify-live.sh return menus` |
| Traffic and site switching | `cargo v2-check -- site_roots queue_test scene::tests` | `v2/tools/verify-live.sh sites open-days` |
| Equipment, resale or upgrades | `cargo v2-check -- build_input placement_guide guide_tracks_ upgrade radial_menu::tests` | `v2/tools/verify-live.sh shift upgrades management` and the browser test matching `3D transformer sale` |
| Property listings and purchases | `cargo v2-check -- rent_panel fleet_offers_follow` | [Browser gameplay](../tests/e2e/specs/gameplay-flow.spec.ts) buys a second lot in 2D and revisits all five after a 3D reload |
| World camera and controls | `cargo v2-check -- camera_controller overhead_camera navigation host::orders host::motion::body` | `v2/tools/verify-live.sh navigation management` |
| Repair or billing | `cargo v2-check -- hero_incidents garage:: utility_billing` | `v2/tools/verify-live.sh preopen shift hero` |
| Broader regression check | `cargo v2-check --no-fail-fast` | `cargo v2-check -- --ignored` for long traffic, weekly and cable sweeps |
| Browser compatibility | `cargo check --locked --target wasm32-unknown-unknown --features v2 --bin kilowatt_tycoon` | Build with Trunk and exercise the [browser tests](../tests/e2e/) |

The quick command runs library and live binary tests. CI also builds integration tests. The [core schedule tests](../src/systems/schedule/tests.rs) check selected shared writers and the state gates. The [client test](../v2/live/schedule_test.rs) initializes the actual plugin schedules without a GPU. A valid schedule can still produce a bad visual result or charge the wrong price. Use the live checks for player actions. The return check owns a disposable company across two native processes.

### Browser checks

Run Playwright from `tests/e2e`. Install dependencies with `npm ci` and `npx playwright install chromium` on first use. `npm run check` type-checks the browser tests without a game build. By default the [browser configuration](../tests/e2e/playwright.config.ts) starts Trunk on port 8080 if needed and runs Chromium with SwiftShader. Set `BASE_URL` to point to another running build. Each test gets its own isolated browser storage.

```sh
cd tests/e2e
npx playwright test --project=iphone-14-landscape --workers=1 -g '3D station picker'
```

On a Mac, prefix the test command with `KW_E2E_MODE=metal` to use the GPU. For a second browser engine, install `npx playwright install webkit` and use `KW_E2E_MODE=webkit`. This mode runs only the landscape phone project. The simulated viewport still needs a separate check on physical hardware.

Use the [shared game fixture](../tests/e2e/game.ts) for gameplay tests. It catches uncaught exceptions and engine failures across tabs and reloads. The bridge exposes observations only. Press once, wait for the expected state and assert the exact charge after release. Check a reload or a second view for operations that should persist.

## Game flow

```text
Loading ── company selection and restoration ──> Playing
                                                 ├─ pause ────> Paused ── resume ──> Playing
                                                 ├─ closing ──> DayEnd ── next day ─> Playing
                                                 ├─ terminal result ──> GameOver ──> Loading
                                                 └─ leave or change company ────────> Loading
```

[Loading](../src/states/loading.rs) prepares assets. [Save lifecycle](../src/save/lifecycle.rs) resets the previous world on reentry and applies the chosen launch on exit. The operator picker is a `SetupStep` overlay during `Playing`. A new visit to `Playing` can mean three different things.

| Previous state | Work on entering play |
| --- | --- |
| Loading | Use restored sites or rent the starter lot. Attach site roots before restoring equipment. Set the day baseline and build the view. |
| DayEnd | The overnight advance has run. Take the new accounting and achievement baseline and open the next weekly shift if applicable. |
| Paused | Keep the same shift, declined offers, navigation, work and achievement baseline. |

The pause menu, clock speed, and whether the station is open are independent. An existing end result can still take the player to GameOver before opening or at zero speed. Before opening, players can build, authorize a repair or book a technician. A clock pause stops timed work. The menu suspends play and keeps the view visible. A pending report takes priority over a menu click.

### Save boundary

The durable position is a playable morning. The shared Start Day control and the service shift both use `begin_shift` to validate the site and attribute its receipts. The first live tick follows the opening checkpoint in `Last`. A menu press in that frame still permits the checkpoint. Leaving during an active shift restores the saved morning. At close, settlement runs before the next morning is captured.

Keep runtime entity IDs out of saved relationships. Resolve hardware by site and charger ID after the new roots exist. A repair also belongs to a particular fault and occurrence time. Queues and avatars can be rebuilt from approved requests. Repeated input must never buy parts twice, and a replacement fault must receive its own authorization.

[Storage](../src/save/storage.rs) keeps two generations of the current format. The [recovery tests](../src/save/tests/recovery.rs) exercise an interrupted Marina repair, verify that a round trip preserves the serialized fields and check replacement and backup behavior. See [the writer checklist](RETURN_VISITS.md#when-changing-saved-fields) before editing persistent state.

## Architecture review and remaining work

The [post-upgrade review](ARCHITECTURE_REVIEW.md) maps every crate and the main module groups to their owners. It tracks the autosave and replay fixes, then prioritizes host retries, construction, accounting and Company extraction with tests for each change.

The main sources of fragile behavior were dependencies hidden in UI registration, multiple writers for derived state, duplicated pricing rules and tests that arranged systems differently from a live shift. The update schedule, company lifecycle, navigation grid, purchase logic and repair checks give those decisions specific owners.

| Next boundary | Why it matters | How to verify a change |
| --- | --- | --- |
| Displayed and historical prices | The save format records installed models, so a later balance change can affect their resale value. | When repricing hardware, load an earlier company and compare the individual and whole-site sales. Decide whether existing models should retain historical prices. |
| Physical contact in 3D | Hands, cables and technician movement cross the frame boundary. Moving a visual system can change when gameplay sees contact. Keep that handoff explicit in tests. | Replay the same repair paused, running, at low frame rates and after switching views. |
| Large driver, technician and Garage modules | Pricing, journey state, input and drawing evolve for different reasons. Extract one decision at a time when changing it, retaining the public entry point. | Cover one complete customer or repair lifecycle first, including cancellation and recovery. |
| Random incidents and routing | An unrecorded draw makes a rare failure hard to reproduce. Capture the layout, actor states, clock and random input with a failure. | Use a [fixed queue](../src/systems/northstar_movement/queue_test/closing.rs) alongside the randomized traffic checks. Incident replay still needs a reproducible input stream. |

## Components and ownership

| Authority | Owns | Common mistakes |
| --- | --- | --- |
| [Charger](../crates/kwt-engine/src/charger.rs) and [hardware](../crates/kwt-engine/src/charger/) | Fault, real power allocation, connector state, rack capacity, wear and installed parts | A displayed rating is a ceiling. Use the live allocation to meter power. Check which connector the customer holds. |
| [Driver](../crates/kwt-company/src/components/driver.rs), [traffic](../src/components/traffic.rs) and [emotion](../src/components/emotion.rs) | Visit, vehicle, parking reservation, route and patience | A parked driver can still be plugging in, withdrawing or asking for help. A free-looking model does not imply an available bay. |
| [Power](../crates/kwt-engine/src/power.rs) and [site energy](../crates/kwt-company/src/resources/site_energy.rs) | Transformer and site load, solar, batteries and demand | Keep instantaneous power, energy over a time interval and the peak used in billing distinct. |
| [Ticket](../src/components/ticket.rs) and [repair registry](../crates/kwt-company/src/resources/repair_requests.rs) | Customer support and authorization for physical work respectively | Resolving the complaint alone cannot buy parts, release a jammed lead or restore the cabinet. |
| [Technician state](../crates/kwt-company/src/resources/technician.rs) and [avatar](../src/components/technician.rs) | A global worker and its physical representation on a lot | Removing an avatar must leave the authorized work recoverable. Each worker gets one movement source at a time. |
| [Site](../crates/kwt-engine/src/site.rs) and [charger index](../src/hooks/charger_hooks.rs) | Site root, ownership and lookup by site plus local ID or position | Bay labels and pad coordinates repeat. Store stable IDs in a checkpoint and rebind entities during restore. |
| [Robber](../src/components/robber.rs) and [hacker](../src/components/hacker.rs) | Actor type, target and stage of the incident | Test intervention before and after physical contact. Replacing a target invalidates a pending interaction. |

### Follow a purchase through the engine

1. [BuildTool](../crates/kwt-company/src/resources/build_state.rs) maps each tool to a model and base price. The model determines the anchor tile and footprint. The [cable kit](../crates/kwt-company/src/systems/garage.rs) prices the same number of leads that the [installed charger](../crates/kwt-engine/src/charger/connector.rs) exposes.
2. The [placement guide](../src/ui/sidebar/build_panels/placement.rs) caches legal anchors for the current site, grid revision, tool and affordability. Both 3D marker systems consume that list. The player can still select the base charger to remove an expensive option.
3. [Placement](../crates/kwt-company/src/systems/build_input/transaction.rs) resolves the tile and installed price again on each click. The [engine](../crates/kwt-engine/src/equipment.rs) installs the equipment and reconciles the physical entities. A failed placement leaves the ledger untouched. The service shift stages every item on a copy of the lot and commits one payment after the whole setup passes opening checks.
4. [Sale targeting](../crates/kwt-engine/src/grid/sale.rs) checks the installed layer and footprint before removal. A roof comes off before the charger beneath it. Selling a charger restores its original surface. A destroyed transformer has no resale value, and its replacement has a new installation identity.
5. Resale currently pays half the **current catalog base price** per sellable item. Custom finishes and optional cable guides add no resale credit. A whole-site sale also credits 20% of that site's lifetime revenue. A noncatalog scenario transformer has no purchase price to refund. Saves keep the model and rating, so changing catalog prices also affects existing companies. Historical-cost refunds would require saving the amount paid and migrating older saves.
6. [SiteUpgrades](../crates/kwt-company/src/resources/site_upgrades.rs) owns prices, prerequisites, repeat promotions and billing. A [locked strategy control](../src/ui/sidebar/strategy_panels.rs) carries one offer for the overhead label and the 3D preview link. The viewed station determines which controls are unlocked. A card previews a copy. Buying a locked upgrade never purchases its prerequisites. The UI checks that the player is still viewing the reviewed site, then requests a purchase against the live balance.
7. Both charger inspectors share the [button handler](../src/ui/radial_menu.rs). It ignores a press from a previous selection and consumes the current selection on success. [Cable protection](../src/systems/charger.rs) uses the equipment ledger and the same depreciation rule. [Interaction tests](../src/ui/radial_menu/tests.rs) cover simultaneous presses and changes of target.

[Purchase tests](../src/systems/build_input/economy_tests.rs) exercise every tool at the exact price and one dollar short, repeated clicks, layered sales, a replacement on the same pad and a partially blocked opening order. [Browser gameplay](../tests/e2e/specs/gameplay-flow.spec.ts) crosses the view and save boundaries using real input.

### Follow a repair through the engine

1. A fault creates or reuses a [request](../crates/kwt-company/src/resources/repair_requests.rs) on a specific charger. Repeated detection of the same incident preserves the request and payment history. A replacement incident cancels the earlier request. For a legacy fault with no occurrence time, the first observation supplies a stable time.
2. [Dispatch](../src/systems/technician/dispatch.rs) verifies the request, charger and current incident before accepting a booking. A closed station can keep the booking. Paid travel and normal dispatch parts wait for an open, running shift. A manual [Garage callout](../src/systems/garage/settlement/callout.rs) has its own approved scope and completion bill.
3. [Travel and field work](../src/systems/technician.rs) validate the active job. The [operator](../src/systems/technician/hero.rs) bills on completion. Both routes must agree on the current incident, any prepaid parts and who owns the job.
4. [Cleanup](../src/systems/technician/cleanup.rs) retires missing targets and avatars. It has no access to the company balance. Dispatch can pick up a surviving booking later in that frame when play permits.
5. Terminal requests stay available for history. Live scans use the active index. Closing a request goes through `resolve` so the outcome, timestamp and active index change together. [Checkpoint validation](../src/save/snapshot.rs) rejects duplicate request IDs and more than one current request for the same site and charger.
6. The [service card](../v2/live/garage/flow.rs) can present a fresh invoice and a new outage together. The map pin and Open action target the outage. Dismiss clears the receipt without deferring the new job.

The [incident checks](../src/systems/hero_incidents.rs) exercise wrong-site input, duplicate messages, replacement faults, selling hardware, and resuming with a lost queue. The [save tests](../src/save/tests.rs) check that those relationships survive loading into another world.

## Systems (`src/systems/`)

The [engine schedule](../crates/kwt-engine/src/schedule.rs) owns frame order. The [game](../src/systems/schedule.rs) supplies the run conditions for each phase. Register simulation work in the appropriate set. Add an explicit dependency between operations inside a phase when one consumes the other's result. A skipped phase still orders its neighbours.

| Order | Phase | Work |
| --- | --- | --- |
| 1 | SiteUpdate, Input | Switch properties, remove sold sites, ensure roots, read normal play controls. |
| 2 | TimeUpdate, Environment | Advance an open, running station and its conditions. |
| 3 | BuildInput, GridSync | Apply placement and sale, then update equipment and navigation before any new reservation. |
| 4 | DriverSpawn, Northstar PathingSet, MovementUpdate, Arrival | Book bays, plan paths, move and only then process arrivals. |
| 5 | ChargerUpdate, PowerDispatch, ChargingUpdate | Apply faults and capacity limits, allocate power and meter sessions. |
| 6 | PatienceUpdate, TicketUpdate, PowerUpdate, UtilityBilling | Account for customer outcomes, equipment load and utility costs. |
| 7 | ActionExecution | Process remote actions and requests. Dispatch takes priority over competing hero work. Closed stations can still accept bookings and hero repairs. |
| 8 | WinLoseCheck, EndOfShift | Evaluate results and let departing traffic clear before the report. |
| 9 | SpriteUpdate, UiUpdate | Present current state and accept Start Day after the simulation phases. |

The client uses PreUpdate for gestures, PostUpdate for camera, handling and scene work, and Last for checkpoints and the read-only [browser bridge](../src/systems/test_bridge.rs). A browser animation callback can run before Bevy has projected the next camera frame. In a browser test, wait for the expected control or projected position before a single click. See the [navigation flow](../tests/e2e/specs/gameplay-flow.spec.ts).

Each press of Escape should reach one handler. Once the visible panel has had a chance to close, [build input](../src/systems/build_input.rs) cancels an active tool or drag and consumes the press in either view. [Pause](../src/states/mod.rs) runs after build input. The [schedule regression](../src/systems/schedule/tests.rs) checks consecutive presses. The browser test `3D transformer sale` buys in 3D, reloads, sells in the overhead view, checks Escape twice and reloads again to verify the refund.

A plugin can register systems at any time during setup. Establish dependencies in the schedule, including dependencies between systems that live in different plugins.

Bevy evaluates a shared run condition once for a whole group. If one system removes a resource, the rest of the group can lose access during that same frame. The [operator picker](../src/states/character_setup.rs) reads the selection, handles Next and text input, and finally submits the name and removes `SetupStep`. The [native checks](../v2/tools/verify-live.sh) fail on system errors even if the rest of a playthrough succeeds.

### Key System Files

| File | Purpose |
|------|---------|
| `time.rs` | Game clock and speed control |
| `driver.rs` | Driver spawning, arrival, departure, queue assignment |
| `charger.rs` | Charger state, faults (scripted/stochastic), cooldowns, reliability |
| `power_dispatch.rs` | Power allocation with solar/BESS integration |
| `power.rs` | Transformer thermal model, phase balancing |
| `utility_billing.rs` | Energy cost and demand charge calculation |
| `ticket.rs` | Support ticket SLA tracking |
| `technician.rs`, `technician/` | Dispatch, travel, field repairs, completion and cleanup |
| `actions.rs` | Remote action processing |
| `scene.rs` | Grid-to-entity synchronization, infrastructure gauges |
| `northstar_movement.rs` | bevy_northstar pathfinding integration |
| `site_switching.rs` | Multi-site switching and sale cleanup |
| `world_camera.rs` | Overhead camera layout, framing and viewport scaling |
| `site_visibility.rs` | Entity visibility per site |
| `site_roots.rs` | Site root entity management |
| `ambient_traffic.rs` | Background vehicle simulation |
| `emotion.rs` | Driver emotional state evaluation |
| `win_lose.rs` | Win/lose condition checking (**currently a no-op stub**) |
| `demand_warnings.rs` | Demand charge monitoring and warning events |
| `robber.rs` | Robber spawning, movement, stealing, cleanup |
| `achievements.rs` | Achievement checking |
| `interaction.rs` | Charger click selection, keyboard shortcuts |
| `sprite.rs` | All sprite spawn/update systems (vehicles, chargers, VFX) |
| `build_input.rs`, `build_input/transaction.rs` | Pointer, previews, purchases, starter orders and refunds |
| `tiled_maps.rs` | Tiled map spawning and visibility |
| `screenshot.rs` | Screenshot automation |
| `environment.rs` | Weather, temperature, news events |

---

## Resources (`src/resources/`)

### Core Game State

| Resource | Purpose |
|----------|---------|
| `GameClock` | Game time, day counter, speed (Normal=1440x, Fast=2880x) |
| `GameState` | Economy (cash, revenue), reputation, session stats, daily history |
| `MultiSiteManager` | Multi-site management (owned sites, viewed site) |
| `BuildState` | Build mode state (open/closed, placement mode) |
| `PlayerProfile` | Character selection, player name, leaderboard ID |

### Per-Site State (in `SiteState`)

Each owned site maintains independent state.
- `SiteGrid`: Tile-based placement grid
- `ChargerQueue`: Driver queues per charger type
- `DriverSchedule`: Site-specific driver spawn schedule
- `UtilityMeter`: Energy cost and demand charge tracking
- `SiteEnergyConfig`: Solar/BESS configuration
- `SiteUpgrades`: O&M tier, purchased upgrades
- `ServiceStrategy`: Player strategy (pricing, power density, maintenance, amenities)
- `DemandState`: Peak demand tracking

### Global Resources

| Resource | Purpose |
|----------|---------|
| `TechnicianState` | Global technician status (travels between sites) |
| `EnvironmentState` | Weather, news events, temperature |
| `ImageAssets` | Loaded image and sprite handles |
| `SoundEnabled` | Player preference for music and effects |
| `SiteTemplateCache` | Parsed site template data |
| `GameDataAssets` | Loaded JSON asset handles |
| `TiledMapRegistry` | Tiled map tracking |
| `TutorialState` | Tutorial step tracking |
| `AchievementState` | Achievement system |
| `LeaderboardData` | Leaderboard data |
| `UnitSystem` | Metric/imperial display toggle |
| `CarbonCreditMarket` | Carbon credit trading |
| `DailyRobberyTracker` | Robbery event tracking |

---

## Messages, observers and hooks

- [Messages](../src/events/mod.rs) carry requests and notifications between systems. Many types still end in `Event`. Register a buffered message with `add_message` and use `MessageWriter` and `MessageReader`. A paused consumer can miss a transient message. Store accepted work in the responsible resource.
- [Observers](../src/observers/mod.rs) handle triggered events such as `ChargerFaulted` and `TicketClosed`. Check which path already handles an outcome before adding a second charge or reward.
- [Hooks](../src/hooks/) maintain indexes on component lifecycle changes. Spawn the owner tag with the charger. Use `ChargerIndex::get_by_id(site, id)` or `get_by_position(site, x, y)`.

A `TechnicianDispatchEvent` represents a request to book work. Look up the actual request and check its current state before acting. Do the same for remote commands that might arrive after a charger was sold.

## UI (`src/ui/`)

Use the [control inventory](controls/README.md) for the shared game panels, v2 HUD, shortcuts and browser inputs. [Object rules](controls/objects.md) distinguish inspecting a site from changing it. [Parity checks](HUD_PARITY.md) cover opening the same surface in solo and connected play, including a handoff while it is open. Update the inventory when adding an input or changing who can act.

Read pending input before replacing its control. Bevy stores `Interaction` on the button entity. Deleting a pressed button and creating an identical one can lose that click. The [rental panel](../src/ui/sidebar/rent_panel.rs) compares what the player can see, so an unrelated payment leaves its buttons intact. Both views send the property type and quoted price for validation. The [site tabs](../src/ui/site_tabs.rs) only rebuild when properties are added or removed. Income and selection update in place. The [regressions](../src/ui/sidebar/rent_panel/tests.rs) include a payment on the click frame.

UI modules organized by feature:

| Module | Purpose |
|--------|---------|
| `hud.rs` | Top bar (cash, time, reputation, speed controls) |
| `top_nav.rs` | Panel switcher tabs, weather display, news ticker |
| `sidebar/` | Unified sidebar with multiple panels |
| `sidebar/build_panels.rs` | Build mode panels (charger placement) |
| `sidebar/strategy_panels.rs` | Strategy panels (pricing, power, OpEx) |
| `sidebar/operations_panel.rs` | Operations panel |
| `sidebar/rent_panel.rs` | Site rental panel |
| `sidebar/start_day.rs` | Start Day button |
| `sidebar/power_panel_inline.rs` | Inline power/demand display |
| `power_panel.rs` | Floating power grid visualization |
| `radial_menu.rs` | Charger selection radial menu |
| `site_tabs.rs` | Multi-site tab switcher |
| `speech_bubbles.rs` | Driver/technician dialogue bubbles |
| `toast.rs` | Notification toasts |
| `demand_toasts.rs` | Demand charge warning toasts |
| `overlay.rs` | Game info overlay |
| `tutorial.rs` | Interactive tutorial system |
| `achievement_modal.rs` | Achievement display modal |
| `leaderboard_modal.rs` | Leaderboard display modal |
| `leaderboard_systems.rs` | Leaderboard data fetching/submission |

---

## Pathfinding (`bevy_northstar`)

Vehicle movement uses `bevy_northstar` for pathfinding:

### Integration
- [Grid conversion](../crates/kwt-engine/src/navigation.rs) builds navigation from the site's logical tiles.
- [Lane preferences](../crates/kwt-engine/src/navigation/lanes.rs) select routes. [Vehicle movement](../crates/kwt-engine/src/traffic.rs) applies the physical clearance and motion rules.

### Key Systems
- `northstar_move_vehicles`: Smooth visual interpolation
- `northstar_arrival_detection`: Detect when vehicles reach targets
- `northstar_trigger_departure`: Initiate departure pathfinding
- `northstar_cleanup_exited`: Remove vehicles that left the site
- `northstar_cleanup_ambient`: Remove ambient vehicles that exited
- `northstar_handle_pathfinding_failed`: Handle blocked paths (with cooldown)
- `northstar_handle_reroute_failed`: Handle reroute failures (with cooldown)
- `northstar_clear_cooldown_on_success`: Clear cooldowns on success

### Grid Management

Each owned site retains its own logical `SiteGrid`. Northstar expects one `CardinalGrid` on the viewed root. [Site roots](../src/systems/site_roots.rs) reconciles the actual components on each pass. A site switch removes obsolete grids, an unchanged revision reuses navigation, and a missing grid is rebuilt even when the selected site ID stays the same.

### Replaying a blocked exit

Run `cargo v2-check scooter_alley_clears -- --nocapture` for a sample of four operating days at 24, 30 and 60 fps. For 1,000 randomized days across the five sites, use `KW_TRAFFIC_RUNS=50 cargo v2-check queue_test:: -- --nocapture`. The [traffic test](../src/systems/northstar_movement/queue_test.rs) records the number stranded **when day end was first requested**. It keeps observing for diagnostics. A later exit cannot turn the original failure into a success.

To reproduce a failed run, copy the involved vehicles into a [closing queue test](../src/systems/northstar_movement/queue_test/closing.rs). Use each vehicle's occupied cell, next waypoint, remaining route, fraction of the current step, direction of travel and bay. Include the vehicles immediately behind the blockage. Even a rider on a different route can occupy the only space for reversing. Run `cargo v2-check queue_test::closing` to check that every vehicle reaches the exit without skipping cells or crossing another vehicle's center.

Keep [turn clearance](../crates/kwt-engine/src/traffic/sweep.rs) separate from [deadlock recovery](../crates/kwt-engine/src/traffic/junction.rs). A stopped rider can reserve another driver's only retreat. The junction follows those reservations and chooses one safe move. Cancelled road arrivals can return to the centre they still own. A through driver at the entrance can back up and wait on the same route. Boats keep their separate fairway rules.

Grid positions alone miss the rear swing of a reversing model. Run `cargo v2-check reversing_rider_clears` for a [headless collision check](../v2/live/parking_test/clearance.rs) using the actual turning curve and body dimensions. Follow with `v2/tools/verify-live.sh fleet fleet-fast` to check the rendered vehicles at both speeds.

For a semitrailer, the [3D turn](../v2/live/bends/freight.rs) traces the fifth wheel along the reserved route. The tractor faces the tangent and the [trailer axle](../v2/live/traffic/trailer.rs) follows successive hitch positions with a 35° articulation limit. A long, straight approach leaves room for a small steering correction to line up the trailer before stopping. Short approaches retain the docking guide. These adjustments affect the rendered pose only. Route ownership, simulation time and billing stay with the engine.

Run `cargo test --locked --features v2 --bin kilowatt_tycoon trailer` to check wheel slip, clearance, consecutive corners and a pause between reservations. The native `v2/tools/verify-live.sh --logs-only sites fleet fleet-fast` run covers the campaign sites and both fleet speeds.

## Multi-site architecture

The [site manager](../crates/kwt-company/src/resources/multi_site.rs) tracks every owned property and which one is viewed. Each property has its own grid, queue, demand and meter. The company balance and technician span properties. The site switch updates visibility and the camera. The single road grid follows the viewed root. A job can still refer to a different property.

The [overhead camera](../src/systems/world_camera.rs) fits the map on first entry and when the selected lot changes. Payments, pause and the day report preserve the player's pan and zoom. The [3D camera](../v2/live/navigation.rs) has its own gestures. A hidden overhead camera ignores those controls.

[Navigation](../v2/live/navigation.rs) decides once whether a press belongs to a tap, the camera or a run. Only a tap can emit a destination on release. [Hero orders](../v2/live/host/orders.rs) translates a held pointer or keyboard axis into movement for one frame. This uses the same floor and traffic as walking. In Hero view, steering uses the camera's center so camera lag cannot steer the hero. On the map it stops at the pointer. Input gestures and strides are transient and never belong in a company checkpoint.

Use `SiteState::world_offset()` to map site-local coordinates to the shared world. Use the [shared projection](../src/helpers/projection.rs) for 3D coordinates and pointer conversion. Do not add the site offset a second time when a parent transform already supplies it.

## Level Rendering (`src/data/`, `bevy_ecs_tiled`)

### Tiled-Based Architecture

Both views read the same Tiled map. The classic view uses the Tiled renderer. [3D terrain](../v2/live/terrain.rs) and [equipment](../v2/live/equipment.rs) use the same site data.

The [overhead infrastructure layer](../src/systems/scene.rs) is a child of the viewed site root. Its revision lives on the layer itself so removing the layer also invalidates the cache. Match each transformer gauge by site and pad, even when several transformers share a rating. The warning gauge uses the same overload duration as the simulation.

Transformer logic also belongs to the site root. A placement keeps its live entity until the unit is sold. A replacement on the same pad starts fresh, and restoring a checkpoint reconnects each saved unit to a new entity while retaining its condition. Only the operating site receives a fresh load and advances its overload countdown.

- **bevy_ecs_tiled** renders all base tiles (terrain, walls, parking, decorations) from TMX files
- **Entity overlays** handle infrastructure with dynamic state (transformers, solar, batteries, chargers)
- **SiteGrid** maintains gameplay state (pathfinding, placement validation) initialized from TMX

### Data Files

| Path | Purpose |
|------|---------|
| `assets/maps/01_first_street.tmx` | Level 1 Tiled map |
| `assets/maps/02_quick_charge_express.tmx` | Level 2 Tiled map |
| `assets/maps/03_central_fleet_plaza.tmx` | Level 3 Tiled map |
| `assets/maps/04_scooter_alley.tmx` | Level 4 Tiled map |
| `assets/maps/05_breakwater_marina.tmx` | Level 5 Tiled map |
| `assets/maps/06_dirtworks_depot.tmx` | Level 6 Tiled map |
| `assets/maps/07_frostpeak_resort.tmx` | Level 7 Tiled map |
| `assets/maps/08_canal_street.tmx` | Level 8 Tiled map |
| `assets/data/chargers/mvp_chargers.chargers.json` | Charger definitions |
| `assets/data/scenarios/mvp_drivers.scenario.json` | Driver schedules |

### Loading Flow

1. The game enters `Loading`.
2. `start_asset_loading` queues JSON and TMX assets.
3. `populate_template_cache` parses site templates from TMX properties.
4. `populate_game_data_from_assets` extracts charger and driver data.
5. `check_loading_complete` transitions to `Playing` after the assets are ready.

---

## Additional Modules

### Audio (`src/audio.rs`)

`AudioPlugin` crossfades each station’s [two looping arrangements](../assets/sounds/README.md) as speed changes. The [mixer](../src/audio/score.rs) follows the viewed site, waits for the next cue to be ready and interpolates power on the real clock. A station retains its played tracks during pause and repairs. Changing sites releases them after the crossfade. The browser [loader and player](../assets/js/audio.js) share one Web Audio context and hand over the opening cue without restarting it. The device stores master and music preferences independently of company checkpoints. Forced silent launches skip playback and preference writes.

`src/audio/effects.rs` combines `PlaySfx` requests with charging, fault and repair messages. It selects one cue by priority and limits repeats in real time. Desktop and browser players cache the synthesized cues on first use. The [generation tools](../tools/audio/README.md) run separately from the game.

### API (`src/api/`)
- `ApiPlugin`: finds the online leaderboard, if the page or `KWT_LEADERBOARD_URL` names one
- `LeaderboardService` resource: the endpoint. Absent means no online leaderboard
- `leaderboard.rs`: Fetch and submit scores

### Protocols

For connected play, the [private host package](PROTOCOL_INTEGRATION.md) compiles the same Company rules with no graphical dependencies. It binds [kwt-ocpp](../crates/kwt-ocpp/src/lib.rs) for OCPP 1.6J and 2.0.1 and [kwt-ocpi](../crates/kwt-ocpi/src/lib.rs) for OCPI 2.3.0. Each adapter consumes ordered transitions and proposes [network commands](NETWORK_INTERFACE.md). A host authenticates the sender and applies approved commands to the single Company. All connected tabs observe the resulting equipment, charging, financial and service changes. The engine remains independent of the protocols and the view.

### Solo protocol feeds

[OCPP](../src/protocols/ocpp.rs), [OCPI](../src/protocols/ocpi.rs) and [OpenADR](../src/openadr.rs) are feature gated. The solo chargers run the [kwt-ocpp](../crates/kwt-ocpp/src/station.rs) and [kwt-ocpi](../crates/kwt-ocpi/src/projection.rs) adapters of the connected game. [kwt-openadr](../crates/kwt-openadr/src/publish.rs) writes the OpenADR messages. The [browser feed tests](../tests/e2e/specs/protocol-feed.spec.ts) check identity across properties and transactions. The OCPP module includes the following features.

- `ProtocolsPlugin`: one OCPP 1.6J station per charger, answered by a local CSMS
- WebSocket streaming to Central System
- Optional disk writer for native builds

---

## Performance considerations

- Keep a grid revision stable on an unchanged lot. Walking a map, spawning models or rebuilding navigation every frame makes idle time depend on map size.
- A hidden site can still have active simulation work. Gate each system by the state it needs, including when the view switches during travel.
- Keep the browser snapshot deterministic. Stable element keys let identical frames reuse the last JS object.
- Profile release builds separately from the faster development tests. The headless schedule test checks initialization and selected ordering edges. It does not render a frame.

## Extending the Game

### Adding a New Charger Type

1. Add the model, kW rating and hardware properties to [ChargerPadType](../crates/kwt-engine/src/grid.rs). Check the connector count and tier used at spawn.
2. Add the tool to `BuildTool::catalog_entry`, `BuildTool::all_placeables` and the appropriate [build tab](../src/ui/sidebar/mod.rs). A new model needs one base price for purchase and resale.
3. Update the classic sprites and the live equipment model, including the cable and cabinet geometry. Review service pricing and parts for the new rating.
4. Run `cargo v2-check -- build_input placement_guide scene::tests` and check a real sale after a reload.

### Adding a New Fault Type

1. Add variant to `FaultType` enum
2. Update `FaultType::display_name()` and repair cost/duration
3. Map to `TicketType` in `TicketType::from_fault()`
4. Decide who can resolve the fault and test repeated detection, dispatch, save and recovery.

### Adding a New Site Type

1. Add variant to `SiteArchetype` enum in `multi_site.rs`
2. Update display methods and site-specific parameters
3. Create TMX map file in `assets/maps/`
4. Check 3D terrain, service access and traffic coverage for every bay on the new map.

### Adding a New UI Panel

1. Put shared controls in `src/ui/` and a 3D-only presentation in `v2/live/`.
2. Install the view through the relevant plugin and preserve setup and pause guards.
3. Reuse the shared operation for shortcuts and clicks. Check that closing the panel restores camera and input ownership.
