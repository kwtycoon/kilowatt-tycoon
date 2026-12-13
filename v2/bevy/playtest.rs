//! Exercise actual Bevy UI picking with the fixed camera before taking a capture.
use super::{Capture, Game, Status, Tool};
use bevy::{
    input::{ButtonState, mouse::MouseButtonInput},
    prelude::*,
};

pub(super) fn drive(
    shot: Res<Capture>,
    mut game: ResMut<Game>,
    mut window: Single<(Entity, &mut Window)>,
    mut mouse: MessageWriter<MouseButtonInput>,
    site: Res<super::plaza::Site>,
    cam: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
) {
    let frame = shot.frames;
    let project = |p| cam.0.world_to_viewport(cam.1, p).unwrap();
    let action = |height: f32, offset: f32| {
        super::hud::card_position(game.anchor, vec2(1672., 941.), height).0 + vec2(159., offset)
    };
    let point = match frame {
        5 => action(170., 130.), // Soft reboot
        8 => {
            assert_eq!(game.view.bays[3].status, Status::Rebooting);
            game.sim.tick(3.);
            game.view = game.sim.station();
            assert_eq!(game.view.bays[3].status, Status::Charging);
            return;
        }
        11 => project(site.car(1) + Vec3::Y * 0.55), // Vacant bay 01
        14 => {
            assert_eq!(game.selected, Some(1));
            action(274., 78.) // First model in the construction list
        }
        17 => {
            assert_eq!(game.view.bays[0].model, 1);
            vec2(702., 904.) // Power
        }
        20 => {
            assert_eq!(game.tool, Some(Tool::Power));
            vec2(830., 725.) // Set limit to 490 kW
        }
        23 => {
            assert_eq!(game.view.limit, 490);
            project(site.charger(4) + Vec3::Y) // Return to the charging driver
        }
        26 => {
            assert_eq!(game.selected, Some(4));
            assert!(game.tool.is_none());
            println!("Bevy playtest passed");
            return;
        }
        6 | 12 | 15 | 18 | 21 | 24 => {
            mouse.write(MouseButtonInput {
                button: MouseButton::Left,
                state: ButtonState::Released,
                window: window.0,
            });
            return;
        }
        _ => return,
    };
    window.1.set_cursor_position(Some(point));
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: window.0,
    });
}
