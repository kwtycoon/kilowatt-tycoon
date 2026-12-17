# Local network measurements

On an Apple M2 Pro with 32 GiB RAM, ten independent Quick Charge Express worlds completed **54,000 of 54,000 scheduled network steps** across 3 trials. The highest ten-site p99 was **2.13 ms** against a 33.33 ms budget. The ten-site runner missed **1** deadline. The largest end-of-window backlog was 0.000 ms. Each network step advances every site exactly once.

## Method

Measured on 17 December 2026 on macOS-27.2.1-arm64-arm-64bit-Mach-O. The [release example](../examples/network/bench.rs) used the default game features plus `headless`, no rendering, no viewers, no protocol clients and no database. The coordinator stepped worlds sequentially on a monotonic clock at 30 Hz. No dedicated compute pool was installed. The machine also ran development and validation workloads, so timing includes host scheduling noise.

The [benchmark](../tools/network/benchmark.py) alternates one and ten worlds in separate processes. Each process warms up at 1× for 60 seconds, then measures 600 seconds at 1×. Four patient drivers arrive in a burst every 90 seconds, requesting 0.35 kWh each at two 150 kW pads. Random seed 42. Startup and accelerated final drain are separate from the active time percentiles. The runner retains late steps. A catch-up step starts after its scheduled time without a preceding sleep.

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

## Connected checks

The [combined 1× run](../tools/network/combined.py) used the mixed two-site release host with five loopback OCPP 2.0.1 connections, the SQLite journal, OpenADR events and OCPI reads. During a 50 kW utility cap on Edison, DC-01 honored 20 kW and Santa Clarita stayed at 23 kW. Four terminal OCPP registers matched four OCPI CDRs at 5,000 Wh, 5,000 Wh, 500 Wh and 500 Wh. The tests also matched driver tokens across protocols. A signed-in viewer exported OCPP traffic with the test vehicle ID, followed that ID to the $2.25 CDR and checked the 5 kWh meter difference and 50 kW utility report in F2.

| Release run | Late ticks through last stop |
| --- | --- |
| Initial combined exercise | 0 |
| Token checks during native build and regression tests | 22 |
| Token checks with a browser | 2 |
| Final combined exercise | 1 |

The host catches up by running the next steps without sleeping. It retains metered work. These local observations include concurrent workloads and do not establish an unattended service guarantee. Separate debug socket runs during compilation saw 25 misses on 2.0.1 and six on 1.6J. All four transactions reconciled on both versions.

An additional independent localhost CSMS harness used `ocpp-rpc` 2.2.1 with strict message validation. Each protocol registered five stations, authorized four remote starts, reported metered delivery and completed four remote stops. Both versions passed strict message validation twice. The initial pair had no missed ticks. A repeat had three late ticks on 2.0.1 and none on 1.6J. The harness was an ad hoc check, separate from the checked-in loopback tests.

Reproduce the checked-in tests from the [pilot guide](../tools/network/README.md#verify). These are local fixture results. The same workload with ten connected sites, independent partner qualification, long-duration storage and a candidate hosting environment remains to be measured.
