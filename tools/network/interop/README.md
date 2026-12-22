# Independent charging protocol checks

Run this from the repository root on Linux after `make web`.

```sh
sh tools/network/interop/run.sh
node tools/network/release.mjs verify-peers "${CARGO_TARGET_DIR:-target}"
```

The runner replaces `kwt-interop.json` beside the two archives only after a successful exchange with both peers. It removes the previous result before a new run and rechecks the archive hashes afterwards. The report contains the source commit, UTC time, archive digests, peer versions, optional browser and synthetic readings. Keep it with the manifest. `verify-peers` works offline with Node and Python 3. It rejects missing evidence, a different release pair or incomplete results. The [archive check](../verify_archives.py) also compares every file under `kwt-game-web/` and `kwt-host/` with the matching archive. Keep test reports outside both directories. It checks consistency. It cannot attest who ran the test. Repeat the live run for the release candidate.

For an existing build, point `CARGO_TARGET_DIR` at the directory containing `kwt-web-release.json`, both archives and their unpacked directories. Use Node 22.24 or 24, npm, Git, OpenSSL, Rust 1.96 or newer, a C toolchain and uv with Python 3.12. The [runner](run.sh) verifies the package pair and installs the host archive offline in an empty consumer. It needs network access to obtain the independent peers and their dependencies. It builds the test-only Rust binary under the target directory. It creates temporary test keys, a virtual environment and a detached upstream checkout and removes them on exit.

To watch both sites in the real game, install the [browser prerequisites](../README.md#verify-connected-play) and add `--browser chromium` or `--browser firefox` to the command. The [browser check](../../../v2/tests/interop-3d.mjs) connects the ordinary controller and observer to the supplied host, selects a different station in each tab and compares aggregate power, energy and the cabinet meters with the same physical frames used by the peer test. The controller also sets a 60 kW limit on DC-01 through the inspector. With the CSMS cap active the inspector must show an effective 20 kW and an operator setting of 60 kW. Clearing the player setting leaves the CSMS in control until it clears its own profile. On headless Linux the runner uses Xvfb and Mesa.

* [EVerest ocpp-csms](https://github.com/EVerest/ocpp-csms/tree/3f3240c505df906867833ba63fd0fb28fba9ade8) runs its unmodified 1.6 and 2.0.1 central systems. [The controller](csms.py) selects the upstream class and invokes its management API. OCPP calls and results cross five negotiated loopback WebSockets per run. EVerest approves online requests. Denial uses its configuration and SendLocalList calls to install a blocked token before the next arrival.
* [ocpi-kit 0.10.0](https://docs.rs/ocpi-kit/0.10.0/ocpi_kit/) runs its registration client, typed modules, eMSP test peer, receiver stores and callback router over HTTPS. [The eMSP process](emsp.rs) initiates requests and records typed callbacks. [The host](roaming.mjs) authenticates the test partner, discovers receiver URLs, forwards the unmodified JSON payloads and acknowledges deliveries. Trust the ephemeral CA only for this test. All exchanges use synthetic identities on loopback.
* The pipes select operations and read observations. [Assertions](reconcile.mjs) compare the actual responses, peer stores, register samples, company journal, adapter readings and receipts. These checks cover the two-site exercise: Express with `DC-01` and `DC-02`, and First Street with `AC-01` to `AC-03` (see the [M2 trace](#m2-trace)). They do not certify a deployment, online refusal handling, TLS for OCPP, certificate provisioning or every action in the [support matrix](../../../spec/PROTOCOL_SUPPORT.md).

## eMSP regressions

To drive an installed Company with an independent OCPI 2.3.0 eMSP, run the following from the repository root after [web setup](../../../README.md#wasm).

```sh
make web-host
sh tools/network/interop/run.sh --emsp-only
```

For an existing host, skip the build and set `CARGO_TARGET_DIR` to the directory containing `kwt-host.tar.gz`. Use the Node, npm, OpenSSL and Rust prerequisites above. The runner installs the archive offline and uses temporary HTTPS certificates on loopback. Cargo needs the peer dependencies on the first run. To reuse a peer build across host directories, set `KWT_INTEROP_TARGET` to an absolute path.

The [17 cases](emsp-test.mjs) run without a CSMS, game or browser. The independent [ocpi-kit peer](emsp.rs) validates typed responses and stored objects. Tests compare them with the actual connector, meter and restored Company. The full run includes these cases before the two-site test. Its format 2 report records the passing count, effective profile changes and any expected peer errors. Skipped cases fail verification. Running only these cases leaves `kwt-interop.json` untouched.

| Exchange | Observed result |
| --- | --- |
| Discover, register, refresh and unregister | Eight endpoints. The individual location, EVSE and connector matched the inventory after credential rotation. Unregister invalidated the grant. |
| Push, patch, pull and authorize tokens | Two one-item pages could not overwrite a newer revocation. An uncached EMAID authorized online. A blocked token and an unknown token (2004) drew no power. The UID `card/2?x=1#%2F` survived both directions. |
| Lose an authorization reply and restart | A valid ALLOWED_OFFLINE card admitted the driver. NEVER refused the same fallback. |
| Start before plug-in | Only the bound visit could start. For an absent driver there was no result at 59 simulated seconds, then one TIMEOUT at 60 and no bill. |
| Reserve, extend, restart and plug in | One session ID and no second authorization. The CDR began at the first hold. RESERVATION_TIME ended at plug-in and carried no tariff. Priced ENERGY matched the meter. POWER stayed in the Session under the [2.3.0 CDR rules](https://github.com/ocpi/ocpi/blob/2.3.0-ed2/mod_cdrs.asciidoc). |
| Cancel from either side | Repeated cancellation returned UNKNOWN_RESERVATION. Operator cancellation delivered CANCELED_RESERVATION to the extension's callback URL. Neither produced a CDR. |
| Change preferences and profiles | REGULAR paced a 1 kWh request toward departure. A 3,500 W cap took precedence until cleared. FAST released pacing. An absolute schedule changed from 10.5 A to 20 A across restart and expired. GET, POST results and PUT updates matched the outlet. Clearing the expired schedule returned UNKNOWN without a new update. |
| Stop, replay and unlock | Replaying a settled stop caused no second callback or charge. Unlock on an unpowered connector completed after disconnection. |

Tested 2026-12-20 UTC on Linux with Node 22.24.0 and ocpi-kit 0.10.0. The optimized host built from [`d9e6901`](https://github.com/kwtycoon/kilowatt-tycoon/commit/d9e6901858df23683e198435cba10bb2965911c6) had SHA-256 `9f13a26381a4ae2a45a81c2cafc0978013edb5f67d7c2aa91d49acd2caea5d2a`. The same installed archive passed both [combined peer tests](test.mjs) with the pinned EVerest checkout. Each run matched four sales, four CDRs, $3.97 of energy, one refusal, four callbacks and two active schedule updates. The candidate still needs a fresh paired run.

**Peer limitation.** EVerest's OCPP 2.0.1 server accepted `NotifyChargingLimit` at 3,500 W and returned `CALLERROR NotImplemented` for `ClearedChargingLimit`. The [WebSocket check](link.mjs) passes that error to the station and records it separately. [Reconciliation](reconcile.mjs) checks the exact exchange, the restored 11,500 W profile and a single settlement. Other call errors fail the test.

**Related checks.** The [package suite](../test-package.sh) passed 65 tests, including 22 report checks. Both [workerd runs](../workerd/test.py) restored exactly with the optimized host. A separate [Chromium test](../../../v2/tests/pricing-3d.mjs) matched both inspectors, six price periods and the ledger with an existing interface 9 game build. The second tab timed out on the first run and passed on retry with the same timeout.

The [support matrix](../../../spec/PROTOCOL_SUPPORT.md#ocpi-230) lists supported operations and limits. The [integration guide](../../../spec/PROTOCOL_INTEGRATION.md#connect-an-emsp) covers partner scope, admission and host responsibilities.

## Verify a release pair

Use a clean checkout of the same revision that built the archives. Follow the [web setup](../../../README.md#wasm), [browser prerequisites](../README.md#verify-connected-play) and [Linux workerd setup](../../../spec/PROTOCOL_INTEGRATION.md#verify-the-installed-host-in-workerd). Install the native build dependencies, rustfmt, Clippy and the [Java SDK prerequisites](../../../sdk/java/README.md). With an active Python 3.12 virtual environment, run the following from the repository root.

```sh
python3 -m pip install -r tools/network/requirements.txt
npm ci --prefix tests/e2e
make web
sh tools/network/interop/run.sh --browser chromium
make verify-release
```

For an existing pair and report, skip the build and peer run. Set `CARGO_TARGET_DIR` to their directory. Optionally set `KWT_NATIVE_TARGET_DIR` to a separate Cargo cache for native tests. On Linux use the native `WORKERD` executable. On other platforms the command prints the outstanding Linux check.

[The local check](../verify-release.sh) verifies the report before running any suites. It runs the installed TypeScript and JavaScript examples, workerd recovery on Linux, asset and site checks, formatting, Clippy, workspace tests, multi-site replay, external Rust consumers, network tests, OCPP schema checks and the [Java SDK check](../../../sdk/java/check.sh). It runs the production game in Chromium and Firefox against both installed Wasm and native Rust hosts. It then runs the [phone and tablet suite](../../../tests/e2e/README.md#ci-integration) and verifies that the release pair is unchanged. Failure stops the check. Browser artifacts stay under `browser-tests/` in the build directory.

Keep the [full CI jobs](../../../.github/workflows/ci.yml), [platform and hardware checks](../../../spec/V2_RELEASE_PLAN.md#platform-matrix), manual comparisons, extended trial and candidate decision separate. A successful local check covers this pair only.

## First Street power checks

The [accelerated scenario](test.mjs) uses the same two cars as the [server test](../../../crates/kwt-server/src/tests.rs). At First Street each cabinet offers 11.5 kW. The EV9 draws 10.9 kW and the Ioniq 6 draws 11 kW, for a total of 21.9 kW.

Setting a 3,500 W profile reduces the EV9 to 3.5 kW. When the profile clears, OCPI must report 11,500 W available and the EV9 must draw 10.9 kW again. The Ioniq 6 delivers a second check on the meter. Its 93 seconds at 11 kW should yield 284.167 Wh. Charging at the cabinet rating would produce the same 13-cent bill, so the [report verifier](evidence.mjs) checks both energy and price.

## M2 trace

This earlier run predates the vehicle-specific AC limits. Its First Street readings describe the archived build below.

Tested 2026-12-19 UTC with Linux, Node 22.24.0, Python 3.12, ocpp 2.0.0 and websockets 13.1. The EVerest revision above pins Josev at `6aaaacf690008217bd094447d91c2a723c6261ee`. Chromium 149 and Firefox 151 used Mesa on Linux. Both browsers ran a controller and an observer against the same installed host for each OCPP version. The two `kwt-interop.json` reports matched on every cabinet, reading and receipt.

* Source [`158efa0`](https://github.com/kwtycoon/kilowatt-tycoon/commit/158efa000eae60e45c633b1d5fa6a6f16872756f)
* Host SHA-256 `73fdfd149242c9ce493cee75ebc28744ea607bf612142155809d2c004a408f8f`
* Game SHA-256 `35680bb89f1593af6f2b60f85020e965ee95945142993b2957ca59decb3be38c`

| Operation | Expected | Observed in each run |
| --- | --- | --- |
| Boot, heartbeat and admission | 5 registered cabinets, 4 allowed visits, 1 denied | All five booted and sent heartbeats. The second attempt on DC-01 was refused before energy or payment. |
| At 95 s, cap DC-01 at 20 kW and withdraw AC-03 | DC-02 takes the released capacity. AC-01 and AC-02 stay at 11.5 kW | DC loads went from 138 and 19.32 to 20 and 137.32 kW. The other site held at 23 kW. |
| Apply a 60 kW setting in the game and a 20 kW profile at the CSMS | The inspector distinguishes the operator setting from the effective cap | DC-01 delivered 20 kW. The controller saw both limits and cleared the 60 kW setting. Delivery returned to 138 kW after both limits cleared. |
| Reconnect DC-01 during the cap, restore AC-03, clear cap, remotely stop DC-01 | Same transaction, no duplicated start, continuous billing | DC loads returned to 138 and 19.32 kW, then 0 and 138 kW. One receipt on DC-01. |
| Discover OCPI 2.3.0, exchange credentials, page by one, round-trip an RFID token | 8 interfaces, 2 locations, 5 EVSEs, 7 connectors, 2 tariffs | All present. AC-03 changed to INOPERATIVE while the four other EVSEs stayed CHARGING. |
| Read 4 active sessions. Set, query and clear a profile on AC-01, stop AC-02 | 4 immediate replies followed by 4 distinct callbacks | All accepted. Readback 3,500 W. AC-01 returned to 11.5 kW, AC-02 went to zero. |
| Settle, restore, resend the same stop | One CDR per sale. No duplicate command or income | 4 CDRs matched the completed sessions on both push and pull. $3.97 of energy and two local $0.02 idle fees posted once. |

The network code is `E01`. Each row below used connector 1, attempt 1 and physical session 1 on its own cabinet. Joining by transaction number alone would conflate four different visits. OCPP 1.6J shows the number issued by the CSMS. OCPP 2.0.1 shows the station ID for the transaction and inclusive sequence range.

| EVSE | 1.6J number | 2.0.1 ID and sequence | Wh measured | Energy charge |
| --- | --- | --- | ---: | ---: |
| E01-1-1 | 1 | `1-1` · 0–87 | 3,034.444 | $1.37 |
| E01-1-2 | 1 | `2-1` · 0–194 | 5,000 | $2.25 |
| E01-2-1 | 1 | `1-1` · 0–161 | 500 | $0.22 |
| E01-2-2 | 1 | `2-1` · 0–94 | 297.083 | $0.13 |

The test matched 532 periodic 1.6J registers and 540 2.0.1 registers including start and end. [Rounding and meter tolerances](../../../spec/PROTOCOL_INTEGRATION.md#reconcile-a-charge) apply. Rerun against the exact candidate and copy only the redacted summary, digest, source revision and date into the [release evidence](../../../spec/V2_RELEASE_PLAN.md#protocol-interoperability-gate).
