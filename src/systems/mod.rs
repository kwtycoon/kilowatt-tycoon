//! ECS Systems for game logic
//!
//! Systems are organized into sets that run in a specific order during the Playing state.
//! Most game systems are gated by `in_state(AppState::Playing)` to ensure they only run
//! during active gameplay.

pub mod achievements;
pub mod actions;
pub mod ambient_traffic;
pub mod build_input;
pub mod charger;
pub mod demand_warnings;
pub mod driver;
pub mod emotion;
pub mod environment;
pub mod fleet;
pub mod gameplay_tips;
pub mod garage;
pub mod hacker;
#[cfg(all(feature = "headless", not(target_arch = "wasm32")))]
pub use utility_billing::dirtworks_day::dirtworks_report;
#[cfg(test)]
mod hero_incidents;
pub mod incident;
pub mod interaction;
pub mod northstar_movement;
pub mod power;
pub mod power_dispatch;
pub mod robber;
pub mod scenario_events;
pub mod scene;
mod schedule;
#[cfg(feature = "v2")]
pub(crate) use schedule::connected_controls;
pub mod screenshot;
pub mod site_roots;
pub mod site_switching;
pub mod site_visibility;
pub mod sprite;
#[cfg(any(test, feature = "headless"))]
mod station;
pub mod technician;
pub mod ticket;
pub mod tiled_maps;
pub mod time;
pub mod utility_billing;
mod walking;
pub mod win_lose;
mod world_camera;

#[cfg(target_arch = "wasm32")]
pub mod test_bridge;

use bevy::prelude::*;

use crate::states::{
    AppState, check_game_over_transition, is_game_visible, is_playing, is_station_open,
};

pub use achievements::*;
pub use actions::*;
pub use ambient_traffic::*;
pub use build_input::*;
pub use charger::*;
pub use driver::*;
pub use emotion::*;
pub use environment::*;
pub use fleet::*;
pub use hacker::*;
pub use interaction::*;
pub use northstar_movement::*;
pub use power::*;
pub use power_dispatch::*;
pub use robber::*;
pub use scenario_events::*;
pub use scene::*;
pub use screenshot::*;
pub use site_roots::*;
pub use site_switching::*;
pub use site_visibility::*;
pub use sprite::*;
pub use technician::*;
pub use ticket::*;
pub use tiled_maps::*;
pub use time::*;
pub use utility_billing::*;
pub use win_lose::*;
pub use world_camera::*;

pub use schedule::{GameSystemSet, RandomIncidents};

/// Detailed service view of the selected connector.
#[derive(Component)]
pub struct ConnectorInspection;

/// Full-screen dialogs that exist only while shown. Their non-button areas
/// don't carry Interaction but still cover the world underneath.
pub type BlockingModal = Or<(
    With<crate::states::PauseMenuUI>,
    With<ConnectorInspection>,
    With<garage::OnSite>,
    With<crate::ui::LedgerModalUI>,
    With<crate::ui::LeaderboardModalUI>,
    With<crate::ui::AchievementModalUI>,
    With<crate::resources::FleetOfferBanner>,
)>;

pub fn world_input_enabled(
    setup: Option<Res<crate::states::SetupStep>>,
    tutorial: Option<Res<crate::resources::TutorialState>>,
    dialogs: Query<(), BlockingModal>,
) -> bool {
    dialogs.is_empty() && crate::states::gameplay_shortcuts_enabled(setup, tutorial)
}

fn cancel_placement_preview(
    mut commands: Commands,
    mut build: ResMut<crate::resources::BuildState>,
    previews: Query<Entity, Or<(With<PlacementCursor>, With<SellCursor>)>>,
) {
    if build.is_dragging {
        build.is_dragging = false;
        build.last_placed_tile = None;
    }
    for entity in &previews {
        commands.entity(entity).try_despawn();
    }
}

#[test]
fn dialogs_block_the_lot_but_tutorial_instructions_allow_building() {
    use crate::resources::{FleetOfferBanner, TutorialState, TutorialStep};
    use bevy::ecs::system::RunSystemOnce;

    let mut world = World::new();
    let allowed = |world: &mut World| world.run_system_once(world_input_enabled).unwrap();
    world.init_resource::<crate::states::SetupStep>();
    assert!(!allowed(&mut world));
    world.remove_resource::<crate::states::SetupStep>();
    world.init_resource::<TutorialState>();
    for step in [
        TutorialStep::Welcome,
        TutorialStep::PlaceCharger,
        TutorialStep::PlaceTransformer,
        TutorialStep::StartDay,
        TutorialStep::FixCharger,
        TutorialStep::SwitchSite,
    ] {
        world.resource_mut::<TutorialState>().advance_to(step);
        assert_eq!(allowed(&mut world), !step.shows_modal(), "{step:?}");
    }
    world.resource_mut::<TutorialState>().skip();
    assert!(allowed(&mut world));
    let offer = world
        .spawn(FleetOfferBanner {
            contract_id: "fleet".into(),
        })
        .id();
    assert!(!allowed(&mut world));
    world.despawn(offer);
    assert!(allowed(&mut world));
    world.spawn(crate::ui::LedgerModalUI);
    assert!(!allowed(&mut world));
}

/// Plugin that registers all game systems
pub struct SystemsPlugin;

impl Plugin for SystemsPlugin {
    fn build(&self, app: &mut App) {
        // Initialize revision tracking resources for grid change detection
        app.init_resource::<scene::ChargerSyncRevision>()
            .init_resource::<demand_warnings::DemandWarnings>()
            .init_resource::<scene::TransformerSyncRevision>();

        schedule::install(app);
        app.add_systems(
            Update,
            update_ambient_sprite_positions
                .in_set(GameSystemSet::SpriteUpdate)
                .run_if(is_playing.and_then(is_station_open)),
        );

        // Sprite systems - run when game is visible (Playing, Paused, or GameOver)
        // All rendering uses SVG assets - no fallback sprites
        // Note: run_if(is_game_visible) is set at the set level, not here
        // Note: spawn_charger_sprites was removed - ChargerSprite is now spawned
        // in sync_chargers_with_grid (scene.rs) to avoid deferred command timing issues
        app.add_systems(
            Update,
            (
                (
                    spawn_vehicle_sprites,
                    update_charger_sprites,
                    update_vehicle_positions,
                    update_driver_mood_sprites,
                    update_soc_indicators,
                    cleanup_driver_sprites,
                    update_floating_money,
                    update_floating_wrench,
                    spawn_fault_pulse_vfx,
                    spawn_fault_pulse_on_fault,
                    update_fault_pulse_vfx,
                ),
                (
                    spawn_broken_charger_icons,
                    update_broken_charger_icon_positions,
                    sync_charger_badges,
                    spawn_frustration_indicators,
                    update_frustration_indicator_positions,
                    spawn_technician_sprite,
                    update_technician_sprite,
                    animate_technician_working,
                    spawn_power_throttle_icons,
                    update_power_throttle_icon_positions,
                    sync_anti_theft_shield_indicators,
                    sync_charger_screens,
                    animate_security_camera_swivel,
                    animate_security_camera_led,
                    update_security_alert_bubble,
                ),
                (
                    update_theft_alarm_vfx,
                    update_stealing_spark_vfx,
                    update_robber_loot_bubble,
                    update_stolen_cable_sprite,
                    update_hacking_glitch_vfx,
                    update_hacker_loot_bubble,
                    fleet::fleet_visual_system,
                    fleet::animate_vehicle_halos,
                    fleet::toggle_fleet_debug,
                    fleet::fleet_debug_label_sync,
                ),
                (
                    update_grid_visuals,
                    (
                        update_transformer_gauges,
                        update_solar_generation_bar,
                        update_battery_soc_bar,
                    ),
                )
                    .chain(),
            )
                .in_set(GameSystemSet::SpriteUpdate),
        );
        app.add_systems(
            Update,
            fleet::ensure_fleet_halo_texture
                .in_set(GameSystemSet::SpriteUpdate)
                .before(fleet::fleet_visual_system)
                .before(fleet::toggle_fleet_debug)
                .before(fleet::fleet_debug_label_sync),
        );

        world_camera::install(app);
        app.add_systems(
            Startup,
            spawn_grid_background.after(crate::resources::load_image_assets),
        );

        // Screenshot automation systems
        app.init_resource::<ScreenshotMode>();
        app.add_systems(
            Update,
            screenshot_skip_menu_system.run_if(screenshot_mode_enabled),
        );
        app.add_systems(
            OnEnter(AppState::Loading),
            screenshot_skip_character_setup.run_if(screenshot_mode_enabled),
        );
        app.add_systems(
            OnEnter(AppState::Playing),
            screenshot_init_system
                .in_set(crate::states::PlayingEntry::Company)
                .before(crate::states::rent_starter_site)
                .run_if(screenshot_mode_enabled),
        );
        app.add_systems(
            Update,
            screenshot_automation_system
                .run_if(screenshot_mode_enabled)
                .run_if(in_state(AppState::Playing)),
        );

        // Publish one consistent browser snapshot after PostUpdate finishes
        // camera projection, UI layout and transform propagation.
        #[cfg(target_arch = "wasm32")]
        test_bridge::install(app);
    }
}
