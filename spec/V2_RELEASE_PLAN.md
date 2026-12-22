# Kilowatt Tycoon v2.0 release tracker

Use this file to claim work, hand it off and decide whether to ship `v2.0.0`. The release goal is a tested 3D game, a clean checkout and reusable Rust and Wasm components that let another application run a company and connect the browser game, charging management systems and roaming partners to it.

## Current priorities

**V2 is released on main.** 39 of 52 checklist tasks have recorded sign-off. Track the remaining 13 as follow-up work. Updated 2026-12-21.

**Verified branch build.** All 16 [CI jobs for `e706cb7`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50745498614) passed. The production builds took 10m 24s. The six browser jobs finished in 15m 05s including setup and queues. The [game and embedded host](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50745498614/artifacts/17414534598) passed 90 offline package checks. The host digest matches the four [workerd recovery checks](#ci-003-schedule-long-regression-checks). Both preview domains served the same revision. The 3D and classic launch pages passed at phone and tablet widths.

**Branch builds.** Open the [latest main run](https://github.com/kwtycoon/kilowatt-tycoon/actions/workflows/ci.yml?query=branch%3Amain) and download the `kwt-web-integration` artifact for the commit under test. [Check the pair](../tools/network/integration.md) before installing it. Confirm the [deployed version](https://kwtycoon.com/version.txt) separately. CI can upload the pair before the browser tests finish.

**Connected play · 11 of 11 tasks done.** All [four HUD tasks](#hud-001-verify-the-shared-game-hud) and [64 browser cases](#net-007-audit-connected-controls-and-verify-the-packaged-host) passed across the initial runs and targeted retries. The [two-hour soak](evidence/perf-002/README.md) passed. Repeat both browsers on a single candidate in [CI-002](#ci-002-run-production-regression-tests-on-merge).

**Solo gameplay.** [Fleet play](#qa-001-play-a-solo-company-through-multiple-days), [repairs and save recovery](#qa-002-verify-repairs-and-persistence) passed through exit. The hero repair exited normally under GDB. Track the earlier intermittent shutdown failures during the platform checks.

| Open work | What remains |
| --- | --- |
| Game and devices · 3 | [Finish 3D](#3d-002-verify-rendering-and-interaction) by checking the tablet grid, equipment, inputs and HUD against approved references. Measure [performance](#perf-001-resolve-startup-latency-and-meet-frame-budgets) on real devices and complete the [beta matrix](#qa-003-complete-the-platform-matrix). |
| Setup and embedding · 2 | Have a new contributor follow the [setup guide](#doc-001-verify-the-clean-checkout) on a clean machine. Test the [external Rust examples](#srv-002-exercise-external-rust-consumers) against the candidate tag. |
| Verification and guides · 4 | Compare [browser captures](#ci-002-run-production-regression-tests-on-merge) with approved references, finish the [long regression runs](#ci-003-schedule-long-regression-checks), review the [clean release check](#ci-004-provide-one-local-release-check) and have a contributor follow the [release guide](RELEASING.md). |
| Release · 4 | [Package the candidate](#rel-002-build-the-release-candidate), [rehearse rollback](#rel-003-rehearse-upgrade-and-rollback), [decide whether to ship](#rel-004-decide-whether-to-ship) and [publish and verify](#rel-005-publish-and-verify-v200). |

| Milestone | Target | Original estimate | Tasks done | Exit gate |
| --- | --- | --- | --- | --- |
| [M1 Repository cleanup](#m1-repository-cleanup) | `alpha.1` | 1 week | 4 / 5 | A new contributor can build, test and launch from a clean checkout. |
| [M2 Embeddable engine and server](#m2-embeddable-engine-and-server) | `alpha.2` | 2 weeks | 18 / 19 | External Rust and JS consumers run from tagged source and packages. The installed host passes [runtime](#sdk-005-verify-the-installed-host-in-workerd) and [protocol interoperability](#protocol-interoperability-gate) checks. |
| [M3 Connected gameplay](#m3-connected-gameplay) | `alpha.3` | 2 weeks | 11 / 11 | Solo, controller and observer use the same game HUD. Two tabs can operate, observe and recover the same company. |
| [M4 3D verification](#m4-3d-verification) | `beta.1` | 3 weeks | 4 / 7 | The [platform matrix](#platform-matrix), HUD comparisons and performance checks pass. |
| [M5 Maintenance and CI](#m5-maintenance-and-ci) | `rc.1` | 1 week | 1 / 5 | Contributors and CI can reproduce the release checks, including shared HUD regressions. |
| [M6 Release and distribution](#m6-release-and-distribution) | `v2.0.0` | 1 week | 1 / 5 | The verified artifacts are published and the live smoke test passes. |

M3 has passed its gameplay checks. The other five milestones remain open. The count includes 51 required tasks and one recommended task, [SDK-006](#sdk-006-publish-deterministic-integration-scenarios). The original ten-week estimate assumed one developer and predates the protocol and shared HUD gates. [Deferred work](#deferred-work) stays outside the counts and gates.

## Release assessment

The [solo campaign](levels/README.md) has one starter station, seven rentals and 102 bays. [Connected play](CONNECTED_PLAY.md) supports four layouts (Express, Edison, FirstStreet and EightBay). For example, players can rent Canal Street or try it in Explore. A shared Company cannot host it yet.

| Next decision | Evidence and action |
| --- | --- |
| Can we close M1? | The [root guide](../README.md) covers players and integrators. The Linux and macOS builds passed. [First-party licensing](#repo-004-resolve-first-party-licensing) is settled. Complete the [contributor walkthrough](#doc-001-verify-the-clean-checkout). |
| Can another application run the game? | [Rust embedding examples](../tools/network/README.md#embed-the-simulation-in-rust) run independently. [The installed example](CONNECTED_PLAY.md#try-the-installed-host) served the regular game to two tabs. The [handoff and recovery checks](#net-003-verify-two-tab-control-and-recovery) passed. The [local workerd test](#sdk-005-verify-the-installed-host-in-workerd) restored both adapters mid-charge. The [SDK catalog](EMBEDDING.md#campaign-locations-and-installed-layouts) exposes all eight properties and the layouts each can host. [Verify all five Rust examples](#srv-002-exercise-external-rust-consumers) against the candidate tag. |
| Can an external system operate the network? | The installed host passed [independent tests](../tools/network/interop/README.md#m2-trace) with EVerest for OCPP 1.6J and 2.0.1 and ocpi-kit for OCPI 2.3.0. Repeat the [interoperability gate](#protocol-interoperability-gate) for the candidate. |
| Is the shared HUD ready? | The [shared HUD walkthrough](#hud-001-verify-the-shared-game-hud) passed on equivalent lots in all three roles. [Manage station](#hud-002-verify-manage-station) passed all 18 settings and reconciled both ledgers over a restart. [Command feedback](#hud-003-verify-command-feedback-and-notifications) passed handoff, storage failure, retry and late replies. Only the controller saw the reboot refusal when a new fault arrived in the same poll. The [visual comparison](#3d-002-verify-rendering-and-interaction) remains open. |
| How much of connected play has been tested? | [Connected scope](#connected-scope-for-v20) covers operating an existing company. The [evidence index](HUD_EVIDENCE.md) maps the required controls to checks. The [packaged host audit](#net-007-audit-connected-controls-and-verify-the-packaged-host) passed 32 scenarios in each browser, including repair shortcuts. The native and installed inspectors showed the fault with the cart instructions. |
| Can we ship the 3D build? | The [solo checks](#qa-001-play-a-solo-company-through-multiple-days) cover all eight properties. The [service-shift recovery test](#qa-002-verify-repairs-and-persistence) now passes. The [two-hour soak](evidence/perf-002/README.md) passed. Verify remaining HUD comparisons, hardware frame budgets and the [platform matrix](#platform-matrix). |

The Bevy 0.20.1 architecture review at `ba4ddce` (its open guidance is now in [ARCHITECTURE.md](ARCHITECTURE.md#fragile-boundaries)) covers the original five crates and the new company library, records the replay and autosave fixes, and gives test cases for host retries, atomic construction and Company extraction.

Results below refer to `5186dca` unless a task says otherwise. Keep the platform matrix open until the actual beta and candidate builds have been tested.

## How to collaborate

1. **Claim one task.** Sync with the shared branch and check active PRs for the ID and overlapping files. Pick an unassigned Open task whose `Needs` are Done, or take an unassigned Review task to verify it. An omitted `Needs` means no prerequisite.
2. **Make the claim visible.** Change the first checkbox line to `- [ ] **In progress** · agent-name · branch · YYYY-MM-DD`, preserving dependencies. Share the claim in the branch or draft PR before editing shared code. Use the ID in the PR and keep unrelated changes separate.
3. **Work through the indented checks.** Check each one when verified. Add a test for changed behavior and update the owning guide or [control inventory](controls/README.md). Keep task IDs stable, give new tasks the next unused ID in their workstream and preserve other agents' edits when merging.
4. **Hand off explicitly.** Record the last working revision, what passed, what failed and the next step. Use Blocked for a concrete obstacle and name its resolution. Use Review for implemented work awaiting verification. Set the owner to Unassigned when releasing a claim.
5. **Close with evidence.** Only mark `- [x] **Done**` when every acceptance check passes. Add the evidence below the task. Reopen it and uncheck affected checks if a regression appears. Update the dashboard when a milestone changes state. Close milestones in order once all required tasks and the exit gate pass.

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

**Parallel work.** Four agents can independently [walk through a clean checkout](#doc-001-verify-the-clean-checkout), [verify independent peers](#proto-002-verify-independent-peers), [verify connected charging](#net-004-complete-connected-charging-operations) and [profile startup](#perf-001-resolve-startup-latency-and-meet-frame-budgets). Coordinate changes to Cargo features, Company types, browser bindings and shared CI workflows. Use a separate save directory or browser profile for each run.

## Release decisions

- **Pre-release compatibility.** Support the current tree only. Remove obsolete aliases, migration code and earlier save readers. Update all in-tree callers and examples together. Keep rejection checks for mismatched clients, corrupt files and mixed checkpoint groups. Preserve current-format restart and backup recovery. Classic 2D, OCPP 1.6J and OCPP 2.0.1 remain active release targets.
- **Game.** The root Bevy game and [live 3D view](../v2/live/mod.rs) are the production path. Reuse the regular HUD for solo, controller and observer play. Launch in 3D by default. Retain explicit 2D launch and F6 switching in the same company.
- **Rust.** `kwt-engine` owns station rules. `kwt-server` coordinates stations. [`kwt-company`](../crates/kwt-company/src/company.rs) owns finances, progression, player commands and gameplay snapshots. Station observations alone cannot populate the game. Keep rendering and input in the game.
- **Embedding.** Ship Rust dependencies by Git tag and a downloadable private `@kwt/host` package. Keep `kwt-ocpp` and `kwt-ocpi` independent. The host owns credentials, transport, authorization, scheduling and persistence. One Company clock advances the network. Each `?network` tab renders confirmed state and sends player intents through the embedding page.
- **Support.** Ship [connected station operations](#connected-scope-for-v20) and test the full solo game on desktop and web. Keep the existing native in-process demo. Relion Inc. releases its original work under [`GPL-3.0-only`](../README.md#license). Keep the [third-party notices](../NOTICE.md) with the packages.

## Protocol interoperability gate

**Hold M2 until PROTO-001 through PROTO-005 are Done and every M2 row below passes.** Repeat the checks against the exact release candidate for [REL-004](#rel-004-decide-whether-to-ship). A missing, failed or stale result blocks sign-off. Schema checks, the Python pilot and [simulated replies](../tools/network/host.mjs) provide regression coverage. The [support matrix](PROTOCOL_SUPPORT.md) defines the local scope. Only an independent peer exchanging messages with the installed `@kwt/host` adapters qualifies for the table.

| Protocol | Independent peer | M2 evidence | Candidate evidence |
| --- | --- | --- | --- |
| OCPP 1.6J | Charging station management system (CSMS) | [✅ Passed](../tools/network/interop/README.md#m2-trace) | ⬜ Pending |
| OCPP 2.0.1 | CSMS | [✅ Passed](../tools/network/interop/README.md#m2-trace) | ⬜ Pending |
| OCPI 2.3.0 | E-mobility service provider (eMSP) | [✅ Passed](../tools/network/interop/README.md#m2-trace) · [eMSP checks](../tools/network/interop/README.md#emsp-regressions) | ⬜ Pending |

For each result, record the revision, host archive digest, peer implementation and version, date and tested operations. Link a redacted trace comparing expected and observed outcomes. Use synthetic identities. Keep credentials, private host code, deployment configuration and raw partner logs outside the repository. Rerun affected rows when the artifact or tested behavior changes.

## M1 Repository cleanup

### REPO-001 Check build outputs and the asset manifest

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Confirm build, dependency, capture and test output directories are ignored and contain no tracked files.
  - [x] Validate the asset manifest.
  - Evidence — `5186dca` · `git ls-files` returned zero paths and `git check-ignore -v` matched probes under `target`, `dist`, `v2/{pkg,dist,node_modules,sim/target,captures}` and `tests/e2e/{node_modules,test-results}`. `python3 tools/validate_manifest.py` passed for 120 tiles, 18 vehicles and 11 effects without warnings.

### REPO-002 Separate production code from development tools

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Removed obsolete level migration tools, stale map captures, unused dependencies, design exports and unused APIs. Kept the Unbounded font and license under `assets/ui/fonts`.
  - [x] Retired the browser prototype and its separate simulator. [Quick Charge Express](../v2/README.md#quick-charge-express-sample) now uses the live game, shared engine and built-in example layout. Kept the geometry imported by [LivePlugin](../v2/live/mod.rs).
  - [x] Moved model and site import checks into [workspace CI](../.github/workflows/ci.yml) and verified production code and assets.
  - Evidence — `ae953b1`, `cfc7d30` and `4b8cc84` · `python3 tools/build_assets.py --skip-existing` checked 298 entries. Both staged packs matched the previous build byte for byte. `npm test --prefix v2` verified operators, vehicles and 27 site import tests. Workspace library, game, charger sync, layout and control inventory tests passed (1,025 passed, 3 ignored), including power delivery on the authored showcase map.

### REPO-003 Make development builds reproducible

- [x] **Done** · Codex · `v2` · 2026-12-19
  - Evidence · 2026-12-20 · [Local iteration](ARCHITECTURE.md#small-verification-loops) and [agent guidance](../AGENTS.md). On Linux, the same 315 gameplay tests went from 15 executables (2,658 MiB) to one (200 MiB). The same 336 simulation tests passed before and after grouping the engine and server integrations. Two UI edits, each followed by a focused test and a desktop build, cost 69–73 CPU seconds per edit before and 45–46 after. Elapsed times varied with machine load.
  - Verification · The desktop game and Trunk preview built. All 885 enabled client unit tests passed, including two local socket tests rerun with loopback access. The updated control inventory and 313 current gameplay tests passed. The local verifier keeps the CI dependency override on the native host example. Full release verification and rendered play remain separate checks.
  - [x] Pin moving build dependencies and document the Bevy stack, toolchain versions and lockfiles. Check fresh dependency resolution.
  - [x] Reconcile [Cargo aliases](../.cargo/config.toml), [web packaging](../Makefile) and [npm scripts](../v2/package.json). Document one supported command per build, run, test and package operation.
  - Evidence — `1ad734a` and `ba4ddce` · Bevy 0.20.1, Tiled and Northstar now come from crates.io without local forks or Git patches. The locked game and renderer-free Wasm host both built. The four-layout network, mixed traffic with 22 restores, and installed host archive tests passed.
  - Evidence — 108 save and Garage tests passed on Linux. All 18 closed-station strategy settings trigger an independent save and Continue. The current writer recovered a partially completed repair and rejected previous company formats without automatic replacement. The Company and server suites passed 64 and 48 tests with the migration paths removed.
  - Evidence — `58b0f95` · Fresh `cargo generate-lockfile` in an isolated source copy resolved Bevy 0.20.1, bevy_ecs_tiled 0.16.2, tilemap 0.20.0 and Northstar 0.8.0 from the registry. Both dependency trees stayed free of graphics and transport dependencies. Keep the committed lockfile for builds.
  - Evidence — The [build and launch guide](../README.md) at `d66e4c4` lists the minimum Rust and Node versions, the locked Trunk install and the supported desktop, web, test and release commands. With `d359923`, all four browser integration tests passed on Chrome using the locked wasm-bindgen runner.

### REPO-004 Resolve first-party licensing

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Review provenance and redistribution rights for first-party code, art and audio. Record [exceptions](../assets/sounds/README.md#reuse) and preserve [vendor and third-party notices](../NOTICE.md).
  - [x] Reconcile the MIT declarations in the root and crate manifests with the [GPLv3 license](../LICENSE) and [README](../README.md#license). Verify first-party `GPL-3.0-only` metadata and package notices before distribution.
  - Decision — Relion Inc. confirmed `GPL-3.0-only` for its original game, five crates, tools, host, artwork and locally synthesized audio. `aae6a2e` records the original MIT grant and `60e7375` selected GPL version 3 only.
  - Music — The maintainer opted to keep all 19 tracks. The [score inventory](../assets/sounds/README.md#how-the-music-was-made) identifies the four local loops and the 15 Eleven Music recordings excluded from Relion's GPL grant.
  - Evidence — `9eb21f2` plus REPO-004 · `cargo metadata --locked --no-deps` reported GPL-3.0-only for all six packages. `sh tools/network/test-package.sh` verified the installed host's license and both notices. Web staging preserved all 19 recordings byte for byte. [Web packaging](../tools/package_game.sh) checks the GPL text, notices and asset credits before archiving.

### DOC-001 Verify the clean checkout

- [ ] **Open** · Unassigned · Needs REPO-001, REPO-002, REPO-003
  - [x] Give players, contributors and embedders clear entry points in the [README](../README.md). Link the campaign, headless simulation, connected play and public and private build outputs.
  - [x] Correct setup issues found in the walkthrough and label production and development tools consistently across the guides.
  - [x] Use a fresh clone to install the web dependencies, build the pair with `make web`, launch the game and test the offline host package. Check that `git status --porcelain` stays empty.
  - [ ] Have a contributor follow only the setup guide on a clean machine, including native build, tests and launch. Record the commands and check the tree again.
  - [x] Check local links in the release, map, architecture, contributor and embedding guides. Verify the Ubuntu build prerequisites.
  - Evidence — 2026-12-20 · Fresh disk clone of tree `2e66e399` over `d9e6901`, Ubuntu 24.04, Rust 1.100.0, cached registry, empty target directory, debug symbols and incremental compilation disabled. `cargo build --locked` succeeded. `cargo run --locked` reached the 3D operator picker and exited cleanly. `cargo test --locked --workspace --all-features` passed 1,584 tests with 13 ignored. `git status --porcelain` was empty and all 2,167 tracked files matched the checkout. This verified the [native steps](../README.md#native) on the development machine. A separate contributor walkthrough is still open.
  - Evidence — [Web setup](../README.md#wasm) distinguishes local preview from production packages. The [network setup](../tools/network/README.md#run-a-live-network-on-your-own-servers) and [spec index](README.md) now build both outputs once. `make -n web` lists one host build, one game build and the pair manifest.
  - Evidence — A local scan found four obsolete concept image paths and a reference to the removed Northstar fork. The original briefs now use the existing lot views. The [network notes](../tools/network/README.md#hundreds-of-native-sites) link the current Cargo features. Ubuntu 24.04 had the development packages in the [native setup](../README.md#native). A fresh checkout selected Rust 1.93.1, which Bevy rejected. The guide now checks the toolchain in the new directory. A second scan resolved 2,717 local references in 93 documents, including the [site import kit](../v2/site-import/extension/package.mjs) at its packaged paths.
  - Evidence — Verified the README’s local links and anchors. The [deployment diagram](../artwork/connected-play.svg) shows a private host running one simulation per network in native Rust or WebAssembly. Both README links resolve and the SVG renders within its 960 × 784 frame in Chromium.
  - Evidence — Linux x86_64, `d66e4c4`, Rust 1.100.0, Trunk 0.21.14 and Node 22.24.0. A fresh clone ran `npm ci --prefix v2`, `npm test --prefix v2`, `make web` and `sh tools/network/test-package.sh` with an empty build directory and cached registry downloads. Both archives passed the [manifest check](#rel-001-check-the-existing-web-package-manifest). The clone remained clean.
  - Evidence — Fresh local clone, macOS arm64, Rust 1.100.0, Trunk 0.21.14, Node 24.16.0, cached Cargo dependencies. `npm ci --prefix v2`, `make web`, `sh tools/network/test-package.sh` and six browser cases passed. The clone remained clean. See [REL-001](#rel-001-check-the-existing-web-package-manifest).

## M2 Embeddable engine and server

### ARCH-001 Check the existing headless dependency boundary

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Check the native engine and server graphs for either game package and for graphics, windowing and audio dependencies.
  - [x] Check the Wasm host graph for those presentation dependencies and `reqwest`.
  - Evidence — `5186dca` · Ran `cargo tree --offline --locked --prefix none -e normal,build` separately with `-p kwt-engine`, `-p kwt-server` and `--no-default-features --features host-protocols --target wasm32-unknown-unknown`. No forbidden matches using the [server](../.github/workflows/ci.yml) and [host](../tools/network/build-host.sh) checks. The Wasm host still builds through the root package.

### ARCH-002 Extract the headless company

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs ARCH-001
  - [x] Move Company, gameplay commands, observations and checkpoint ownership into `kwt-company`. Update game and host imports and move the behavior tests with the code.
  - [x] Switch the game and Wasm host to that library. Confirm one 30 Hz clock, matching financial and station outcomes, and a renderer-free dependency graph.
  - Evidence — With the same [two-site price and repair fixture](../crates/kwt-company/examples/company_host.rs) on `1fa685c` and after extraction, both runs reached tick 2700 and cursor 292, delivered 350 Wh, settled one visit and invoiced 20,025 cents for one repair. The [host tests](../crates/kwt-company/src/company/tests.rs) own billing and restore. The [client tests](../src/network/company_tests.rs) own projection and local control.
  - Evidence — `ece6958` and `1b4f933` · 60 tests passed with `cargo test --locked -p kwt-company` and 17 with the client network filter. Normal and build dependency graphs for Linux x86_64 and Wasm exclude the game, renderer, windowing, audio and HTTP transport. The [Wasm guest](../examples/wasm_company.rs) passed all four layouts, 9,015 ticks of mixed traffic, 22 restores and 20 completed sessions. The [host](../tools/network/test-connected.mjs) advances the shared 30 Hz clock independently of tab count.

### ENG-001 Run a single station outside the workspace

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Stabilize station construction, fixed stepping and metering. Extend the [station example](../crates/kwt-engine/examples/station.rs) into a standalone `single-station` consumer that shows sessions, energy and sales.
  - [x] Supply portable map data for native and Wasm use. Run `cargo test --locked -p kwt-engine` and launch the consumer from an unrelated working directory with no implicit checkout paths. Test a missing or incompatible layout.
  - Evidence — `d3c5d2c` · 98 engine tests and six additional [headless tests](../crates/kwt-engine/tests/simulation/headless.rs) passed with `--features northstar --test headless`. All four layout revisions match the directory inputs. An explicit missing directory fails. [External Rust consumers](../tools/network/test_rust_consumers.py) ran with path dependencies and a temporary local Git tag. The station completed four sessions, delivered 1.400 kWh and earned $0.63.

### ENG-002 Settle partial charges when drivers give up

- [x] **Done** · Codex (charger billing) · `v2` · 2026-12-20
  - [x] Bill delivered energy once on zero-power timeout or exhausted patience in both solo play and the connected station. Leave empty visits free.
  - [x] Verify the [charger fault rules](CHARGER_FAULTS.md) with partial and empty charges, including a second outlet after a fault.
  - Evidence — Working tree based on `f358145` · `cargo test --locked -p kwt-engine --features northstar --lib --test simulation` passed 131 unit and 60 simulation tests. [Two outlets](../crates/kwt-engine/tests/simulation/driver_plans.rs) billed their own energy when a cable fault preceded a timeout or the loss of all modules.
  - Evidence — All 11 [solo energy tests](../tests/gameplay/energy_trace_test.rs) passed with `cargo test --locked --test gameplay -- energy_trace_test::`. The [connected pause test](../crates/kwt-server/tests/network/network_api.rs) restored before and after timeout, then verified one stop and one payment.

### ENG-003 Finish charger recovery

- [x] **Done** · Codex · `v2` · 2026-12-21
  - [x] Complete automatic recovery and self-tests using the shared [fault rules](CHARGER_FAULTS.md).
  - [x] Separate solo and connected incident rates and test them.
  - [x] Keep First Street's first day focused on the tutorial and one ground fault. Remove forced theft.
  - [x] Recover tripped and hot power modules and show the available kW in both modes.
  - [x] Exercise the finished controls and recovery in connected browser play.
  - Follow-up — The [fault guide](CHARGER_FAULTS.md) still calls out two separate checks. Derive upgrade uptime estimates from measured downtime and confirm a live CSMS interprets the OCPP 2.0.1 fault component and variable names as intended.
  - Evidence — 2026-12-21 · `505dc0b` through `532332b` · The [fault and cooling rules](CHARGER_FAULTS.md) passed 133 engine tests, 66 running simulations, 62 server tests, 16 network tests and 93 Company tests. The game passed 308 gameplay tests and 921 library and 3D tests with the two mirror loopback tests run separately. The host contract, control inventory and 52 installed host tests passed.
  - Evidence — Chromium 149 on Linux with Mesa · Game `9035a23c0e58ef97…` and host `281f86f4c69fc04e…` verified with `tools/network/release.mjs verify`. Four [two-tab service cases](../v2/tests/service-3d.mjs) passed. A hot rack showed 92 of 138 kW, rose to 115 kW on free reset and recovered as it cooled. O&M restarted the neighboring charger. A restored filter job billed $75.04 and module work billed $440.42. A trapped driver incurred no idle fee. Both manual reboot paths and Send again passed. The Firefox repeat is tracked in [CI-002](#ci-002-run-production-regression-tests-on-merge).
  - Evidence — 2026-12-21 · [Restart regressions](../crates/kwt-engine/tests/simulation/station_faults.rs) ruled out an interrupted charge from enable, disable and release requests sent to the restart API. The [solo protocol test](../src/protocols/tests.rs) kept one boot after two refused resets. On the [installed host](../tools/network/test-dispatch.mjs), every reset mode left the ground fault, incident and seeded checkpoint unchanged.
  - Evidence — 2026-12-21 · The [company tests](../crates/kwt-company/src/company/tests.rs) reproduce a missed appointment and a failed repair after a host books at priority 200. After restoring, a player can rebook the first and the host can approve the second. Both keep the priority. A stale price or revision and a second approval are refused.
  - Evidence — The [Garage settlement tests](../src/systems/garage/tests.rs) caught two stolen-cable labour charges in ordinary repairs. Completed and superseded tickets now use the quoted fault. Labour and parts for damage remain separate from theft. The premium warranty and the net repair cost are unchanged.

### SRV-001 Verify station coordination and recovery

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Run `cargo test --locked -p kwt-server` and `sh tools/network/test-wasm.sh` against the [network interface](NETWORK_INTERFACE.md).
  - [x] Confirm independent sites, ordered observations, rejected invalid targets and recovery of an active session without duplicate metering or settlement. Record the tested layouts.
  - Evidence — `5186dca` · 58 server tests passed, including [ordered events and session recovery](../crates/kwt-server/src/interface_tests.rs), [stale targets](../crates/kwt-server/tests/network/network_api.rs) and [clock transitions](../crates/kwt-server/tests/network/clock.rs). The [Wasm scenario](../tools/network/wasm.mjs) ran Express, Edison, FirstStreet and EightBay together. It rejected a wrong network, reduced Express from 138 to 60 kW and recorded 350 Wh and one sale through three restores.
  - Evidence — `ad2883b` and `4d23aef` · All 23 [pilot](https://github.com/kwtycoon/kilowatt-tycoon/blob/95ddb08/tools/network/test_network.py) and [scale](../tools/network/test_scale.py) tests passed with debug and optimized servers. A job that would run past midnight UTC required a new dispatch. The [owner](https://github.com/kwtycoon/kilowatt-tycoon/blob/95ddb08/tools/network/runtime.py) rejected seven incomplete or stale database cases before starting a simulator. A valid 899-tick tail replayed exactly and the next tick rotated the native checkpoint.

### SRV-002 Exercise external Rust consumers

- [ ] **Review** · Unassigned · Needs ARCH-002, ENG-001, SRV-001
  - [x] Provide `multi-site` and `company-host` examples covering commands, site switching, saving and restoration. Publish the supported Rust entry points and feature flags.
  - [ ] Run the station, network, company and protocol examples from separate Cargo projects pinned to the candidate Git tag. Verify no hidden workspace patches, game dependencies or source edits are required.
  - Evidence — `d3c5d2c` · `python3 tools/network/test_rust_consumers.py` built a [multi-site host](../crates/kwt-server/examples/multi_site.rs) in a separate Cargo project. After a checkpoint and one simulated second, the two sites reached tick 644 and the active session went from 0.6 Wh to 17.2 Wh. Both existing consumers also passed with `--tag` in a disposable clone. All three [standalone examples](../tools/network/README.md#embed-the-simulation-in-rust) now pass as independent path dependencies.
  - Evidence — `ece6958` · `python3 tools/network/test_rust_consumers.py --tag private-integration-test` resolved and ran all three independent consumers from a temporary tag in a disposable clone. No release tag was created on the shared branch. Repeat against the actual candidate tag.
  - Evidence — The [protocol host](../examples/protocol_host.rs) combines the public company and adapter crates. Restoring a live visit, accepting a player limit of 17.25 kW and stopping through OCPI produced one 0.559 kWh sale at $0.25. [Shared player messages](../crates/kwt-company/src/player.rs) and [the connected game test](../src/network/tests.rs) cover decoding a fractional power limit from the browser. The [consumer check](../tools/network/test_rust_consumers.py) also supports an exact development revision with `--rev HEAD`.
  - Evidence — `b8c4afc` · `python3 tools/network/test_rust_consumers.py --rev HEAD` built and ran all four examples as standalone applications from Git. The candidate tag check remains open.
  - Evidence — `652d5d3` · All five applications passed from Git, both by exact revision and through a temporary tag in an isolated clone with no remote. The [native Rust host](CONNECTED_PLAY.md#connect-to-a-native-rust-company) served sites 23 and 41 to two ordinary tabs. Chromium and Firefox passed the dropped reply, independent navigation, observer refusal, control handoff and release checks. Both [API examples](EMBEDDING.md) ran independently. Cargo fetched the documented Rust dependency directly from GitHub.
  - Evidence — `e706cb7` · All six [standalone applications](../tools/network/test_rust_consumers.py), including the [controller](../crates/kwt-server/examples/controller.rs), built and ran with `python3 tools/network/test_rust_consumers.py --rev HEAD` in a clean clone. The tag check is still open.
  - Handoff — No candidate tag exists yet. Run `python3 tools/network/test_rust_consumers.py --tag <candidate>` on the actual candidate and record its commit.

### SRV-003 Fix the multi-site replay comparison

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Reproduced the mismatch with `cargo run --locked -p kwt-server -- replay 2 120 0` on `ba4ddce`. The [outlet](../crates/kwt-server/src/observe.rs) and its trace events have a site-specific charger location.
  - [x] Check actual identities within each site. Compare equivalent visits, ordered events, metering and billing across sites. Run 1, 2 and 10 sites in [CI](../.github/workflows/ci.yml) and retain these cases in [CI-003](#ci-003-schedule-long-regression-checks).
  - Evidence — `780c858` · `kwt-server replay N 120 0` for N = 1, 2 and 10 drained after 5,896 ticks. Each site completed eight visits, settled 2.8 kWh and recorded a $6.46 utility bill. The [regression test](../crates/kwt-server/src/bench.rs) also rejects wrong identities, missing outlets, different ticks, changed energy and altered receipts.

### SDK-001 Check the existing Wasm host archive

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Install a local archive offline in a temporary consumer, compile strict TypeScript and verify manifest and binding hashes.
  - [x] Exercise OCPP 1.6J and 2.0.1 with OCPI, including restore and connector replacement.
  - Evidence — `5186dca` · `sh tools/network/test-package.sh` on Node 24.16.0 passed offline installation, strict TypeScript, manifest and binding checks for the [new archive](#rel-001-check-the-existing-web-package-manifest). OCPP 1.6J and 2.0.1 each recorded one start, one end and an OCPI CDR. Both delivered 20 kWh at 40 kW across UTC midnight and five restores. Replacement identity checks passed.

### SDK-002 Ship runnable host examples

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs ARCH-002, SDK-001
  - [x] Provide `wasm-host` and `protocol-host` examples using only the installed package. Demonstrate advancing, observing, command outcomes and restoring a company with its adapters.
  - [x] Verify the [integration guide](PROTOCOL_INTEGRATION.md) in a fresh JS/TypeScript project. Keep credentials and private host files out of the public web root.
  - Evidence — `1fa685c` release and `ece6958` Wasm development build · [Offline install](../tools/network/test-package.sh) passed a fresh strict TypeScript consumer with WebWorker types, both installed examples, OCPP 1.6J and 2.0.1 operation through five restores, OCPI CDR creation and package digest checks. [Loopback tests](../tools/network/test-connected.mjs) confirmed private host files stay outside the public game routes.

### SDK-003 Define the compatibility contract

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs ARCH-002
  - [x] Apply semantic versioning to supported public APIs. Document how command, snapshot, checkpoint, protocol and layout revisions relate to the game and host [release manifest](../tools/network/release.mjs).
  - [x] Test matching and mismatched versions and layouts. Reject incompatible input with an actionable error, preserve the last valid state and document which checkpoints require the original binary.
  - Evidence — The [compatibility guide](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades) covers all six Rust packages, the web pair and the pre-alpha development version `2.0.0-alpha.0`. [Company](../crates/kwt-company/src/company.rs) supplies the shared interface, tick rate and four map revisions. The [installed example](../tools/network/test-connected.mjs) rejected four mismatches with HTTP 409 before assigning Player 1. [Client tests](../src/network/tests.rs) retained the last valid view after incompatible input. Both OCPP versions and OCPI passed the [offline package checks](../tools/network/test-package.sh), including wrong checkpoint versions and epochs, successful restores and a 20 kWh session across midnight.

### SDK-005 Verify the installed host in workerd

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs SDK-001
  - Test budgets — local Linux `workerd` with four sites for 180 simulated seconds across UTC midnight per OCPP version. Allow 5 seconds each for cold start and restore, 1 second wall time at p95 per 30-tick batch, 500 ms mean CPU per batch, 512 MiB peak process RSS and 16 MiB per saved group. A late wake may advance at most 30 ticks per batch. A backward wake advances none. Compare the resumed run with a continuous control at identical ticks. These are local regression limits. Hosting plans and devices have separate capacity requirements.
  - [x] Cold-start the installed `@kwt/host` in a local `workerd` test harness without a DOM, filesystem, rendering dependencies or runtime asset downloads. Exercise all four connected layouts, both OCPP versions and OCPI. Keep the private Worker and Durable Object implementation outside this project.
  - [x] Replace the isolate mid-charge. Restore Company, adapters and outstanding host requests together. Exercise late wakes and a backward clock correction using [bounded catch-up](PROTOCOL_INTEGRATION.md#follow-utc-or-replay-the-same-run). Compare ticks, UTC, event sequence, transaction identity, Wh and settlement with an uninterrupted run.
  - [x] Run sustained traffic across UTC midnight. Record the runtime version, workload, duration, cold start, CPU per batch, peak memory, checkpoint sizes and restore latency. Set and publish the test budgets before the run. Investigate missed deadlines, unbounded growth and budget overruns.
  - Evidence — `1b4f933` · [Linux workerd test](../tools/network/workerd/test.py) · 2026-12-17 runtime, V8 16.0.141.12 · archive SHA-256 `99d16c38b4ab368aafbec5cd8559de9cc52a668e532620f2e6d40eac8cde8cda`. Four runs (continuous and replacement for 1.6J and 2.0.1 with OCPI 2.3.0), 180 simulated seconds each. At tick 630 the company, active transaction and outstanding request moved to a fresh process. At UTC midnight the meter read 489 Wh and was still advancing. Each pair matched through tick 5,400, 49,288 events and 11 receipts and CDRs. Worst cold start 478 ms, restore 410 ms, p95 batch 65 ms, mean CPU 51 ms per batch, peak RSS 195 MiB, checkpoint 0.081 MiB. [Reproduce locally](PROTOCOL_INTEGRATION.md#verify-the-installed-host-in-workerd) or run the Wasm CI job. All peers were simulated.
  - Evidence — Clean checkout `3b3bca7` · installed archive SHA-256 `f066f9718382b908961e7be39ce0934e430fe81bdfb0d855e7f273ae822b948a`. The four Linux runs repeated all 49,288 events and 11 receipts. Cold start ranged from 278 to 3,511 ms on a machine also compiling and running browser tests. The worst restore took 507 ms. Maxima across runs were 98 ms at p95, 65 ms mean CPU per batch, 191 MiB peak RSS and 0.081 MiB per checkpoint. All are within the local budgets. Use an idle runner for performance comparisons.
  - Evidence — `652d5d3` · [Installed workerd probe](../tools/network/workerd/probe.mjs) · host `7c96b4c0c99fc2112ccc5371e55fd5983b6c64fa0ca0ed04f3327ce5c601c6aa`. All four runs matched 49,288 events and 11 receipts. The fresh process also restored two players, a completed handoff and the private rejection of a write from the previous controller. Worst cold start 272 ms, restore 275 ms, p95 batch 44 ms, mean CPU 38 ms, peak RSS 191 MiB, saved group 0.083 MiB.
  - Evidence — [Linux pair `158efa0`](#rel-001-check-the-existing-web-package-manifest) · The continuous and restored runs for both OCPP versions agreed on 49,288 events and 11 receipts each. Cold start took 133–152 ms and restore took 158–161 ms. Across the four runs, p95 stayed under 21 ms per batch, mean CPU under 21 ms per batch, peak memory under 178 MiB and checkpoints under 0.084 MiB.

### SDK-006 Publish deterministic integration scenarios

- [x] **Done** · Codex · `v2` · 2026-12-19 · **Recommended** for v2.0 · Needs SRV-001
  - [x] Provide a browser-free fixture using the existing [scenario inputs](../crates/kwt-server/src/scenario.rs). Pin the epoch, seeds, sites, arrival times, energy, patience, scheduled faults, technician availability, travel and repair times.
  - [x] Fork a checkpoint. Verify that identical inputs and decisions reproduce the same events and totals. Let the host change decisions on one fork while preserving external conditions. Keep the decision policy in the host.
  - [x] Export [machine-readable outcomes](../crates/kwt-server/src/business.rs) with stable IDs and units. Cover served, retried and abandoned drivers, successful and failed attempts, Wh, charging revenue, downtime, availability, repair costs, technician time and operating profit.
  - Evidence — `611f92c` plus the [installed scenario](../examples/connected/scenario.mjs) · Linux, Node 22.24.0, `wasm-dev` · [offline package test](../tools/network/test-package.sh). Replaying from tick 150 reproduced 2,391 ordered events, three decisions and the business totals at tick 7,200. Two served, one retry, one abandonment, two successful and two failed attempts. Moving the second site's dispatch from 5 to 110 seconds increased downtime on its first charger from 1,220 to 4,070 ticks. The alternate cabinet served the later driver. Both runs charged 134 cents, spent 55,126 cents on repairs and ended with a 55,814-cent operating loss. [Reproduce and export JSON](PROTOCOL_INTEGRATION.md#compare-repair-decisions).

### SDK-007 Publish named values and typed embedding contracts

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs SDK-003
  - [x] Derive a machine-readable embedding contract from the public Rust messages. Check for drift in CI. Keep dynamic IDs and endpoint URLs as data.
  - [x] Generate named JavaScript values and TypeScript types for stable choices. Accept structured company, command and protocol options without making callers format JSON. Keep the native and Wasm wire representations aligned.
  - [x] Exercise the installed package in Node and worker consumers. Test invalid options, misspelled values and both OCPP versions. Update the [embedding API](EMBEDDING.md) with verified examples.
  - Evidence — `1fafc55`, `94202bf`, `369b56c`, `10e219c` and `57a68b3` · [Generated contract](embedding.schema.json) checked against Rust inputs and replies. The [installed package](../tools/network/test-package.sh) compiled strict Node and worker clients, rejected invalid examples, ran the TypeScript guide and passed the page-only check and 35 Node scenarios. Limits work before tick 1 on all layouts. Mutating a copy of a queued command or result cannot alter recovery. Worker replacement matched 49,288 events and 11 CDRs per OCPP version with OCPI 2.3.0. The [Node and Rust starts](EMBEDDING.md) ran from the archive and a separate Git application.
  - Evidence — `c3c27d5` and `0a894e6` · The [location catalog](EMBEDDING.md#campaign-locations-and-installed-layouts) matched all eight Tiled properties. The engine installed all four advertised presets. TypeScript rejected using a campaign property as a site ID or layout. The installed SDK passed 36 Node scenarios. A separate Rust application fetched the revision from GitHub and used `Layout::Express.location()`. The [packager](../tools/network/release.mjs) at `5c867b1` pins the installed Rust example to the host revision. The package check rejected the earlier pin.
  - Evidence — `158efa0` and `7a9c917` · [Offline installation](../tools/network/test-package.sh) loaded all eight properties without WebAssembly. The [OCPI check](../tools/network/test-contract.mjs) started all four layouts in one company. First Street Station exposed three cabinets with `FirstStreet` and eight with `EightBay`. QuickCharge Express exposed two cabinets with each preset. The four host-assigned IDs remained distinct in the live inventory.
  - Evidence — 2026-12-21 · Linux, Node 22, local host `448bb3a1c852bf78…` · All 87 [offline package checks](../tools/network/test-package.sh) and four [dispatch snippets](PROTOCOL_INTEGRATION.md#add-drivers-faults-and-the-technician) passed. The [installed example](../examples/connected/dispatch.mjs) completed one 500 Wh visit per OCPP version through a payment fault and a hard reset. Both workerd restores matched.
  - Evidence — 2026-12-21 · Linux, Node 22, local host `f06512b9825e36f0…` · All 89 installed package checks and all five dispatch examples in the [host guide](PROTOCOL_INTEGRATION.md#send-the-technician) passed. The [return visit](../tools/network/test-dispatch.mjs) used Express seed 6. One order survived a checkpoint and two attempts. The second visit billed the approved 2,625 cents once.

### PROTO-001 Publish the protocol support matrix

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Inventory all 28 [OCPP 1.6J](../crates/kwt-ocpp/src/v16.rs) and 64 [OCPP 2.0.1](../crates/kwt-ocpp/src/v201.rs) actions and the [OCPI 2.3.0 modules and roles](../crates/kwt-ocpi/src/wire.rs). Classify each operation as simulated, host-delegated or unsupported. Include direction, supported parameters, rejection behavior and a test reference.
  - [x] Document which operations change physical state, which require a host reply and when a queued command becomes final. Verify the matrix against both catalogues and OCPI discovery. Flag coverage drift in CI.
  - [x] Link the matrix from the [integration guide](PROTOCOL_INTEGRATION.md). Distinguish the connected adapters from the [solo feed](PROTOCOL_FEED.md) and [Python pilot](../tools/network/README.md). State the limits of the tested profiles.
  - Evidence — [Support matrix](PROTOCOL_SUPPORT.md) · 20 shared names, eight 1.6J-only and 44 2.0.1-only actions. [Rust routing](../crates/kwt-ocpp/tests/roundtrip.rs) checked the caller and host delegation against typed requests. Ten OCPP tests passed with 368 independent fixtures. [Python](../tools/network/protocol_schemas.py) validated 1,455 messages across all 92 request and response pairs and correctly failed a copy missing SetMonitoringBase. Ten [OCPI tests](../crates/kwt-ocpi/tests/integration.rs) passed including the eight discovered roles, unsupported session preferences and a physical unlock across restart. These local tests do not close PROTO-002.

### PROTO-002 Verify independent peers

- [x] **Done** · Codex · `v2` · 2026-12-20 · Needs PROTO-001, SDK-001
  - [x] Exercise OCPI 2.3.0 from the eMSP side beyond the two-site trace. Check wire shapes, how commands affect real visits, failure responses, retries and recovery against the installed package. Document the supported operations and limits.
  - [x] Run the [two-site test](../tools/network/interop/README.md) through the installed package with an independent CSMS for each OCPP version. Exercise registration, heartbeat, accepted and denied admission, metering, profile changes, remote stop and reconnect. Match the CSMS-issued 1.6J transaction number or station-issued 2.0.1 ID and sequence to the physical session.
  - [x] Connect the same Company to an independent OCPI 2.3.0 eMSP. Verify discovery, host-mediated credentials, paged inventory, tariffs, tokens, active sessions, charging profiles, asynchronous command callbacks and final charge detail records (CDRs).
  - [x] Correlate each peer's messages with the same network, cabinet, connector, attempt and session. Confirm another site's traffic remains independent. Complete the M2 column of the [interoperability table](#protocol-interoperability-gate) for all three rows.
  - Evidence — [Independent two-site run and trace](../tools/network/interop/README.md#m2-trace) · The installed archive passed with EVerest ocpp-csms over five WebSockets per version and ocpi-kit over HTTPS. Both runs matched four visits, a CSMS-issued local blocklist denial, a reconnect, four asynchronous callbacks and four CDRs. Company income split into $3.97 of energy and $0.04 of local idle fees. The same stop after recovery created no second payment. Repeat against the release candidate.
  - Evidence — [eMSP regressions and trace](../tools/network/interop/README.md#emsp-regressions) · Optimized host from `d9e6901`. All 17 independent HTTPS cases passed with ocpi-kit 0.10.0. Both combined EVerest runs matched four bills and two schedule updates. The 2.0.1 peer returned `NotImplemented` for `ClearedChargingLimit`. The test checked that exact error, restored power and a single payment. The paired release candidate check remains open.

### PROTO-003 Recover interrupted protocol operations

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs SDK-001
  - [x] Exercise the [failure policy](PROTOCOL_INTEGRATION.md#save-and-resume) for both OCPP versions. Delay authorization past departure, lose a start reply, disconnect mid-charge, expire a profile offline and lose the stop acknowledgement after settlement. Reconcile uncertain calls by their original IDs before retrying.
  - [x] Interrupt OCPI after command handoff, after execution and before callback or CDR acknowledgement. Exercise duplicate, conflicting, expired and out-of-order requests and replies. Verify that immediate acceptance and the eventual physical result remain distinguishable.
  - [x] [Restore the saved group](PROTOCOL_INTEGRATION.md#save-and-resume) at each boundary. Reject mismatched checkpoints and recover journal gaps. Require ordered meter readings, no stale action on the next driver and one financial effect per billable transaction. Retain unresolved outcomes for host reconciliation.
  - [x] Interrupt an active charge by physical power loss, OCPP 1.6J Hard and Soft resets and OCPP 2.0.1 Immediate. Check OnIdle and EVSE-only reset separately. Restore mid-cycle, discard a stale meter acknowledgment and preserve the final Wh and one settlement.
  - [x] Exercise DLM priorities 0, 100 and 200 on both versions. Reject 201, report the separate 64-profile capacity and verify fallback after removal or expiry.
  - Evidence — 2026-12-20 · [Rust round trips](../crates/kwt-ocpp/tests/roundtrip.rs), [smart charging](../crates/kwt-ocpp/tests/smart_charging.rs) and [loopback WebSockets](https://github.com/kwtycoon/kilowatt-tycoon/blob/95ddb08/tools/network/test_network.py) passed. The WebSocket pilot exercised Hard and Immediate during charging. These checks use local peers.
  - Evidence — The [OCPI unlock regression](../crates/kwt-ocpi/tests/integration.rs) caught a missing server admission decision. An unlock now closes the outstanding authorization in the journal, so both adapters can observe the same connector through release. A restored retry produces one callback, zero Wh and no CDR. [Server tests](../crates/kwt-server/src/interface_tests.rs) also cover an unlock after approval in the same tick. The additional interruption checks follow below.
  - Evidence — [Installed recovery checks](../tools/network/test-recovery.mjs) · 11 scenarios passed for the two OCPP versions and OCPI, alongside six host and routing tests. Both OCPP versions initially sent an unsent start and stop for a departed driver. [The fix](../crates/kwt-ocpp/src/transaction.rs) discards the unsent start on refusal and retains handed-off calls for reconciliation. A fresh contact, offline profile expiry, ordered samples and lost acknowledgments are covered. The [checkpoint group](../examples/connected/protocol-group.mjs) preserves command outcomes across restarts. OCPI accepted, denied and timed-out results were distinguished. Replaying 4,200 ticks after a journal gap matched the original frame and business report. These are local regressions. Independent peer verification remains in PROTO-002.

### PROTO-004 Reconcile energy and money across interfaces

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs SDK-001
  - [x] For both OCPP versions trace the same visit through the physical register, transaction samples, OCPI Session and CDR, receipt and Company ledger. Record units, rounding and permitted tolerances. Reconcile opening and closing Wh, tariff intervals and billed amounts.
  - [x] Cross a tariff change and midnight with concurrent operator, OCPP and OCPI limits. Clear them in different orders. Verify actual delivery follows the strictest active ceiling. Repeat with suspension, interruption and restore, including an interrupted delivery and a zero-energy departure.
  - [x] Decide and document how roaming bills treat post-charge idle fees. Verify the agreed breakdown through unplug and replay, with each amount posted once. Reuse the same expected totals in [NET-005](#net-005-verify-prices-and-power-against-actual-delivery).
  - Evidence — [Charge reconciliation](PROTOCOL_INTEGRATION.md#reconcile-a-charge) and [eleven installed-package tests](../tools/network/test-billing.mjs) passed. Both OCPP versions produced $0.98 and $0.96 on 2 kWh visits across UTC midnight, depending on cap order. Replaying unplug from the same group added one $0.02 idle fee to the local ledger with no CDR change. A remote stop and a zero-power timeout each posted $0.07 for 220 Wh, including after restore. A timeout at zero Wh produced a free CDR and no sale. The $0.125 test posted exactly 12 cents on every surface.
  - Evidence — 2026-12-21 · Interface 11 · All 79 installed-package tests passed on Linux with the updated schema and [contract checks](../tools/network/test-contract.mjs). For both OCPP versions, one full sample interval offline queued a meter reading before the stop. Reconnecting delivered both in order without a second boot.
  - Evidence — `e2330b2` · [Two-tab pricing](../v2/tests/pricing-3d.mjs) passed with the installed interface 5 package and Chromium. Both inspectors, one physical receipt, the ledger, OCPI Session and CDR agreed on $2.32 for 4,589.722 Wh. The six periods ran at $0.45, $0.30, $0.55, $0.84, $0.35 and $0.45 per kWh. [Unplug and replay](../tools/network/test-billing.mjs) verified the local-only idle charge and unchanged CDR.

### PROTO-005 Isolate networks sharing external systems

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs SDK-001
  - [x] Run two Companies with distinct network IDs but identical local sites, installation serials and request counters against the same CSMS and roaming peer. Define [external identity mappings](PROTOCOL_INTEGRATION.md#sharing-a-backend-across-companies) for station, connector, EVSE, transaction, Session and CDR IDs. Include a case where both networks share a charge point operator (CPO) identity.
  - [x] Route commands, replies and callbacks by authenticated network, peer and endpoint. Reject misrouted commands, stale grants, crossed adapter checkpoints and unapproved callback destinations. Verify the other Company's events, meters, balances and pending requests stay unchanged.
  - [x] Repeat after upgrade, replacement on the same pad and restore. Preserve retained IDs, retire replaced equipment permanently and prove that a delayed Stop cannot affect a replacement or another network.
  - Evidence — The [host mapping](PROTOCOL_INTEGRATION.md#sharing-a-backend-across-companies), [OCPI tests](../crates/kwt-ocpi/tests/integration.rs) and [installed routing tests](../tools/network/test-routing.mjs) use two networks with the same CPO, cabinet serials, visit counters and transaction IDs. Both OCPP versions rejected crossed routes, expired grants, unapproved callbacks, wrong adapter saves and delayed Stops after refitting the same pad. The second company and its adapters stayed byte-identical. These are simulated authenticated connections. [Independent peers](#proto-002-verify-independent-peers) remain a separate gate.

## M3 Connected gameplay

Use the [connected play guide](CONNECTED_PLAY.md) for the host boundary, the [control inventory](controls/README.md) for coverage and the [HUD acceptance scenarios](HUD_PARITY.md#acceptance-scenarios) for expected behavior. For each supported company change, verify acceptance, refusal as an observer, a stale action after handoff or target replacement, and the confirmed result after restore. Record evidence once and link it from related tasks.

### Connected scope for v2.0

**Release decision · 2026-12-19.** Players join a company the host has already created. One connection controls all its stations. Each tab can choose a site, inspect it and manage its own camera, preferences and read state. The host owns time, permissions and recovery. The full solo campaign, classic view and hands-on Garage still ship and need [solo QA](#qa-001-play-a-solo-company-through-multiple-days).

| Required in connected play | What has to work |
| --- | --- |
| Station operations | Inspect the four supported layouts, control demand, admit or decline a driver, pause, resume, stop, change availability and apply limits. Respect independent power constraints. Match the meter, tariff, receipt and ledger. |
| Manage and finances | Keep all six Manage entries. Ground solar and PV canopies must follow engine weather and local daylight, including zero output at night. Verify actual import, storage, export, pricing, maintenance and warranty. Show confirmed costs, credits and repair invoices. |
| Service | Keep Garage access to the crew, queue and equipment. Resolve faults and stuck plugs through the inspector, hero or technician without entering the workshop. Show travel, progress and a single settlement across recovery. |
| Construction and upgrades | Every offered purchase, sale and upgrade on a supported site must affect the shared simulation, equipment and accounts as advertised. Recheck placement, prerequisites and funds. Reject stale edits after a refit. |
| Control and feedback | An observer can inspect and request control. Preserve shared work through handoff, lost replies, reconnect and restore. Keep rejections private. Never show completion for a pending request. |

For [deferred features](#deferred-work), hide the action or disable it with a reason, including shortcuts, touch and notifications. Reject unsupported player commands at the company boundary before any change or charge. Keep existing host scheduling, fleet and protocol capabilities independent of the player menus. Future shared jobs and property changes must use the same company clock, stable identities and checkpoint boundary.

### NET-001 Check the browser callback surface

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Compare the [Rust bindings](../v2/live/network/web.rs), [page integration table](CONNECTED_PLAY.md#page-integration) and generated game declarations.
  - Evidence — `5186dca` · All three surfaces now agree on six names, `networkSnapshot`, `networkControl`, `networkTakeIntents`, `networkOutcome`, `networkPresent` and `networkDisconnect`. The new `networkOutcome` correlates the host reply with the requesting tab. The generated declaration SHA-256 is `852c90a27ccb0d236c7b29b8151bfd1b37fd62172e461e3314e93ea75535bc7e`.
  - Evidence — `d66e4c4` · Rechecked all six exports in the Trunk build. The generated declaration SHA-256 is `25496d4b3df027440fd3aa1b78af959b092a63c82025e8d4da668d7daf9143e1`.

### NET-002 Provide a working embedding page

- [x] **Done** · Codex · `v2` · 2026-12-19 · Needs NET-001, SDK-002
  - [x] Connect the regular `?network` game to a private host using the packaged `GameCompany`. Show initial snapshot, grant, incremental updates, optional interpolation, intent forwarding and disconnect.
  - [x] Return command outcomes to the originating tab with `networkOutcome` and the matching request number. Keep [ownership requests](controls/network.md) separate. Verify [feedback and notifications](#hud-003-verify-command-feedback-and-notifications) through the page.
  - [x] Validate sender, scope and grant revision in the host. Reject raw trusted operations from the player. Demonstrate that opening another tab or a menu never adds ticks or pauses the company clock.
  - Evidence — `1fa685c` · The [installed host](../examples/connected/serve.mjs) ran two regular game tabs on Linux with software WebGL. [The browser test](../v2/tests/embedded-3d.mjs) dropped a POST reply, retried the same request, observed one price change and passed handoff and release. The loopback demo uses in-memory storage. Production deployments supply authentication and durable storage.
  - Evidence — `ece6958` · [Host tests](../tools/network/test-connected.mjs) passed. Joining, pressing a control, receiving a refusal and polling did not step the simulation. A three-second late wake advanced only the next 30 ticks. Crossed grants, raw station commands and expired retries were rejected.
  - Evidence — The [installed-page test](../v2/tests/embedded-3d.mjs) also passed against the extracted `ece6958` host. Only the observer received its refusal in local history. The dropped response and retry returned the same request number and outcome. Control transferred with a menu open, then the new controller released it.
  - Evidence — `f0b0904` · [Node applications](CONNECTED_PLAY.md#try-the-installed-host) can attach their own Company to the loopback page, keep their scheduler and restore player retries alongside protocol adapters. [Two game tabs](../v2/tests/interop-3d.mjs) on Chromium and Firefox showed the DC and AC meters during both independent OCPP and OCPI exercises.
  - Evidence — 2026-12-21 · On `61242cf` a returning observer took 171 seconds to load on Mesa and lost a 120-second lease. The [installed page test](../tools/network/test-serve.mjs) caught the early join. The connector now waits for [engine readiness](CONNECTED_PLAY.md#page-integration) and skips closed tabs. The [browser check](../v2/tests/entry-3d.mjs) failed on the old page in Firefox. Chromium 149 and Firefox 151 passed with the updated launcher and host, including a failed download, retry, one join and control handoff. All 90 package tests passed on host `c832baff762225a3…`.

### NET-003 Verify two-tab control and recovery

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Run `cargo v2-check network::tests` and the [two-tab test](../v2/tests/network-3d.mjs) using the [verification steps](CONNECTED_PLAY.md#verification). Verify independent site selection, request, handoff, release and a read-only observer.
  - [x] Check malformed or stale frames, cursor gaps and disconnect mid-charge. Require a full resync and fresh grant, discard queued input and compare session identity, Wh and receipts after restore.
  - Evidence — `5186dca` · Ten `network::tests` and four `live::schedule_test` checks passed. [Client tests](../src/network/tests.rs) rejected malformed frames, gaps, stale grants and queued commands after disconnect. `sh tools/network/test-company.sh` also passed 22 mixed-traffic restores with 20 sessions.
  - Evidence — `KWT_GAME_DIST=target/kwt-game-web npm --prefix v2 run test:network` passed. Two Chromium tabs selected sites independently, requested, handed off and released control, restored the same charging attempt across UTC midnight, agreed on energy and closed with one receipt and one idle fee.
  - Evidence — `1fa685c` · The [two-tab test](../v2/tests/network-3d.mjs) passed in Chromium with software WebGL on Linux. It captured all six Manage panels in both roles and verified admission, limits, grant transfer, release, restoration across UTC midnight, energy, a single receipt, the idle fee and technician dispatch. The [installed page](../v2/tests/embedded-3d.mjs) also passed after the slow-frame fix. All 17 client network tests passed after Company extraction.

### NET-004 Complete connected charging operations

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Verify the server can refuse a fitted attempt without a sale, pause and resume one session, and reject an old Stop after replacement or restore.
  - [x] Admit the fitted visit from the controller and verify the observer cannot issue Admit or set the initial cap in the [two-tab scenario](../v2/tests/network-3d.mjs).
  - [x] Inspect equipment, driver, visit, energy and session on each site. Exercise Decline, suspend and resume a single session, then stop it once as controller.
  - [x] Verify one receipt, no duplicate authorization and no stale Stop affecting the next driver. Use the [operations inventory](controls/operations.md) to cover shortcuts and inspector actions.
  - [x] Bind individual breaker commands to the current installation and the station main to the current location. Test observer refusal, stale targets, restore, control transfer, service holds, new installations under an open main and a single interrupted sale.
  - Evidence — 2026-12-20 · [Server breaker tests](../crates/kwt-server/src/interface_tests.rs) and the [installed SDK](../tools/network/test-contract.mjs) verified independent handles, power recovery and a single OCPP boot on the same installation. Follow the [breaker controls](CONNECTED_PLAY.md#weather-and-power) and [host API](EMBEDDING.md#control-charger-power).
  - Evidence — [Server sessions](../crates/kwt-server/src/interface_tests.rs) and the [next-customer regression](../crates/kwt-server/tests/network/network_api.rs) passed. Both verify identities across restore.
  - Evidence — The [two-tab charging run](../v2/tests/charging-3d.mjs) passed on Chromium with Mesa. The controller declined a visit at the second site without a sale, admitted the first driver, paused, restored, resumed and stopped once. Both inspectors showed the driver, cabinet, attempt, session and meter. Brackets, Z, M and K sent no command. Retrying the old Stop left the next driver charging. A [server test](../crates/kwt-server/src/interface_tests.rs) also checks a pause across two other power limits and settlement while paused.

### NET-005 Verify prices and power against actual delivery

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Exercise [pricing modes](controls/station.md) and a tariff boundary. Reconcile displayed rates, metered intervals, receipt and ledger on both tabs. Check another site stays unchanged.
  - [x] Apply and change the operator limit. Confirm a 60 kW operator cap and 40 kW host cap deliver 40 kW. Clear the operator cap, retain 40 kW, then remove the host cap and see output rise above 60 kW.
  - [x] Reconcile Wh across those exact intervals, reverse the clearing order and test site import limits separately.
  - Evidence — [NET-003](#net-003-verify-two-tab-control-and-recovery) checked the cap sequence, a rejected price command, a site-specific idle rate and the resulting single fee after restore.
  - Evidence — [Pricing](../v2/tests/pricing-3d.mjs) passed in two Chromium tabs. Flat, time-of-use, cost-plus and surge pricing, the 09:00 split, host-first clearing, and a separate site import limit produced 4,589.722 Wh and a $2.32 receipt. Cash, inspector and business report agreed.
  - Evidence — The [handoff test](../v2/tests/network-3d.mjs) passed on Chromium with operator-first clearing. For each interval the meter agreed with confirmed kW × elapsed ticks / (3.6 × Hz) within 0.001 Wh. The second site stayed independent.

### NET-006 Complete fault response

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Test a remote reset with cooldown in the server and a single repair invoice across a Company restore.
  - [x] Inspect a fault on site two from both tabs. Verify that observer dispatch sends no command and controller dispatch creates one job that travels, resolves and clears the fault.
  - [x] Exercise both reboot paths in the UI. Verify pending, rejection, cooldown and resumed charging. Test a second dispatch against an already booked job.
  - [x] Rejoin during repair. Both tabs must show the same job, progress, cost and recovered state with one charge.
  - [x] Verify that a failed visit waits across a restore even with O&M Optimize. Use Send again to approve a return visit at the displayed labor estimate. Reject duplicates without buying parts again.
  - Evidence — 2026-12-21 · `532332b` · The [installed browser test](../v2/tests/service-3d.mjs) restored a failed $294.69 repair. Both inspectors showed $19.69 for return labor. The observer could not approve it. The controller approved the current revision once and the host rejected stale and duplicate approvals. After a second restore, one order resolved with exactly $19.69 in new charges.
  - Evidence — 2026-12-20 · Working tree based on `6affbba` · All 90 [Company tests](../crates/kwt-company/src/company/tests.rs) passed, including the failed visit. In the [native menu check](../src/ui/radial_menu/tests.rs), Send again issued one Dispatch for the controller and none for the observer. The prompt matched only the displayed site, charger and incident. `cargo v2-check -- network:: ui::radial_menu:: live::inspect:: live::host::orders::` passed 31 library and 19 game tests. The subsequent browser check below covers the revised approval command.
  - Evidence — The [reset test](../crates/kwt-server/src/interface_tests.rs) and [dispatch, coverage and invoice tests](../crates/kwt-company/src/company/tests.rs) passed.
  - Evidence — [Company tests](../crates/kwt-company/src/company/tests.rs) passed for two successive communication faults without a technician ticket, a saved cooldown, a late reboot after firmware failure and a restored $200.25 invoice.
  - Evidence — [Service and recovery](../v2/tests/reboots-3d.mjs) passed in two Chromium tabs. Both reboots recovered, an old revision and duplicate dispatch were rejected, and a new observer watched the remaining work after restore. One $201.04 invoice reached both inspectors and the ledger. Charging resumed.

### HUD-001 Verify the shared game HUD

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Use the regular game in both connected tabs. Switch stations independently, inspect equipment and hand off control with a menu open. Check that navigation sends no station command and shared time keeps running.
  - [x] Repeat the same route in solo, as controller and as observer on [equivalent lots](HUD_PARITY.md#compare-the-same-saved-station). Compare the hero, dock, inspector, menus, bell and back navigation using keyboard, pointer and touch.
  - [x] Verify the intended differences. Solo owns pause, speed and saves. Connected tabs show one network controller, keep their own selection and explain unavailable actions. Check a handoff while a control is pressed.
  - Evidence — Chromium 149 on Linux Mesa · The [installed HTTP walkthrough](../v2/tests/hud-3d.mjs) passed with Doc, the same AC cabinet at (6, 5) and the same 500 kVA transformer at (13, 1). Compared 12 captures of the dock, inspector, menu and bell at 1280 × 720 and 844 × 450. Connected tabs showed the network owner, retained local preferences and sent zero commands, including during the handoff. Game Wasm SHA-256 `34cadbcdb111c3bc0ce3724854a886f4e6da951cf4db06f21f94c6234c2bd536` · installed archive SHA-256 `476f7f4614525ee1b60ef5769dd8132a579cf9a7631e592c515d57db8463217e`.
  - Evidence — [NET-003](#net-003-verify-two-tab-control-and-recovery) exercised both roles in Chromium. The [station input test](../src/ui/station_input.rs) rejects stale clicks after a grant or equipment change.
  - Evidence — `586f4dd` · Chromium 149 on Linux Mesa passed the [First Street walkthrough](../v2/tests/hud-3d.mjs) on the installed HTTP host. One 11.5 kW cabinet at (6, 5), no arrivals, sunny midnight. The saved solo and controller views used 1280 × 720 and the touch observer used 844 × 450. Each visited the hero, inspector, Manage, Reports, bell, ledger, Controls and settings. Only solo could save or change speed. Shared time advanced behind the menu. Holding the price button through handoff submitted no edit. The first captures used Doc in solo and Mallard in the network, with an extra transformer on the network. Keep [3D-002](#3d-002-verify-rendering-and-interaction) separate.

### HUD-002 Verify Manage station

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Open Garage, Operations, Reports, Power controls, Running costs and Pricing in both tabs. Follow a Garage unit into the usual inspector and a fault in Operations to the correct station.
  - [x] Test shared bounds and cycling for all 18 [strategy controls](../crates/kwt-company/src/resources/strategy/controls.rs).
  - [x] Verify both modes lock the idle fee at charge completion, bill only the remaining plugged-in time and post once on unplug.
  - [x] Exercise each setting through the HUD in solo and connected play, including locked, mode-specific and out-of-range choices. Check that observers can inspect without changing the company and that another station stays unchanged.
  - [x] Reconcile [prices, power and running costs](controls/station.md) with actual delivery, storage, exports, ad income, maintenance and warranty. Match Reports and the ledger after restore. Reuse NET-004 through NET-006 for visits, limits and technician work.
  - [x] Use the saved solo lot to edit all 18 settings, including all four pricing modes, five storage modes, three solar policies, maintenance at its lower bound and the three paid warranty tiers.
  - [x] Lock parts coverage and the labor rate together at booking. Verify adding or canceling coverage after approval, including across a restart.
  - [x] Measure the battery response in each mode and separate solar stored, curtailed and exported.
  - Evidence — 2026-12-20 · Both [Manage cases](../v2/tests/manage-3d.mjs) passed in Chromium. With a host restart on either side of midnight, both tabs showed the same $959,998.71 cash balance and a balanced ledger. The first day closed at −$40,000 for upgrades. The next day posted $1.25 of maintenance and $0.04 of warranty once across two stations.
  - Evidence — The [dispatch test](../crates/kwt-engine/tests/simulation/station_energy.rs) held a 95 kW load to a 70 kW peak target and paced 40 kWh over nine remaining peak hours. At 50 kW solar and 5 kW load the meter exported 0, 15 and 45 kW for Never, Excess Only and Max Export. The reserve stayed intact. The [company checks](../crates/kwt-company/src/company/tests.rs) also passed export billing, ad income, idle charges and quoted labor rates.
  - Evidence — The [coverage test](../crates/kwt-company/src/company/tests.rs) compared charges with and without a restart. Six seconds of travel and work at $150/hour plus a $200 part cost $200.25 without coverage, $0.25 under Standard and $0.05 under Premium. The job kept its terms even when the player changed the warranty.
  - Evidence — Chromium 149 · [Manage](../v2/tests/manage-3d.mjs) verified all 18 settings through the real controls, including the four pricing modes, three solar policies, five storage modes, access locks and lower bounds. The observer saw each setting and sent no changes. Both stations retained their distinct settings through a host restart. [Prices and limits](../v2/tests/pricing-3d.mjs) and [reboots and service](../v2/tests/reboots-3d.mjs) also passed on the installed HTTP host.
  - Evidence — The [Manage walkthrough](../v2/tests/manage-3d.mjs) passed the saved First Street case in Chromium 149 on Linux Mesa at 1280 × 850. One AC charger showed the quoted $40, $65 and $130 monthly premiums. Locked power and below-minimum maintenance edits made no change.
  - Evidence — The [two-tab test](../v2/tests/network-3d.mjs) covered all six entries, a price change, an upgrade, the idle fee and one cross-site dispatch. The [solo billing test](../src/systems/driver.rs) charged $1.13 for 90 seconds at $0.75/min. [Company tests](../crates/kwt-company/src/company/tests.rs) cover idle fees, ads and repair invoices across restore.

### HUD-003 Verify command feedback and notifications

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Show applied, pending and rejected results in the requesting tab. Keep a rejection private, ignore a duplicate reply and wait for the actual charging or repair event before announcing completion.
  - [x] Test late replies, handoff and resync in Rust. Count detected incidents once between frames, keep unread state per tab and fill a late joiner's history without replaying cards.
  - [x] In two browser tabs, deliver replies before and after observations. Disconnect or hand off during a pending command. Ensure an old reply cannot confirm work on a new visit, repair or grant.
  - [x] Dismiss a card in one tab, resync both tabs and verify independent read state and site visibility. Follow [notification shortcuts](controls/notifications.md) after a site change, refit or expired power offer. Prevent stale writes and duplicate cards.
  - [x] Repeat a full resync after dismissing a single card, then transfer control before delivering the admission response.
  - [x] Keep earlier repair receipts in history when a later incident is already being serviced. Verify storage and reservation state through a host restart.
  - [x] Show a private rejection if a new fault and the reason the previous reboot was refused arrive in the same poll. Drop earlier approvals, pending completions and duplicate results.
  - [x] Check refusal, success, pending, duplicate and stale responses against a single replacement tick in Rust.
  - Evidence — 2026-12-20 · Chromium 149 and Firefox 151 passed the [reboot scenario](../v2/tests/reboots-3d.mjs) with the `d9e6901` fix and the installed host. Only the controller saw “fault changed” when the replacement arrived at tick 1440. Both tabs saw the hard reboot and the returning observer saw a single $201.04 invoice. The sedan resumed charging. Retrying the dispatch produced no second charge.
  - Evidence — The [reboot regression](../src/network/tests.rs) passed. The old target accepts only one host refusal at the tick that replaced it. It cannot report success, enter pending work or display an older refusal. All 28 network, feedback and notification tests passed together.
  - Evidence — 2026-12-20 · [Installed page](../examples/connected/connect.js) on Linux Mesa with Chromium 149. Receipts follow the original charger, visit, fault and authority grant. [Shared activity](CONNECTED_PLAY.md#feedback-and-activity) preserves completed work through subsequent visits. The [network tests](../src/network/company_tests.rs) and inventory passed with 21 network cases and 1,186 source bindings.
  - Evidence — Both roles followed Review visit after removing the other charger moved the waiting driver from outlet 1 to 0. The [shortcut tests](../v2/tests/stale-3d.mjs) also held a grid export request across a local billing rollover. Neither its refusal nor the retry after restore changed the export policy. The [network tests](../src/network/tests.rs) check that replacing the cabinet or its reported fault retires the link.
  - Evidence — [Feedback](../v2/tests/feedback-3d.mjs) and [charging](../v2/tests/charging-3d.mjs) passed in Chromium. With the same grant and charger, the second driver remained at Awaiting admission after the delayed first approval. Both tabs recorded one earlier session. Replaying the old 22 kW session ceiling and clearing it were both refused.
  - Evidence — Chromium 149 passed the [installed two-tab checks](../v2/tests/stale-3d.mjs). A delayed dispatch reply left the second repair on site. The two invoices debited $201.04 and $200.83 exactly once. The same game showed one host failure, retry and recovery, then kept the reasons for three ended reservations across resync. A stale extension could neither extend nor recreate a hold.
  - Evidence — [Two-tab notifications](../v2/tests/feedback-3d.mjs) passed this case in Chromium 149 on the installed HTTP host. The original driver charged once. Neither player saw a confirmation from the previous grant. The second visit opened at #41 from its own card while the other tab stayed at #24. The [charging controls](../v2/tests/charging-3d.mjs) also passed a late Stop and an occupied replacement attempt.
  - Evidence — [Client tests](../src/network/tests.rs) and [Company tests](../crates/kwt-company/src/company/tests.rs) cover correlation, late admission, activity recovery and expired offers. [NET-003](#net-003-verify-two-tab-control-and-recovery) checked independent unread counts, a private price refusal and pending admission and dispatch. Follow the [feedback contract](CONNECTED_PLAY.md#feedback-and-activity) for the embedding page.

### HUD-004 Account for every control

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Check that the inventory accounts for all registered controls and bindings.
  - [x] Mark each [inventory](controls/README.md) entry required for v2.0, intentionally solo-only or deferred with a task ID. Keep scope separate from access and implementation status. Preserve host and internal boundaries.
  - [x] Link each required behavior to a passing test or recorded walkthrough for the applicable roles. Include readings, automatic outcomes, shortcuts and aliases. Review every Partial, Gap and Local risk entry and close gaps in required behavior.
  - [x] Hide unsupported actions or disable them with a reason across buttons, keys, touch and notices. Verify that none can mutate a local copy or show false success. Keep Garage access, inspection and technician dispatch in scope.
  - [x] Verify stuck-connector assistance from a connected tab. Check the same visit in another tab, observer refusal, competing responders, handoff and restore. Require one release and no duplicate bill.
  - [x] Test the connected and solo catalogs. Refuse direct connected commands for site security, cable protection, Cyber Firewall and Agentic SOC before a debit, refund or refit.
  - [x] Exercise each offered construction tool and upgrade on a compatible lot. Check prerequisites, charge, restore, stale retries and resale where applicable.
  - [x] Retry a lost purchase reply through a handoff and restore. Preserve the new charger and one debit. Reject an old sale on the same pad.
  - [x] Check that a drag advances through its own confirmed installations. Skip repeated cells and revalidate each edit after a refusal. Stop on a different refit, site, tool or grant.
  - [x] Walk, run and steer in Hero view. Check a neutral hold, different snapshot intervals, loss of control and restore during a stride.
  - [x] Verify delivery-based ad income, UTC carbon credits on an open visit, marketing demand and the four-hour Demand Blitz countdown through recovery.
  - [x] Check Low and High patience drivers together. For each amenity, verify that waiting costs, hourly expenses and removal match the advertised effect. Compare RF booster coverage with its preview.
  - [x] Buy solar and storage. Verify curtailment, charging from excess solar, export revenue and the energy balance. Retain charge across a refit and restore.
  - [x] Verify sustained overload trips the affected property, reports one fire, preserves damage and costs through restore and requires replacement to reconnect power.
  - [x] Verify all advertised benefits from the HUD and the matching cash and equipment in another tab. Include a lost HTTP response, touch placement and a stale purchase after changing stations.
  - [x] Miss a [cart drop](controls/hero.md), park at a charger, restore, repair and return to the locker. Require one kit and one charge.
  - [x] Verify [ground solar and charger canopies](controls/building.md) under all five engine weather conditions and at night. Restore one tick before a forecast change. Match production to local daylight on the next tick.
  - [x] Keep [grid import](controls/operations.md) limits independent of charging density and cabinet ceilings. Clear and expire utility and operator limits in both orders through a restore.
  - [x] Compare weather, solar generation, battery charge and export in both tabs across a restart and a site switch.
  - [x] Store engine weather directly in [solo saves](../src/save/tests/recovery.rs) and [station checkpoints](../crates/kwt-engine/tests/simulation/headless.rs). Require the current formats and reject missing weather. Keep the saved forecast through a restart.
  - [x] Hand off a grid limit and verify actual kW, expiry and the observer's controls.
  - [x] Read each posting, running cash and balanced account totals in the installed game after a lost reply, handoff and host restore. Keep the selected ledger tab and dismissal local.
  - [x] Count unserved departures across sites. Keep the lifetime count and credit the correct reporting day through a restart.
  - [x] Check held keys and a right drag through a real control transfer. Recheck conflicting responses to a stuck driver through the installed host.
  - [x] Compare cabinet energy to the physical meter during an open visit, after midnight and on settlement. Preserve the split and lifetime total through a restore.
  - [x] Reconcile a metered sale and the utility day across Energy, Reports, the cabinet and both journals. Test event expiry and restored solar and storage readings.
  - Evidence — 2026-12-20 · The [late sale](../v2/tests/readings-3d.mjs) on `0311bc2` assumed every sedan could draw 138 kW until close. The default sedan tapered to 89.32 kW and delivered only 1.69 of 2 kWh by midnight. With a BYD K9 that accepts full power, both Chromium and Firefox on `32801ba` verified 1,553 Wh imported and 1,429 Wh delivered after one minute, one $0.92 sale before close, the $3.96 utility bill and both balanced journals after restart.
  - [x] Use Manage → Garage and the inspector to compare leads and inlets in Plug & pinout, then check playback and individual contacts in Fit test. Keep wear samples local and connected time running.
  - [x] Price, install and revisit all 18 construction tools and five connected upgrades in the two-player HUD.
  - [x] Verify the H shortcut, observer refusal, parts, guard, recall and technician quote for each physical cabinet.
  - [x] Reconcile the host’s fleet retainer, miss penalty and sale on the correct reporting day.
  - [x] Protect the [evidence index](HUD_EVIDENCE.md) against missed, duplicate and stale rows and missing test links.
  - [x] Exercise Shift+H, guard, recall and the R restock shortcut on two different cabinets.
  - [x] Keep the diagnosis in the inspector text when the operator must bring or restock the parts cart.
  - [x] Render the fault and cart instructions together in the native charger inspector.
  - Evidence — 2026-12-20 · All 357 required controls are mapped in the [index](HUD_EVIDENCE.md). The inventory check passed and all 95 required writes were routed. In [two live Firefox tabs](../v2/tests/reboots-3d.mjs), both 1600 × 900 captures showed “Ground Fault” and “Bring cart” on the same panel. The controller could send Mallard or dispatch the technician. Both actions were disabled for the observer.
  - Evidence — The [inventory test](../tests/inventory/control_inventory.rs) counted 591 controls and outcomes, 1,201 source bindings and 357 required controls after the two-tab change. Seven [inspector tests](../v2/live/inspect.rs) passed, including compact labels, Ground Fault with Bring cart and Cable Damage with the missing part.
  - Evidence — `135e3f4699203117…` with installed host `df7b931ecfeab2d7…` · The [repair scenario](../v2/tests/repairs-3d.mjs) passed in Chromium 149 in 392 seconds. Shift+H submitted nothing. The first repair changed only lead A and charged $350 once after a restart. A viewer could neither order nor restock. H recalled the second guard. R replenished the cart and did nothing when it was full.
  - Evidence — The [shared HUD](../v2/tests/hud-3d.mjs) isolates saves and controls. [Entry](../v2/tests/entry-3d.mjs) tests camera, debug and classic-view keys without changing shared state. [Garage](../v2/tests/inspection-3d.mjs) preserves connected inspection, [dispatch](../v2/tests/reboots-3d.mjs) and [field work](../v2/tests/field-3d.mjs) through Manage while J remains solo. [Notice actions](../src/ui/toast/feed.rs) can open review without editing a connected copy.
  - Evidence — Chromium 149 passed [every setting](../v2/tests/manage-3d.mjs) from the saved solo lot and the installed two-tab host, including the two larger upgrade purchases, active fields, help, lock reasons, handoff-safe denials, debits and the closing journal. [Placement](../v2/tests/placement-3d.mjs), [hardware](../v2/tests/catalog-3d.mjs) and [remaining upgrades](../v2/tests/upgrades-3d.mjs) cover the other offers. [Retry through handoff](../crates/kwt-company/src/player/tests.rs) preserved one debit and refused a stale sale.
  - Evidence — The [inventory check](../tests/inventory/control_inventory.rs) passed for the full catalog with every required write routed. Five deliberate errors in a temporary copy failed as expected, including a required row marked Partial. The [installed camera checks](../v2/tests/entry-3d.mjs) passed in Chromium, and 45 client, notice and advice checks passed, including hidden and hovered card timing and local mute.
  - Evidence — A [company regression](../crates/kwt-company/src/company/tests.rs) reproduced the $10 retainer landing one tick late. The [server](../crates/kwt-server/src/contracts.rs) settles after the last visit and before the midnight checkpoint. Both results passed after restoring mid-visit and at close. A completed visit yielded $0.25 charging, $0.02 idle and $0.15 carbon in addition to the retainer. An authorization timeout cost $40 once. Player offers remain in NET-008.
  - Evidence — [Repair rates and dispatch](../v2/tests/repairs-3d.mjs) passed on the installed HTTP host in Chromium. A $350 lead replacement used one part across a restart. A fresh observer saw $300/h at the repaired cabinet and $225/h with a guard at its neighbor. The two invoices were $200.50 and $200.19. The second charged no additional travel.
  - Evidence — The [catalog checks](../v2/tests/catalog-3d.mjs) verified six charger models, options and wiring, a sale and replacement on the same pad, four transformer ratings, generation, storage, amenities and radio. The [upgrade checks](../v2/tests/upgrades-3d.mjs) compared prerequisite locks, 75°C protection and 100%, 110% and 220% demand through a restart and rejoin. Chromium 149, installed HTTP host.
  - Evidence — The [installed inspection tests](../v2/tests/inspection-3d.mjs) passed in Chromium 149. The solo bench paused and restored normal speed. Both connected roles stayed live, one viewed lead B while the other wore a sample to 100%, and neither changed the installed leads or cash through restart.
  - Evidence — Chromium 149 passed [readings](../v2/tests/readings-3d.mjs), [event expiry](../v2/tests/stale-3d.mjs) and [solar output](../v2/tests/grid-3d.mjs). Both tabs posted $3.70 for demand, $0.26 for electricity and $0.50 for maintenance against $1.22 of prior-day income. Today reset to zero, lifetime stayed at 2.0 kWh and both ledgers balanced at $999,996.76 cash.
  - Evidence — The [company boundary test](../crates/kwt-company/src/company/tests.rs), [engine rollover](../crates/kwt-engine/tests/simulation/headless.rs) and [two-midnight test](../crates/kwt-engine/src/period.rs) passed. Snapshots include open delivery. A 10 kWh lifetime meter with 5 kWh carried into a final 8 kWh sale showed 3 kWh for the new day.
  - Evidence — The [installed service tests](../v2/tests/service-3d.mjs) passed in Chromium 149. Steering stopped after handoff and restore. The observer could Watch, took control, dispatched once and saw the same release. Competing hero work and a duplicate dispatch were rejected. The [installed grid tests](../v2/tests/grid-3d.mjs) also passed the solar forecast and grid ceiling checks across restore and handoff.
  - Evidence — `unserved_exits_count_once_across_sites_midnight_and_restore` passed in the [company tests](../crates/kwt-company/src/company/tests.rs). A first-site-only view reported the second station’s unanswered visit once after physical exit. It remained on the May 2 record after restore and May 3 started at zero.
  - Evidence — `586f4dd` · [Installed power and ledger](../v2/tests/installed-power-3d.mjs) passed in Chromium 149 on Linux Mesa. Both tabs showed a single $0.03 charge on May 2 and $1,000,000.03 in cash. The observer kept the journal open while the controller inspected balances.
  - Evidence — [Inventory check](../tests/inventory/control_inventory.rs) prints totals by scope and status and names the outstanding controls with `cargo test --locked --test control_inventory -- --nocapture`. A routed command still needs the applicable [acceptance checks](HUD_PARITY.md#acceptance-scenarios).
  - Evidence — [Service test](../v2/tests/service-3d.mjs) in Chromium with a Wasm company. The observer used Watch, took control and dispatched for the same trapped visit. A conflicting hero request and duplicate dispatch were refused. A mid-repair restore produced one release, one $1.04 invoice and a separate idle fee.
  - Evidence — [Company tests](../crates/kwt-company/src/company/tests.rs) exercise all 18 connected construction tools, seven upgrades, economic effects, fire recovery, the free release and late Stop. [Client tests](../src/network/tests.rs) check the starter lot’s outage and notice after rejoin. [Catalog tests](../src/ui/sidebar/mod.rs) keep radio and maintenance available in connected play.
  - Evidence — [Player session tests](../crates/kwt-company/src/player/tests.rs) replay the original purchase receipt after restore. [Station input tests](../src/ui/station_input.rs) check delayed and repeated replies, an occupied cell, competing changes and cancellation.
  - Evidence — The [drag test](../v2/tests/placement-3d.mjs) sold two cabinets in one gesture in Chromium and ignored a repeated cell. [Hero view](../v2/tests/field-3d.mjs) passed in Chromium and Firefox. In Chromium a missed cart drop issued no order, the field repair consumed one kit and $200, and restocking preserved the balance.
  - Evidence — The [engine forecast test](../crates/kwt-engine/src/weather.rs) compares 50 weather changes across restore. The [company tests](../crates/kwt-company/src/company/tests.rs) check a 25 kW array and a 6 kW canopy at noon and midnight, rain’s effect on demand, heatwave charging and independent limits at the meter and cabinet. A one-hour offset change kept the same forecast while the array produced 7.5 kW at 15:00 and 3.75 kW at 16:00.
  - Evidence — Earlier Linux Mesa run · game Wasm SHA-256 `5d38d3ba8f10029bd5cbd369d80082036dfe7e27f07694fed86271a0a8c4a9a7` · installed host archive SHA-256 `1f7c73a5ab13d594825be259445089597a73aa3523e102c4b1ccbf7197d231c7`. The [solar case](../v2/tests/grid-3d.mjs) passed in Chromium 149 and Firefox 151. Both tabs showed the forecast change after restore. At 16:00 cloud cover reduced export from about 6.25 to 3.75 kW. The other station stayed sunny.
  - Evidence — Eight Chromium save checks passed. [Continue](../tests/e2e/specs/early-launch.spec.ts) opened `KWT4` and stayed hidden for `KWT3`. [Reload](../tests/e2e/specs/gameplay-flow.spec.ts) preserved a purchase and its backup, settled a resumed repair once and required confirmation to replace two damaged copies. Native tests verified the exact temperature, two forecast periods and campaign news after restart.
  - Evidence — The [grid tests](../v2/tests/grid-3d.mjs) in Chromium kept the utility’s 45 kW cap across a restore, handoff and operator reset. Both tabs showed 150 kW after expiry and 25 kW after the new controller applied a preset. Only the controller could edit the limit. Across the 09:00 tariff boundary both inspectors, the ledger and the OCPI receipt agreed on $2.32.
  - Evidence — `sh tools/network/test-package.sh` passed offline. The [installed SDK check](../tools/network/test-contract.mjs) verified the forecast at the period boundary and rejected a negative operator limit without changing either ceiling. The [native utility tests](https://github.com/kwtycoon/kilowatt-tycoon/blob/95ddb08/tools/network/test_network.py) verified cancellation and preserved an operator-only limit.
  - Evidence — Interface 6 · Company checkpoint 3 · station checkpoint 4 · game Wasm SHA-256 `99be0060faa4016dcac65e7af7f2c2ebfb288375962b7c50ff299b4daf792654` · host archive SHA-256 `822d230e34b4cc7f1a88a024973c2535fbffde3e16aa8fb792b9f860d31d188b`. All 53 offline package tests passed. Chromium 149 on Linux Mesa repeated the [two-tab solar and grid handoff checks](../v2/tests/grid-3d.mjs) across restore.
  - Evidence — 2026-12-20 · Linux Mesa · The [management scenario](../v2/live/management_test.rs) passed with all nine screenshots. At 1600 × 900 the service view showed “Ground Fault” and “Bring cart” above the technician controls. The final ledger balanced.

### NET-007 Audit connected controls and verify the packaged host

- [x] **Done** · Codex · `v2` · 2026-12-20 · Needs NET-002, NET-003, NET-004, NET-005, NET-006, HUD-001, HUD-002, HUD-003, HUD-004
  - [x] Run the existing two-tab scenario with the installed package in place of the test guest.
  - [x] Use the installed HTTP host for admission, pause, handoff, resume, charger and main breakers. Lose the charger breaker reply, restore the host and retry. Check for one receipt and uninterrupted service at the other site.
  - [x] Verify the installed archive offline and confirm browser coverage and branch job count.
  - [x] Transfer control while a viewer is holding a price button. Reject the original press and preserve the saved solo company.
  - [x] Automate the installed package run through the NET-002 embedding page. Verify two tabs and a lost response in Chromium and Firefox.
  - [x] Pass the saved solo and installed controller and observer [Manage scenarios](../v2/tests/manage-3d.mjs) in both browsers.
  - [x] Finish NET-004 through NET-006 and the connected HUD scenarios in both browsers. Check the results against the [required controls](#hud-004-account-for-every-control).
  - [x] Preserve the tab on a single timed-out observation. Rejoin on a refusal or a second timeout.
  - Evidence — 2026-12-20 · On the [installed game and host](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50675472666/artifacts/17386701417) from `32801ba`, Chromium 149 and Firefox 151 each passed [breaker recovery](../v2/tests/installed-power-3d.mjs), [midnight billing](../v2/tests/readings-3d.mjs) and [stuck connector handoff](../v2/tests/service-3d.mjs). The [shared test vehicle](../v2/tests/company-page.mjs) sustains cabinet power for short top-ups. The journal still requires exactly three cents for the interrupted sale.
  - Evidence — 2026-12-20 · The [installed game results](evidence/hud-review.md#installed-game-coverage) record 32 passes in each browser. The initial runs covered 53 of 64. Focused reruns covered the other 11 across successive local builds. Repeat the full suite on one frozen candidate for CI-002.
  - Evidence — On the [First Street pair](evidence/hud-review.md), Chromium 149 passed with two mouse inputs. Firefox 151 routed both mouse presses to the capturing canvas. The [handoff test](../v2/tests/hud-3d.mjs) now uses touch on the granting tab. After the change, Chromium passed in 683 seconds and Firefox in 940 seconds. There were no price changes, host commands or save changes. Seeding the [saved company](../v2/tests/installed-company.mjs) on the first navigation also avoids cancelling the welcome page’s protocol download.
  - Evidence — 2026-12-20 · The offline [package check](../tools/network/test-package.sh) passed 58 tests plus standalone host scenarios. All eight [runner checks](../tools/network/test_check_game.py) passed, including discovery of installed-page cases, the six branch jobs and release verification before the browser starts. All five [HUD report tests](../v2/tests/hud-report.test.mjs) passed.
  - Evidence — `7d3d2df` · Chromium 149 passed the [two-tab recovery scenario](../v2/tests/installed-power-3d.mjs) on the installed host. Both tabs saw the interrupted sale once. Cycling the main preserved the open charger breaker. The [pricing and power tests](../v2/tests/pricing-3d.mjs) passed in Chromium and the [charging controls](../v2/tests/charging-3d.mjs) passed in Firefox.
  - Evidence — A second local run of [the same browser assertions](../v2/tests/network-3d.mjs) passed against the offline-installed archive from [REL-001](#rel-001-check-the-existing-web-package-manifest). Only the fixture loader changed in memory. Each guest used a fresh `initSync` instance of the installed Wasm and its `GameCompany` export. Keep this distinction when adding the repeatable packaged test and the embedding page.
  - Evidence — [Offline package loading](../v2/tests/installed-host.mjs) is now part of the [browser runner](CONNECTED_PLAY.md#verification). Chromium completed the full host-driven test with 12 Manage captures. The example page also runs a smaller clock-driven test in both browsers.
  - Evidence — Firefox reported a timed-out poll after 31.97 seconds as the second scene loaded. The [installed transport regression](../tools/network/test-serve.mjs) reproduced the disconnect on the old package. On host `476e59489e9a18d9…` all 66 offline tests passed. A separate loopback test with the installed [page script](../examples/connected/connect.js) and a real Wasm host delayed one observation beyond 30 seconds. Chromium 149 and Firefox 151 retried with the same session and cursor, rejoined on HTTP 400 and rejoined after two timeouts. Only the page bindings were simulated. These transport checks are separate from the 64 game cases.

## M4 3D verification

Use the [architecture test guide](ARCHITECTURE.md#small-verification-loops), [native scenarios](../v2/README.md#verification-and-footage) and [browser tests](../tests/e2e/). Link each applicable control to an automated case or a recorded manual result. Inventory coverage alone cannot establish gameplay correctness.

### 3D-001 Make 3D the default and retain classic mode

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Confirm `cargo v2` selects the live 3D renderer and the browser’s default Play route enters a 3D company.
  - [x] Launch the [default desktop build](../Cargo.toml) in 3D with `cargo run --locked`. Use [classic mode](../README.md) with `cargo run --locked -- --2d`. The [argument tests](../src/main.rs) in `d66e4c4` also cover screenshot mode and connected play.
  - [x] Start with `?view=2d#play` and load a current company. In a separate new company, build a charger, use the camera menu to switch to 2D and back, check the balance and open for charging.
  - [x] Test explicit classic desktop launch and F6 in both directions. Preserve the company, camera usability, active visits and work orders without extra simulation steps.
  - Evidence — Linux x86_64 with Vulkan software rendering · `d66e4c4` · `--verify-3d --verify-logs-only` passed placement, picking, F6 in both directions, storage, billing and journal settlement. The first 1.5 kWh sale earned $0.72. After a slow GPU caused day end on map six, `02880e9` captured all eight maps at 1600 × 900 via `--2d --screenshot`. [Captures now go to the build directory](levels/AUTHORING.md#screenshot-mode).
  - Evidence — The [native alias](../.cargo/config.toml) supplies `--features v2` and `--3d`. The [browser station picker](../tests/e2e/specs/gameplay-flow.spec.ts) asserts 3D after starting, renting, reloading and visiting properties.
  - Billing recheck — The [rescue replay](../v2/live/rescue_test.rs) on `61242cf` expected a $147.21 idle charge for waiting on a stuck latch. [Current billing](../crates/kwt-engine/src/charger/idle.rs) waives that fee. The corrected Linux Mesa replay passed all 1,770 frames on native binary `73d0c2cefd0ea237…` built from `6fddfbb` with the rescue check in `e706cb7`. The technician released the driver. One $19.20 energy sale posted, with no idle or parts charge. The ledger balanced. The normal idle billing tests also passed.

### 3D-002 Verify rendering and interaction

- [ ] **Open** · Unassigned
  - [x] Check the distant ground and road ends from high station views on all eight maps.
  - Evidence — Chromium 149, release WebAssembly. Compared four 1440 × 810 views per site and two 1600 × 900 night views on a saved First Street lot. First Street loads its parks and four sides of apartments after the shops. [Ground coverage](../v2/live/terrain/streets/outskirts.rs) and [Frostpeak approach](../v2/live/terrain/frostpeak/plaza.rs) tests check clearance around roads, water and the playable lot. The Dirtworks quarry already enclosed its lot. `cargo test --locked --features v2 --bin kilowatt_tycoon` passed 459 tests with one ignored. The separate native `sites` tour stopped at Scooter Alley on both unchanged `1ca4d85` and the scenery build. Visit-4-0 started charging at 0.9 kW and then entered `DepartingAngry`.
  - [x] Give Focus, Meter and Cable a dedicated row. Limit connector inspection to Plug & pinout and Fit test. Verify desktop and landscape touch controls, live readings and local-only changes.
  - Evidence — [Installed inspection](../v2/tests/inspection-3d.mjs) on `3f79587` passed in Chromium 149 and Firefox 151. At 844 × 390, Focus, Meter and Cable fit on one line and responded to touch. Both AC inlet choices worked. Solo restored the original speed and cash. At 1600 × 900 the two connected players inspected different leads. One scrubbed the fit test and selected a contact while the observer previewed wear. Neither paused the company or submitted a command. The station retained its leads and cash after restart.
  - Evidence — Native Linux Mesa, build `9b3d3dfa8f66d303…`. The [management check](../v2/live/management_test.rs) verified charger navigation, cable purchase and refund, dispatch, meter readings and a clean process exit. The close-up showed 138 kW on both the cabinet and the charger panel. Meter and Cable each changed to Back in their own view.
  - [x] Make all repair actions reachable from the edge of the larger charger panel at 844 × 390. Keep active visits visible when a charger develops a fault.
  - Evidence — 2026-12-20 · With cable A damaged at Express, `4b61867` placed Dispatch below the panel at y=376 and ignored a swipe at x=829. The [installed game on `3f79587`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50684937981/artifacts/17390291269) put Dispatch at y=337. The [connected repair test](../v2/tests/repairs-3d.mjs) resized the open panel to 844 × 390. Chromium 149 scrolled from the right edge by touch and Firefox 151 by wheel. In both browsers the player opened and closed Usage history without sending an order, returned to desktop and paid once after a restart. The [scroll regression](../src/states/mod.rs) checks the scaled edge at 2×. The [charger test](../v2/live/inspect.rs) keeps the visit visible with a driver assigned.
  - [x] Keep the parts cart out of the detail shot. Check all three operators and confirm the cart returns after the shot.
  - Evidence — 2026-12-20 · The [entrance tour](../v2/live/host_test.rs) on Linux Mesa reproduced the obstruction on build `164d3bdc413402ee…`. The fixed build `c4ff0fee493f28e2…` exited normally. Comparing 64 pairs of 1600 × 900 captures across all eight sites confirmed that the eight close-ups show Mallard’s briefcase, Doc’s glove or Ant’s connector. The tour checks that the cart returns when the shot ends. All 27 focused operator, cart and camera tests passed.
  - [x] Correct [semitrailer tracking](../v2/live/bends/freight.rs) through the entrance turn and verify both game speeds.
    - Evidence — macOS arm64 · 2026-12-20 · `e6a14e0` with local steering changes. Five trailer tests passed, including both turn directions, adjacent corners, a reservation gap, reverse motion, kerb clearance and docking. In the Central Fleet Plaza replay the peak lateral step at the trailer axle fell from 510 mm to about 2 mm. The tractor and trailer stayed below 35° of articulation.
    - `cargo test --locked --features v2 --bin kilowatt_tycoon` passed 444 tests. The longer 30/60 fps cable test passed separately. The release WebAssembly check passed. `v2/tools/verify-live.sh --logs-only sites fleet fleet-fast` covered eight layouts, 102 bays and 21 paid visits, including a semi at Central Fleet Plaza. All 33 fleet visits settled at each speed with no missed windows. Bevy logged stale entity warnings during the site tour. The first site produced the same 12 warnings on unmodified `e6a14e0`.
  - [ ] Recheck the affected tablet at default quality, including the picker, First Street, Bay 04 and the HUD. Record the device and browser and confirm that the grid no longer flashes.
  - [x] Put Show hints and Hide hints beside the Garage repair actions. Keep G and check the control on desktop and touch during a job.
  - Evidence — 2026-12-20 · `0311bc2` · The [service shift test](../tests/e2e/specs/gameplay-flow.spec.ts) passed at 1440 × 900 and 844 × 390 in Chromium. The quote places Show hints beside Back to station. During a repair the toggle sits above the actions. One tap each showed and hid the hint on an emulated phone. G restored manual play on desktop. The [native Garage check](../v2/live/garage_test.rs) also covers the narrow work card. Mobile web still asks players to rotate to landscape.
  - [x] Make the actions in Garage and the charger panel identifiable before hover. Check action, disabled and read-only states on desktop and touch.
  - Evidence — 2026-12-20 · The [control tests](../v2/live/control.rs) checked visible edges, press feedback and disabled states on hover and touch. The [native management run](../v2/live/management_test.rs) verified focus, cable purchase and refund, remote actions, dispatch and meter readings. The [service shift](../tests/e2e/specs/gameplay-flow.spec.ts) showed the quote and parts pages at both landscape sizes.
  - [x] Match the installed lead count, plug standard and contact layout on the 3D cabinet, in service and in the inspector. Flag cut, missing and worn leads by letter and severity.
  - Regression check — At 1600 × 900 the percent sign in “Replace soon · 98%” touched the first button’s edge beside a worn-out second lead. The [inspector](../v2/live/inspect.rs) gives the two buttons the full panel width. The [native service replay](../v2/live/service_test.rs) checks that both rendered labels fit inside their buttons after unplugging.
  - Evidence — `0311bc2` · In Chromium, both [inspection cases](../v2/tests/inspection-3d.mjs) and the [repair and quote case](../v2/tests/repairs-3d.mjs) passed. The observer saw damage on A in red and a separate wear reading on B. The [3D lead tests](../v2/live/equipment/lead.rs) covered changes of plug and wear. [Status tests](../src/ui/connector_status.rs) checked cut and missing leads, unused slots and the 55% and 80% wear thresholds.
  - [x] Keep the connector type and price visible in Build and Garage. Put finish and swivel choices on a separate page. Verify desktop and touch, including returning without a purchase or dispatch.
  - Evidence — `0311bc2` · The [catalog check](../v2/tests/catalog-3d.mjs) installed all six models and checked the price and lead selection in both tabs. On desktop and an emulated phone, adding the guide changed the Garage quote from $350 to $435. Removing it restored $350. Returning from customization neither spent money nor hired a crew.
  - [x] Keep a toolbar click on its original target when the pointer moves onto the lot before the next frame. Make one purchase, finish the day and scroll the expanded report on an emulated tablet.
  - [x] Refresh the [public tour](../index.html) with four current station views, including Frostpeak, a three-operator slide, a larger Relion credit and a single default 3D launch.
    - Evidence — 2026-12-20 · macOS arm64 · `3f79587` with local changes. The [viewport tests](../tests/e2e/specs/mobile-viewport.spec.ts) verified the credit, all five stops and the return to First Street across six desktop, phone and tablet profiles. The control inventory passed.
    - Evidence — 2026-12-21 · The four [mobile jobs](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50694046447) on `1ca4d85` caught 3D portrait downloads in classic mode. The [view check](../tests/e2e/specs/mobile-viewport.spec.ts) covers both sets. All 18 splash checks and the iPad Air gameplay flow passed locally. All four mobile jobs passed on `f358145`. On the live site, `?view=2d` loaded the three classic portraits without 3D requests at 844 × 390 and 1180 × 820.
  - [x] Verify that the landing page, operator picker and saved company menus in 2D and 3D omit weekly challenges. Keep the calendar and scoring tests.
  - [x] Check walking and service access on every campaign map, including the two Canal Street crossings. Verify the branch, row and main breakers.
  - [x] Check that the Pricing plus and minus signs remain visible at desktop and compact widths in the connected game.
  - [x] Capture the [shared HUD](#hud-001-verify-the-shared-game-hud) in solo, controller and observer views at both desktop and compact sizes. Match the lot, equipment, hero, time, camera, scale and graphics settings. Include the dock, inspector, six Manage panels, notification history and command feedback.
  - [ ] Compare each capture with its approved baseline. Record expected differences in ownership, time controls and action availability. Flag missing controls, clipping, overlap and unreadable values. Attach the build, inputs, images and diffs to the review.
  - [x] Refresh [Lounge & Snacks](../v2/art/addons/lounge.png), [Driver Rest](../v2/art/addons/driver-rest.png) and the [Restaurant](../v2/art/addons/restaurant.png) in 3D, classic mode and both build menus.
    - On `v2` after `d2529d1`, `cargo test --locked --features v2 --bin kilowatt_tycoon` passed 442 tests with one ignored, including sign orientation, entrance clearance, footprints and transparency. Local variants of the native menu check bought each amenity on First Street, verified hourly costs of $15, $10 and $35 respectively and switched to classic mode.
  - [x] Confirm that a [backup internet connection](RF.md#restoring-connectivity) fits on all eight maps and all four connected layouts. Keep waiting spaces and charger pads clear. Check that a sale restores the surface.
  - Evidence — The [placement guide](../src/ui/sidebar/build_panels/placement.rs) tests all eight maps. The [company tests](../crates/kwt-company/src/company/tests.rs) install a mast, reload the company, sell it and check the original tile and lock on every connected layout. The [engine checks](../crates/kwt-engine/src/rf/outage.rs) measure the new 5% and 12% daily rates and simultaneous outages with a backup. The [two-tab browser check](../v2/tests/catalog-3d.mjs) used a real host outage on First Street. Looking at the booster cost nothing. One $25,000 purchase restored service for both tabs and survived a refit and reload.
  - Evidence — The [`dea344c` game and host](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50723197489/artifacts/17405876797) passed all three [catalog scenarios](../v2/tests/catalog-3d.mjs), including an outage, a booster purchase and a reload in two tabs.
  - [x] Refresh the [RF booster](../v2/art/addons/rf-booster.png), [classic sprite](../assets/props/prop_rf_booster.png) and [build icon](../assets/ui/catalog/rf-booster.png). Reviewed the native catalog render and both smaller images. All nine catalog, equipment and placement preview tests passed, including the one-tile footprint check.
  - [ ] Exercise every production map, operator and equipment family. Check models, materials, lighting, character motion, cable contact, camera movement, occlusion, clipping and picking. Save comparable captures.
  - Evidence — The `8384df9` [native screenshot run](../src/systems/screenshot.rs) produced eight distinct 1600 × 900 views on Linux Mesa. Reviewed the initial lots at midnight, including the docks at Breakwater, the ski slope at Frostpeak and both Canal Street crossings. These views cover the sites before purchases. The equipment and motion checks remain open.
  - [x] Exercise keyboard, mouse and touch, resize, display scaling, focus, long labels, overlays and hidden HUD. Confirm one action per input and no click through a menu. Start with `v2/tools/verify-live.sh --list`.
  - Evidence — `61242cf` and `8384df9` · [Connected input after a resize](evidence/tablet.md#connected-input-after-a-resize) passed in Chromium 149 at 1× and Firefox 151 at 2×. A touch and a mouse press across a focus change sent exactly two price changes. Tapping through photo mode only restored the HUD. Long IDs distinguished two Express sites at 844 × 390.
  - [x] Switch operator cards by touch, keyboard and mouse. Turn the selected operator automatically, preserve all three portraits while loading and let the player proceed during a download.
  - [x] Exercise both viewports for each role and check the report generator with a controlled visual change.
  - [x] Compare the three roles side by side at both sizes in Chromium and Firefox. Keep the approved reference comparison open until references are available.
  - [x] Inspect the operator portraits, selection and rotation, then review each model’s face, hands, grip and footwear.
  - [x] Recheck a saved gallery without launching either browser. Require a new output directory and preserve the originals.
  - [x] Check the guided opening, pointer zoom, free orbit, redirecting the operator and selecting them through the charger.
  - [x] Check the [Garage light grid](evidence/tablet.md#garage-lighting) on a 1280 × 648 drawing buffer. The deployed `dea344c` game used one light list on emulated touch, even after resize. Its desktop build retained clustered lighting.
  - Evidence — [Tablet investigation](evidence/tablet.md) · The reported grid on `d9e6901` did not appear in Chromium or WebKit screenshots or 312 canvas samples. Recheck both settings on the affected device. The low setting passed resize and touch checks. Two connected tabs applied a price change once after a lost reply and transferred control.
  - Evidence — [Toolbar purchase](evidence/tablet.md#toolbar-purchase) · Local game `65a144461c8c5a7b` with host `cb31982a8481d0be`. All four input traces bought one charger and left $997,000. The original tablet test scrolled the report from 0 to 333 pixels without retries. The [branch fix](https://github.com/kwtycoon/kilowatt-tycoon/commit/546ebe9) passed the tablet CI job. Formatting and 20 pointer, navigation, HUD and welcome tests passed on `86f3d50`.
  - Evidence — [Frostpeak](../v2/tests/frostpeak-3d.mjs) cleared all three mouse and touch scenarios in both browsers on the local pair. The 2× speed control waits for the station to open. One software-rendered run first charged at 59.5 seconds and completed a 12 kWh session at 61.4 seconds.
  - [x] Verify native lighting, all eleven road vehicle classes, seated riders, charging customers, service staff, emergency response and cleanup.
  - Evidence — 2026-12-20 · Linux Mesa. The first `cast` run aborted at shutdown after the scene checks. An isolated rerun of the same executable (`164d3bdc413402ee`) with swap disabled for the process captured 17 views, verified both hacker and robber variants and exited successfully. The earlier crash remains unexplained.
  - Evidence — [Menus](evidence/tablet.md#menus) · Three production phone checks, nine save and weekly tests and five welcome tests passed. Only the isolated native return check enables the weekly challenge button.
  - Evidence — The [First Street review](evidence/hud-review.md) covered 66 captures per browser. Firefox 151 finished in 610 seconds with no host writes. The compact observer retained the same station readings as the controller and showed view-only actions. Solo kept its workshop and time controls.
  - Evidence — Linux Vulkan on Mesa · The [guided game](../v2/live/onboarding_test.rs) reached 138 kW on frame 252 and confirmed revenue on frame 291. The [navigation check](../v2/live/navigation_test.rs) passed the sidewalk and lawn crossing, held run, reversal, arrival at the charger and a full orbit. The camera cleared the cabinet and clicking Doc returned to the open aisle. Reviewed 12 guided and 13 navigation captures.
  - Evidence — The [offline comparison](../v2/tools/compare-hud.mjs) reproduced the [trial result](evidence/hud-review.md#trial-comparison) in 8.5 seconds. The JSON and all 198 PNGs matched byte for byte. Comparing the same 66 images with their extracted copies passed in 7.6 seconds. Five [report tests](../v2/tests/hud-report.test.mjs) passed, including a single-pixel change and refusal to write to either input.
  - Evidence — Linux Vulkan with Mesa · The [operator check](../v2/live/operator_test.rs) rendered all three picker views and twelve detail views. Ant, Mallard and Doc had 26, 24 and 18 complete materials respectively, each with colour, normal and roughness maps. The face, prop and shoe details were visible. Separate blink captures showed Ant’s eyelids and Mallard’s expression.
  - Evidence — 2026-12-20 · The [First Street comparison](evidence/hud-review.md) produced 66 images in Chromium 149. Each of the three roles reached all 11 screens at both sizes with zero host commands. The review records the role differences and a trial comparison against an earlier capture. Approval remains open.
  - Evidence — The first [HUD run](../v2/tests/hud-review-3d.mjs) passed in Chromium 149 with 66 captures in 570 seconds. It showed the solo cable workshop and the connected service queue for Garage. The [comparison tests](../v2/tests/hud-report.test.mjs) rejected a changed pixel, incorrect browser, missing screens and a reference pointing to the output. Wait for staged scenery in both browser runs before selecting a baseline.
  - Evidence — 2026-12-20 · `2176a26` · Chromium 149 passed the [844 × 390 picker test](../tests/e2e/specs/gameplay-flow.spec.ts) with a delayed Antonia download. No card went blank in 89 frames sampled across four selections at 1280 × 720. Only the selected portrait changed while turning. The [native Vulkan test](../v2/live/operator_test.rs) passed all three selections, both blinks and twelve zoom views at 1600 × 900 on Mesa. Reproduce with `cargo v2 --verify-3d --verify-operators --mute`.
  - Evidence — `c4f66db` · The [menu regression](../v2/live/menu.rs) reproduces a page marker overwriting the selected page in Bevy 0.20. After separating them, Chromium opened Controls and displayed Back with mouse and touch.
  - Evidence — The [walking tests](../v2/live/host/orders.rs) reached all 102 pad positions. The [native panel tour](../v2/live/sites_test/panels.rs) operated 130 breakers across eight properties, applied and released 130 locks and tags and rejected eight wrong feeds. The visual and input review remains open.
  - Evidence — The [Chromium test](../v2/tests/network-3d.mjs) checked price signs at 1600 × 900, 844 × 450 and 844 × 390. Set `KWT_HUD_CAPTURES="$PWD/target/hud"` on the NET-003 browser command to save the six panels per tab. These captures pair a desktop controller with a compact observer. Matched captures for all three modes remain open.

### QA-001 Play a solo company through multiple days

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Rent seven properties, reload and revisit all eight in one company. Check site identity, cash and the active view.
  - [x] Run one scripted day per property and a separate tour with ordinary demand. Check paid visits, overnight cleanup and return to First Street.
  - [x] Play all 224 weekly combinations with their own cash and power budgets.
  - [x] Complete one player-led run through operator choice, tutorial, build, rotate, cable, cancel, sell and rebuild. Trace a driver through traffic, parking, charging, release and departure.
  - [x] Check transformers, phase balance, caps, batteries, solar, utility bills, pricing, expenses and ledger totals. Close the day, expand to another lot and verify bookings, fleet work and challenges.
  - Evidence — 2026-12-20 · Linux Mesa, `86f3d50`, binary `3bc57d693e670963…`. The [two-day fleet run](../v2/live/fleet_test.rs) delivered 2,320.32 kWh to eight Metro Transit buses and 89.27 kWh to 25 GrabFood vehicles. All 33 paid, none missed their window and neither close left unsettled work. Both reports, scrolling, Continue and process exit passed with swap disabled for the process. An earlier Linux run aborted at shutdown with `double free or corruption (!prev)`. The cause remains unknown.
  - [x] Check the build quote, cancellation, sale and rebuild through the production tutorial.
  - [x] Reconcile charging, idle fees, repairs, maintenance, utility charges, carbon credits and expansion across two closes in one company.
  - [x] Exercise AC phase loads and DC input limits, storage, solar, utility settlement, fleet bookings and all eight sites under slow frames.
  - Evidence — 2026-12-20 · The full `weekly::tests::all_weekly_rotations_are_playable` run passed all 224 combinations in 7,134 seconds.
  - Evidence — Working tree over `2176a26` · 24 focused tests passed. [Power dispatch](../src/systems/power_dispatch/protection_tests.rs) covered the three phase readings, DC limits, overload protection and isolated paths. [Storage](../src/systems/power_dispatch/storage.rs) checked solar priority and reserve. [Fleet](../src/systems/fleet.rs) verified separate bays and one departure across a resume. The [weekly runs](../src/weekly/tests.rs) used the actual properties, budgets and payment messages, including 4–20 FPS with both connector modes.
  - Evidence — 2026-12-20 · [First Street walkthrough and journal](evidence/first-street.md) · Chromium 149, 1280 × 720. The pickup in bay 04 received 216.626 kWh. The day-two loss was $2,075.15. The $80,750 equipment purchase stayed outside profit. Rented Canal Street for $8,000 on day three and continued there with $690,884.85.
  - Evidence — The [daily report](../src/states/day_end/report.rs) counted warning states that block charging as online. The regression exposed five online cabinets instead of two. All 27 targeted library tests and 12 game tests passed after the count switched to the same hardware rule as charging. The 3D report now shows closing cash from the ledger to the cent.
  - Evidence — The [station picker](../tests/e2e/specs/gameplay-flow.spec.ts) passed on desktop Chromium and at 844 × 390 with touch emulation. The company retained $826,000 of its starting $1,000,000 after all seven rents.
  - Evidence — Pre-commit native runs for `5186dca` · `v2/tools/verify-live.sh --quick --logs-only sites open-days panels` selects the three scenarios. [Scripted play](../v2/live/sites_test.rs) settled 21 visits across 102 installed bays. [Default demand](../v2/live/open_days.rs) settled 58 sessions for $1,767.60. The separate `cargo v2-check -- --ignored weekly::tests::all_weekly_rotations_are_playable` run passed.

### QA-002 Verify repairs and persistence

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Resume Ant's authorized Marina repair before opening, pay once and leave a verified bay from the closed panel without a purchase in the [browser flows](../tests/e2e/specs/gameplay-flow.spec.ts).
  - [x] Direct the hero, trigger faults, dispatch a technician and complete a Garage repair. Test tools, component replacement, cancellation and recovery with correct parts and cost.
  - Evidence — 2026-12-20 · Linux Mesa, executable `a5d7749778a35079…`. The [hero scenario](../v2/live/hero_test.rs) reached tick 2,593 under GDB and exited normally after a cut cable, $350 repair, technician dispatch and recall. The first run had reported `free(): invalid pointer` at shutdown. The isolated repeat ran with swap disabled for the process. The cause remains unconfirmed.
  - [x] Load [current company fixtures](../src/save/tests/recovery.rs), recover a damaged head from backup and reject unsupported formats. Confirm a restored company can rent Canal Street without an automatic purchase.
  - [x] On a full browser store, preserve both saves through a failed write, retry and cancelling a new company.
  - [x] Exercise manual save, morning checkpoint, mid-shift restart and next-day Continue using disposable saves. Verify the recovery prompts protect the original data.
  - Evidence — 2026-12-20 · Native Linux, working tree over `d9e6901`, isolated saves and swap disabled for the processes. The [two-process return run](../v2/live/return_test.rs) closed day one with 13 sessions and 1,160.27 kWh. A fresh process cancelled replacement, continued day two, accepted Night Owl Cabs and saved manually. Leaving mid-charge and choosing Continue restored the opening clock, company, cash, equipment and accepted booking. Day two closed with 13 sessions, 1,273.04 kWh and a returning customer. The day-three checkpoint appeared in the company menu. The separate weekly fixture recorded a three-day personal best of 12 on-time visits. Both processes exited successfully.
  - [x] Quote stolen cable parts by model in both daily reports. Check the crew invoice separately.
  - [x] Protect both company copies when cancelling a replacement by touch with the mouse over Start new game.
  - [x] Dismiss the work order, settle one technician invoice, resume charging and preserve the company in each practice scenario.
  - Evidence — Chromium 149 · `fee5a3d7c4c44a24…` · 844 × 390 touch emulation. The [four service scenarios](../tests/e2e/specs/gameplay-flow.spec.ts#L610) charged $475 normally, $537.50 with Doc watching, $515 with Ant watching and $600 after Mallard’s prior repair. Each saw two paid visits and at least 18.9 kWh without a second charge or a changed company save. Reusing the cleaned filter and leaving a verified bay also passed.
  - Evidence — Chromium 149 · 844 × 390 phone emulation. Both [single-tap scenarios](../tests/e2e/specs/gameplay-flow.spec.ts) failed with game archive `135e3f4699203117…`. With `fee5a3d7c4c44a24…` they passed in 1.4 minutes. Keep company preserved both saves, Ant completed one $200 job and the picker switched to Mallard with the mouse over Doc. The [navigation tests](../v2/live/navigation/tests.rs) cover the inactive lot camera and restore the old mouse position after the UI pass.
  - Evidence — Day one originally quoted $2,000 for the missing NACS lead on the 150 kW cabinet. [The summary regression](../src/states/day_end/report.rs) exposed a second discrepancy across all six charger models ($12,000 against $15,550). Both reports now use the Garage parts calculation. All 18 targeted day-end and technician tests passed. In the browser, booking before opening left cash unchanged. Day two charged $1,750 for the lead and $110 for travel and labour once. The repaired cabinet came back online.
  - Evidence — 2026-12-20 · Chromium 149, 844 × 390 iPhone 14 landscape emulation. The [three repair flows](../tests/e2e/specs/gameplay-flow.spec.ts) resumed Ant at 37%, settled $200 once, verified the repaired charger on Continue, cleaned and reused the filter, stopped the exit sequence and left the verified bay from the closed panel without buying another part.
  - Evidence — `cargo v2-check` passed 474 library and 422 game tests, with three ignored by default. [Save tests](../src/save/tests.rs) include the full portfolio, backup recovery and [repairs in progress](../src/save/tests/shifts.rs).
  - Evidence — 108 save and Garage tests passed on Linux. All 18 closed-station strategy settings trigger an independent save and Continue. The current writer recovered a partially completed repair and rejected previous company formats without automatic replacement. The Company and server suites passed 64 and 48 tests with the migration paths removed.
  - Evidence — `58b0f95` · All 43 save tests passed, including changing only the peak-shaving threshold with the station closed and recovering it with Continue.
  - [x] Verify the [cold-start service shift](../tests/e2e/specs/gameplay-flow.spec.ts#L658) through cart delivery, isolation, reload and the hired crew invoice.
  - Evidence — `0311bc2` · The [service shift](../tests/e2e/specs/gameplay-flow.spec.ts) passed on desktop and an emulated landscape phone. A $10.20 sale at another bay exposed an incorrect test assumption. While the station trades, the quote and hint checks now reconcile cash with sales and require unchanged operating expenses. The phone run continued through reload, dispatch and payment.
  - Evidence — `a4dab5d` · Chromium with `iphone-14-landscape` against the merged Bevy 0.20.1 build. The test now brings the parts cart to Bay 04 when offered. It passed through the breaker and filter checks, a morning reload, a contractor dispatch and payment without buying the site twice.
  - Evidence — `3be95ea` · A phone trace caught a missed Leave repair press when the panel finished moving. One of three single-press reruns also failed. The [overlay regression](../v2/live/garage/overlay.rs) now holds the same pressed entity through that change. The [browser checks](../tests/e2e/specs/gameplay-flow.spec.ts) read operating expenses separately from charging and idle fees.
  - [x] Manually save two properties, cancel the replacement prompt and Continue at the saved location. Verify the rent posting and balance in the [journal](evidence/first-street.md#day-three-and-recovery).
  - [x] Hand back the repaired charger using touch, then watch its first metered visit and dismiss the payment receipt.
  - Evidence — 2026-12-20 · Linux Mesa, build `a349f5bc5747df28…` over `86f3d50` with the updated Garage controls. [The touch scenario](../v2/live/garage_test.rs) passed through process exit with 32 captures. Doc replaced cable A in bay 04 for $435. The 44 kW load test passed, then the first customer paid $1.44 for 3.0 kWh.
  - Evidence — 2026-12-20 · Linux Mesa · `6affbba` · The [Marina pre-opening test](../v2/live/sites_test/preopen.rs) now checks the displayed $101.00 shortfall including cents. At bay 02, $99 blocked the repair. With $200 available, cart delivery was free and the ledger recorded one $200 parts charge after approval and probe contact. The day stayed closed, the technician was booked for opening and the process exited normally.
  - Evidence — 2026-12-21 · Three [iPhone cases](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50703488119) failed when the browser loaded First Street and Marina fixtures from before the charger changes. The [company format](RETURN_VISITS.md) now uses `KWT5`. The nine [recovery tests](../src/save/tests/recovery.rs) passed with the refreshed fixtures, including the Marina repair, backup selection and protection against replacing older saves. The browser launcher hides Continue for `KWT4`.
  - Follow-up — Seven emulated phone repair cases passed, including a cold start with $760,000 and a hired crew. Earlier native runs reported a Bevy material mismatch at handback and a hashbrown panic after the second close. The machine also logged DMA mapping errors during swap writes. Keep the isolated rerun results separate from any diagnosis.

### PERF-001 Resolve startup latency and meet frame budgets

- [ ] **Open** · Unassigned
  - [ ] Reproduce the [reported engine startup stalls](../v2/PERFORMANCE.md#split-startup-work-on-the-web), including 219 ms and 262 ms acknowledgements. Repeat new and saved games using the [cold and throttled routes](../v2/PERFORMANCE.md#minimum-release-criteria). Record each miss and the medians.
  - [ ] Verify choice under 5 s, acknowledgement within 100 ms and in-game Start or Continue to usable lot within 500 ms. Report early download waits separately.
  - [ ] Require at least 30 FPS during setup, entry and panning, 95% of frame intervals at or below 33.34 ms and none above 100 ms in those segments. Target 60 FPS on desktop. Record real GPU, resolution and build.

### PERF-002 Run a two-hour gameplay soak

- [x] **Done** · Codex · `v2` · 2026-12-20
  - [x] Exercise repeated arrivals, site changes, operations and repairs for two hours on a release build. Record memory over time, frame times and simulation totals.
  - [x] Investigate any crash, unbounded growth, lost or duplicated transaction, inconsistent meter or corrupt state. Attach a passing run and reproduction steps for any fixes.
  - Evidence — 2026-12-20 · `2176a26` · [Chromium on Linux Mesa](evidence/perf-002/README.md) passed 120 minutes and 216,000 ticks. All 96 receipts, 192 kWh, $88.32 gross, 24 repairs and 24 restores matched. Closing cash was $985,263.36. See the [raw readings](evidence/perf-002/soak.jsonl) and [verified manifest](evidence/perf-002/kwt-web-release.json). Measure frame budgets on hardware separately.
  - Evidence — The opt-in [runner](CONNECTED_PLAY.md#verification) passed a five-minute Chromium trial. A fast installed-host replay found a one-cent repair discrepancy on the fifth dispatch. After switching to itemized rounding, six repairs, six restores and 24 sales reconciled to the cent.
  - Evidence — The first run timed out in round 17 at the [HUD comparison](../v2/tests/company-page.mjs). At tick 144,810 a replay showed 128,247.88887798786 Wh on the meter and 128.2479 kWh in the HUD. Both give the same single-precision reading. Chromium accepted three reproduced readings and rejected each deliberate +1 Wh error after the fix. Money, receipt and whole-session energy checks remain exact.

### QA-003 Complete the platform matrix

- [ ] **Open** · Unassigned · Needs 3D-001, 3D-002, QA-001, QA-002, PERF-001, PERF-002, NET-007
  - [ ] Fill the matrix for the beta build using the scenarios above. Include real desktop hardware and physical phones. Attach control coverage, failure reports and the [HUD comparisons](#3d-002-verify-rendering-and-interaction) for Chromium and Firefox. Label emulated viewports separately from physical devices.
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

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Stop [Rust Quality Checks](../.github/workflows/ci.yml) after formatting and strict Clippy for all targets and features. Run the [control inventory test](../tests/inventory/control_inventory.rs) locally for control changes and in release verification.
  - [x] Keep the asset and installed host checks on pushes. Run unit tests and standalone consumers during [release verification](../tools/network/verify-release.sh).
  - [x] Compare PROTO-001 with the [OCPP schema checks](../tools/network/protocol_schemas.py) and [OCPI discovery tests](../crates/kwt-ocpi/tests/integration.rs). Fail when the advertised surface and documented coverage diverge.
  - [x] Check the production HUD on branches and pull requests within six Playwright jobs. Open Manage in solo and both connected roles, apply one change, refuse an observer write and verify feedback. Prove that changes confined to `src`, `crates`, `v2/live` or HUD assets trigger the checks.
  - Evidence — The original workspace job ran `cargo test --locked --workspace --all-features`, which includes the inventory test. The [prototype run](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50503078381) passed on `5186dca`. The cleanup retired that workflow. The model and import checks now run in workspace CI. The production smoke result follows below.
  - Evidence — `d66e4c4` · The all-feature Linux workspace passed 1,437 tests, with three long checks and ten documentation snippets ignored. Strict Clippy, 21 Python network tests, ten OCPP round-trip tests and schema checks on 732 wire messages passed. These were local runs with reduced build optimization. Keep independent peer results separate.
  - Evidence — The [production job](../.github/workflows/ci.yml) has no pull-request path filters. The [short browser run](CONNECTED_PLAY.md#verification) passed both Chromium cases on the `5346c86` game and installed host. All three roles opened Manage. Solo and controller pricing succeeded, a lost reply kept one result, and the observer saw the refusal. A deliberately mismatched package digest stopped the runner before browser launch. The workflow conditions were checked locally, including changes under `src/`, `crates/`, `v2/live/` and assets.

  - Evidence — [Branch run on `3cc01ac`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50571144297) · All 15 jobs passed. Rust finished after Clippy in 1m 27s. Production builds took 9m 37s in parallel. The six Playwright jobs took 10m 26s including queue time.
  - 2026-12-20 — The [branch matrix](MOBILE.md) selects Chromium hosts, Firefox charging and four mobile jobs. Seven runner tests and actionlint passed locally. The current Playwright list assigns all 325 project-qualified cases once across the four jobs. The default branch retains full desktop coverage.

  - Evidence — The [Pixel 7 test on `3ae2d40`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50655882096/job/156311965500) flagged 92.67475891113281 kWh against a 92,674 Wh register change. The [rounding fix](https://github.com/kwtycoon/kilowatt-tycoon/commit/d2529d1) passed six [phone tests](../tests/e2e/specs/protocol-feed.spec.ts) with the state-of-charge changes. Both exact 1 Wh differences and a 150 Wh discrepancy still raised warnings.
  - 2026-12-22 · `feature/java-wasm-sdk` · Pushes to `main` now deploy, so CI runs native tests again. The new Rust Tests job runs `cargo test --locked --workspace --all-features`. The new Java SDK job runs WASI Clippy and the [Java check](../sdk/java/check.sh). Deployment needs both. This replaces the earlier choice to stop after Clippy. The first Actions run is still to be recorded. The four tasks still claimed on the retired `v2` branch are open and unassigned again.

### CI-002 Run production regression tests on merge

- [ ] **Review** · Unassigned · Needs SRV-002, SDK-002
  - Main CI — 2026-12-21 · [Run 50882251682](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50882251682) built both packages. Six desktop jobs hit 20 minutes, and the iPhone repair reached the DC meter check when its wait expired. The full browser stage took 31m 37s including queues. The [runner](../tools/network/check_game.py) now separates independent checks across 42 desktop and seven mobile jobs. Each job has 20 minutes. The full suite has 40 minutes including queues. Branches keep six jobs and 20 minutes total. Local coverage, inventory and Worker tests passed. Verify the [latest main run](https://github.com/kwtycoon/kilowatt-tycoon/actions/workflows/ci.yml?query=branch%3Amain) before relying on the build. Visual baseline approval remains open.
  - Production handoff — 2026-12-21 · Only `main` can deploy to the `v2` environment. [Worker tests](../tools/cloudflare/test.mjs) passed all five cases locally. The [deployment checks](../tools/cloudflare/check.sh) verify the canonical build and HTTP and www redirects. [Early launch](../tests/e2e/specs/early-launch.spec.ts) checks that only accepted new companies count as starts. The installed host from [the previous run](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50875571334) reported 16.884695 °C at tick 1800. The browser test now checks the rounded 17 °C and compares both the snapshot and displayed value.
  - [x] Run `cargo test --locked --workspace --all-features`, the shared simulation and recovery suites, web packaging, offline package installation and the external consumer examples.
  - [x] Run the SDK-005 cold-start and recovery checks and local fixtures for PROTO-003 through PROTO-005 with the installed archive. Keep independent peer verification in [PROTO-002](#proto-002-verify-independent-peers) separate from these repeatable CI runs.
  - [x] Explicitly run [Explore](../v2/tests/explore-3d.mjs), [Frostpeak](../v2/tests/frostpeak-3d.mjs) and [two-tab play](../v2/tests/network-3d.mjs) against the regular game. Build the Company guest first. Extend the Chromium-only runners for desktop Firefox. Retain traces, logs and screenshots on failure.
  - [ ] Run HUD-001 through HUD-003 and the [installed host audit](#net-007-audit-connected-controls-and-verify-the-packaged-host) in the production browser suites. Fail on missing required control coverage, stale actions, duplicate settlement or unreviewed HUD differences. Save expected, actual and difference images by mode and viewport.
  - [x] Repeat the [ENG-003 service checks](../v2/tests/service-3d.mjs) in Firefox on the verified game and host pair.
  - Evidence — 2026-12-21 · Firefox 151 with Linux Mesa passed all six cases in the service group on the [`51780ca` package](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50712048474/artifacts/17400928096). Verified game `7a466669a4c23cf9…`, host `03e719a32e430bdb…`. This includes all four two-tab service cases covering trapped drivers, restarts, cooling and return billing.
  - Evidence — Served the fresh game bundle locally and pointed `KWT_GAME_URL` and `FROSTPEAK_URL` at it. `node --test --test-concurrency=1 v2/tests/explore-3d.mjs v2/tests/frostpeak-3d.mjs` passed six Chromium cases, including all eight Explore cards, a nine-post street import, readable charger screens and Frostpeak’s touch takeoff. The initial run used Chromium alone.
  - Evidence — The [production runner](../tools/network/check_game.py) runs Explore, Frostpeak, the solo HUD and both two-tab routes on pushes to `main`. Chromium and Firefox passed all six Explore and Frostpeak checks locally. Chromium passed the full in-process scenario with the installed host. Firefox exposed an overlapping Playwright route during a poll. The [loopback page](../v2/tests/embedded-3d.mjs) passed after moving the lost-response fixture to one router. Failures leave screenshots, traces and the browser log under `target/browser-tests/`.
  - Evidence — Firefox 151 (Mesa on Linux) passed all nine cases in the production suite on `3b3bca7`, including the installed example with a lost reply and the two-tab network handoff. The expanded suite also runs pricing, charging and repair paths.
  - Evidence — The installed interface 5 pair from `e2330b2` passed all twelve production cases in both Chromium and Firefox on Linux with Mesa. The [runner](../tools/network/check_game.py) now adds a native Rust backend on pushes. The [offline host suite](../tools/network/test-package.sh) passed all 29 package regressions and its separate asynchronous server test.
  - Evidence — 2026-12-21 · [CI-004](#ci-004-provide-one-local-release-check) verified one matched pair from `f358145` in Chromium and Firefox. Both passed 41 of 41 production cases including the solo, controller and observer routes. Each browser saved 116 HUD images. These captures still need visual review.
  - Branch check — [`8384df9`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50735170632) built both packages. The [downloaded pair](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50735170632/artifacts/17411135185) passed 89 package tests. Firefox reached the 20-minute limit on charging, so deployment stayed on `61242cf`. The [charging check](../v2/tests/charging-3d.mjs) now uses the standard 1280 × 720 desktop viewport and reads both tabs concurrently. Keep the six branch jobs and the 20-minute browser budget.
  - Branch check — [`6fddfbb`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50741215765) passed Firefox charging in 14m 41s. The [integration bundle](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50741215765/artifacts/17413566039) passed 90 package tests and Firefox charging in 11m 41s locally. Mobile group 3 spent 4m 43s on setup and hit the 20-minute cap. The mobile jobs now install only the headless browser and [redistribute longer cases](../tools/network/check_game.py). All 380 entries appeared once in each matrix. The tablet resize and Garage lighting tests passed with only the shell installed.
  - Branch check — The [`e706cb7` download](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50745498614/artifacts/17414534598) passed all six installed service cases in Firefox 151. The return visit waited for explicit dispatch after recovery and posted labor once. Both browsers passed [HUD capture](evidence/hud-review.md#branch-comparison-on-21-december-2026). The strict image comparisons found changes in all 132 views.
  - Branch check — [`fb6d192`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50760607516) passed all six browser jobs in 14m 29s. Both domains served the commit. The [final address check](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50760607516/job/156652175989) failed in Actions and passed on replay with the same staged files. The exact failed request was unavailable. The [deployment check](../tools/cloudflare/check.sh) now retries individual probes and reports the failing address and comparison. Both browsers passed the [repair and quote case](../v2/tests/repairs-3d.mjs) on the [downloaded pair](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50760607516/artifacts/17420824551).
  - Handoff — Compare the [HUD captures](evidence/hud-review.md) with approved references by mode and viewport. Keep missing or changed references visible in the results.

### CI-003 Schedule long regression checks

- [ ] **Open** · Unassigned
  - [ ] Run extended traffic, cable and weekly scenarios, seeded simulation replay, checkpoint recovery and visual comparisons nightly. Include the [desktop and compact HUD baselines](#3d-002-verify-rendering-and-interaction) for all three modes. Record seeds, layouts, build and capture settings.
  - [x] Track SDK-005 runtime and checkpoint growth under a fixed workload. Retain timing, memory and recovery results alongside the tested host digest.
  - Evidence — 2026-12-21 · Linux x86-64, workerd 2026-12-17, V8 16.0.141.12 · The [four-site probe](PROTOCOL_INTEGRATION.md#verify-the-installed-host-in-workerd) measured installed hosts `51780ca` (`03e719a32e430bdb…`) and `dea344c` (`f8ba9c37278f7620…`) under the same load. Both restored exactly under both OCPP versions. Across two runs of `dea344c`, the checkpoint grew from 77 KB to 326 KB, peak RSS stayed under 190 MiB and restore took under 611 ms. A deliberately lowered 0.18 MiB limit rejected the final checkpoint and preserved a failed report.
  - Evidence — `61242cf` · The [workerd report](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50731690305/artifacts/17408777610) matches the [integration archive](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50731690305/artifacts/17408634405) by full host SHA-256. All four runs stayed within budget and restored exactly. The final checkpoint was at most 325,647 bytes.
  - [ ] Track performance trends on comparable hardware. Surface regressions with reproduction steps and distinguish hardware results from software rendering.
  - Handoff — Reuse the 1, 2 and 10 site replay loop from [SRV-003](#srv-003-fix-the-multi-site-replay-comparison) alongside the 224-week run from [QA-001](#qa-001-play-a-solo-company-through-multiple-days). Keep load and replay results separate.

### CI-004 Provide one local release check

- [ ] **Review** · Unassigned · Needs CI-001, CI-002, CI-003
  - [x] Add [`make verify-release`](../tools/network/verify-release.sh) using the same commands as CI. Fail on errors and identify checks requiring another OS, real hardware or a manual run.
  - [x] Report the [independent peer results](#protocol-interoperability-gate) separately. Flag missing evidence or a host digest mismatch even when all local fixtures pass.
  - [x] Demonstrate a clean run from a fresh clone and a failing run for a broken fixture. Confirm the command leaves tracked files unchanged.
  - Evidence — `bca1b02` · [Independent checks](../tools/network/interop/README.md#verify-a-release-pair) recorded both EVerest versions with ocpi-kit and four receipts per run in Chromium. Offline verification rejected missing results, a different host digest, a mismatched source and a changed charge. A disposable checkout with an invalid `Expres` layout failed the installed TypeScript test and retained exactly the same tracked diff.
  - Evidence — 2026-12-20 · On the `b0180bd` package the old [First Street check](../tools/network/interop/README.md#first-street-power-checks) expected both AC vehicles to draw the full 11.5 kW. The corrected check confirmed 10.9 and 11 kW in both live peer runs, a restored 11,500 W profile and four matching receipts per run. The [offline tests](../tools/network/test-evidence.mjs) reject a false power, profile or energy reading even when the price matches.
  - Evidence — 2026-12-21 · Linux, clean clone of `f358145` · `make web` produced a local game (`c83818fa178fa5a5…`) and host (`b69dc6031d6a5f2a…`). [Package verification](../tools/network/interop/README.md#verify-a-release-pair) checked 933 game files, 35 host files and 74 installed tests. Both OCPP versions passed EVerest with four receipts each. The peer reported its known `ClearedChargingLimit` limitation. All 17 OCPI tests passed. Both workerd runs recovered exactly. The installed browser suite passed all 41 tests in each of Chromium and Firefox on Linux Mesa. In a second clone, `make verify-release` rejected the invalid layout `Expres` and preserved the injected diff byte for byte.
  - Evidence — 2026-12-21 · The same [clean run](../tools/network/verify-release.sh) finished with 100 passing phone and tablet cases across five emulated profiles and 275 skipped combinations. It rechecked peer evidence and both archive digests, and `git status --porcelain` remained empty.
  - Handoff — Review after CI-002 and CI-003. Run [the full check](RELEASING.md#verify-the-build) again with the candidate and its own peer report. These results apply to `f358145` only.

### DOC-002 Maintain contributor and release guides

- [ ] **Open** · Unassigned · Needs DOC-001, SDK-003, CI-004
  - [x] Link setup, [architecture](ARCHITECTURE.md), embedding, verification and release instructions from the [README](../README.md) and [contributor guide](../CONTRIBUTING.md). Update moved source links and document module owners and supported interfaces.
  - [x] Document version bumps, compatibility, artifact checks, deployment and rollback. Require behavior changes to update relevant tests and guides.
  - [ ] Have another contributor follow the instructions and record any corrections.
  - Evidence — 2026-12-21 · Verified the [release guide](RELEASING.md) with a disposable version change on `f2a8fad`. Rust 1.100 refreshed the eight workspace versions in Cargo.lock without changing a dependency. The installed `dea344c` pair passed the checksum and archive checks. Staging the game locally reproduced the live version and launcher bytes on both preview domains.
  - Handoff — Have another contributor check [setup](#doc-001-verify-the-clean-checkout), then follow the guide through verification in a fresh checkout. Record the revision, platform and corrections. Leave the deployment decision to [REL-004](#rel-004-decide-whether-to-ship).

## M6 Release and distribution

### REL-001 Check the existing web package manifest

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Recompute sizes and SHA-256 digests for the local pair and all listed browser and host bindings.
  - Evidence — `d66e4c4` · A Linux clone rebuilt the pair with `make web` and verified all eleven entries independently. Its manifest digest was `2b0f9a02b01f8b7136ca52670eaedae8b4437412d01e1d3de0740f1e9d27ed61`. These archives predate the new embedding examples.
  - Evidence — Linux x86_64, `1fa685c` · The clean checkout rebuilt the release pair, passed the installed host tests and stayed clean. Both archives, four browser files and five host bindings matched manifest SHA-256 `16f11996e6dbdf4038124165be3ac247b93a713025f9e383ecfac2942032ce33`.
  - Evidence — `5186dca` · Rebuilt both archives together with `make web`. All eleven entries in `target/kwt-web-release.json` matched sizes and independent SHA-256 checks using Python `hashlib.file_digest` (two packages, four browser files, five host bindings). The current SDK has additional bindings.
  - Evidence — Linux x86_64, `158efa0` · Both archives, four browser entry files and 27 host bindings matched independent SHA-256 and byte-count checks. [Archive verification](../tools/network/verify_archives.py) compared all 918 public files and 32 host files. The [peer results](../tools/network/interop/README.md#m2-trace) identify this same pair. Generate new fingerprints for the candidate.

| Local artifact from `158efa0` | SHA-256 |
| --- | --- |
| `kwt-game-web.tar.gz` | `35680bb89f1593af6f2b60f85020e965ee95945142993b2957ca59decb3be38c` |
| `kwt-host.tar.gz` | `73fdfd149242c9ce493cee75ebc28744ea607bf612142155809d2c004a408f8f` |
| `kwt-web-release.json` | `850b4f0a5fc53e6e365fa96b2b93cf977b4e6c40d0ddfef62a86f7432c188762` |

### REL-002 Build the release candidate

- [ ] **Open** · Unassigned · Needs REPO-004, SRV-002, SDK-003, SDK-005, PROTO-001, PROTO-002, PROTO-003, PROTO-004, PROTO-005, NET-007, QA-003, CI-004, DOC-002, REL-001
  - [ ] Freeze the candidate revision and versions. Build Windows, macOS and Linux archives with required assets. Launch each from an extracted directory outside the checkout.
  - [ ] Run `make web`. Pair `kwt-game-web.tar.gz`, `kwt-host.tar.gz` and `kwt-web-release.json`. Package tagged Rust source, embedding examples, license and third-party notices. Publish checksums with the candidate for verification.

### REL-003 Rehearse upgrade and rollback

- [ ] **Open** · Unassigned · Needs REL-002
  - [ ] Rehearse restart using copies of current saves and host checkpoints. Verify rejected formats leave originals intact. Roll back with the original binaries and their own save group.
  - [ ] Rehearse rollback with a live transaction, a handed-off command and an unacknowledged delivery. Verify the restored Company, adapters and host records agree on IDs, outcomes, UTC, energy and money before reconnecting.
  - [ ] Retain the previous working game, host, manifest and compatible backups. Rehearse restoring the pair and rejoining a company. Verify the [deployment workflow](../.github/workflows/deploy.yml) serves only public game files.
  - Branch rehearsal — 2026-12-21 · Repeated the stop and restore checks on the `61242cf` and `e706cb7` hosts. All eight combinations of source, target and OCPP version passed. The stop settled once and all five pending deliveries survived.
  - Branch rehearsal — 2026-12-21 · Installed the archived hosts from `4b61867`, `dea344c` and `61242cf` offline. For each [test visit](../tools/network/protocol-fixture.mjs) in OCPP 1.6 and 2.0.1, saved a charging session, a pending stop, five unacknowledged OCPI deliveries and both player grants. Tried all 18 source and target combinations on copies. Ten restores preserved UTC, IDs, the command result and control ownership. Replaying the stop produced one receipt, one callback and one posting for 23 Wh and 1 cent. The eight incompatible combinations and truncated copies were refused. All backups retained their original checksums. Repeat with the actual candidate, previous build and game saves.

### REL-004 Decide whether to ship

- [ ] **Open** · Unassigned · Needs REL-002, REL-003
  - [ ] M1–M5 are Done. The candidate builds from a clean clone and all required CI jobs pass on the candidate revision.
  - [ ] Pass the [protocol interoperability gate](#protocol-interoperability-gate) on the candidate archive. Verify PROTO-001 through PROTO-005 and SDK-005 against its digest. Require all three independent peer results in the candidate column before shipping.
  - [ ] Repeat the [platform matrix](#platform-matrix), performance profiles and soak on the candidate. Attach results, including the 2D fallback and controller/observer recovery.
  - [ ] Verify archive checksums, `sh tools/network/test-package.sh`, all [six external Rust applications](../tools/network/test_rust_consumers.py), the installed host examples and the embedded game with both Wasm and native hosts against candidate artifacts.
  - [ ] No unresolved critical or high-severity defects, known save corruption, duplicate billing or unauthorized connected actions. Record the issue review and any lower-severity limitations.
  - [ ] Verify release notes, setup instructions, redistribution rights, source, notices and rollback evidence. Record the release decision and tested revision. Recheck affected gates if the candidate changes.

### REL-005 Publish and verify v2.0.0

- [ ] **Open** · Unassigned · Needs REL-004
  - [ ] Tag the approved revision `v2.0.0`. Attach the verified artifacts, checksums, examples, notices and release notes to the GitHub release. Deploy the matching public game.
  - [ ] Download and verify published files. Run consumers against the final tag and packages. Smoke-test new game, Continue and embedded join, then record the release URL and results. If live checks fail, restore the previous compatible deployment and reopen the affected gates.

## Post-release integration work

### SDK-008 Embed a company in Java

- [x] **Done** · Codex · feature/java-wasm-sdk · 2026-12-22
  - [x] Generate a Java 17 contract from the Rust schema and install it as a standalone GPL-3.0-only Maven artifact.
  - [x] Run the Rust company in a JVM with Wasm. Check real-time stepping, operations, event delivery, player sessions and checkpoint recovery.
  - [x] Include OCPP 1.6J and 2.0.1, OCPI and OpenADR in the default runtime. Check command authorization, recovery and real adapter traffic from Java.
  - [x] Exercise an external Maven consumer and verify local signatures, source and Javadoc packages. Keep publishing separate.

Evidence for `155cfa8` on Linux, 2026-12-22. See the [Java SDK guide](../sdk/java/README.md) for commands and examples. The two local Maven artifacts use version `0.1.0-SNAPSHOT`. No release key, deployment or publication was involved.

- `sdk/java/check.sh` passed 17 tests on JDK 17 and 21. The [external consumer](../sdk/java/example/src/main/java/example/Station.java) authorized one driver, measured 20 kW and stopped at 43.89 Wh. An offline contract-only install compiled its controller with just `java.base`. Native Rust, web Wasm and JVM Wasm agreed on equipment, outcome, clock, all 894 events and the business report after 1,500 ticks with a restore at tick 750.
- [Protocol tests](../sdk/java/runtime/src/test/java/com/kwtycoon/runtime/ProtocolTest.java) covered both OCPP versions, OCPI 2.3.0 and OpenADR 3.1.0. An OCPI stop survived a restart during an OCPP-authorized sale under a utility limit. `sdk/java/example/steve/check.sh` matched a 1× OCPP 1.6J session against SteVe 3.15.0 at 20 kW and 20 Wh. The 92 focused Rust protocol tests, queue review test, host schema, formatting, workspace and WASI Clippy and 92 installed web package tests passed.
- The [two-tab browser check](../v2/tests/embedded-3d.mjs) passed on Chromium 149 and Firefox 151 with Mesa, the signed Java host and the cached production game from `f307d42` after matching game, interface 11, tick rate and layout revisions. It checked separate viewed sites, observer refusal, retry after a lost reply and control handoff.
- `sdk/java/bundle.sh` verified the three POMs, six JARs and signed checksum list with a disposable key. Rebuilding from the exported source offline with cached dependencies on JDK 17 reproduced all six JARs byte for byte. The contract SHA-256 was `3ac95e083736c6b49a5d6f75109337e1a90ed7dc0d15ea129167e3f331a2451e` and the runtime SHA-256 was `fd99ea9f84abf0ff78824fe0fdef83614281a93ceb7ea01f9740b9f02a70b22c`.

## Deferred work

These are candidates for v2.1 or later. Keep their IDs when promoting them into a future milestone.

- [ ] **NET-008** · ⚪ Deferred · Full connected campaign and workshop parity. Keep [station operations](#connected-scope-for-v20) required.
  - Company creation, choosing an operator, tutorial and progression, new properties and rental purchases, returning-customer bookings, player fleet contracts, challenges, awards and campaign closeout.
  - Additional maps, equipment and upgrades beyond the supported connected lots. Existing offers still need verified effects or a clear restriction.
  - Hands-on Garage jobs, including entry from the hero or connector bench, bay reservations, workshop crew and parts, tools, panel and component steps, tests, cancellation and unfinished work. Keep the shared service queue, inspection, field repairs and dispatch.
- [ ] **NET-009** · ⚪ Deferred · Direct remote connections from desktop and hosted multiplayer infrastructure.
- [ ] **NET-010** · ⚪ Deferred · Connected theft, attacks, interception and advanced security. This includes site security systems, anti-theft cable purchases and resale, Cyber Firewall and Agentic SOC. Keep radio coverage, RF boosters and ordinary equipment faults in scope.
- [ ] **SDK-004** · ⚪ Deferred · Public crates.io and npm releases.
- [ ] **PROTO-006** · ⚪ Deferred · OCPP 2.1 adapter support and independent interoperability verification.
- [ ] **PROTO-007** · ⚪ Deferred · Qualify the [OpenADR adapter](../crates/kwt-openadr/src/lib.rs) against an independent VTN. The solo game and the live network host already use it.
