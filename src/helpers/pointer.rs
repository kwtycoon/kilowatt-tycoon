//! Unified pointer abstraction that works for both mouse and touch input.
//!
//! On desktop: uses `window.cursor_position()` + `ButtonInput<MouseButton>`.
//! On touch: uses `Res<Touches>` for single-finger interactions.
//!
//! When 2+ fingers are active, game interactions are suppressed so that
//! two-finger camera gestures (pan/pinch-to-zoom) don't accidentally place tiles.

use bevy::input::mouse::MouseButton;
use bevy::input::touch::Touches;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use bevy::window::{PrimaryWindow, WindowEvent};

/// Share a pointer sample between UI hit testing and the lot in either view.
pub struct PointerPlugin;

impl Plugin for PointerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GamePointer>()
            .init_resource::<PressFocus>()
            .add_systems(
                PreUpdate,
                (
                    update_pointer_state.after(bevy::input::InputSystems),
                    press_focus.before(UiSystems::Focus),
                    restore_cursor.after(UiSystems::Focus),
                )
                    .chain(),
            );
    }
}

// Bevy UI reads the window directly. A tap can end between frames, or a
// mouse can move from a button to the lot before the next frame. Supply
// the press only for focus, leaving clipping and z-order to Bevy.
#[derive(Resource, Default)]
struct PressFocus(Option<Option<Vec2>>);

fn press_focus(
    pointer: Res<GamePointer>,
    touches: Res<Touches>,
    mut focus: ResMut<PressFocus>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if !pointer.just_pressed {
        return;
    }
    let at = if pointer.is_touch {
        touches
            .iter_just_pressed()
            .next()
            .map(|touch| touch.start_position())
    } else {
        pointer.screen_position
    };
    if let Some(position) = at
        && window.cursor_position() != Some(position)
    {
        focus.0 = Some(window.cursor_position());
        window
            .bypass_change_detection()
            .set_cursor_position(Some(position));
    }
}

fn restore_cursor(
    mut focus: ResMut<PressFocus>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if let Some(cursor) = focus.0.take() {
        window.bypass_change_detection().set_cursor_position(cursor);
    }
}

/// Unified input state representing a single pointer (mouse cursor or primary touch finger).
///
/// Updated every frame in `PreUpdate` so all `Update` systems see a consistent snapshot.
#[derive(Resource, Default, Debug)]
pub struct GamePointer {
    /// Screen position at mouse-down on a press, then the current hover or drag position.
    pub screen_position: Option<Vec2>,
    /// True on the frame the pointer was first pressed / finger first touched.
    pub just_pressed: bool,
    /// True while the pointer button is held / finger is on the screen.
    pub pressed: bool,
    /// True on the frame the pointer was released / finger lifted.
    pub just_released: bool,
    /// True when input is coming from a touch screen rather than a mouse.
    pub is_touch: bool,
}

// Winit has already moved the window cursor to the end of this batch.
// A press on the build palette, release, then motion onto a pad can all
// arrive together. The first motion after the press starts at its origin.
fn mouse_press_position(events: &mut MessageReader<WindowEvent>, window: Entity) -> Option<Vec2> {
    let mut pressed = false;
    let mut origin = None;
    for event in events.read() {
        match event {
            WindowEvent::MouseButtonInput(button)
                if button.window == window
                    && button.button == MouseButton::Left
                    && button.state.is_pressed() =>
            {
                pressed = true;
                origin = None;
            }
            WindowEvent::CursorMoved(motion) if pressed && motion.window == window => {
                origin = motion.delta.map(|delta| motion.position - delta);
                pressed = false;
            }
            WindowEvent::CursorLeft(left) if left.window == window => pressed = false,
            _ => {}
        }
    }
    origin
}

/// A tap can begin and end between rendered frames. Touch takes priority
/// over the last mouse location, which a hybrid browser may keep indefinitely.
pub fn update_pointer_state(
    mut pointer: ResMut<GamePointer>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    mut events: MessageReader<WindowEvent>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut gesture: Local<bool>,
) {
    let primary = windows.single().ok();
    let press = if mouse_button.just_pressed(MouseButton::Left) {
        primary.and_then(|(id, _)| mouse_press_position(&mut events, id))
    } else {
        events.clear();
        None
    };
    let mut contacts = touches.iter().chain(touches.iter_just_released());
    let first = contacts.next();
    // Do not turn the last finger of a pinch into a placement drag.
    if *gesture || contacts.next().is_some() || touches.any_just_canceled() {
        *gesture = touches.iter().next().is_some();
        *pointer = GamePointer::default();
    } else if let Some(finger) = first {
        let id = finger.id();
        *pointer = GamePointer {
            screen_position: Some(finger.position()),
            just_pressed: touches.just_pressed(id),
            pressed: touches.get_pressed(id).is_some(),
            just_released: touches.just_released(id),
            is_touch: true,
        };
    } else if let Some(pos) = press.or_else(|| primary?.1.cursor_position()) {
        *pointer = GamePointer {
            screen_position: Some(pos),
            just_pressed: mouse_button.just_pressed(MouseButton::Left),
            pressed: mouse_button.pressed(MouseButton::Left),
            just_released: mouse_button.just_released(MouseButton::Left),
            is_touch: false,
        };
    } else {
        *pointer = GamePointer::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TouchPhase::{Canceled, Ended, Moved, Started};
    use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};

    #[test]
    fn palette_press_cannot_follow_the_mouse_onto_a_charger_pad() {
        use bevy::{
            input::{ButtonState, InputPlugin, mouse::MouseButtonInput},
            window::CursorMoved,
        };

        let palette = vec2(125.5, 273.);
        let pad = vec2(633., 518.);
        let mut app = App::new();
        app.add_plugins((InputPlugin, PointerPlugin))
            .add_message::<WindowEvent>()
            .add_systems(
                PreUpdate,
                (move |window: Single<&Window>, pointer: Res<GamePointer>| {
                    let at = if pointer.just_pressed { palette } else { pad };
                    assert_eq!(window.cursor_position(), Some(at));
                    assert_eq!(pointer.screen_position, Some(at));
                })
                .in_set(UiSystems::Focus),
            );
        let mut window = Window::default();
        window.set_cursor_position(Some(pad));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();

        // Winit forwards both the individual button messages and the ordered
        // window events. Hover has already reached the pad when Bevy runs.
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let button = MouseButtonInput {
                window,
                button: MouseButton::Left,
                state,
            };
            app.world_mut().write_message(button);
            app.world_mut()
                .write_message(WindowEvent::MouseButtonInput(button));
        }
        let halfway = palette.midpoint(pad);
        for (from, position) in [(palette, halfway), (halfway, pad)] {
            app.world_mut()
                .write_message(WindowEvent::CursorMoved(CursorMoved {
                    window,
                    position,
                    delta: Some(position - from),
                }));
        }
        app.update();
        let pointer = app.world().resource::<GamePointer>();
        assert!(pointer.just_pressed && pointer.just_released && !pointer.pressed);
        assert_eq!(
            app.world().get::<Window>(window).unwrap().cursor_position(),
            Some(pad)
        );
        app.update();
        assert!(!app.world().resource::<GamePointer>().just_pressed);
    }

    #[test]
    fn a_tap_reaches_the_lot_once_and_a_pinch_never_places_a_tile() {
        let mut app = App::new();
        app.init_resource::<Touches>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<GamePointer>()
            .add_message::<WindowEvent>()
            .add_message::<TouchInput>()
            .add_systems(
                Update,
                (touch_screen_input_system, update_pointer_state).chain(),
            );
        let cursor = vec2(10., 20.);
        let mut window = Window::default();
        window.set_cursor_position(Some(cursor));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let pad = vec2(387., 219.);
        let mut frame = |events: &[(u64, TouchPhase, Vec2)]| {
            for &(id, phase, position) in events {
                app.world_mut().write_message(TouchInput {
                    phase,
                    window,
                    position,
                    force: None,
                    id,
                });
            }
            app.update();
            let p = app.world().resource::<GamePointer>();
            (
                p.screen_position,
                p.just_pressed,
                p.pressed,
                p.just_released,
                p.is_touch,
            )
        };
        let idle = (Some(cursor), false, false, false, false);
        let blocked = (None, false, false, false, false);
        assert_eq!(frame(&[]), idle);
        assert_eq!(
            frame(&[(1, Started, pad), (1, Ended, pad)]),
            (Some(pad), true, false, true, true)
        );
        assert_eq!(frame(&[]), idle);
        assert_eq!(
            frame(&[(2, Started, pad)]),
            (Some(pad), true, true, false, true)
        );
        assert_eq!(
            frame(&[(2, Moved, cursor)]),
            (Some(cursor), false, true, false, true)
        );
        assert_eq!(
            frame(&[(2, Ended, cursor)]),
            (Some(cursor), false, false, true, true)
        );
        assert_eq!(frame(&[(3, Started, pad), (4, Started, cursor)]), blocked);
        assert_eq!(frame(&[(4, Ended, cursor)]), blocked);
        assert_eq!(frame(&[(3, Moved, cursor)]), blocked);
        assert_eq!(frame(&[(3, Ended, cursor)]), blocked);
        assert_eq!(frame(&[(5, Started, pad), (5, Canceled, pad)]), blocked);
        assert_eq!(frame(&[]), idle);
    }
}
