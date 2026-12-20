# Local network measurements

On an Apple M2 Pro with 32 GiB RAM, ten independent Quick Charge Express worlds completed **54,000 of 54,000 scheduled network steps** across 3 trials. The highest ten-site p99 was **2.13 ms** against a 33.33 ms budget. The ten-site runner missed **1** deadline. The largest end-of-window backlog was 0.000 ms. Each network step advances every site exactly once.

## Method

Measured on 17 December 2026 on macOS-27.2.1-arm64-arm-64bit-Mach-O. The [release example](../crates/kwt-server/src/bench.rs) used the default game features plus `headless`, no rendering, no viewers, no protocol clients and no database. The coordinator stepped worlds sequentially on a monotonic clock at 30 Hz. No dedicated compute pool was installed. The machine also ran development and validation workloads, so timing includes host scheduling noise.

The [benchmark](../tools/network/benchmark.py) alternates one and ten worlds in separate processes. Each process warms up at 1× for 60 seconds, then measures 600 seconds at 1×. Four patient drivers arrive in a burst every 90 seconds, requesting 0.35 kWh each at two 150 kW pads. Random seed 42. Startup and accelerated final drain are separate from the active time percentiles. The runner retains late steps. A catch-up step starts after its scheduled time without a preceding sleep.

These measurements predate the server split. The current [benchmark runner](../crates/kwt-server/src/bench.rs) builds with `cargo build --locked --release -p kwt-server`.

## Whole-network timings

Durations and lag are in milliseconds. Step times exclude planned sleep. A miss counts a step finishing after the next scheduled boundary. The final column times the unpaced work needed to clear remaining visits.

| Trial | Sites | Startup | p50 | p95 | p99 | Max | On clock | Missed | Catch-up | Worst lag | End lag | Drain |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 1 | 1.76 | 0.197 | 0.439 | 0.728 | 8.812 | 18,000 | 0 | 0 | 0.000 | 0.000 | 24.97 |
| 1 | 10 | 16.97 | 0.728 | 1.432 | 2.133 | 12.632 | 18,000 | 1 | 1 | 3.614 | 0.000 | 142.68 |
| 2 | 1 | 1.97 | 0.130 | 0.339 | 0.408 | 11.825 | 18,000 | 0 | 0 | 0.000 | 0.000 | 27.38 |
| 2 | 10 | 17.13 | 0.369 | 1.264 | 1.634 | 21.895 | 18,000 | 0 | 0 | 0.000 | 0.000 | 162.30 |
| 3 | 1 | 1.74 | 0.106 | 0.342 | 0.599 | 10.357 | 18,000 | 0 | 0 | 0.000 | 0.000 | 26.76 |
| 3 | 10 | 17.04 | 0.608 | 1.505 | 1.784 | 14.328 | 18,000 | 0 | 0 | 0.000 | 0.000 | 160.25 |

## Process cost

Medians across runs. CPU is user plus system time over process lifetime, expressed in cores. Resident memory is in MiB. Steady RSS uses the median of roughly one-second samples after warm-up. Peak uses the process high-water mark. Growth is last minus first steady sample. Each process retains its trace for comparison.

| Sites | CPU | CPU/site | Steady RSS | RSS/site | Peak RSS | Growth |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 0.0052 | 0.0052 | 16.92 | 16.92 | 17.12 | -3.39 |
| 10 | 0.0226 | 0.0023 | 18.97 | 1.90 | 24.31 | -3.11 |

Subtracting the one-site medians and dividing by nine gives about **0.0019 cores and 0.23 MiB per additional site** in this fixture. Long-lived journal growth, a production CSMS, GPU costs and cloud capacity require separate measurements.

## Physical and financial checks

The initial 110-second 1× proof finished 3,300 steps with no misses and a 0.760 ms p99. Eight drivers arrived. Four remained at the mark and all eight completed and exited after drain. One queued driver followed this path.

| Event | Tick | Elapsed since preceding row |
| --- | --- | --- |
| Entered | 159 | — |
| Reached waiting tile | 412 | 8.43 s |
| Promoted | 1,202 | 26.33 s |
| Parked at charger | 1,485 | 9.43 s |
| Connector seated, 0 Wh | 1,771 | 9.53 s |
| First delivery | 1,772 | 0.033 s |
| Began retrieval, 350 Wh | 2,045 | 9.10 s |
| Departed bay | 2,360 | 10.50 s |
| Exited | 2,802 | 14.73 s |

The one- and ten-site trials produced identical per-site outcomes. Counters below include the warm-up.

| Per site | Arrivals | Paid | Exits | Active | Delivered kWh |
| --- | --- | --- | --- | --- | --- |
| Warm-up end | 4 | 2 | 1 | 3 | 0.7371 |
| Measurement end | 32 | 29 | 28 | 4 | 10.3187 |
| After 2,296 additional simulated steps | 32 | 32 | 32 | 0 | 11.2000 |

Peak queue was two. No driver abandoned. Each outlet recorded 5,600 Wh and 16 receipts. The site collected $5.04 and imported 12.1739 kWh including 0.9739 kWh of cabinet loss. The $25.81 utility calculation includes demand charges. The accelerated Dirtworks control independently settled 21 transactions and CDRs over 1,440 billed minutes with zero open energy and a balanced ledger.

The timed binary was built during E5–E6 from a working tree based on `0da499b573b4`, before the later service and protocol additions. Its SHA-256 was `1a2ec485dabf13da85bda941c292ee6df164d9d3f2ea95c0a2e5bf350f55da8d`. An unpaced release replay after integration matched all 640 transitions by tick and vehicle and every common outlet and energy field. Sixteen same-tick entries changed relative order between builds. Raw trace checksums across these builds therefore differ. The one- and ten-world replays of the integrated build agree byte for byte.

## Native networks

On 17 December 2026 the [release host](../crates/kwt-server/src/scale.rs) ran hundreds of First Street sites on the same M2 Pro. The host used the game’s Bevy systems with `headless` and the shared `kwt-engine` rules. One coordinator advanced every world sequentially at 30 Hz. Each site ran eight 50 kW cabinets, a 500 kVA service and eight drivers requesting 1.5 kWh each. Site starts were staggered over two seconds. No live sockets, browser, persistence or rendering were included in the process.

Both workloads powered every charger at the 40-second sample. The peaks were 88 MW and 176 MW respectively. The short run stopped during delivery. The 500-site repeat finished **4,000 visits, 4,000 receipts, 4,000 exits and 6,000 kWh**. Every step ran even after a late deadline.

| Sites | Chargers | Duration (s) | Startup (ms) | Mean step (ms) | Max step (ms) | Missed | Worst lag (ms) | End lag (ms) | Peak RSS (MiB) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 250 | 2,000 | 90 | 492 | 7.73 | 15.54 | 0 | 0.00 | 0.00 | 197.6 |
| 500 | 4,000 | 210 | 1035 | 13.39 | 42.24 | 6 | 11.96 | 0.00 | 403.7 |

Startup includes loading the maps and step one. Work excludes sleep and report serialization. The first run timed 2,699 further steps and the repeat timed 6,299. One compact JSON report was written per simulated second. Resident memory comes from `/usr/bin/time -l`. These single trials included other work on the machine. An earlier 500-site run finished the same visits but measured 605.63 s of process wall time for a 230 s monotonic window, with 1,354 late steps and 4.05 s maximum lag. That clock discrepancy prompted the repeat with idle sleep inhibited. No cause for the discrepancy was established.

The [control test](../tools/network/test_scale.py) separately stepped 250 sites for 270 simulated seconds without pacing. It viewed one site, limited another, changed subscriptions and then requested totals only. The limit expired on schedule. All 2,000 vehicles paid and exited, totaling 3,000 kWh and 2,000 ledger entries. Selected replies stayed below 1 MiB. Shared fleet and work order history can still enlarge a reply.

A separate unpaced four-site check over ten five-minute waves (`scale 4 2999 --unpaced`) recorded 320 arrivals, receipts and exits and 480 kWh. All 32 chargers powered vehicles in every wave, including after removal of the first 64 consumed arrivals at each site.

An additional 70-second local check used a Python client on the private `pump` pipe at 30 Hz with 500 sites. It requested one detailed site per tick and decoded the full reply. While viewing site 500, the client limited site 1’s first outlet to 3 kW, switched to site 1 and verified 44 → 3 → 44 kW across expiry. Network power changed by exactly 41 kW. The largest reply was 9,224 bytes. Mean round trip was 13.55 ms and p99 was 26.74 ms. There were 24 late steps with 55.59 ms worst lag and zero end lag. This ad hoc client used no protocol sockets.

[Reproduce the runs](../tools/network/README.md#hundreds-of-native-sites) with `scale 250 90` and `scale 500 210`. Both used a working tree based on `7fbc6f1`. The first binary’s SHA-256 was `fc514fc3856fe865a53da2b9f26e2790c2c6597bfb6290277987f7582175f3ea` and the repeat’s was `aaf0eb40a96afca459b681d00e951330082a33e6d2643397b91a2cf0fd421424`. Use these figures for the native workload only. Longer runs need separate measurements of retained postings, utility periods, calendar history and the connected adapters.

## Linked network Wasm

The [library consumer](../crates/kwt-server/examples/wasm_network.rs) uses the workspace `wasm-release` profile on `wasm32-unknown-unknown`. With Rust 1.100.0 and wasm-bindgen 0.2.114, the linked module contained the two source maps and tileset (42,961 bytes). The game art and browser renderer ship separately in the [game bundle](CONNECTED_PLAY.md#artifacts).

With [network identities, commands and event replay](NETWORK_INTERFACE.md), both test consumers ran in the filesystem-free guest. These measurements include the bindings for command results and event reads. The company guest also runs purchases, Hero orders and the game ledger.

| Test consumer | Wasm before binding | Wasm after wasm-bindgen | Wasm with gzip -n -9 | JavaScript |
| --- | ---: | ---: | ---: | ---: |
| [Network](../crates/kwt-server/examples/wasm_network.rs) | 3,281,608 B | 2,675,923 B | 929,732 B | 16,188 B |
| [Game company](../examples/wasm_company.rs) | 3,867,677 B | 3,215,059 B | 1,123,176 B | 25,593 B |
| [Company with OCPP and OCPI](PROTOCOL_INTEGRATION.md) | 5,199,947 B | 4,435,657 B | 1,487,122 B | 58,237 B |

The release package contains the independent host bindings, tests, declarations and manifest. The release manifest records the exact archive size and digest. The game ships separately. The previous Company test linked 9,915,529 bytes after binding. The [engine](../crates/kwt-engine/Cargo.toml) uses Northstar without its default features. The [game](../Cargo.toml) enables Northstar rendering for graphical builds. The build script checks the headless dependency tree on every host build. Both OCPP versions, a remote OCPI stop, checkpoint recovery and a cabinet replacement ran against the compiled module in a disposable local workerd test.

The earlier navigation comparison below used the smaller asset-only test API in both builds.

| Local build | Wasm after wasm-bindgen | Wasm with gzip -n -9 |
| --- | ---: | ---: |
| Workspace dependencies | 6,162,300 B | 1,604,920 B |
| Local experiment omitting Northstar debug rendering | 5,886,401 B | 1,553,462 B |

The earlier workspace build produced 7,465,819 bytes before binding generation. Both builds also emitted 15,422 bytes of JavaScript. The experiment omitted the gizmo and render dependencies while keeping pathfinding unchanged. Both passed the same [four-layout test](../tools/network/wasm.mjs), including the 60 kW limit, repeated mid-charge restores and a single 350 Wh Express sale. This isolated comparison measured a 3.2% compressed saving. The release also removes graphical dependencies from the rest of the company package. These sizes describe the test consumer only. Measure a host's actual linked program separately.

For the combined package, run `make web-host` and measure `target/kwt-host/kwt_host_bg.wasm`. The two Company builds write the same pre-binding example filename, so record that size before rebuilding the other variant.

Run [the Wasm check](../tools/network/README.md#run-the-network-without-a-filesystem), then measure `target/wasm-network/wasm_network_bg.wasm` with `wc -c` and `gzip -n -9c`. The experimental dependency changes are outside the workspace.

## Connected checks

A combined 1× run of the former Python pilot used the mixed two-site release host with five loopback OCPP 2.0.1 connections, the SQLite journal, OpenADR events and OCPI reads. During a 50 kW utility cap on Edison, DC-01 honored 20 kW and Santa Clarita stayed at 23 kW. Four terminal OCPP registers matched four OCPI CDRs at 5,000 Wh, 5,000 Wh, 500 Wh and 500 Wh. The tests also matched driver tokens across protocols. A signed-in viewer exported OCPP traffic with the test vehicle ID, followed that ID to the $2.25 CDR and checked the 5 kWh meter difference and 50 kW utility report in F2.

| Release run | Late ticks through last stop |
| --- | --- |
| Initial combined exercise | 0 |
| Token checks during native build and regression tests | 22 |
| Token checks with a browser | 2 |
| Final combined exercise | 1 |

The host catches up by running the next steps without sleeping. It retains metered work. These local observations include concurrent workloads and do not establish an unattended service guarantee. Separate debug socket runs during compilation saw 25 misses on 2.0.1 and six on 1.6J. All four transactions reconciled on both versions.

An additional independent localhost CSMS harness used `ocpp-rpc` 2.2.1 with strict message validation. Each protocol registered five stations, authorized four remote starts, reported metered delivery and completed four remote stops. Both versions passed strict message validation twice. The initial pair had no missed ticks. A repeat had three late ticks on 2.0.1 and none on 1.6J. The harness was an ad hoc check, separate from the checked-in loopback tests.

These are local fixture results. The [online test](../tools/network/test-online.mjs) covers the same three protocols with the host that replaced the pilot. The same workload with ten connected sites, independent partner qualification, long-duration storage and a candidate hosting environment remains to be measured.
