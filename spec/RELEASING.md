# Releasing Kilowatt Tycoon v2

Use the [release tracker](V2_RELEASE_PLAN.md#m6-release-and-distribution) to record the source revision, artifact digests, test results, remaining risks and decision. A passing push to `main` publishes the browser game on Cloudflare. The [release decision](V2_RELEASE_PLAN.md#rel-004-decide-whether-to-ship) covers the desktop builds, browser game, SDK and tagged source together.

## Prepare a revision

1. Start from the [setup guide](../README.md#quick-start). Check the [module owners](ARCHITECTURE.md#components-and-ownership), [public interfaces](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades) and [protocol support](PROTOCOL_SUPPORT.md) for the changes being shipped. Include a regression test and update the relevant guide for each behavior change.
2. Set `[workspace.package].version` in [Cargo.toml](../Cargo.toml). The game, six Rust libraries and the control inventory test package inherit it. Run `cargo check -p kwt-engine --lib` once to refresh [Cargo.lock](../Cargo.lock). Review the lockfile diff for unrelated dependency changes. Update the version in the [integration guide](PROTOCOL_INTEGRATION.md#compatibility-and-upgrades). The [host packager](../tools/network/release.mjs) reads the version from the compiled Company.
3. Review the [separate interface and storage versions](README.md#contracts). Bump the affected version when its contract changes. Follow the [schema workflow](../tools/network/README.md#changing-the-embedding-contract) for SDK changes. Keep the previous binaries with their saves and checkpoints. There is no migration between incompatible formats.
4. Commit the reviewed changes. In a fresh checkout of the chosen commit, recheck `rustc --version` because directory overrides are local to a checkout. Record `git rev-parse HEAD`, check that `git status --short` is empty and use locked dependencies for verification.

## Verify the build

For a branch build, download the `kwt-web-integration` artifact from the [CI run](https://github.com/kwtycoon/kilowatt-tycoon/actions/workflows/ci.yml?query=branch%3Amain) for that SHA. Follow the [included instructions](../tools/network/integration.md) to check the digests, install the host offline and test two tabs. Check that the installed package's `gitHead` matches the run.

For a candidate, follow the [release pair prerequisites and commands](../tools/network/interop/README.md#verify-a-release-pair). With the default output directory, run these from the checkout root.

```sh
make web
node tools/network/release.mjs verify target
sh tools/network/interop/run.sh --browser chromium
make verify-release
git status --short
```

Keep `kwt-game-web.tar.gz`, `kwt-host.tar.gz`, `kwt-web-release.json` and the matching peer report together. Verification compares the archives, extracted files, entry points and bindings. A rebuild changes the evidence required for that pair. Record the checksums alongside the [platform results](V2_RELEASE_PLAN.md#platform-matrix). Exercise each extracted desktop build outside the checkout and test the [external Rust consumers](../tools/network/test_rust_consumers.py) against the same revision.

## Deploy and verify

- **Public game.** [CI](../.github/workflows/ci.yml) deploys the tested game on the current `main` commit to the [Cloudflare Worker](../tools/cloudflare/README.md). Verify [version.txt](https://kwtycoon.com/version.txt) and check that HTTP and www redirect directly to the HTTPS root domain. [GitHub Pages](../.github/workflows/deploy.yml) is a manual fallback only.
- **Release.** After approval, [tag the tested commit and publish](V2_RELEASE_PLAN.md#rel-005-publish-and-verify-v200) the verified files, checksums, source, examples, license, notices and release notes. Download them afresh and recheck the digests. Test a new game, Continue and a connected join using the published pair.
- **Private installations.** Serve only the unpacked game from the public origin. Install the matched host in a private process. Check [client compatibility](CONNECTED_PLAY.md#page-integration) before admitting a player. Keep credentials, checkpoints and peer traffic private.

## Rehearse rollback

Before switching versions, stop new work. Save a copy of the old game data and one consistent [host checkpoint](PROTOCOL_INTEGRATION.md#save-and-resume) with adapter state, outstanding commands and deliveries. Keep the old executable and archives. Rehearse on copies with peer connections disabled.

1. Restore the previous build with its own data. Check a live transaction, a handed-off command and an unacknowledged delivery. Compare IDs, UTC, meter totals, amounts billed and outcomes before reconnecting. Confirm a refused restore leaves the original files intact.
2. For production, use [Worker rollback](../tools/cloudflare/README.md) with the previous compatible deployment. Check the canonical origin against the previous SHA and verify all three redirects. To repeat the CI comparison, run the following in the previous checkout with its verified archive in `target/` and a fresh staging directory.

```sh
bash tools/cloudflare/stage.sh target "$(git rev-parse HEAD)"
bash tools/cloudflare/check.sh target/cloudflare https://kwtycoon.com
```

A Worker rollback changes the served files only. Browser saves stay on their original origin. Recheck Continue with a compatible save and record the [rollback evidence](V2_RELEASE_PLAN.md#rel-003-rehearse-upgrade-and-rollback) before resuming traffic.
