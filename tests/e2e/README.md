# Browser tests

Playwright tests for the packaged web game on desktop, phone and tablet viewports. They drive the game with real pointer and keyboard input and read state from a read-only bridge. For how touch reaches Bevy, see [touch input](../../spec/MOBILE.md).

## Test bridge

[test_bridge.rs](../../src/systems/test_bridge.rs) runs every frame in `PostUpdate` and writes a JSON snapshot to `window.__kwtycoon_bridge`. It never changes game state or injects input. Its fields are typed as `BridgeState` in [game.ts](game.ts): app state, day, cash, ledger, speed, sessions, selected build tool, scroll position, owned and viewed sites, and a map of named elements.

Each named element (`StartDayButton`, `BuildTool_<tool>`, `NavButton_<nav>`, `SiteTab_<n>`, `PlacementHint_Charger_<n>` and so on) is a rect `{ x, y, width, height }` in CSS pixels. For UI nodes, `to_rect` divides both `UiGlobalTransform.translation` and `ComputedNode::size()` by the camera's target scale factor. Position and size must use the same divisor, or offset clicks break wherever `UiScale` isn't 1. World-space hints come from `camera.world_to_viewport`, which is already in CSS pixels.

## Helpers

Frames can take over a second on software WebGL in CI, so [game.ts](game.ts) never assumes a frame rate.

- `waitForElement(page, name)` polls the bridge until the element is wider and taller than 1 px and the launch screen has handed input to the canvas.
- `tapElement(page, name, accepted?, timeout)` moves the mouse to the element's center and presses. With an `accepted` predicate it holds the button while polling the bridge at 50 to 150 ms until the predicate is true, then releases. It never presses twice, so a dropped click or a double purchase fails the test. Without a predicate it holds for 2 s. Placement hints wait two animation frames and re-read the rect before pressing.
- `tapElementUntil(page, name, label, accepted, timeout)` is `tapElement` with a predicate, plus a bridge log line.

All input uses `page.mouse`. Chromium pointer events reach winit's canvas listener the same way touch does. `page.mouse.wheel` does not scroll Bevy UI panels: scroll with a pointer drag in several small moves.

## Projects

[playwright.config.ts](playwright.config.ts) defines one local desktop project and five mobile ones. Each spec picks the projects it needs.

| Project | Viewport | DPR | Purpose |
| --- | --- | --- | --- |
| `desktop-chromium` | 1440 × 900 | 1 | Local iteration only |
| `iphone-14-landscape` | 844 × 390 | 1 | Phone landscape |
| `pixel-7-landscape` | 915 × 412 | 1 | Phone landscape |
| `ipad-air-landscape` | 1180 × 820 | 1 | Tablet landscape |
| `ipad-air-landscape-retina` | 1180 × 820 | 2 | A 2360 × 1640 canvas behind a 1180 × 820 CSS box, to catch physical and CSS pixel mix-ups |
| `iphone-14-portrait` | 390 × 844 | default | The rotation prompt |

Most projects use DPR 1 because SwiftShader frames already exceed a second.

## CI integration

The [production browser job](../../.github/workflows/ci.yml) and `make verify-release` use the same packaged game and [loopback runner](../../tools/network/check_game.py). To run only the mobile tests from the repository root, build the pair with `make web` and run:

```sh
npm ci --prefix tests/e2e
npm run check --prefix tests/e2e
(cd tests/e2e && npx playwright install chromium)
python3 tools/network/check_game.py --mobile
```

The runner verifies the release manifest and both archives, serves `kwt-game-web/` from the build directory on a private loopback port and passes that URL to Playwright. Set `CARGO_TARGET_DIR` to test a pair outside `target/`. An explicit `BASE_URL` disables the Playwright development server.

Each runner uses one worker and one diagnostic retry; a flaky result still fails. Real devices are covered by the [platform matrix](../../spec/V2_RELEASE_PLAN.md#platform-matrix).

Branches other than `main` and all pull requests run six browser jobs. Chromium checks the installed host and control handoff, Firefox checks connected charging, and four Chromium jobs share the mobile suite. Pushes to `main` run every desktop group on both browsers and split mobile across seven jobs. A manual run checks the installed host in Chromium and attaches the integration bundle.

Each browser job has 20 minutes including setup. CI also times the browser stage from the first job queuing to the last one finishing. The full suite on `main` has 40 minutes for multiple waves of runners. Other runs have 20 minutes. The production builds have a separate timer.

The runner interleaves Playwright's project-qualified test list across mobile jobs so the longer phone flows run at the same time. To repeat a failing job on a local release pair:

```sh
python3 tools/network/check_game.py --matrix push
python3 tools/network/check_game.py --browser chromium --group mobile-branch-1
```

Jobs upload the selected tests, the log, and failure traces and screenshots under `browser-tests/`. Locally, `--mobile` runs every mobile project in one invocation.
