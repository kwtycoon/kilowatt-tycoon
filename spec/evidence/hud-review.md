# First Street HUD review

The [capture script](../../v2/tests/hud-review-3d.mjs) compares one solo save and two connections to the same installed host. This is a review record for [3D-002](../V2_RELEASE_PLAN.md#3d-002-verify-rendering-and-interaction). Baseline approval is still open.

## Reproduce the station

On 2026-12-20 the Linux run used Xvfb, Mesa software rendering and the shipping 3D defaults. The [browser runner](../../tools/network/README.md#review-the-same-station-across-roles) writes a gallery and a JSON manifest in each browser’s `hud/review` folder. Keep those directories with their release pair.

| Input | Value |
| --- | --- |
| Game archive SHA-256 | `135e3f4699203117cff66885d3927d81867acfc1ab5dbf5960beb3f081c78fdb` |
| Installed host archive SHA-256 | `df7b931ecfeab2d751b4e00d6a5436bf655c5b9909ed502891a67a89479efd75` |
| First Street layout revision | `f1b48ee68c3deddbb5ad71da6bb41a652a3ecda57f74855a08067324d71384ec` |
| View | Home in perspective, 1280 × 720 with the mouse and 844 × 450 with emulated touch, scale 1 |
| [Fixture](../../v2/tests/first-street.mjs) | Doc, one 11.5 kW Level 2 at (6, 5), one 500 kVA transformer at (13, 1) |
| Time | Day one at 12:00 AM, sunny, 75 °F, no drivers or active faults. Setup advanced the host by five ticks. Both connections stayed at the same tick. |
| Company | Solo site 1 had $947,000. Both players saw site 24 and $1,001,500 after selling the original units and building one Level 2. |

## Side-by-side checks

Chromium 149.0.7827.55 completed all 66 captures in 908 seconds. Firefox 151.0 completed the same 66 views in 610 seconds on a repeat after the save was seeded on first navigation. All three roles reached the dock, inspector, notifications, Manage menu, six panels and feedback in each size. No host commands were submitted during the comparisons.

| Screen | What changed with the role |
| --- | --- |
| Dock | Solo offers Start day and speed controls. The controller can release control. The observer can request control. Both connected views show a site ID and network traffic. |
| Inspector | The same available charger appears in all three. The solo view offers Garage work and protection. Connected controls reflect the operator grant. |
| Notifications | The two connected views list sales of the original units and installation of the replacement. The first solo history is empty. The compact pass includes the earlier refusal in each tab’s own history. |
| Manage and Garage | All six panels can be reached. Solo opens the cable workshop. Both connections show the technician queue and the observer has a view-only label. |
| Operations and Reports | The cabinet count, connector type and visit totals agree. Company cash and the number of sites depend on the fixture. |
| Running costs and Pricing | The $0.45 energy price, idle rate and adjustment controls fit at both widths. A viewer can read the price without editing it. |
| Power controls and feedback | Network views include the operator cap. A locked charging power adjustment explains the required upgrade above the dock in all roles. |

## Installed game coverage

On 20 December 2026 the [installed browser suite](../../tools/network/README.md#verify-connected-play) ran 32 scenarios per browser on Linux Mesa. Chromium 149 passed 30 and Firefox 151 passed 23 on the first attempt. The remaining 11 passed on focused reruns. This table counts each scenario once per browser, using its last successful run. The archive columns show SHA-256 prefixes.

| Game | Host | Chromium | Firefox | What changed |
| --- | --- | ---: | ---: | --- |
| `135e3f4699203117` | `df7b931ecfeab2d7` | 31 | 25 | First Street archives above. Repeated the held-button handoff with touch, the gallery and Manage. |
| `135e3f4699203117` | `476e59489e9a18d9` | 0 | 4 | [Retry a timed-out observation](../../examples/connected/connect.js). Checked lead inspection, the lost breaker reply, drag placement and the closing meter. |
| `ae7803bc19c7e53e` | `476e59489e9a18d9` | 1 | 3 | [Keep the refusal for one replacement tick](../../src/network/feedback.rs). Both browsers completed the reboot and single-invoice test. Firefox also passed repair shortcuts and cart restocking. |
| **Total** | | **32** | **32** | [CI-002](../V2_RELEASE_PLAN.md#ci-002-run-production-regression-tests-on-merge) still requires a complete run against one release candidate. |

## Trial comparison

The earlier Chromium capture used game archive `b458d7a3cbb5cc40…` and host `8b32c479a575d7a6…`. The [report](../../v2/tests/hud-report.mjs) rejected this comparison. Three compact history screens matched exactly. Of the 63 changes, 11 early desktop views gained scenery after the capture began waiting for street assets, two workshop views caught the camera moving and 50 differences were confined to at most 15 × 17 pixels at Doc’s position.

### Repeat with the workshop camera settled

One Chromium run reached 53 images before the 20-minute limit. The isolated repeat finished all 66 in 19 minutes 54 seconds with the same archives and limit. The installed host received no gameplay writes. The [capture script](../../v2/tests/hud-review-3d.mjs) now waits for two seconds of camera movement at the game's per-frame cap before taking each solo Garage image.

The strict comparison against the 908-second run failed on 61 images. Five were identical. In both solo Garage views the camera moved closer to the charger while the buttons and prices stayed in place. Each of the other 59 changes affected at most 75 pixels around the operator or street scenery. In 20 compact views that included five pixels on the crossing at the far right. These are trial captures. Approval of a reference set remains open in [3D-002](../V2_RELEASE_PLAN.md#3d-002-verify-rendering-and-interaction).

The report stores pixel counts, bounding rectangles, originals and difference images. A one-pixel change still fails. Use the same browser and display settings when repeating the comparison. Inspect animation and loading changes before approving a reference.

## Branch comparison on 21 December 2026

The [`e706cb7` integration bundle](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50745498614/artifacts/17414534598) contained game `ca900d3e3742416115f86183eba2c97e603af518950f2890c541bc5d5793e32f` and host `4ee665287d7ffc8d897ce32525fb87da55306ede6561f167108640f5d6047353`. Ran the [HUD review](../../v2/tests/hud-review-3d.mjs) with Linux Mesa at 1×. Each browser captured eleven panels at 1280 × 720 and 844 × 450 in solo, controller and observer modes.

| Browser | Capture time | Game states matching `f358145` | Images with changes |
| --- | ---: | ---: | ---: |
| Chromium 149 | 12m 10s | 66 / 66 | 66 / 66 |
| Firefox 151 | 8m 47s | 66 / 66 | 66 / 66 |

Both browsers completed the capture checks without writing to the company. The [strict comparison](../../v2/tools/compare-hud.mjs) flagged all images. The largest differences were in the compact observer dock, with 23.65% of pixels changed in Chromium and 24.03% in Firefox. The [expanded street scenery](../../v2/live/terrain/streets/outskirts.rs) adds a court and seating at the edges of the lot. Spot checks confirmed the breaker controls appeared for the controller and stayed hidden for the observer. The older captures remain unapproved. Keep the baseline review open.
