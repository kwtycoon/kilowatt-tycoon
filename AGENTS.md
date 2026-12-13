# Working on Kilowatt Tycoon

Follow [CONTRIBUTING.md](CONTRIBUTING.md) for the shared v2 checklist. See
[small verification loops](spec/ARCHITECTURE.md#small-verification-loops)
for the relevant gameplay scenarios.

## Keep the edit loop small

- Start with the crate and target that own the change. Use `cargo check --locked -p <crate> --lib`
  for compiler feedback. Go straight to a focused test if it will answer the question.
- For unit tests use `cargo test --locked -p <crate> --lib <filter>`. The engine's
  running station needs `--features northstar`. Also exercise the standalone
  engine when changing its feature-independent API.
- When moving between those three libraries, use `cargo sim-check` or
  `cargo sim-test <filter>` throughout the session. Include their integration
  tests with `cargo sim-test --tests`.
- For a protocol change select the adapter package and its test target, for
  example `cargo test --locked -p kwt-ocpp --test roundtrip`. Include the host
  contract checks when changing the embedding API.
- For `src/lib.rs` and its modules use `cargo test --locked --lib <filter>`.
  For `src/main.rs` or `v2/live/` use `cargo test --locked --bin kilowatt_tycoon <filter>`.
  Use `cargo v2-check` when the change spans both.
- Select the integration target before filtering. A name filter alone still
  builds unrelated executables. Check that the intended tests actually ran.
  - `cargo test --locked -p kwt-engine --features northstar --test simulation -- driver_plans::`
  - `cargo test --locked -p kwt-server --test network -- traffic::`
  - `cargo test --locked --test gameplay -- marina_test::`
- For controls and catalog links, `cargo test --locked --test control_inventory`
  reads the sources directly. Run the relevant behavior tests too.
- For disposable play use `KW_NO_SAVE=1 cargo v2-dev`. Keep persistence checks in
  an isolated save directory. For a rendered check use
  `v2/tools/verify-live.sh --logs-only smoke` or pick a scenario from `--list`.
  For browser iteration use `make web-dev`. Use normal Trunk builds to check
  art quality, compression or download behavior.
- Widen verification to affected callers before handing off. Preserve the full
  [release checks](tools/network/verify-release.sh) for release work. Report what ran
  and what remains unverified.

## Reuse builds

- Keep the checkout's existing Cargo target directory and profile across edits.
  A new directory per task, new rustflags, or changing feature sets can rebuild Bevy.
  Use `KW_VERIFY_DIR` for separate capture folders. If packaging needs distinct
  `CARGO_TARGET_DIR` values, point `CARGO_BUILD_BUILD_DIR` at the same absolute
  intermediate directory for each build in this checkout.
- When Cargo waits for another build, let it share the result. Avoid competing full
  builds on the same machine. Use `--timings` on the slow command to find the cost.
- Keep incremental compilation enabled for repeated local edits. Preserve other
  sessions' caches, builds, verification output and release pairs. Avoid routine
  `cargo clean` and deleting the Cargo registry.
- When adding test dependencies, compare `cargo tree --locked -e normal,build -f '{p} {f}'`
  with `cargo tree --locked -e normal,build,dev -f '{p} {f}'`. Check for feature changes in
  shared dependencies that force a second renderer build.
