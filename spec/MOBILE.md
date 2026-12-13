# Touch input and mobile graphics

How a tap on a phone or tablet becomes a button press, and how the UI scales. The browser tests that exercise this are described in [tests/e2e](../tests/e2e/README.md).

## Tablet graphics

Touch-capable browsers use one light list for the 3D views at native resolution, including Garage and the operator picker. This avoids the screen-space light grid seen in the [tablet report](evidence/tablet.md#garage-lighting). Browsers without touch keep clustered lighting by default. The game checks both `navigator.maxTouchPoints` and `(any-pointer: coarse)`. This covers touch browsers that report zero touch points and keeps the same settings with a mouse attached.

Use `?quality=low#play` to run 3D with one drawing pixel per CSS pixel. The canvas still covers the screen. On a 2× tablet at 1180 × 820 this reduces the drawing buffer from 2360 × 1640 to 1180 × 820. The station uses one light list and skips FXAA. The setting applies only to the current page, works with a connected game (`?network&quality=low`), and is removed by dropping the parameter. [web-quality.spec.ts](../tests/e2e/specs/web-quality.spec.ts) covers it.

## 1. Touch event pipeline

```mermaid
flowchart TD
    A["Browser touch / pointer events on the canvas"] --> B["winit WindowEvent::Touch"]
    B --> C["bevy_winit: TouchInput (logical pixels)"]
    C --> D["bevy_input: Res&lt;Touches&gt;"]
    C --> E["bevy_picking: PointerInput"]
    D --> F["bevy_ui ui_focus_system → Interaction"]
    E --> G["bevy_ui ui_picking → PickingInteraction"]
    F --> H["Game systems query Changed&lt;Interaction&gt;"]
```

- The winit web backend listens with the Pointer Events API, so mouse, touch and pen arrive the same way.
- `bevy_winit` converts positions to logical pixels and emits `TouchInput`. Two systems read it in `PreUpdate`: `touch_screen_input_system` updates `Res<Touches>`, and `touch_pick_events` writes `PointerInput` for picking.
- `ui_focus_system` sets `Interaction` from the mouse or the first touch, hit-testing the `UiStack` from the top. Game buttons use `Interaction`; the picking path also runs but nothing relies on `PickingInteraction`.

## 2. Buttons and gestures

- **`GamePointer`.** The [pointer plugin](../src/helpers/pointer.rs) updates `Res<GamePointer>` in `PreUpdate` for both views, combining mouse and touch into `screen_position`, `just_pressed`, `pressed`, `just_released` and `is_touch`. Two or more fingers suppress placement until the gesture ends. A single finger wins over a parked mouse, and a quick tap uses the finger's starting position even if it has already lifted. A left click uses the position at press time for UI and world input, so a toolbar click followed by a move over a pad in the same frame never buys equipment. World interaction (placement, radial menu dismiss) reads `GamePointer`.
- **Touch scrolling.** `ui_touch_scroll_system` in `src/states/mod.rs` turns single-finger drags over an `Overflow::scroll_y()` container into `ScrollPosition` changes after an 8 px dead zone. A drag that is mostly sideways (for example on a slider) is left alone. While scrolling it suppresses `just_pressed` and `just_released`, so the button under the finger doesn't fire.
- **Two-finger camera.** `touch_camera_system` in `src/helpers/camera_controller.rs` reads `Res<Touches>` and acts only with exactly two fingers: the centroid pans and the finger distance zooms.
- **`touch-action: none`** on the canvas in `index.html` stops Safari from scrolling, zooming or navigating back instead of passing the gesture to winit.

## 3. UI scale and pointer coordinates

The game uses upstream Bevy 0.20.1. `ComputedNode` dimensions and `UiGlobalTransform` translations are in physical pixels. `UiScale` already affects the computed layout. To compare a logical pointer position with that layout, multiply by the camera target scale factor and subtract the viewport origin. Applying `UiScale` a second time offsets the hit test.

The [shared game button](../src/ui/input.rs) requires a UI node, blocking focus and Bevy's press/hover state. Both views react to press, including short taps. Bevy 0.20 deprecates `Interaction`. One alias isolates that dependency while the controls still use the focus system. Before replacing it, verify taps that start and end in one frame, labels over buttons, scrolling panels, disabled controls and clicks over the map. Test both views at DPR 1 and 2.
