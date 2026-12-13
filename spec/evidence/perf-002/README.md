# Two-hour gameplay soak

[PERF-002](../../V2_RELEASE_PLAN.md#perf-002-run-a-two-hour-gameplay-soak) passed on 2026-12-20, 06:26–08:26 UTC. The [manifest](kwt-web-release.json) identifies the production game and installed host built from [2176a26](https://github.com/kwtycoon/kilowatt-tycoon/commit/2176a2658663f55d5224a7734becbb145b5e9531). The browser test used the corrected [HUD comparison](../../../v2/tests/company-page.mjs) described below. The [raw measurements](soak.jsonl) include all 120 samples, 24 reconciliations and the final elapsed time of 7,200.128 seconds.

## What passed

The [scenario](../../../v2/tests/soak-3d.mjs) alternated between two Express sites every five minutes. The player dispatched through the game inspector. The host ran at 30 ticks per second for 216,000 ticks. Each round checked four arrivals, the meter, unique completed sessions, one technician invoice, sales, ledger and event cursor. Each of the 24 restores reproduced the business report, calendar, cash, meter and cursor. The browser reported no uncaught errors.

| Measure | Final result |
| --- | ---: |
| Receipts | 96 |
| Delivered energy | 192,000 Wh |
| Charging sales | $86.40 |
| Connector release fees | $1.92 |
| Repair bills | 24 × $201.04 = $4,824.96 |
| Cash after the two initial upgrades | $990,000.00 |
| Closing cash | $985,263.36 |

## Rendering and memory

Chromium 149.0.7827.55 ran at 1600 × 900 on Xvfb with ANGLE, OpenGL 4.5 and Mesa 25.2.8 llvmpipe (LLVM 20.1.2, 256 bits, three software rendering threads). The shared Linux machine used Ubuntu 24.04.5, kernel 6.8.0-155-generic x86_64, an Intel Xeon E-2278G (8 cores, 16 threads) and 62.4 GiB RAM. Node was 22.24.0 and Rust was 1.100.0. Other workloads were active. Use [PERF-001](../../V2_RELEASE_PLAN.md#perf-001-resolve-startup-latency-and-meet-frame-budgets) for the hardware frame budget.

Each row groups readings by simulation tick. Memory and p95 columns show medians of the sample values. Browser memory is proportional set size across the browser process tree. Host memory is resident set size for Node, including the runner. Frame intervals come from `requestAnimationFrame`.

| Minutes | Samples | Frames | Browser MiB | Host MiB | Median p95 ms | Worst ms |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 0–30 | 29 | 5,556 | 1,721 | 209 | 283.4 | 1,799.8 |
| 30–60 | 30 | 6,592 | 1,756 | 217 | 283.4 | 383.3 |
| 60–90 | 30 | 6,572 | 1,791.5 | 221 | 283.4 | 333.3 |
| 90–120 | 31 | 6,606 | 1,798 | 225 | 283.4 | 416.6 |

The browser peaked at 1,826 MiB and ended at 1,780 MiB. Node rose from 192 to 228 MiB. Its median increased by 4 MiB in each of the last two intervals. The JS heap peaked at 73.1 MiB. Checkpoints fluctuated between 160,636 and 191,552 bytes, ending at 172,756. Recheck the Node trend in longer sessions and on the candidate build.

## Reproduction

Build the same revision or unpack both matching packages beside the manifest. Keep the fixed test helper when replaying this build. From the repository root, with the [browser prerequisites](../../CONNECTED_PLAY.md#verification) installed, run the following.

```sh
node tools/network/release.mjs verify "${CARGO_TARGET_DIR:-target}"
python3 tools/network/check_game.py --browser chromium --soak 120
```

The runner verifies both archives before launch and writes `browser-tests/chromium/soak.jsonl` under the build directory. The game uses the installed Wasm host through the snapshot and command bridge. The [installed HTTP check](../../V2_RELEASE_PLAN.md#net-007-audit-connected-controls-and-verify-the-packaged-host) tests the network transport separately.

The first attempt timed out during round 17. The old test compared the meter in double precision with the shortest decimal representation of a single-precision HUD value. Replaying the same sequence at tick 144,810 gave 128,247.88887798786 Wh on the host and 128.2479 kWh in the HUD. The difference of 0.000011122 kWh exceeded the old 0.00001 kWh tolerance. Both values round to exactly 128.24789428710938 kWh at the game's precision.

The corrected test compares the two single-precision readings exactly. In Chromium it accepted the frames at ticks 144,810, 150,210 and 150,570 and rejected each with a 1 Wh change to the meter. A separate fast replay through 216,000 ticks found 19 false mismatches under the old comparison and zero with the corrected comparison. Whole-session energy, receipt uniqueness, money and restore comparisons stayed exact throughout the full rerun.

| File used for the passing run | SHA-256 |
| --- | --- |
| `kwt-web-release.json` | `3ce8c1d9b94f22dff7bdd06e7390ee8f74a9291da8e9977e1a184a39550baa10` |
| `soak.jsonl` | `b4b504e99fdf2d18543180b9886581a9e633b6bd23e3bf0069ad81a084e56b36` |
| `v2/tests/company-page.mjs` | `a5881aa86f4c3d0fe12e910a970f2f40327fc4752576dcfd8e88a00591956c11` |

