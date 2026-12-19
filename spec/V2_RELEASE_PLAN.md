# Kilowatt Tycoon v2.0 release tracker

Use this file to claim work, hand it off and decide whether to ship `v2.0.0`. The release goal is a tested 3D game, a clean checkout and reusable Rust and Wasm components that let another application run a company and connect the browser game to it.

| Milestone | Target | Estimate | Status | Exit gate |
| --- | --- | --- | --- | --- |
| [M1 Repository cleanup](#m1-repository-cleanup) | `alpha.1` | 1 week | ⬜ Open | A new contributor can build, test and launch from a clean checkout. |
| [M2 Embeddable engine and server](#m2-embeddable-engine-and-server) | `alpha.2` | 2 weeks | ⬜ Open | Independent Rust and JS consumers run from tagged source and packages. |
| [M3 Connected gameplay](#m3-connected-gameplay) | `alpha.3` | 2 weeks | ⬜ Open | Two tabs can operate, observe and recover the same company. |
| [M4 3D verification](#m4-3d-verification) | `beta.1` | 3 weeks | ⬜ Open | The [platform matrix](#platform-matrix) and performance checks pass. |
| [M5 Maintenance and CI](#m5-maintenance-and-ci) | `rc.1` | 1 week | ⬜ Open | Contributors and CI can reproduce the release checks. |
| [M6 Release and distribution](#m6-release-and-distribution) | `v2.0.0` | 1 week | ⬜ Open | The verified artifacts are published and the live smoke test passes. |

The initial estimate is ten weeks for one developer. The gates determine release readiness. [Deferred work](#deferred-work) stays outside those gates.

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

**Parallel work.** Four agents can independently [audit the prototype](#repo-002-separate-production-code-from-development-tools), [run an external station](#eng-001-run-a-single-station-outside-the-workspace), [verify two-tab recovery](#net-003-verify-two-tab-control-and-recovery) and [profile startup](#perf-001-resolve-startup-latency-and-meet-frame-budgets). Coordinate changes to Cargo features, Company types, browser bindings and shared CI workflows. Use a separate save directory or browser profile for each run.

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
  - Evidence — `07584d2` · `git ls-files` returned zero paths and `git check-ignore -v` matched probes under `target`, `dist`, `v2/{pkg,dist,node_modules,sim/target,captures}` and `tests/e2e/{node_modules,test-results}`. `python3 tools/validate_manifest.py` passed for 120 tiles, 18 vehicles and 11 effects without warnings.

### REPO-002 Separate production code from development tools

- [ ] **Open** · Unassigned
  - [ ] Trace tracked assets, unused dependencies, prototype code and duplicate simulation paths to their consumers. Record what stays and remove obsolete files and references together.
  - [ ] Preserve the [showcase and prototype](../v2/README.md#earlier-browser-prototype) where still consumed. Check `v2/sim` in [Cargo](../Cargo.toml), the [Wasm builder](../v2/tools/wasm.mjs) and shared `v2/bevy` geometry in the live view before retiring anything.
  - [ ] Rebuild art and run the affected authoring, site import, showcase and production checks. Confirm the release game uses the shared engine.

### REPO-003 Make development builds reproducible

- [ ] **Open** · Unassigned
  - [ ] Pin moving build dependencies and document the Bevy UI and Northstar patches, toolchain versions and lockfiles. Check fresh dependency resolution.
  - [ ] Reconcile [Cargo aliases](../.cargo/config.toml), [web packaging](../Makefile) and [npm scripts](../v2/package.json). Document one supported command per build, run, test and package operation.

### REPO-004 Resolve first-party licensing

- [ ] **Open** · Unassigned
  - [ ] Review provenance and redistribution rights for first-party code, art and audio. Record exceptions and preserve vendor and third-party notices.
  - [ ] Reconcile the MIT declarations in the root and crate manifests with the [GPLv3 license](../LICENSE) and [README](../README.md#license). Verify first-party `GPL-3.0-only` metadata and package notices before distribution.

### DOC-001 Verify the clean checkout

- [ ] **Open** · Unassigned · Needs REPO-001, REPO-002, REPO-003
  - [ ] Give players, contributors and embedders clear entry points. Correct stale setup instructions and identify the production game, development tools and generated files.
  - [ ] In a fresh clone follow only those instructions. Build, test, launch native and web, and run `make web`. Record the commands and confirm `git status --porcelain` is empty afterwards.

## M2 Embeddable engine and server

### ARCH-001 Check the existing headless dependency boundary

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Check the native engine and server graphs for either game package and for graphics, windowing and audio dependencies.
  - [x] Check the Wasm host graph for those presentation dependencies and `reqwest`.
  - Evidence — `07584d2` · Ran `cargo tree --offline --locked --prefix none -e normal,build` separately with `-p kwt-engine`, `-p kwt-server` and `--no-default-features --features host-protocols --target wasm32-unknown-unknown`. No forbidden matches using the [server](../.github/workflows/ci.yml) and [host](../tools/network/build-host.sh) checks. The Wasm host still builds through the root package.

### ARCH-002 Extract the headless company

- [ ] **Open** · Unassigned · Needs ARCH-001
  - [ ] Move Company, gameplay commands, observations and checkpoint ownership into `kwt-company`. Preserve old import paths with compatibility re-exports and move existing behavior tests with the code.
  - [ ] Switch the game and Wasm host to that library. Confirm one 30 Hz clock, matching financial and station outcomes, and a renderer-free dependency graph.

### ENG-001 Run a single station outside the workspace

- [ ] **Open** · Unassigned
  - [ ] Stabilize station construction, fixed stepping and metering. Extend the [station example](../crates/kwt-engine/examples/station.rs) into a standalone `single-station` consumer that shows sessions, energy and sales.
  - [ ] Supply portable map data for native and Wasm use. Run `cargo test --locked -p kwt-engine` and launch the consumer from an unrelated working directory with no implicit checkout paths. Test a missing or incompatible layout.

### SRV-001 Verify station coordination and recovery

- [ ] **Review** · Unassigned
  - [ ] Run `cargo test --locked -p kwt-server` and `sh tools/network/test-wasm.sh` against the [network interface](NETWORK_INTERFACE.md).
  - [ ] Confirm independent sites, ordered observations, rejected invalid targets and recovery of an active session without duplicate metering or settlement. Record the tested layouts.

### SRV-002 Exercise external Rust consumers

- [ ] **Open** · Unassigned · Needs ARCH-002, ENG-001, SRV-001
  - [ ] Provide `multi-site` and `company-host` examples covering commands, site switching, saving and restoration. Publish the supported Rust entry points and feature flags.
  - [ ] Run all three Rust examples from separate Cargo projects pinned to the candidate Git tag. Verify no hidden workspace patches, game dependencies or source edits are required.

### SDK-001 Check the existing Wasm host archive

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Install a local archive offline in a temporary consumer, compile strict TypeScript and verify manifest and binding hashes.
  - [x] Exercise OCPP 1.6J and 2.0.1 with OCPI, including restore and connector replacement.
  - Evidence — `sh tools/network/test-package.sh` passed on Node 22.24.0 with the local `kwt-host.tar.gz`, SHA-256 `91e20f1766cc851eae663896db73028a767749b94e789bdd926c0b9cd458f5cf`. Both runs recorded one start, one end, a restored session and a CDR. Repeat on the release archive in M6.

### SDK-002 Ship runnable host examples

- [ ] **Open** · Unassigned · Needs ARCH-002, SDK-001
  - [ ] Provide `wasm-host` and `protocol-host` examples using only the installed package. Demonstrate advancing, observing, command outcomes and restoring a company with its adapters.
  - [ ] Verify the [integration guide](PROTOCOL_INTEGRATION.md) in a fresh JS/TypeScript project. Keep credentials and private host files out of the public web root.

### SDK-003 Define the compatibility contract

- [ ] **Open** · Unassigned · Needs ARCH-002
  - [ ] Apply semantic versioning to supported public APIs. Document how command, snapshot, checkpoint, protocol and layout revisions relate to the game and host [release manifest](../tools/network/release.mjs).
  - [ ] Test matching and mismatched versions and layouts. Reject incompatible input with an actionable error, preserve the last valid state and document which checkpoints require the original binary.

## M3 Connected gameplay

Use the [connected play guide](CONNECTED_PLAY.md), [network controls](controls/network.md) and [HUD acceptance scenarios](HUD_PARITY.md). For each write, verify acceptance, refusal as an observer, a stale action after handoff or target replacement, and the confirmed result after restore.

### NET-001 Check the browser callback surface

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Compare the [Rust bindings](../v2/live/network/web.rs), [page integration table](CONNECTED_PLAY.md#page-integration) and generated game declarations.
  - Evidence — `07584d2` · Compared `js_name` exports with `export function` in the local `kilowatt_tycoon-*.d.ts` (SHA-256 `d396644446686d5bc9c7c7d6e404a9b39592f484ade3f3f3971dc15482acb13b`). All three list `networkSnapshot`, `networkControl`, `networkTakeIntents`, `networkPresent` and `networkDisconnect`. This checks names only.

### NET-002 Provide a working embedding page

- [ ] **Open** · Unassigned · Needs NET-001, SDK-002
  - [ ] Connect the regular `?network` game to a private host using the packaged `GameCompany`. Show initial snapshot, grant, incremental updates, optional interpolation, intent forwarding and disconnect.
  - [ ] Validate sender, scope and grant revision in the host. Reject raw trusted operations from the player. Demonstrate that opening another tab or a menu never adds ticks or pauses the company clock.

### NET-003 Verify two-tab control and recovery

- [ ] **Review** · Unassigned
  - [ ] Run `cargo v2-check network::tests` and the [two-tab test](../v2/tests/network-3d.mjs) using the [verification steps](CONNECTED_PLAY.md#verification). Verify independent site selection, request, handoff, release and a read-only observer.
  - [ ] Check malformed or stale frames, cursor gaps and disconnect mid-charge. Require a full resync and fresh grant, discard queued input and compare session identity, Wh and receipts after restore.

### NET-004 Complete connected charging operations

- [ ] **Open** · Unassigned
  - [ ] Inspect equipment, driver, visit, energy and session on each site. Admit or decline the fitted attempt, suspend and resume the same session, then stop it once.
  - [ ] Verify one receipt, no duplicate authorization and no stale Stop affecting the next driver. Use the [operations inventory](controls/operations.md) to cover shortcuts and inspector actions.

### NET-005 Verify prices and power against actual delivery

- [ ] **Open** · Unassigned
  - [ ] Exercise [pricing modes](controls/station.md) and a tariff boundary. Reconcile displayed rates, metered intervals, receipt and ledger on both tabs. Check another site stays unchanged.
  - [ ] Apply, change and clear operator limits. Verify kW and Wh with a 60 kW operator cap and 40 kW external cap. Clearing one must preserve the other. Test site import limits separately.

### NET-006 Complete fault response

- [ ] **Open** · Unassigned
  - [ ] Surface faults on the correct site and cabinet. Test remote recovery and on-site technician dispatch, including pending work, rejection and completion.
  - [ ] Rejoin during repair. Both tabs must show the same job, progress, cost and recovered state with one charge.

### NET-007 Audit connected controls and verify the packaged host

- [ ] **Open** · Unassigned · Needs NET-002, NET-003, NET-004, NET-005, NET-006
  - [ ] Review every Partial, Gap and Local risk entry in the [inventory](controls/README.md). Close core gaps. Hide unsupported actions or disable them with a reason, including aliases and notifications. Prevent false local confirmations.
  - [ ] Run `cargo test --locked --test control_inventory -- --nocapture`. Repeat the core two-tab scenarios on the packaged host. The existing test guest covers a separate integration path.

## M4 3D verification

Use the [architecture test guide](ARCHITECTURE.md#small-verification-loops), [native scenarios](../v2/README.md#verification-and-footage) and [browser tests](../tests/e2e/). Link each applicable control to an automated case or a recorded manual result. Inventory coverage alone cannot establish gameplay correctness.

### 3D-001 Make 3D the default and retain classic mode

- [ ] **Open** · Unassigned
  - [ ] Make plain `cargo run`, packaged desktop launches and browser Play open the live 3D game. Today plain `cargo run` starts in 2D.
  - [ ] Test explicit classic launch, `?view=2d#play` and F6 in both directions. Preserve the company, camera usability, active visits and work orders without extra simulation steps.

### 3D-002 Verify rendering and interaction

- [ ] **Review** · Unassigned
  - [ ] Exercise every production map, operator and equipment family. Check models, materials, lighting, character motion, cable contact, camera movement, occlusion, clipping and picking. Save comparable captures.
  - [ ] Exercise keyboard, mouse and touch, resize, display scaling, focus, long labels, overlays and hidden HUD. Confirm one action per input and no click through a menu. Start with `v2/tools/verify-live.sh --list`.

### QA-001 Play a solo company through multiple days

- [ ] **Review** · Unassigned
  - [ ] Start fresh, choose an operator, play or skip the tutorial, build, rotate, cable, cancel, sell and rebuild. Trace drivers through traffic, parking, charging, release and departure.
  - [ ] Check transformers, phase balance, caps, batteries, solar, utility bills, pricing, expenses and ledger totals. Close the day, expand to another lot and verify bookings, fleet work and challenges.

### QA-002 Verify repairs and persistence

- [ ] **Review** · Unassigned
  - [ ] Direct the hero, trigger faults, dispatch a technician and complete a Garage repair. Test tools, component replacement, cancellation and recovery with correct parts and cost.
  - [ ] Use disposable saves. Exercise manual save, morning checkpoint, mid-shift restart, next-day continue and [older company fixtures](../src/save/tests/compat.rs). Recover safely from damaged or incompatible data without overwriting the original.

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

### CI-001 Require fast checks on pull requests

- [ ] **Open** · Unassigned
  - [ ] Retain formatting, Clippy, unit tests, control inventory, asset and protocol checks in [workspace CI](../.github/workflows/ci.yml). Extend dependency and consumer checks to the extracted Company and add a production 3D browser smoke test.
  - [ ] Prove that changes in `src` and `crates` trigger affected 3D checks. The [prototype workflow](../.github/workflows/v2.yml) filters paths and its `npm test` glob misses the production `*-3d.mjs` suites.

### CI-002 Run production regression tests on merge

- [ ] **Open** · Unassigned · Needs SRV-002, SDK-002
  - [ ] Run `cargo test --locked --workspace --all-features`, the shared simulation and recovery suites, web packaging, offline package installation and the external consumer examples.
  - [ ] Explicitly run [Explore](../v2/tests/explore-3d.mjs), [Frostpeak](../v2/tests/frostpeak-3d.mjs) and [two-tab play](../v2/tests/network-3d.mjs) against the regular game. Build the Company guest first. Extend the Chromium-only runners for desktop Firefox. Retain traces, logs and screenshots on failure.

### CI-003 Schedule long regression checks

- [ ] **Open** · Unassigned
  - [ ] Run extended traffic, cable and weekly scenarios, seeded simulation replay, checkpoint recovery and visual comparisons nightly. Record seeds, layouts, build and capture settings.
  - [ ] Track performance trends on comparable hardware. Surface regressions with reproduction steps and distinguish hardware results from software rendering.

### CI-004 Provide one local release check

- [ ] **Open** · Unassigned · Needs CI-001, CI-002, CI-003
  - [ ] Add `make verify-release` using the same commands as CI. Fail on errors and identify checks requiring another OS, real hardware or a manual run.
  - [ ] Demonstrate a clean run from a fresh clone and a failing run for a broken fixture. Confirm the command leaves tracked files unchanged.

### DOC-002 Maintain contributor and release guides

- [ ] **Open** · Unassigned · Needs DOC-001, SDK-003, CI-004
  - [ ] Link setup, [architecture](ARCHITECTURE.md), embedding, verification and release instructions from the [README](../README.md) and [contributor guide](../CONTRIBUTING.md). Update moved source links and document module owners and supported interfaces.
  - [ ] Document version bumps, compatibility, artifact checks, deployment and rollback. Require behavior changes to update relevant tests and guides. Have another contributor follow the instructions and record any corrections.

## M6 Release and distribution

### REL-001 Check the existing web package manifest

- [x] **Done** · Codex · `v2` · 2026-12-19
  - [x] Recompute sizes and SHA-256 digests for the local pair and all listed browser and host bindings.
  - Evidence — Compared `target/kwt-web-release.json` with file sizes and Python `hashlib.file_digest`. Both archives, four browser entries and five host entries matched. Game SHA-256 `104a1f3f34786675c8923d14c2d7efc89d4d6fa2eed4f8602605223e48fbd4c9`, host as in SDK-001. This verifies the local pair only.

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
