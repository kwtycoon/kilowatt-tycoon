# HUD, navigation and local preferences

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

The [3D deck](../../v2/live/deck.rs) and [classic sidebar](../../src/ui/sidebar/mod.rs) reuse the underlying panels. Distinguish opening a panel, reading the selected site, and committing a change. An observer can select and inspect without taking control. A camera gesture aimed at the hero or a tool can become a world action. Route that part through [hero](hero.md) or [building](building.md).

## Main display

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Press a game button | View | Local | View | Required | Capture the press on the visible control so it cannot reach the map. The resulting action follows its own access rule. | [Ui.Button](../../src/ui/input.rs) |
| Selected site | Sites | Read | Routed | Required | Show the current site’s name. A different tab can watch another site at the same tick. | Gauge.Site |
| Resize or rotate the view | View | Local | View | Required | Scale the HUD to this window before interpreting input. Keep the dock, top bar, Manage and the menu accessible. Preserve the other tab’s layout, camera and selected site. | [Fn.update_ui_scale](../../src/systems/world_camera.rs), [Fn.compute_ui_scale](../../src/systems/world_camera.rs) |
| Electrical load | Power | Read | Routed | Required | Read the sum of the active station’s phase loads in kVA against its service limit. Opening Energy leaves dispatch unchanged. | Gauge.Load |
| Weather and charging derating | Power | Read | Routed | Required | Show weather, site temperature and any reduction in charging power. Use the engine’s combined weather and cold multiplier for the selected site. | Gauge.Weather, Weather.Sunny, Weather.Overcast, Weather.Rainy, Weather.Heatwave, Weather.Cold |
| Change units | Preferences | Local | View | Required | Switch between Imperial and Metric via the weather control or menu. Keep the physical readings unchanged. | Deck.Weather, Menu.Units, [Ui.UnitToggleButton](../../src/ui/top_nav.rs), Units.Imperial, Units.Metric, [Fn.handle_unit_toggle_button_click](../../src/ui/top_nav.rs) |
| Time and closing indicator | Clock | Read | Routed | Required | Show the reporting day and the viewed station’s local clock. Connected time continues through midnight and between sites. Solo shows its own closing phase. | Gauge.Time |
| Opening guidance | View | Read | Partial | NET-008 | Offer the next relevant build or setup step with the current lot’s prerequisites. A live site may already be open. | Gauge.Hint |
| Manage station | View | Local | View | Required | Open Pricing, Power Controls, Running Costs, Operations, Garage or Reports. Connected Garage shows the crew, equipment and service queue. Apply the destination’s permissions to each action. | Deck.Manage, Drawer.Strategy, [Fn.navigate](../../v2/live/deck.rs) |
| Back to Manage | View | Local | View | Required | Return from a panel to the same station’s choices. | Deck.BackToManage |
| Dismiss Manage | View | Local | View | Required | Close via the outside target or close button. Restore normal pointer routing. | Deck.DismissManage |
| Open primary panel | View | Local | View | Required | Select Build, Manage, reports, upgrades or locations as applicable. Leave incompatible tool modes and drafts safely. | Deck.Open, [Ui.PrimaryNavButton](../../src/ui/top_nav.rs), [Fn.handle_primary_nav_clicks](../../src/ui/top_nav.rs) |
| Change subtab | View | Local | View | Required | Make the active subpanel visible. Changing tabs carries no purchase or sale. | [Ui.SecondaryTabButton](../../src/ui/sidebar/mod.rs), [Fn.handle_secondary_tab_clicks](../../src/ui/sidebar/mod.rs) |
| Close drawer | View | Local | View | Required | Dismiss the active panel and clear its transient focus. | Deck.Close, [Fn.reserve_panel](../../v2/live/management.rs) |
| Shared button builder | Internal | Internal | Internal | Required | Generic styling and construction helper. Apply permission to its bound semantic action. | [Ui.UiButton](../../src/helpers/ui_builders.rs) |

## Camera, inspection and photographs

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Open or close camera controls | View | Local | View | Required | Keep the lens menu, its visibility and focus in the current tab. | Camera.Camera, Camera.Close, [Fn.lens_controls](../../v2/live/view_bar.rs) |
| Move over the map | View | Local | View | Required | Use drag, WASD or arrows to pan, right or middle drag to orbit and wheel or pinch to zoom. Respect UI capture, touch focus, tool and hero modes. | [Fn.read](../../v2/live/navigation.rs), [Fn.drive](../../v2/live/navigation.rs), Gesture.Pending, Gesture.Camera, [Fn.Drag.update](../../v2/live/navigation.rs), [Fn.camera_pan_system](../../src/helpers/camera_controller.rs), [Fn.direction](../../v2/live/navigation.rs), [Fn.sync_camera](../../v2/live/mod.rs) |
| Orbit | View | Local | View | Required | Use the camera controls or Q and E. Changing the camera leaves site and vehicle headings intact. | Camera.Left, Camera.Right |
| Zoom | View | Local | View | Required | Zoom in and out within the active lens bounds. | Camera.Closer, Camera.Wider |
| Fit station | View | Local | View | Required | Use Home to reset the framing for the displayed lot. | Camera.Fit |
| Frame charging rows | View | Local | View | Required | V selects a busy row, then cycles through available rows. | Camera.Row, [Fn.yield_to_camera](../../v2/live/deck.rs) |
| View neighborhood | View | Local | View | Required | C selects the surrounding district when available. The same key has a separate photo binding. | Camera.Neighborhood |
| View fleet service | View | Local | Partial | NET-008 | Shift+C frames the quarry workshop when supported by the map. | Camera.Workshop |
| Follow or pick a subject | View | Local | View | Required | Follow a visible vehicle or person by picking it. F starts or stops tracking, N advances to the next subject. Follow the confirmed actor pose between observations on this station. | Camera.Follow, [Fn.select](../../v2/live/observe.rs), [Fn.track](../../v2/live/observe.rs) |
| Next visitor | View | Local | View | Required | N or Next cycles through eligible subjects without advancing their journeys. | Camera.Next |
| Stop following | View | Local | View | Required | Release the follow camera. This never stops a charge. | Camera.Stop |
| Hero view | Hero | Local | View | Required | O or a click on the hero switches perspective. Keep a pending view request local to the same site during model loading. Respect incompatible inspection, build and follow states. Actual walking is a separate order. | Camera.Operator, [Fn.aim](../../v2/live/host.rs), [Fn.input](../../v2/live/host.rs) |
| Enter or exit photo mode | View | Local | View | Required | F8 frames a scene or subject and hides the HUD. Restore it on exit, including touch or Escape. Keep receiving changes while hidden. | Camera.Photo, [Ui.PhotoButton](../../v2/live/photo.rs), [Fn.exit_tap](../../v2/live/photo.rs), [Fn.toggle](../../v2/live/photo.rs) |
| Cycle portrait framing | View | Local | View | Required | With the hero framed in photo mode, press C to cycle through full body, face, hands, detail and shoes. The detail shot hides the parts cart to keep the operator’s gear in view. The cart reappears when you change shots or leave photo mode. | Shot.Full, Shot.Face, Shot.Hands, Shot.Detail, Shot.Shoes |
| Switch 2D and 3D | View | Local | Gap | Solo | F6 and Back to 3D are local presentation choices. The connected toolbar currently omits the switch. | Camera.Toggle, Camera.Return |
| Show the game menu | View | Local | View | Required | Open the same game menu from the toolbar or Escape. Connected stations keep running. Back to station closes only this tab’s overlay. | Camera.Menu, [Fn.toggle_pause](../../src/states/pause.rs), [Fn.local_navigation](../../v2/live/menu.rs) |

## Time and audio

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Start day, pause or resume | Clock | Solo | Solo | Solo | Use the opening control after readiness checks. During play it toggles pause, also available with Space. Connected play replaces these controls with ownership. | Deck.Start, Gauge.Start, [Ui.StartDayButton](../../src/ui/sidebar/start_day.rs), [Fn.handle_start_day_button](../../src/ui/sidebar/start_day.rs), [Fn.update_start_day_button](../../src/ui/sidebar/start_day.rs) |
| Choose speed | Clock | Solo | Solo | Solo | Only a local campaign controls the rate. Connected networks run in real time, including while a controller is away. | Deck.Speed, [Ui.SpeedButton](../../src/ui/hud.rs), [Fn.handle_speed_buttons](../../src/ui/hud.rs) |
| Pause | Clock | Solo | Solo | Solo | Freeze local simulation time. A local panel cannot suspend a shared network. | Time.Paused, [Fn.keyboard_shortcuts](../../src/systems/interaction.rs) |
| Real time | Clock | Solo | Solo | Solo | Choose one game second per second in solo. The host maintains this rate for connected play. | Time.RealTime |
| Normal | Clock | Solo | Solo | Solo | Allow a full day in 60 real seconds. | Time.Normal |
| Fast | Clock | Solo | Solo | Solo | Allow a full day in 30 real seconds. | Time.Fast |
| Service time | Clock | Auto | Solo | Solo | The solo game uses real time during hands-on work. A connected job takes place in the existing network clock. | Time.Service |
| Sound effects | Preferences | Local | View | Required | Toggle device audio in the menu or with F9. This preference sends no network command. | Menu.Sound, [Ui.SoundToggleButton](../../src/ui/top_nav.rs), [Fn.sound_controls](../../src/ui/top_nav.rs), [Fn.sync](../../v2/live/deck/speaker.rs) |
| Music | Preferences | Local | View | Required | Toggle music independently in the regular game menu in either mode. | Menu.Music, [Ui.MusicButton](../../src/ui/top_nav.rs) |

## Input routing and dormant panels

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Pointer and touch routing | View | Local | View | Required | Each pointer goes to the foremost modal, panel, active tool or scene. A scroll, a drag or a release over another button must not trigger a world command. | [Fn.mouse_press_position](../../src/helpers/pointer.rs), [Fn.update_pointer_state](../../src/helpers/pointer.rs), [Fn.press_focus](../../src/helpers/pointer.rs), [Fn.ui_touch_scroll_system](../../src/states/mod.rs) |
| Back or dismiss, Esc | View | Local | View | Required | Dismiss the topmost overlay first. Return from customization or usage details before deselecting the model or charger. Exiting a photo, cancelling a tool or closing an inspector or report consumes Escape without opening another menu or changing shared time. | [Fn.escape](../../v2/live/management.rs) |
| Temperature details | Power | Read | Routed | Required | Hover the temperature control to read charging power, solar output relative to clear skies and the next two weather conditions. Update these values during a forecast change or site switch. | [Fn.handle_temperature_tooltip](../../src/ui/top_nav.rs) |
