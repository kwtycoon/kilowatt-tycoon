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
use bevy::window::PrimaryWindow;

/// Plugin that registers the `PointerState` resource and the system that updates it.
pub struct PointerPlugin;

impl Plugin for PointerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GamePointer>()
            // Keep taps in the same frame as UI Interaction. A deferred tap
            // can otherwise land on a tile after its dialog has closed.
            .add_systems(
                PreUpdate,
                update_pointer_state.after(bevy::input::InputSystems),
            );
    }
}

/// Unified input state representing a single pointer (mouse cursor or primary touch finger).
///
/// Updated every frame in `PreUpdate` so all `Update` systems see a consistent snapshot.
#[derive(Resource, Default, Debug)]
pub struct GamePointer {
    /// Current screen-space position of the pointer, or `None` when no pointer is active.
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

/// A tap can begin and end between rendered frames. Touch takes priority
/// over the last mouse location, which a hybrid browser may keep indefinitely.
pub fn update_pointer_state(
    mut pointer: ResMut<GamePointer>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mouse_button: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut gesture: Local<bool>,
) {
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
    } else if let Some(pos) = windows.single().ok().and_then(Window::cursor_position) {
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
    fn a_tap_reaches_the_lot_once_and_a_pinch_never_places_a_tile() {
        let mut app = App::new();
        app.init_resource::<Touches>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<GamePointer>()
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
