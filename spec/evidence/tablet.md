# Tablet checks

The 20 December 2026 report concerned build `d9e6901`. A player reported a flashing grid of squares across the whole tablet screen. **The hardware check is open.** The duplicate charger purchase found in CI was a separate input bug.

## Recheck on the affected tablet

Record the device, OS, browser and the [published version](https://v2.kwtycoon.com/version.txt). Use a test company. Compare the same First Street view at [default resolution](https://v2.kwtycoon.com/#play) and [low resolution](https://v2.kwtycoon.com/?quality=low#play).

| Setting | Solo | Connected | Drawing buffer at 1180 × 820 and 2× |
| --- | --- | --- | --- |
| Default | `/#play` | `/?network#play` | 2360 × 1640 |
| Low | `/?quality=low#play` | `/?network&quality=low#play` | 1180 × 820 |

Check the operator picker, the stationary lot, a camera pan and the Pricing panel. Rotate the tablet, return to landscape and tap Pricing again. Record whether the squares cover the controls, stay fixed when the camera moves or change with the graphics setting. A short recording can show flashes that a screenshot misses.

The [low setting](../MOBILE.md#tablet-graphics) uses one light list and disables FXAA. The published `d9e6901` build predates this option. Removing the parameter restores normal rendering.

## Garage lighting

On 21 December a second report showed a grid across the 3D scene behind the Garage controls. The canvas was 1280 × 648. Strong edges were spaced about 71 pixels horizontally and 72 pixels vertically. That matches the 18 × 9 screen tiles in the default light grid. Software rendering did not reproduce the flashing itself.

The check used Ant at First Street, Bay 04, with cable A cut and cable B at 0% wear. Chromium on Linux read the active WebGL light buffer in the downloaded games.

| Build | Input | Light grid (columns × rows × depth) |
| --- | --- | --- |
| [`51780ca`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50712048474) | Touch, default | 18 × 9 × 24 |
| `51780ca` | Touch, low | 1 × 1 × 1 |
| [`4341555`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50715887718) | Touch, default | 1 × 1 × 1, including after resize |
| `4341555` | Mouse, no touch, default | 18 × 9 × 24 |
| [`dea344c`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50723197489) | Touch, default, downloaded and deployed | 1 × 1 × 1, including after resize |
| `dea344c` | Mouse, no touch, default | 18 × 9 × 24 |

In the same scene, WebKit 26.5 on Linux accepted taps but reported zero touch points. The browser exposed a coarse pointer. The updated camera used one light list before and after resizing. The affected physical tablet still needs the checks above.

The [Garage regression test](../../tests/e2e/specs/web-quality.spec.ts) opens a service shift through the welcome screen. At 1280 × 648 drawing pixels it checks the active camera on desktop and a 2× tablet. Both passed on the `4341555` archive. On the affected tablet, reload the default game, select Ant, open a company on service shift and check the pavement, cabinet and bollard at Bay 04. Recheck after rotating back to landscape. Keep the hardware item open until that run is confirmed.

## What the browser checks established

Chromium 149 and WebKit 26.5 ran on Linux with software rendering and emulated touch. The viewport was 1180 × 820 at 2×. Neither browser showed the reported grid in screenshots or in 312 sampled frames across the published game and the first local low setting. The frames sampled the canvas at 590 × 410 before browser composition. Changes during a pan followed the crossing and bay markings. These samples cannot rule out brief flashes during presentation on a physical display.

| Build | Game archive SHA-256 prefix | Host archive SHA-256 prefix | Result |
| --- | --- | --- | --- |
| Initial local comparison | `303f3265c90cbbc6` | `476e59489e9a18d9` | Both browsers reopened Pricing after a resize at both settings. |
| Local `3b22bff` with the pointer change | `65a144461c8c5a7b` | `cb31982a8481d0be` | The interface 10 pair passed manifest verification, extraction, offline host installation and loopback startup. |
| [Published `b3fbf76`](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50658869398) | `0a3760ecaf9bc91b` | `f0ca95acca48299d` | All 16 CI jobs passed. The downloaded ZIP matched GitHub’s SHA-256 digest. Both inner archives passed verification and the offline SDK checks passed. |

On 20 December, WebKit loaded the public `b3fbf76` build with `quality=low` at 1180 × 820, resized to 1068 × 724 and reopened Pricing at the original size. The drawing buffer matched the viewport throughout. Chromium opened both saved company menus at the default 2× resolution and cancelled replacement in each. Two Pixel 7 landscape runs against the downloaded game checked the charger purchase, transformer, receipt, day close and second site.

On the updated game, the [Chromium resize test](../../tests/e2e/specs/web-quality.spec.ts) verified a 1× buffer at both 1180 × 820 and 1024 × 720 and entered the tutorial by touch. WebKit restored the original dimensions and reopened Pricing. Two low graphics Chromium tabs exercised the [installed host flow](../../v2/tests/embedded-3d.mjs). The observer saw a private refusal, the controller's price change applied once after a lost reply, and control switched tabs.

## Connected input after a resize

On 21 December 2026 the [`61242cf` web bundle](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50731690305/artifacts/17408634405) passed this check on Linux with Mesa software rendering. Chromium 149 used 1× and Firefox 151 used 2×. Both used touch and mouse input in the same browser context. Firefox repeated the full sequence with the [`8384df9` bundle](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50735170632/artifacts/17411135185) and the longer labels in step 4.

1. Open two Express stations in the [installed host](../../v2/tests/installed-company.mjs). Start at 1024 × 576 and open Manage station → Pricing. Resize to 844 × 390 while it stays open. All 28 visible controls fit. The drawing buffers were 844 × 390 and 1688 × 780 respectively.
2. Tap the energy price plus sign once. Change focus to another tab, return, and click minus with the mouse. The host received one action per press, from 45 to 50 cents per kWh and back to 45. The other station stayed at 45.
3. Dismiss the panel with Escape. Hide the HUD with F8 and tap where Manage station had been. Only the HUD returned. Resize to 1100 × 620 and reopen and close Manage station. The host still had exactly two commands.
4. Repeat with station IDs `1000000024` and `1000000041`. At 844 × 390, the selector showed the complete IDs under the shared station name. Switch by touch and return by mouse. The correct station opened each time and the host received no extra commands.

These checks cover input and layout. The [physical tablet recheck](#recheck-on-the-affected-tablet) is still open.

## Toolbar purchase

The [branch run](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50645092068/job/156276357781) found $994,000 after a single $3,000 purchase from $1,000,000. The classic game read the last cursor position of a slow frame. A click on the Level 2 tool followed by movement onto the lot could buy a charger before the pad press.

To reproduce, use `/?view=2d#play`, skip the tutorial, click the already selected Level 2 tool, move straight onto a placement hint and press once. Record pointer events, balance and occupied pads. In the first failing trace the toolbar press was at 20,267 ms. Movement at 20,849 ms was followed by a charge on (6, 5) at 20,912 ms. The first pad press at 22,730 ms bought a second charger on (8, 5).

| Animation callbacks held at tool selection | Previous build after placement | Updated build after placement |
| --- | --- | --- |
| 0 ms | $994,000 | $997,000 |
| 500 ms | $994,000 | $997,000 |
| 1,100 ms | $997,000 | $997,000 |
| 2,200 ms | $997,000 | $997,000 |

The [pointer test](../../src/helpers/pointer.rs) delivers the press, release and move in one frame. The UI and the lot must see the press on the tool. Hover then returns to the pad. In all four updated browser traces the charge followed the pad press. The original [tablet scroll case](../../tests/e2e/specs/touch-scroll.spec.ts) passed without retries and moved the expanded report from 0 to 333 pixels.

The [branch implementation](https://github.com/kwtycoon/kilowatt-tycoon/commit/546ebe9) reconstructs the press from the first motion delta after mouse-down. The four timing traces above used the earlier local implementation. The [original failing CI job](https://github.com/kwtycoon/kilowatt-tycoon/actions/runs/50653685907/job/156303924241) passed with the branch implementation on `86f3d50`. The physical screen report remains separate.

## Menus

The landing page, new operator picker and saved company menus no longer offer weekly challenges. The isolated [native return test](../../v2/live/return_test.rs) can still open the challenge to check its calendar, practice and score handling.

Three production Chromium tests at 844 × 390 passed on the updated game. [Fresh and returning players](../../tests/e2e/specs/early-launch.spec.ts) retained Explore sites. The [2D save test](../../tests/e2e/specs/gameplay-flow.spec.ts) retried a full store, cancelled New game and reopened the company with both copies intact. On the 2× tablet layout, selecting New game then Keep company in both 2D and 3D left the [original save](../../src/save/tests/fixtures/first-street.kwt) unchanged.
