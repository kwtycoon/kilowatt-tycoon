# Mobile Interaction Spec

How touch input on iPad Safari flows through the engine to become button
presses, how the UI scales, and how Playwright E2E tests exercise
the full pipeline.

---

## Tablet graphics

Use `?quality=low#play` to try 3D with one drawing pixel per CSS pixel.
The canvas still covers the screen. On a 2× tablet at 1180 × 820 this reduces
the drawing buffer from 2360 × 1640 to 1180 × 820. The station uses one light
list and skips FXAA. Remove the parameter to restore the default graphics.
This setting changes only the current page and works with a connected game.

To check a report of flashing squares, record the tablet, OS, browser and
build from `version.txt`. Compare the same picker, stationary lot, camera pan
and pricing panel at both settings. Check whether the squares cover the HUD
and whether they stay in place while the lot moves. Use a short recording
if a single screenshot misses the flash.

## 1. Touch Event Pipeline

A single finger tap on the iPad screen passes through five layers before a
Bevy UI button reads `Interaction::Pressed`.

```mermaid
flowchart TD
    A["Safari touchstart / touchmove / touchend"] --> B["winit web backend\n(canvas Pointer Events API)"]
    B --> C["winit WindowEvent::Touch"]
    C --> D["bevy_winit convert_touch_input()\n(logical pixels)"]
    D --> E["TouchInput message"]
    E --> F["bevy_input\ntouch_screen_input_system"]
    E --> G["bevy_picking\ntouch_pick_events"]
    F --> H["Res&lt;Touches&gt;"]
    G --> I["PointerInput\n(Press / Move / Release)"]
    H --> J["bevy_ui  ui_focus_system"]
    I --> K["bevy_ui  ui_picking\n(picking_backend.rs)"]
    J --> L["Interaction component\n(Pressed / Hovered / None)"]
    K --> M["PointerHits → HoverMap\n→ PickingInteraction"]
    L --> N["Game systems\nQuery Changed Interaction"]
```

### Layer by layer

#### 1a. Browser -> winit

Safari fires `touchstart`, `touchmove`, `touchend` on the `<canvas>`.
The winit web backend listens via the Pointer Events API, which unifies
mouse, touch, and pen. It translates each event into a
`winit::event::WindowEvent::Touch`.

#### 1b. winit -> Bevy (`bevy_winit`)

`bevy_winit/src/state.rs` (around line 343) receives `WindowEvent::Touch`,
converts the position to logical pixels via the window's scale factor, and
calls `convert_touch_input` (`bevy_winit/src/converters.rs`, line 47).
The result is a `TouchInput` struct with `phase` (`Started` / `Moved` /
`Ended` / `Canceled`), `position`, `window`, `force`, and `id`.

#### 1c. TouchInput fans out to two consumers

The `TouchInput` message is read by two independent systems:

| Consumer | Schedule | Output |
|----------|----------|--------|
| `bevy_input::touch::touch_screen_input_system` | `PreUpdate` | Updates `Res<Touches>` (pressed, just_pressed, just_released sets) |
| `bevy_picking::input::touch_pick_events` | `PreUpdate` | Spawns `PointerId::Touch(id)` entities, writes `PointerInput` (Press/Move/Release/Cancel) |

#### 1d. `ui_focus_system` (legacy path -- what buttons use)

`bevy_ui/src/focus.rs` runs every frame and determines the `Interaction`
component on each UI node:

1. **Cursor position**: `window.physical_cursor_position()` for mouse,
   falling back to `touches.first_pressed_position() * scale_factor` for
   touch.
2. **Press detection**: `mouse_button.just_pressed(Left) || touches.any_just_pressed()`.
3. **Release detection**: `mouse_button.just_released(Left) || touches.any_just_released()`.
4. **Hit test**: iterates the `UiStack` top-to-bottom; the first node whose
   rect contains the cursor (respecting clipping) gets
   `Interaction::Pressed` or `Interaction::Hovered`.

All game button handlers query `Changed<Interaction>`, so they respond
identically to mouse clicks and finger taps.

#### 1e. `ui_picking` (picking backend -- parallel path)

`bevy_picking::input::touch_pick_events` creates `PointerInput` events that
feed into `bevy_ui/src/picking_backend.rs` (`ui_picking`). This system
projects each pointer position into physical pixels using the camera target
scale, hit-tests the `UiStack`, and writes `PointerHits`.
Downstream, `generate_hovermap` and `update_interactions` turn hits into
`PickingInteraction`. The game currently relies on `Interaction` (from
`ui_focus_system`), not `PickingInteraction`, but both paths are active.

---

## 2. Code Considerations for Buttons and Interactables

### Unified pointer (`GamePointer`)

The [pointer plugin](../src/helpers/pointer.rs) updates `Res<GamePointer>`
in `PreUpdate` for both the classic and 3D games. It combines mouse and touch in
`screen_position`, `just_pressed`, `pressed`, `just_released`, and
`is_touch`.

1. Two or more fingers suppress placement until the gesture ends.
2. A single finger takes priority over a parked mouse. A quick tap uses
   the finger's starting position for UI focus even if it has already lifted.
3. For a left click, the game reads cursor movement and button events in
   order. It uses the position at press time for both UI and world input,
   then restores the latest cursor position. A click on the toolbar followed
   by a move over a pad in the same frame must never buy equipment.

Systems that need raw world interaction (build placement, radial menu
dismiss) read `GamePointer` instead of querying mouse/touch separately.

### Touch-to-scroll (`ui_touch_scroll_system`)

`src/states/mod.rs` converts single-finger drags over any container with
`Overflow::scroll_y()` into `ScrollPosition` updates.

- On `just_pressed`, hit-tests scrollable containers and records the
  target entity.
- Accumulates vertical drag; ignores movement below an 8 px dead zone.
- Once scrolling is active, suppresses `pointer.just_pressed` and
  `pointer.just_released` so buttons underneath do not fire mid-scroll.
- On release, clears state and (if scrolling was active) swallows the
  `just_released` so the button under the finger does not activate.

### Two-finger camera (`touch_camera_system`)

`src/helpers/camera_controller.rs` reads `Res<Touches>` directly and only
activates when `touches.iter().count() >= 2`. Centroid delta drives camera
translation; finger-distance ratio drives pinch-to-zoom. Because
`GamePointer` suppresses during two-finger gestures, there is no conflict
with UI.

### CSS `touch-action: none`

`index.html` sets `touch-action: none` on the game canvas. This prevents
Safari from intercepting gestures for its own scroll, zoom, or
swipe-back-to-navigate behaviour. Without this, single-finger drags would
cause the page to scroll instead of reaching winit.

### Button query pattern

All buttons follow the same pattern and work identically on mouse and touch:

```rust
fn handle_my_button(
    query: Query<(&Interaction, &MyButton), Changed<Interaction>>,
) {
    for (interaction, button) in &query {
        if *interaction == Interaction::Pressed {
            // ...
        }
    }
}
```

This works because `ui_focus_system` unifies mouse and touch before setting
`Interaction`.

---

## 3. UI scale and pointer coordinates

The game uses upstream Bevy 0.20.1. `ComputedNode` dimensions and
`UiGlobalTransform` translations are in physical pixels. `UiScale` already
affects the computed layout. To compare a logical pointer position with
that layout, multiply by the camera target scale factor and subtract the
viewport origin. Applying `UiScale` a second time offsets the hit test.

The [shared game button](../src/ui/input.rs) requires a UI node, blocking
focus and Bevy's press/hover state. Both views react to press, including
short taps. Bevy 0.20 deprecates `Interaction`. One alias isolates that
dependency while the controls still use the focus system. Before replacing
it, verify taps that start and end in one frame, labels over buttons,
scrolling panels, disabled controls and clicks over the map. Test both
views at DPR 1 and 2.

---

## 4. Playwright E2E Test Strategy

### Read-only test bridge

`src/systems/test_bridge.rs` runs every frame in `PostUpdate` and writes a
JSON snapshot to `window.__kwtycoon_bridge`. The bridge is strictly
read-only -- it never mutates game state or injects input events. All test
interactions use real browser input (`page.mouse.move`, `page.mouse.down`,
`page.mouse.up`, `page.keyboard.press`).

### Element rect projection (`to_rect`)

For Bevy UI nodes (buttons, scroll bodies), the `to_rect` helper converts
Bevy's internal coordinate spaces to CSS pixels that Playwright can target.
Both `UiGlobalTransform.translation` and `ComputedNode::size()` are in
physical pixels; the bridge divides both by DPR
(`camera.target_scaling_factor()`) to produce true CSS-pixel rects:

```rust
fn to_rect(ugt: &UiGlobalTransform, cn: &ComputedNode, dpr: f32) -> ElementRect {
    let cx = ugt.translation.x / dpr;
    let cy = ugt.translation.y / dpr;
    let w = cn.size().x / dpr;
    let h = cn.size().y / dpr;
    ElementRect { x: cx - w / 2.0, y: cy - h / 2.0, width: w, height: h }
}
```

It is important that **both** position and size divide by the same DPR
value. An earlier version used `ComputedNode::inverse_scale_factor()`
(which is `1 / (DPR * UiScale)`) for size. This produced `Val::Px` units
instead of CSS pixels. The mismatch was invisible when `UiScale == 1.0`
(desktop) but broke offset-based clicking on viewports where UiScale
differs (phones, tablets, retina displays). Switching to `size() / dpr`
produces a true CSS bounding box and makes proportional click offsets work
identically across all viewports.

For world-space placement hints (charger pads, transformer slots), the
bridge uses `camera.world_to_viewport` which returns logical (CSS-pixel)
coordinates via `logical_viewport_rect`. No additional scaling is needed.

### SystemParam bundling

Bevy limits system functions to 16 parameters. The bridge system uses a
`#[derive(SystemParam)]` struct `UiElementQueries` to bundle 14 query
parameters into one, keeping the total system parameter count at 10.

### Interaction helpers

Tests cannot assume fast frame rates. In CI, debug WASM running on
SwiftShader can produce frames over 1 second long. Two helpers handle this:

| Helper | Behaviour |
|--------|-----------|
| `tapElement(name, holdMs=2000)` | Moves mouse to element center, holds down for 2 s, releases. Guarantees at least one Bevy frame sees `Interaction::Pressed`. |
| `tapElementUntil(name, check, timeout)` | Holds mouse down while polling `__kwtycoon_bridge` every 500 ms. Releases only when the `check` predicate returns true (e.g. `b.selected_build_tool === "ChargerL2"`). Retries with fresh press if the hold window expires. |

Both use `page.mouse` (pointer events), not touch events. On the web,
Chromium's pointer events flow into winit's canvas listener the same way
real touch events do, so this exercises the full pipeline.

### Scrolling

`page.mouse.wheel` does **not** work for Bevy UI scroll containers. Bevy's
`ui_touch_scroll_system` is driven by pointer/touch drag, not wheel events.
Tests scroll via multi-step pointer drags:

```typescript
await page.mouse.move(cx, startY);
await page.mouse.down();
for (let i = 1; i <= 10; i++) {
    await page.mouse.move(cx, startY + (endY - startY) * (i / 10));
    await page.waitForTimeout(80);
}
await page.mouse.up();
```

### Device profiles

The [Playwright configuration](../tests/e2e/playwright.config.ts) includes five mobile projects and one local desktop project.

| Project | Viewport | DPR | Notes |
|---------|----------|-----|-------|
| `desktop-chromium` | 1440 x 900 | 1 | Local iteration only |
| `iphone-14-landscape` | 844 x 390 | 1 | Phone landscape |
| `pixel-7-landscape` | 915 x 412 | 1 | Phone landscape |
| `ipad-air-landscape` | 1180 x 820 | 1 | Tablet landscape |
| `ipad-air-landscape-retina` | 1180 x 820 | 2 | Checks touch coordinates with a 2× backing buffer |
| `iphone-14-portrait` | 390 x 844 | default | Checks the rotation prompt |

Most landscape projects use `deviceScaleFactor: 1` to keep CI fast --
SwiftShader (software GPU) frames already exceed 1 s at DPR 1.

The `ipad-air-landscape-retina` project sets the Playwright device scale and
Chromium's rendering scale to 2. Winit reads the physical pixel box from
`ResizeObserver`, so the canvas must actually be 2360 × 1640 while its CSS
size stays 1180 × 820. This exercises the conversion between physical
pixels and CSS pixels. A regression can make the test bridge miss the
same buttons a player sees.

The portrait project uses the device default DPR to test the CSS media query
that shows the "Rotate Your Device" prompt.

### Test specs

| Spec file | What it tests |
|-----------|---------------|
| `early-launch.spec.ts` | Start and Continue during engine startup, preserve existing companies and recover from damaged saves |
| `loading-screen.spec.ts` | Try a failed model again and fall back from a damaged engine or map download |
| `station-entry.spec.ts` | Place equipment during a new or resumed company while models are still downloading |
| `web-quality.spec.ts` | Check quick and full artwork in Dirtworks and touch on a resized 2× tablet with low graphics |
| `mobile-viewport.spec.ts` | Both launch options, rotation prompt, WebGL 2 startup errors and the canvas size in CSS and physical pixels |
| `gameplay-flow.spec.ts` | Launch 3D, build, switch cameras, inspect live protocol messages and reconcile Garage invoices separately from charging revenue. Run the classic UI through construction, day-end reporting, day two and a second location. |
| `protocol-feed.spec.ts` | Exercise the nerd curtain with known messages, compare receipts with meter readings, inspect grid reports and verify exported files |
| `touch-scroll.spec.ts` | Reaches DayEnd on iPad viewport, expands KPI section, performs pointer drag on scroll body, asserts `ScrollPosition.y` increased |

### CI integration

The [production browser job](../.github/workflows/ci.yml) and `make verify-release` use the same packaged game and [loopback runner](../tools/network/check_game.py). To run only the mobile tests from the repository root, build the pair with `make web` and run the following.

```sh
npm ci --prefix tests/e2e
npm run check --prefix tests/e2e
(cd tests/e2e && npx playwright install chromium)
python3 tools/network/check_game.py --mobile
```

The runner verifies the release manifest and both archives. It serves `kwt-game-web/` from the build directory on a private loopback port and passes that URL to Playwright. Set `CARGO_TARGET_DIR` to test a pair outside `target/`. An explicit `BASE_URL` disables the development server in Playwright.

Both suites pin the same Playwright version. The five mobile projects emulate phones and tablets in Chromium with SwiftShader. Each spec selects the projects it exercises. Each runner uses one worker and one diagnostic retry. A flaky result still fails the check. Real-device testing remains in the [platform matrix](V2_RELEASE_PLAN.md#platform-matrix).

CI builds the game and hosts in parallel. Each browser job checks the archive digests before unpacking them. The **Production game and mobile Playwright** summary reports build time separately. The browser stage has a 20-minute budget from the first browser job entering the queue to the last one finishing. It includes browser setup and artifact downloads. Reruns measure only the current attempt.

Branches other than `main` and all pull requests run six jobs. Chromium checks the installed host and control handoff, Firefox checks connected charging, and four Chromium jobs share the complete mobile suite. Pushes to `main` run every desktop group on both browsers and split mobile across seven jobs. A manual CI run checks the installed host in Chromium and attaches the integration bundle.

The [runner](../tools/network/check_game.py) interleaves Playwright’s project-qualified test list across mobile jobs so the longer phone flows run concurrently. Use the group from the failing job to repeat it on a local release pair.

```sh
python3 tools/network/check_game.py --matrix push
python3 tools/network/check_game.py --browser chromium --group mobile-branch-1
```

The job uploads the selected tests, log and failure traces and screenshots under `browser-tests/`. Running `--mobile` locally still runs every mobile project in one invocation.

---

## 5. Bridge Snapshot Reference

### Scalar fields

| Field | Type | Source |
|-------|------|--------|
| `app_state` | string | `AppState` enum variant |
| `tutorial_step` | string or null | Current tutorial step |
| `day_number` | u32 | `GameClock.day` |
| `cash` | f32 | `GameState.cash` |
| `gross_revenue` | f32 | Cumulative income recorded in the ledger |
| `operating_expenses` | f32 | Net operating costs including repair parts, labor and warranty recoveries |
| `game_time` | f32 | `GameClock.game_time` |
| `selected_build_tool` | string or null | Active `BuildTool` (null when Select) |
| `day_end_scroll_y` | f32 or null | `ScrollPosition.y` of day-end body |
| `num_owned_sites` | usize | `MultiSiteManager.owned_sites.len()` |
| `viewed_site_id` | u32 or null | `MultiSiteManager.viewed_site_id` |
| `carousel_index` | usize | `RentCarouselState.current_index` |

### Named UI elements

Each entry is a CSS-pixel rect `{ x, y, width, height }`.

| Element name | Component | When visible |
|--------------|-----------|--------------|
| `NextButton` | `NextButton` | Character setup |
| `StartButton` | `StartButton` | Character setup |
| `TutorialNextButton` | `TutorialNextButton` | Tutorial active |
| `TutorialSkipButton` | `TutorialSkipButton` | Tutorial active |
| `StartDayButton` | `StartDayButton` | Playing (build phase) |
| `SpeedButton_Normal` | `SpeedButton` | Playing (day running) |
| `SpeedButton_Fast` | `SpeedButton` | Playing (day running) |
| `SpeedButton_Paused` | `SpeedButton` | Playing (day running) |
| `DayEndContinueButton` | `DayEndContinueButton` | DayEnd |
| `KpiToggleButton` | `KpiToggleButton` | DayEnd |
| `DayEndScrollBody` | `DayEndScrollBody` | DayEnd |
| `BuildTool_{:?}` | `BuildToolButton` | Playing (always in sidebar) |
| `NavButton_Rent` | `PrimaryNavButton` | Playing (top nav bar) |
| `NavButton_Build` | `PrimaryNavButton` | Playing (top nav bar) |
| `NavButton_Upgrades` | `PrimaryNavButton` | Playing (top nav bar) |
| `NavButton_Strategy` | `PrimaryNavButton` | Playing (top nav bar) |
| `NavButton_Stats` | `PrimaryNavButton` | Playing (top nav bar) |
| `CarouselButton_Previous` | `CarouselButton` | Rent panel active (zero-size, see section 6) |
| `CarouselButton_Next` | `CarouselButton` | Rent panel active (zero-size, see section 6) |
| `RentSiteButton` | `RentSiteButton` | Rent panel active (zero-size, see section 6) |
| `RentPanel` | `RentPanel` | Rent panel active (container has valid size) |
| `SiteTab_{n}` | `SiteTab` | Playing, sorted by SiteId (zero-size after rebuild, see section 6) |
| `PlacementHint_Charger_{n}` | (world-space) | Valid charger positions |
| `PlacementHint_Transformer_{n}` | (world-space) | Valid transformer positions |

---

## 6. Bevy Deferred-Command Zero-Layout Bug

### Symptom

UI entities created via deferred commands (`commands.entity(parent).with_children(...)`)
report `ComputedNode::size() == Vec2::ZERO` and
`UiGlobalTransform::translation == Vec3::ZERO` permanently, even though
they render visually at the correct position. The zero layout persists
indefinitely across many frames.

This affects any UI element that is dynamically rebuilt at runtime via
deferred commands, regardless of whether the parent has `Display::Flex` or
`Display::None` at the time of creation.

### Root cause

Bevy's taffy-based layout system (`ui_layout_system`) runs in `PostUpdate`.
Entities created via deferred commands within `Update` are flushed before
`PostUpdate`, so they exist when layout runs. However, the layout system
appears not to incorporate newly created entities into its taffy layout tree
on the frame they appear. The `ComputedNode` is initialized to zero and
never recomputed on subsequent frames because the layout system only
recomputes nodes whose `Node` component is marked as changed.

Continuously destroying and recreating entities (e.g. `update_site_tabs`
rebuilds all tabs whenever `multi_site` changes) means the layout system
always sees just-created entities with zero `ComputedNode`, never the
ones that were laid out on the previous frame.

### Affected elements

| System | Component | Behaviour |
|--------|-----------|-----------|
| `update_rent_panel` | `CarouselButton`, `RentSiteButton` | Rebuilt when `multi_site`, `carousel`, or `game_state` changes |
| `update_site_tabs` | `SiteTab` | Rebuilt when `multi_site`, `game_state`, or `build_state` changes |

### Impact on E2E tests

1. `waitForElement` checks `width > 1 && height > 1`, so zero-size
   elements time out.
2. `ui_focus_system` hit-tests against `ComputedNode` rects. A zero-size
   node never matches any click position, so `Interaction::Pressed` is
   never set. Clicking at the correct screen coordinates has no effect.

### Workarounds in place

**Rent panel: dirty-flag deferred rebuild.** `update_rent_panel` uses a
`RentPanelDirty` resource to track when content needs refreshing. It only
spawns children when the panel has `Display::Flex` (checked via the
panel's `Node` component). This avoids creating entities under an invisible
parent, though the zero-layout bug still affects the created entities.

**Proportional offset clicking.** Since the `RentPanel` container entity
(created at startup, not via deferred commands) has valid `ComputedNode`
layout, the test uses it as an anchor. Carousel and rent button clicks are
placed at proportional CSS-pixel offsets from the panel rect:

- Carousel ">" button: 90% of panel width, 17% of panel height
- Rent button: 50% of panel width, 90% of panel height

These proportional offsets work across all viewports because `to_rect`
produces true CSS-pixel rects (both position and size divided by DPR).

**Site tab verification via bridge.** After buying a second location,
the game auto-switches to the new site. The test verifies this via the
bridge's `viewed_site_id` field rather than trying to click site tab
buttons (which also have zero-size `ComputedNode`).

### Potential upstream fixes

- File a Bevy bug: newly created UI entities should be added to the taffy
  layout tree and computed on the same frame they appear, or at minimum
  on the following frame.
- Alternative: use `Visibility::Hidden` instead of `Display::None` for
  panel toggling. `Visibility::Hidden` still computes layout. Downside:
  all panels participate in layout simultaneously.
- Alternative: stop destroying/recreating entities on every data change.
  Update existing entities in place so their `ComputedNode` is never lost.
