//! Click-to-select interaction system

use crate::ui::input::Interaction;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::components::{BelongsToSite, Charger, ChargerSprite};
use crate::helpers::{ChargerHitTarget, GamePointer, WorldProjection, canopy_layout};
use crate::resources::{
    BuildState, BuildTool, ImageAssets, MultiSiteManager, SelectedChargerEntity,
};
use crate::systems::sprite::BrokenChargerIcon;
use crate::ui::radial_menu::RadialMenuDismissLayer;

/// Handle clicks/taps to select chargers.
/// Left-click or single tap: Select chargers when no UI is blocking.
/// Right-click (desktop only): Always select chargers (RTS-style interaction).
pub fn click_to_select_charger(
    mouse: Res<ButtonInput<MouseButton>>,
    pointer: Res<GamePointer>,
    cameras: WorldProjection,
    markers: Query<(&ChargerHitTarget, &GlobalTransform)>,
    broken_icons: Query<(&BrokenChargerIcon, &GlobalTransform, &Sprite)>,
    charger_sprites: Query<(&ChargerSprite, &GlobalTransform, &Sprite)>,
    chargers: Query<(Entity, &GlobalTransform, &Charger, Option<&BelongsToSite>)>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut build_state: ResMut<BuildState>,
    // Exclude radial menu dismiss layer - it handles its own click-to-deselect
    ui_interactions: Query<&Interaction, Without<RadialMenuDismissLayer>>,
    images: Res<Assets<Image>>,
    assets: Res<ImageAssets>,
    sites: Res<MultiSiteManager>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    // Pointer tap (mouse left-click or single touch) OR desktop right-click
    let is_pointer_tap = pointer.just_pressed;
    let is_right_click = mouse.just_pressed(MouseButton::Right);

    if !is_pointer_tap && !is_right_click {
        return;
    }

    if is_pointer_tap && should_ignore_pointer_charger_selection(build_state.selected_tool) {
        return;
    }

    // Right-click dismisses build tool selection (chargers/infra/amenities/sell)
    if is_right_click {
        build_state.selected_tool = BuildTool::Select;
    }

    // Block taps if any UI element is being hovered/pressed.
    // Allow right-clicks through (RTS-style, desktop only).
    if is_pointer_tap && !is_right_click {
        for interaction in &ui_interactions {
            if *interaction != Interaction::None {
                return;
            }
        }
    }

    // Resolve the screen position: pointer state for taps, mouse cursor for right-clicks.
    let cursor_position = if is_right_click && !pointer.is_touch {
        // Desktop right-click: use actual cursor position from the window.
        windows.single().ok().and_then(|w| w.cursor_position())
    } else {
        pointer.screen_position
    };

    let Some(cursor_position) = cursor_position else {
        return;
    };

    let Some(camera) = cameras.active() else {
        return;
    };

    if camera.site.is_some() {
        if build_state.selected_tool == BuildTool::Select {
            let clicked = camera
                .indicator_at(cursor_position, markers.iter())
                .filter(|id| chargers.contains(*id))
                .or_else(|| {
                    camera.charger_at(
                        cursor_position,
                        chargers.iter().map(|(entity, transform, ..)| {
                            (entity, transform.translation().truncate())
                        }),
                    )
                });
            selected.0 = clicked.filter(|&entity| selected.0 != Some(entity));
        }
        return;
    }

    // Convert screen position to world position
    let Some(world_position) = camera.world_at(cursor_position) else {
        return;
    };

    // Check if clicking on any charger sprite
    let mut clicked_charger: Option<Entity> = None;

    for (broken_icon, global_transform, sprite) in &broken_icons {
        if sprite_contains_world_point(sprite, global_transform, world_position, &images)
            && chargers.get(broken_icon.charger_entity).is_ok()
        {
            clicked_charger = Some(broken_icon.charger_entity);
            break;
        }
    }

    if clicked_charger.is_none() {
        for (charger_sprite, global_transform, sprite) in &charger_sprites {
            if sprite_contains_world_point(sprite, global_transform, world_position, &images)
                && chargers.get(charger_sprite.charger_entity).is_ok()
            {
                clicked_charger = Some(charger_sprite.charger_entity);
                break;
            }
        }
    }

    // The fault marker and cabinet take precedence over the roof. Leave
    // construction and sales to the active tool, including on touch.
    if clicked_charger.is_none()
        && build_state.selected_tool == BuildTool::Select
        && let Some(site) = sites.active_site()
        && let Some(image) = images.get(&assets.prop_photovoltaic_canopy)
        && let Some(roof) = site
            .grid
            .photovoltaic_canopies
            .iter()
            .find(|roof| canopy_layout(roof).hit(world_position - site.world_offset(), image))
    {
        clicked_charger = chargers.iter().find_map(|(id, _, charger, owner)| {
            (owner.is_some_and(|owner| owner.site_id == site.id)
                && charger
                    .grid_position
                    .is_some_and(|pad| roof.covered_charger_positions.contains(&pad)))
            .then_some(id)
        });
    }
    selected.0 = clicked_charger.filter(|&entity| selected.0 != Some(entity));
}

fn should_ignore_pointer_charger_selection(tool: BuildTool) -> bool {
    tool == BuildTool::PhotovoltaicCanopy
}

fn sprite_contains_world_point(
    sprite: &Sprite,
    global_transform: &GlobalTransform,
    world_position: Vec2,
    images: &Assets<Image>,
) -> bool {
    // Get the base size from custom_size, or fall back to the image's native size.
    let base_size = if let Some(custom) = sprite.custom_size {
        custom
    } else {
        let Some(image) = images.get(&sprite.image) else {
            return false;
        };
        image.size().as_vec2()
    };

    // Apply global scale to get world-space size.
    let (global_scale, _, _) = global_transform.to_scale_rotation_translation();
    let world_size = base_size * global_scale.truncate().abs();
    let half_size = world_size / 2.0;
    let pos = global_transform.translation().truncate();

    world_position.x >= pos.x - half_size.x
        && world_position.x <= pos.x + half_size.x
        && world_position.y >= pos.y - half_size.y
        && world_position.y <= pos.y + half_size.y
}

/// Handle keyboard shortcuts for speed (keep these working)
pub fn keyboard_shortcuts(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut game_clock: ResMut<crate::resources::GameClock>,
) {
    // Garage owns space for the duration of a stroke, even when the
    // player pauses, resumes or releases it in a later input frame.
    if !game_clock.in_service() && keyboard.just_pressed(KeyCode::Space) {
        game_clock.toggle_pause();
        info!("Pause toggled via spacebar");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ratchet_stroke_cannot_toggle_the_service_clock() {
        use crate::resources::{GameClock, GameSpeed};
        let mut app = App::new();
        app.init_resource::<GameClock>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, keyboard_shortcuts);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Service);
        app.update();
        assert_eq!(
            app.world().resource::<GameClock>().speed,
            GameSpeed::Service
        );
        app.world_mut().resource_mut::<GameClock>().pause();
        app.update();
        assert!(app.world().resource::<GameClock>().is_paused());
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);
        app.update();
        assert!(app.world().resource::<GameClock>().is_paused());
    }

    #[test]
    fn photovoltaic_canopy_tool_blocks_pointer_charger_selection() {
        assert!(should_ignore_pointer_charger_selection(
            BuildTool::PhotovoltaicCanopy
        ));
        assert!(!should_ignore_pointer_charger_selection(BuildTool::Select));
        assert!(!should_ignore_pointer_charger_selection(
            BuildTool::ChargerDCFC150
        ));
    }

    #[test]
    fn sprite_contains_world_point_uses_sprite_bounds() {
        let images = Assets::<Image>::default();
        let sprite = Sprite {
            custom_size: Some(Vec2::new(20.0, 20.0)),
            ..default()
        };
        let transform = GlobalTransform::from(Transform::from_scale(Vec3::splat(10.0)));

        assert!(sprite_contains_world_point(
            &sprite,
            &transform,
            Vec2::new(0.0, 0.0),
            &images,
        ));
        assert!(!sprite_contains_world_point(
            &sprite,
            &transform,
            Vec2::new(101.0, 101.0),
            &images,
        ));
    }
}
