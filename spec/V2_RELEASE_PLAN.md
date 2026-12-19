# Kilowatt Tycoon v2.0 release tracker

Use this file to claim work, hand it off and decide whether to ship `v2.0.0`. The release goal is a tested 3D game, a clean checkout and reusable Rust and Wasm components that let another application run a company and connect the browser game to it.

| Milestone | Target | Original estimate | Tasks done | Exit gate |
| --- | --- | --- | --- | --- |
| [M1 Repository cleanup](#m1-repository-cleanup) | `alpha.1` | 1 week | 1 / 5 | A new contributor can build, test and launch from a clean checkout. |
| [M2 Embeddable engine and server](#m2-embeddable-engine-and-server) | `alpha.2` | 2 weeks | 3 / 9 | Independent Rust and JS consumers run from tagged source and packages. |
| [M3 Connected gameplay](#m3-connected-gameplay) | `alpha.3` | 2 weeks | 2 / 7 | Two tabs can operate, observe and recover the same company. |
| [M4 3D verification](#m4-3d-verification) | `beta.1` | 3 weeks | 0 / 7 | The [platform matrix](#platform-matrix) and performance checks pass. |
| [M5 Maintenance and CI](#m5-maintenance-and-ci) | `rc.1` | 1 week | 0 / 5 | Contributors and CI can reproduce the release checks. |
| [M6 Release and distribution](#m6-release-and-distribution) | `v2.0.0` | 1 week | 1 / 5 | The verified artifacts are published and the live smoke test passes. |

Seven of 38 tasks have passed every check. All six milestones remain open. The original ten-week estimate assumed one developer. Use the exit gates to decide when to advance. [Deferred work](#deferred-work) stays outside those gates.

## Release assessment

**2026-12-19 · [`5186dca`](https://github.com/kwtycoon/kilowatt-tycoon/commit/5186dca608c7efccfb11a1cfe2acf34dacd8ace2) · Hold the release.** The [solo campaign](levels/levels.md) now has one starter station, seven rentals and 102 bays. [Connected play](CONNECTED_PLAY.md) supports four layouts (Express, Edison, FirstStreet and EightBay). For example, players can rent Canal Street or try it in Explore. A shared Company cannot host it yet.

| Next decision | Evidence and action |
| --- | --- |
| Can we close M1? | The [root guide](../README.md) covers players and integrators. Finish the production dependency audit, reproducible setup and licensing review before signing off a clean checkout. |
| Can another application run the game? | Two tabs passed handoff and mid-charge restore in the [test harness](#net-003-verify-two-tab-control-and-recovery). [Extract Company](#arch-002-extract-the-headless-company) and prove the external Rust and installed JS examples. [Reproduce the replay failure](#srv-003-fix-the-multi-site-replay-comparison) separately from the load test. |
| Which connected controls still need work? | Of 142 writes, 62 are routed, 34 partial and 46 missing. [Audit core operations](#net-007-audit-connected-controls-and-verify-the-packaged-host) first. Some of the remainder belongs to NET-008. |
| Can we ship the 3D build? | The [solo checks](#qa-001-play-a-solo-company-through-multiple-days) cover all eight properties. Fix the [service-shift recovery test](#qa-002-verify-repairs-and-persistence), then verify the native default, frame budgets, two-hour soak and [platform matrix](#platform-matrix). |

Results below refer to `5186dca` unless a task says otherwise. Keep the platform matrix open until the actual beta and candidate builds have been tested.

## How to collaborate

1. **Claim one task.** Sync with the shared branch and check active PRs for the ID and overlapping files. Pick an unassigned Open task whose `Needs` are Done, or take an unassigned Review task to verify it. An omitted `Needs` means no prerequisite.
2. **Make the claim visible.** Change the first checkbox line to `- [ ] **In progress** · agent-name · branch · YYYY-MM-DD`, preserving dependencies. Share the claim in the branch or draft PR before editing shared code. Use the ID in the PR and keep unrelated changes separate.
3. **Work through the indented checks.** Check each one when verified. Add a test for changed behavior and update the owning guide or [control inventory](controls/README.md). Keep task IDs stable, give new tasks the next unused ID in their workstream and preserve other agents' edits when merging.
4. **Hand off explicitly.** Record the last working revision, what passed, what failed and the next step. Use Blocked for a concrete obstacle and name its resolution. Use Review for implemented work awaiting verification. Set the owner to Unassigned when releasing a claim.
5. **Close with evidence.** Only mark `- [x] **Done**` when every acceptance check passes. Add the evidence below the task. Reopen it and uncheck affected checks if a regression appears. Update the dashboard when a milestone changes state. Close milestones in order once all their tasks and the exit gate pass.

| Status | Meaning |
| --- | --- |
| ⬜ Open | Unclaimed. Check dependencies before starting. |
| 🟡 In progress | The named contributor owns the next step. |
| 🟠 Blocked | Work needs the recorded obstacle resolved. |
| 🔵 Review | Implementation exists. Verification is outstanding. |
| ✅ Done | The checked scope has reproducible evidence. |
| ⚪ Deferred | Outside v2.0. |

Copy these lines under a task as needed. Keep large logs and captures in linked PR or CI artifacts.

```markdown
  - Evidence — <tested commit or artifact hash> · <command or manual steps> · <actual result> · <PR or run link>
  - Handoff — <agent, branch, UTC date> · <last revision> · <limitation or blocker> · <next step>
```

**Parallel work.** Four agents can independently [audit the prototype](#repo-002-separate-production-code-from-development-tools), [run an external station](#eng-001-run-a-single-station-outside-the-workspace), [reproduce the replay mismatch](#srv-003-fix-the-multi-site-replay-comparison) and [profile startup](#perf-001-resolve-startup-latency-and-meet-frame-budgets). Coordinate changes to Cargo features, Company types, browser bindings and shared CI workflows. Use a separate save directory or browser profile for each run.

## Release decisions

- **Game.** The root Bevy game and [live 3D view](../v2/live/mod.rs) are the production path. Launch in 3D by default. Retain explicit 2D launch and F6 switching in the same company.
- **Rust.** `kwt-engine` owns station rules. `kwt-server` coordinates stations. Extract the [current Company](../src/network/company.rs) into `kwt-company` for finances, progression, player commands and gameplay snapshots. Station observations alone cannot populate the game. Keep rendering and input in the game.
- **Embedding.** Ship Rust dependencies by Git tag and a downloadable private `@kwt/host` package. Keep `kwt-ocpp` and `kwt-ocpi` independent. The host owns credentials, transport, authorization, scheduling and persistence. One Company clock advances the network. Each `?network` tab renders confirmed state and sends player intents through the embedding page.
- **Support.** Require core operations in connected play. Test the full solo game on desktop and web. Keep the existing native in-process demo. Use `GPL-3.0-only` for first-party code once provenance is verified.

## M1 Repository cleanup

### REPO-001 Check build outputs and the asset manifest

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Confirm build, dependency, capture and test output directories are ignored and contain no tracked files.
  - [x] Validate the asset manifest.
  - Evidence — `5186dca` · `git ls-files` returned zero paths and `git check-ignore -v` matched probes under `target`, `dist`, `v2/{pkg,dist,node_modules,sim/target,captures}` and `tests/e2e/{node_modules,test-results}`. `python3 tools/validate_manifest.py` passed for 120 tiles, 18 vehicles and 11 effects without warnings.

### REPO-002 Separate production code from development tools

- [ ] **Open** · Unassigned
  - [ ] Trace tracked assets, unused dependencies, prototype code and duplicate simulation paths to their consumers. Record what stays and remove obsolete files and references together.
  - [ ] Preserve the [showcase and prototype](../v2/README.md#earlier-browser-prototype) where still consumed. Check `v2/sim` in [Cargo](../Cargo.toml), the [Wasm builder](../v2/tools/wasm.mjs) and shared `v2/bevy` geometry in the live view before retiring anything.
  - [ ] Rebuild art and run the affected authoring, site import, showcase and production checks. Confirm the release game uses the shared engine.
  - Handoff — The root [v2 feature](../Cargo.toml) enables the game and Company. The [prototype workflow](../.github/workflows/v2.yml) still builds `v2/sim` and compares fixed-camera captures. Trace those consumers before deleting prototype assets.

### REPO-003 Make development builds reproducible

- [ ] **Open** · Unassigned
  - [ ] Pin moving build dependencies and document the Bevy UI and Northstar patches, toolchain versions and lockfiles. Check fresh dependency resolution.
  - [ ] Reconcile [Cargo aliases](../.cargo/config.toml), [web packaging](../Makefile) and [npm scripts](../v2/package.json). Document one supported command per build, run, test and package operation.
  - Handoff — The root manifest pins the Bevy and Bevy UI fork by revision. `bevy_ecs_tiled` still tracks `v0.10.0-patched` by branch. Check a fresh resolution separately from the locked build.

### REPO-004 Resolve first-party licensing

- [ ] **Open** · Unassigned
  - [ ] Review provenance and redistribution rights for first-party code, art and audio. Record exceptions and preserve vendor and third-party notices.
  - [ ] Reconcile the MIT declarations in the root and crate manifests with the [GPLv3 license](../LICENSE) and [README](../README.md#license). Verify first-party `GPL-3.0-only` metadata and package notices before distribution.
  - Release blocker — The root and four workspace crate manifests still declare `MIT`. The repository [license](../LICENSE) and [README](../README.md#license) say GPLv3. Resolve provenance and [music exceptions](../assets/sounds/README.md) before changing package metadata.

### DOC-001 Verify the clean checkout

- [ ] **Open** · Unassigned · Needs REPO-001, REPO-002, REPO-003
  - [x] Give players, contributors and embedders clear entry points in the [README](../README.md). Link the campaign, headless simulation, connected play and public and private build outputs.
  - [ ] Correct any setup issues found in the walkthrough and label production and development tools consistently across the guides.
  - [x] Use a fresh clone to install the web dependencies, build the pair with `make web`, launch the game and test the offline host package. Check that `git status --porcelain` stays empty.
  - [ ] Have a contributor follow only the setup guide on a clean machine, including native build, tests and launch. Record the commands and check the tree again.
  - Evidence — Verified the README’s local links and anchors. The [deployment diagram](../artwork/connected-play.svg) shows an example host. The repository provides the game and adapters. The integrator provides the Worker or other hosting environment.
  - Evidence — Fresh local clone, macOS arm64, Rust 1.100.0, Trunk 0.21.14, Node 24.16.0, cached Cargo dependencies. `npm ci --prefix v2`, `make web`, `sh tools/network/test-package.sh` and six browser cases passed. The clone remained clean. See [REL-001](#rel-001-check-the-existing-web-package-manifest).

## M2 Embeddable engine and server

### ARCH-001 Check the existing headless dependency boundary

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Check the native engine and server graphs for either game package and for graphics, windowing and audio dependencies.
  - [x] Check the Wasm host graph for those presentation dependencies and `reqwest`.
  - Evidence — `5186dca` · Ran `cargo tree --offline --locked --prefix none -e normal,build` separately with `-p kwt-engine`, `-p kwt-server` and `--no-default-features --features host-protocols --target wasm32-unknown-unknown`. No forbidden matches using the [server](../.github/workflows/ci.yml) and [host](../tools/network/build-host.sh) checks. The Wasm host still builds through the root package.

### ARCH-002 Extract the headless company

- [ ] **Open** · Unassigned · Needs ARCH-001
  - [ ] Move Company, gameplay commands, observations and checkpoint ownership into `kwt-company`. Preserve old import paths with compatibility re-exports and move existing behavior tests with the code.
  - [ ] Switch the game and Wasm host to that library. Confirm one 30 Hz clock, matching financial and station outcomes, and a renderer-free dependency graph.
  - Handoff — [Company](../src/network/company.rs) still lives in the root crate. Preserve the [shared clock](../crates/kwt-server/src/clock.rs), site-specific UTC offsets, idle charges and repair invoices covered by the [Company tests](../src/network/company/tests.rs).

### ENG-001 Run a single station outside the workspace

- [ ] **Open** · Unassigned
  - [ ] Stabilize station construction, fixed stepping and metering. Extend the [station example](../crates/kwt-engine/examples/station.rs) into a standalone `single-station` consumer that shows sessions, energy and sales.
  - [ ] Supply portable map data for native and Wasm use. Run `cargo test --locked -p kwt-engine` and launch the consumer from an unrelated working directory with no implicit checkout paths. Test a missing or incompatible layout.
  - Evidence — `cargo test --locked -p kwt-engine` passed 98 tests. `cargo test --locked -p kwt-engine --features northstar --test headless` passed five more. `cargo run --locked -p kwt-engine --features northstar --example station` reported four sessions, 1.400 kWh and $0.63 sales. The example still resolves `../../assets/maps` from the crate directory.

### SRV-001 Verify station coordination and recovery

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Run `cargo test --locked -p kwt-server` and `sh tools/network/test-wasm.sh` against the [network interface](NETWORK_INTERFACE.md).
  - [x] Confirm independent sites, ordered observations, rejected invalid targets and recovery of an active session without duplicate metering or settlement. Record the tested layouts.
  - Evidence — `5186dca` · 58 server tests passed, including [ordered events and session recovery](../crates/kwt-server/src/interface_tests.rs), [stale targets](../crates/kwt-server/tests/network_api.rs) and [clock transitions](../crates/kwt-server/tests/clock.rs). The [Wasm scenario](../tools/network/wasm.mjs) ran Express, Edison, FirstStreet and EightBay together. It rejected a wrong network, reduced Express from 138 to 60 kW and recorded 350 Wh and one sale through three restores.

### SRV-002 Exercise external Rust consumers

- [ ] **Open** · Unassigned · Needs ARCH-002, ENG-001, SRV-001
  - [ ] Provide `multi-site` and `company-host` examples covering commands, site switching, saving and restoration. Publish the supported Rust entry points and feature flags.
  - [ ] Run all three Rust examples from separate Cargo projects pinned to the candidate Git tag. Verify no hidden workspace patches, game dependencies or source edits are required.

### SRV-003 Fix the multi-site replay comparison

- [ ] **Open** · Unassigned
  - [ ] Reproduce with `cargo run --locked -p kwt-server -- replay 2 120 0`. Compare the first differing fields in the two [observations](../crates/kwt-server/src/observe.rs). Each charger ID includes its site's location and the [benchmark](../crates/kwt-server/src/bench.rs) compares the entire observation.
  - [ ] Check identity within each site. Compare equivalent visits, ordered events, metering and billing across sites. Keep a regression test that detects a real divergence. Rerun with 1, 2 and 10 sites and include it in CI-003.
  - Evidence — `5186dca` · One site passed. Two and ten both stopped at `bench.rs:96` with `different trace at site 2`. The separate `scale 10 120 --unpaced` run completed 3,600 ticks with 80 chargers and zero missed steps. It does not check trace equality.

### SDK-001 Check the existing Wasm host archive

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Install a local archive offline in a temporary consumer, compile strict TypeScript and verify manifest and binding hashes.
  - [x] Exercise OCPP 1.6J and 2.0.1 with OCPI, including restore and connector replacement.
  - Evidence — `5186dca` · `sh tools/network/test-package.sh` on Node 24.16.0 passed offline installation, strict TypeScript, manifest and binding checks for the [new archive](#rel-001-check-the-existing-web-package-manifest). OCPP 1.6J and 2.0.1 each recorded one start, one end and an OCPI CDR. Both delivered 20 kWh at 40 kW across UTC midnight and five restores. Replacement identity checks passed.

### SDK-002 Ship runnable host examples

- [ ] **Open** · Unassigned · Needs ARCH-002, SDK-001
  - [ ] Provide `wasm-host` and `protocol-host` examples using only the installed package. Demonstrate advancing, observing, command outcomes and restoring a company with its adapters.
  - [ ] Verify the [integration guide](PROTOCOL_INTEGRATION.md) in a fresh JS/TypeScript project. Keep credentials and private host files out of the public web root.

### SDK-003 Define the compatibility contract

- [ ] **Open** · Unassigned · Needs ARCH-002
  - [ ] Apply semantic versioning to supported public APIs. Document how command, snapshot, checkpoint, protocol and layout revisions relate to the game and host [release manifest](../tools/network/release.mjs).
  - [ ] Test matching and mismatched versions and layouts. Reject incompatible input with an actionable error, preserve the last valid state and document which checkpoints require the original binary.
  - Handoff — The current host reports interface 2 and checkpoint revisions Company 2, network 3, station 2, OCPP 1 and OCPI 1. The earlier local pair used interface 1, Company 1 and network 2. Both report package version `0.1.0`. Select pairs using the [manifest and binding hashes](../tools/network/release.mjs). Test migration and rejection explicitly.

## M3 Connected gameplay

Use the [connected play guide](CONNECTED_PLAY.md), [network controls](controls/network.md) and [HUD acceptance scenarios](HUD_PARITY.md). For each write, verify acceptance, refusal as an observer, a stale action after handoff or target replacement, and the confirmed result after restore.

### NET-001 Check the browser callback surface

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Compare the [Rust bindings](../v2/live/network/web.rs), [page integration table](CONNECTED_PLAY.md#page-integration) and generated game declarations.
  - Evidence — `5186dca` · All three surfaces now agree on six names, `networkSnapshot`, `networkControl`, `networkTakeIntents`, `networkOutcome`, `networkPresent` and `networkDisconnect`. The new `networkOutcome` correlates the host reply with the requesting tab. The generated declaration SHA-256 is `852c90a27ccb0d236c7b29b8151bfd1b37fd62172e461e3314e93ea75535bc7e`.

### NET-002 Provide a working embedding page

- [ ] **Open** · Unassigned · Needs NET-001, SDK-002
  - [ ] Connect the regular `?network` game to a private host using the packaged `GameCompany`. Show initial snapshot, grant, incremental updates, optional interpolation, intent forwarding and disconnect.
  - [ ] Validate sender, scope and grant revision in the host. Reject raw trusted operations from the player. Demonstrate that opening another tab or a menu never adds ticks or pauses the company clock.
  - Handoff — The two-tab fixture below loads the test guest directly. Port that flow to an embedding page with the installed `@kwt/host` package. Keep the transport and grant checks on the private side.

### NET-003 Verify two-tab control and recovery

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Run `cargo v2-check network::tests` and the [two-tab test](../v2/tests/network-3d.mjs) using the [verification steps](CONNECTED_PLAY.md#verification). Verify independent site selection, request, handoff, release and a read-only observer.
  - [x] Check malformed or stale frames, cursor gaps and disconnect mid-charge. Require a full resync and fresh grant, discard queued input and compare session identity, Wh and receipts after restore.
  - Evidence — `5186dca` · Ten `network::tests` and four `live::schedule_test` checks passed. [Client tests](../src/network/tests.rs) rejected malformed frames, gaps, stale grants and queued commands after disconnect. `sh tools/network/test-company.sh` also passed 22 mixed-traffic restores with 20 sessions.
  - Evidence — `KWT_GAME_DIST=target/kwt-game-web npm --prefix v2 run test:network` passed. Two Chromium tabs selected sites independently, requested, handed off and released control, restored the same charging attempt across UTC midnight, agreed on energy and closed with one receipt and one idle fee.

### NET-004 Complete connected charging operations

- [ ] **Open** · Unassigned
  - [x] Verify the server can refuse a fitted attempt without a sale, pause and resume one session, and reject an old Stop after replacement or restore.
  - [x] Admit the fitted visit from the controller and verify the observer cannot issue Admit or set the initial cap in the [two-tab scenario](../v2/tests/network-3d.mjs).
  - [ ] Inspect equipment, driver, visit, energy and session on each site. Exercise Decline, suspend and resume a single session, then stop it once as controller.
  - [ ] Verify one receipt, no duplicate authorization and no stale Stop affecting the next driver. Use the [operations inventory](controls/operations.md) to cover shortcuts and inspector actions.
  - Evidence — [Server sessions](../crates/kwt-server/src/interface_tests.rs) and the [next-customer regression](../crates/kwt-server/tests/network_api.rs) passed. Repeat the decisions from the controller's inspector and shortcuts, with the other tab observing.

### NET-005 Verify prices and power against actual delivery

- [ ] **Open** · Unassigned
  - [ ] Exercise [pricing modes](controls/station.md) and a tariff boundary. Reconcile displayed rates, metered intervals, receipt and ledger on both tabs. Check another site stays unchanged.
  - [x] Apply and change the operator limit. Confirm a 60 kW operator cap and 40 kW host cap deliver 40 kW. Clear the operator cap, retain 40 kW, then remove the host cap and see output rise above 60 kW.
  - [ ] Reconcile Wh across those exact intervals, reverse the clearing order and test site import limits separately.
  - Evidence — [NET-003](#net-003-verify-two-tab-control-and-recovery) checked the cap sequence, a rejected price command, a site-specific idle rate and the resulting single fee after restore. It leaves the tariff-boundary reconciliation open.

### NET-006 Complete fault response

- [ ] **Open** · Unassigned
  - [x] Test a remote reset with cooldown in the server and a single repair invoice across a Company restore.
  - [x] Inspect a fault on site two from both tabs. Verify that observer dispatch sends no command and controller dispatch creates one job that travels, resolves and clears the fault.
  - [ ] Exercise both reboot paths in the UI. Verify pending, rejection, cooldown and resumed charging. Test a second dispatch against an already booked job.
  - [ ] Rejoin during repair. Both tabs must show the same job, progress, cost and recovered state with one charge.
  - Evidence — The [reset test](../crates/kwt-server/src/interface_tests.rs) and [dispatch, coverage and invoice tests](../src/network/company/tests.rs) passed. Verify the player experience while a job is in flight.

### NET-007 Audit connected controls and verify the packaged host

- [ ] **Open** · Unassigned · Needs NET-002, NET-003, NET-004, NET-005, NET-006
  - [ ] Review every Partial, Gap and Local risk entry in the [inventory](controls/README.md). Close core gaps. Hide unsupported actions or disable them with a reason, including aliases and notifications. Prevent false local confirmations.
  - [x] Check that the inventory accounts for all registered controls and bindings.
  - [x] Run the existing two-tab scenario with the installed package in place of the test guest.
  - [ ] Automate the installed package run. Include the remaining cases from NET-004 through NET-006 and repeat through the NET-002 embedding page.
  - Evidence — `cargo test --locked --test control_inventory --features v2 --config .cargo/v2-fast.toml -- --nocapture` passed. The [inventory](controls/README.md) counts 574 controls and outcomes, 1,177 bindings, 128 enum families and 26 object policies. “Routed” records a command path. The scenarios above verify its effects.
  - Evidence — A second local run of [the same browser assertions](../v2/tests/network-3d.mjs) passed against the offline-installed archive from [REL-001](#rel-001-check-the-existing-web-package-manifest). Only the fixture loader changed in memory. Each guest used a fresh `initSync` instance of the installed Wasm and its `GameCompany` export. Keep this distinction when adding the repeatable packaged test and the embedding page.

## M4 3D verification

Use the [architecture test guide](ARCHITECTURE.md#small-verification-loops), [native scenarios](../v2/README.md#verification-and-footage) and [browser tests](../tests/e2e/). Link each applicable control to an automated case or a recorded manual result. Inventory coverage alone cannot establish gameplay correctness.

### 3D-001 Make 3D the default and retain classic mode

- [ ] **Open** · Unassigned
  - [x] Confirm `cargo v2` selects the live 3D renderer and the browser’s default Play route enters a 3D company.
  - [ ] Make plain `cargo run` and packaged desktop launches default to 3D. Today the [default features](../Cargo.toml) start in 2D. Document the replacement classic desktop command.
  - [x] Start with `?view=2d#play` and load a legacy company. In a separate new company, build a charger, use the camera menu to switch to 2D and back, check the balance and open for charging.
  - [ ] Test explicit classic desktop launch and F6 in both directions. Preserve the company, camera usability, active visits and work orders without extra simulation steps.
  - Evidence — The [native alias](../.cargo/config.toml) supplies `--features v2` and `--3d`. The [browser station picker](../tests/e2e/specs/gameplay-flow.spec.ts) asserts 3D after starting, renting, reloading and visiting properties.

### 3D-002 Verify rendering and interaction

- [ ] **Review** · Unassigned
  - [x] Check walking and service access on every campaign map, including the two Canal Street crossings. Verify the branch, row and main breakers.
  - [ ] Exercise every production map, operator and equipment family. Check models, materials, lighting, character motion, cable contact, camera movement, occlusion, clipping and picking. Save comparable captures.
  - [ ] Exercise keyboard, mouse and touch, resize, display scaling, focus, long labels, overlays and hidden HUD. Confirm one action per input and no click through a menu. Start with `v2/tools/verify-live.sh --list`.
  - Evidence — The [walking tests](../v2/live/host/orders.rs) reached all 102 pad positions. The [native panel tour](../v2/live/sites_test/panels.rs) operated 130 breakers across eight properties, applied and released 130 locks and tags and rejected eight wrong feeds. The visual and input review remains open.

### QA-001 Play a solo company through multiple days

- [ ] **Review** · Unassigned
  - [x] Rent seven properties, reload and revisit all eight in one company. Check site identity, cash and the active view.
  - [x] Run one scripted day per property and a separate tour with ordinary demand. Check paid visits, overnight cleanup and return to First Street.
  - [x] Play all 224 weekly combinations with their own cash and power budgets.
  - [ ] Complete one player-led run through operator choice, tutorial, build, rotate, cable, cancel, sell and rebuild. Trace a driver through traffic, parking, charging, release and departure.
  - [ ] Check transformers, phase balance, caps, batteries, solar, utility bills, pricing, expenses and ledger totals. Close the day, expand to another lot and verify bookings, fleet work and challenges.
  - Evidence — The [station picker](../tests/e2e/specs/gameplay-flow.spec.ts) passed on desktop Chromium and at 844 × 390 with touch emulation. The company retained $826,000 of its starting $1,000,000 after all seven rents.
  - Evidence — Pre-commit native runs for `5186dca` · `v2/tools/verify-live.sh --quick --logs-only sites open-days panels` selects the three scenarios. [Scripted play](../v2/live/sites_test.rs) settled 21 visits across 102 installed bays. [Default demand](../v2/live/open_days.rs) settled 58 sessions for $1,767.60. The separate `cargo v2-check -- --ignored weekly::tests::all_weekly_rotations_are_playable` run passed.

### QA-002 Verify repairs and persistence

- [ ] **Blocked** · Unassigned
  - [x] Resume Ant's authorized Marina repair before opening, pay once and leave a verified bay from the closed panel without a purchase in the [browser flows](../tests/e2e/specs/gameplay-flow.spec.ts).
  - [ ] Direct the hero, trigger faults, dispatch a technician and complete a Garage repair. Test tools, component replacement, cancellation and recovery with correct parts and cost.
  - [x] Load [older company fixtures](../src/save/tests/compat.rs), recover a damaged head from backup and preserve incompatible saves. Confirm an older company can rent Canal Street without an automatic purchase.
  - [x] On a full browser store, preserve both saves through a failed write, retry and a practice run.
  - [ ] Exercise manual save, morning checkpoint, mid-shift restart and next-day Continue using disposable saves. Verify the recovery prompts protect the original data.
  - Evidence — `cargo v2-check` passed 474 library and 422 game tests, with three ignored by default. [Save tests](../src/save/tests.rs) include the full portfolio, backup recovery and [repairs in progress](../src/save/tests/shifts.rs).
  - Blocker — `5186dca` · Chromium with `iphone-14-landscape` at 844 × 390. In [the cold-start service test](../tests/e2e/specs/gameplay-flow.spec.ts#L640), reopen the Bay 04 job and choose **Repair as Doc**. The [90-second wait](../tests/e2e/specs/gameplay-flow.spec.ts#L675) expects **Stop bookings** while the game offers **Bring cart to bay 04**. Follow the [parts cart step](../v2/live/garage/controls.rs#L510) when offered, then rerun through reload. The failure occurs before the save assertion.

### PERF-001 Resolve startup latency and meet frame budgets

- [ ] **Open** · Unassigned
  - [ ] Reproduce the [reported engine startup stalls](../v2/PERFORMANCE.md#split-startup-work-on-the-web), including 219 ms and 262 ms acknowledgements. Repeat new and saved games using the [cold and throttled routes](../v2/PERFORMANCE.md#minimum-release-criteria). Record each miss and the medians.
  - [ ] Verify choice under 5 s, acknowledgement within 100 ms and in-game Start or Continue to usable lot within 500 ms. Report early download waits separately.
  - [ ] Require at least 30 FPS during setup, entry and panning, 95% of frame intervals at or below 33.34 ms and none above 100 ms in those segments. Target 60 FPS on desktop. Record real GPU, resolution and build.

### PERF-002 Run a two-hour gameplay soak

- [ ] **Open** · Unassigned
  - [ ] Exercise repeated arrivals, site changes, operations and repairs for two hours on a release build. Record memory over time, frame times and simulation totals.
  - [ ] Investigate any crash, unbounded growth, lost or duplicated transaction, inconsistent meter or corrupt state. Attach a passing run and reproduction steps for any fixes.

### QA-003 Complete the platform matrix

- [ ] **Open** · Unassigned · Needs 3D-001, 3D-002, QA-001, QA-002, PERF-001, PERF-002, NET-007
  - [ ] Fill the matrix for the beta build using the scenarios above. Include real desktop hardware and physical phones. Attach control coverage and failure reports.
  - [ ] Resolve failures and rerun affected scenarios. Copy the completed beta table to the beta release notes before resetting it for the release candidate.

### Platform matrix

The station and repair checks used macOS 27.2.1 on arm64 and Chromium with Metal. The `iphone-14-landscape` project emulates a phone viewport. Physical iPhone and Android runs are outstanding.

Claim a row by adding your name, branch and date in the last column. Replace ⬜ with 🟡 while testing, 🟠 for a failure with an issue link or ✅ for a pass with evidence. A dash means outside the release scope. Link each run to its revision, OS, device, browser version where applicable, steps and results.

| Platform | Solo 3D | 2D and F6 | Connected core | Performance | Owner and evidence |
| --- | --- | --- | --- | --- | --- |
| Windows native | ⬜ Full | ⬜ Regression | — | ⬜ Native | Unassigned |
| macOS native | ⬜ Full | ⬜ Regression | — | ⬜ Native | Unassigned |
| Linux native | ⬜ Full | ⬜ Regression | — | ⬜ Native | Unassigned |
| Desktop Chromium | ⬜ Full | ⬜ Regression | ⬜ Two tabs | ⬜ Full profile | Unassigned |
| Desktop Firefox | ⬜ Full | ⬜ Regression | ⬜ Two tabs | ⬜ Interaction and frames | Unassigned |
| Android phone | ⬜ Launch, touch, play | — | — | — | Unassigned |
| iPhone | ⬜ Launch, touch, play | — | — | — | Unassigned |

## M5 Maintenance and CI

The [workspace run on `5186dca`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50503078337) includes Rust, Wasm, asset and mobile checks. Use its per-job results alongside the production browser runs below.

### CI-001 Require fast checks on pull requests

- [ ] **Open** · Unassigned
  - [ ] Retain formatting, Clippy, unit tests, control inventory, asset and protocol checks in [workspace CI](../.github/workflows/ci.yml). Extend dependency and consumer checks to the extracted Company and add a production 3D browser smoke test.
  - [ ] Prove that changes in `src` and `crates` trigger affected 3D checks. The [prototype workflow](../.github/workflows/v2.yml) filters paths and its `npm test` glob misses the production `*-3d.mjs` suites.
  - Evidence — On `5186dca` the [prototype workflow](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50503078381) passed. Its trigger covers `v2/**`, the touch icon and its own workflow file. A change confined to `src` or `crates` still needs a production 3D check.

### CI-002 Run production regression tests on merge

- [ ] **Open** · Unassigned · Needs SRV-002, SDK-002
  - [ ] Run `cargo test --locked --workspace --all-features`, the shared simulation and recovery suites, web packaging, offline package installation and the external consumer examples.
  - [ ] Explicitly run [Explore](../v2/tests/explore-3d.mjs), [Frostpeak](../v2/tests/frostpeak-3d.mjs) and [two-tab play](../v2/tests/network-3d.mjs) against the regular game. Build the Company guest first. Extend the Chromium-only runners for desktop Firefox. Retain traces, logs and screenshots on failure.
  - Evidence — Served the fresh game bundle locally and pointed `KWT_GAME_URL` and `FROSTPEAK_URL` at it. `node --test --test-concurrency=1 v2/tests/explore-3d.mjs v2/tests/frostpeak-3d.mjs` passed six Chromium cases, including all eight Explore cards, a nine-post street import, readable charger screens and Frostpeak’s touch takeoff. Wiring these into CI and adding Firefox remain open.

### CI-003 Schedule long regression checks

- [ ] **Open** · Unassigned
  - [ ] Run extended traffic, cable and weekly scenarios, seeded simulation replay, checkpoint recovery and visual comparisons nightly. Record seeds, layouts, build and capture settings.
  - [ ] Track performance trends on comparable hardware. Surface regressions with reproduction steps and distinguish hardware results from software rendering.
  - Handoff — Include the two-site case from [SRV-003](#srv-003-fix-the-multi-site-replay-comparison) alongside the 224-week run from [QA-001](#qa-001-play-a-solo-company-through-multiple-days). Keep load and replay results separate.

### CI-004 Provide one local release check

- [ ] **Open** · Unassigned · Needs CI-001, CI-002, CI-003
  - [ ] Add `make verify-release` using the same commands as CI. Fail on errors and identify checks requiring another OS, real hardware or a manual run.
  - [ ] Demonstrate a clean run from a fresh clone and a failing run for a broken fixture. Confirm the command leaves tracked files unchanged.
  - Handoff — The [Makefile](../Makefile) currently supplies `web`, `web-game` and `web-host`. Use the verified commands above to build the local check.

### DOC-002 Maintain contributor and release guides

- [ ] **Open** · Unassigned · Needs DOC-001, SDK-003, CI-004
  - [ ] Link setup, [architecture](ARCHITECTURE.md), embedding, verification and release instructions from the [README](../README.md) and [contributor guide](../CONTRIBUTING.md). Update moved source links and document module owners and supported interfaces.
  - [ ] Document version bumps, compatibility, artifact checks, deployment and rollback. Require behavior changes to update relevant tests and guides. Have another contributor follow the instructions and record any corrections.

## M6 Release and distribution

### REL-001 Check the existing web package manifest

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Recompute sizes and SHA-256 digests for the local pair and all listed browser and host bindings.
  - Evidence — `5186dca` · Rebuilt both archives together with `make web`. All eleven entries in `target/kwt-web-release.json` matched sizes and independent SHA-256 checks using Python `hashlib.file_digest` (two packages, four browser files, five host bindings). These fingerprints identify this local build. Generate new ones for the release candidate.

| Local artifact | SHA-256 |
| --- | --- |
| `kwt-game-web.tar.gz` | `f070a0f219d1e412ba18dd333ae5232dd875f611e410386cc59ef02d1becee5a` |
| `kwt-host.tar.gz` | `46dc36127d4e7366074eb4cd0dc6937d846195e7e18510f28cedfc7f75a5a7be` |
| `kwt-web-release.json` | `acf66589fb6d66b138c622acdb0aac2d9d675405c3f892cf84979c3e826d9aa3` |

### REL-002 Build the release candidate

- [ ] **Open** · Unassigned · Needs REPO-004, SRV-002, SDK-003, NET-007, QA-003, CI-004, DOC-002, REL-001
  - [ ] Freeze the candidate revision and versions. Build Windows, macOS and Linux archives with required assets. Launch each from an extracted directory outside the checkout.
  - [ ] Run `make web`. Pair `kwt-game-web.tar.gz`, `kwt-host.tar.gz` and `kwt-web-release.json`. Package tagged Rust source, embedding examples, license and third-party notices. Publish checksums with the candidate for verification.

### REL-003 Rehearse upgrade and rollback

- [ ] **Open** · Unassigned · Needs REL-002
  - [ ] Test migration using copies of supported saves and host checkpoints. Verify rejected versions leave originals intact. Document any checkpoint that needs the matching older runtime.
  - [ ] Retain the previous working game, host, manifest and compatible backups. Rehearse restoring the pair and rejoining a company. Verify the [deployment workflow](../.github/workflows/deploy.yml) serves only public game files.

### REL-004 Decide whether to ship

- [ ] **Open** · Unassigned · Needs REL-002, REL-003
  - [ ] M1–M5 are Done. The candidate builds from a clean clone and all required CI jobs pass on the candidate revision.
  - [ ] Repeat the [platform matrix](#platform-matrix), performance profiles and soak on the candidate. Attach results, including the 2D fallback and controller/observer recovery.
  - [ ] Verify archive checksums, `sh tools/network/test-package.sh`, the three external Rust examples, two installed host examples and embedded page against candidate artifacts.
  - [ ] No unresolved critical or high-severity defects, known save corruption, duplicate billing or unauthorized connected actions. Record the issue review and any lower-severity limitations.
  - [ ] Verify release notes, setup instructions, redistribution rights, source, notices and rollback evidence. Record the release decision and tested revision. Recheck affected gates if the candidate changes.

### REL-005 Publish and verify v2.0.0

- [ ] **Open** · Unassigned · Needs REL-004
  - [ ] Tag the approved revision `v2.0.0`. Attach the verified artifacts, checksums, examples, notices and release notes to the GitHub release. Deploy the matching public game.
  - [ ] Download and verify published files. Run consumers against the final tag and packages. Smoke-test new game, Continue and embedded join, then record the release URL and results. If live checks fail, restore the previous compatible deployment and reopen the affected gates.

## Deferred work

These are candidates for v2.1 or later. Keep their IDs when promoting them into a future milestone.

- [ ] **NET-008** · ⚪ Deferred · Full connected construction, upgrades, Garage, campaign and progression parity.
- [ ] **NET-009** · ⚪ Deferred · Direct remote connections from desktop and hosted multiplayer infrastructure.
- [ ] **SDK-004** · ⚪ Deferred · Public crates.io and npm releases.
