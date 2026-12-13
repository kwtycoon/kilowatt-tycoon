//! Game state management for controlling game flow.
//!
//! This module implements a state machine for managing different phases of the game:
//! - `MainMenu`: Initial menu screen
//! - `Loading`: Asset loading with progress display
//! - `Playing`: Operator setup and active gameplay
//! - `Paused`: Game paused (time frozen, UI visible)
//! - `DayEnd`: End of day summary screen
//! - `GameOver`: End screen (win or lose)

pub mod character_setup;
pub mod day_end;
pub mod game_over;
pub mod loading;
pub mod main_menu;
pub mod pause;
pub mod playing;

use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::prelude::*;

pub use character_setup::*;
use day_end::interactions::{
    auto_submit_score_on_day_end, day_end_system, kpi_toggle_system, on_exit_day_end,
};
use day_end::report::prepare_day_end_report;
use day_end::ui::spawn_day_end_ui;
pub use game_over::*;
pub use loading::*;
pub use main_menu::*;
pub use pause::*;
pub use playing::*;

/// Primary application state for controlling game flow.
///
/// # State Transitions
/// ```text
/// Loading -> Playing (including setup) <-> Paused
///               | -> DayEnd   -> Playing (next day)
///               | -> GameOver -> Loading
///               | -> Loading (change company)
/// ```
#[derive(States, Debug, Clone, Copy, Default, Eq, PartialEq, Hash)]
pub enum AppState {
    /// Main menu
    MainMenu,
    /// Loading assets and preparing the scene
    #[default]
    Loading,
    /// Character selection and name input
    CharacterSetup,
    /// Active gameplay (time can be paused/running, building always allowed)
    Playing,
    /// Game paused (from Playing state only)
    Paused,
    /// End of day summary screen
    DayEnd,
    /// Game over screen (win or lose)
    GameOver,
}

impl AppState {
    /// Returns true if the game simulation should be running
    pub fn is_simulation_active(&self) -> bool {
        matches!(self, AppState::Playing)
    }

    /// Returns true if we're in a state where the game world is visible
    pub fn is_game_visible(&self) -> bool {
        matches!(
            self,
            AppState::CharacterSetup
                | AppState::Playing
                | AppState::Paused
                | AppState::DayEnd
                | AppState::GameOver
        )
    }

    /// Returns true if we're in a menu state
    pub fn is_menu(&self) -> bool {
        matches!(self, AppState::MainMenu | AppState::GameOver)
    }
}

pub(crate) fn install_loading(app: &mut App) {
    app.init_state::<AppState>()
        .init_resource::<TouchScrollState>()
        .add_systems(Update, (ui_scroll_system, ui_touch_scroll_system))
        // Loading systems
        .add_systems(
            OnEnter(AppState::Loading),
            (setup_loading_screen, start_asset_loading),
        )
        .add_systems(OnExit(AppState::Loading), cleanup_loading_screen)
        .add_systems(
            Update,
            (
                update_loading_progress,
                populate_template_cache,
                populate_available_sites,
                populate_game_data_from_assets,
                check_loading_complete,
                update_minimal_loading_indicator,
            )
                .run_if(in_state(AppState::Loading)),
        );
}

/// Plugin that sets up the state machine and state-related systems
pub struct StatesPlugin;

impl Plugin for StatesPlugin {
    fn build(&self, app: &mut App) {
        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            PreUpdate,
            pause_behind_landing_page.run_if(in_state(AppState::Playing)),
        );
        playing::install_entry(app);
        character_setup::install_controls(app);
        install_loading(app);
        app
            // Paused state
            .add_systems(OnExit(AppState::Paused), on_exit_paused)
            .add_systems(Update, pause_menu_system.run_if(in_state(AppState::Paused)))
            // DayEnd state
            .add_systems(
                OnEnter(AppState::DayEnd),
                (
                    (
                        cleanup_entities_on_day_end,
                        cleanup_hacker_entities_on_day_end,
                        crate::systems::cleanup_technicians_on_day_end,
                    ),
                    prepare_day_end_report,
                    crate::weekly::settle,
                    crate::returns::prepare_visits,
                    crate::save::checkpoint_day_end,
                    spawn_day_end_ui,
                    auto_submit_score_on_day_end.run_if(crate::weekly::company_mode),
                )
                    .chain(),
            )
            .add_systems(OnExit(AppState::DayEnd), on_exit_day_end)
            .add_systems(
                Update,
                (day_end_system, kpi_toggle_system).run_if(in_state(AppState::DayEnd)),
            )
            // GameOver state
            .add_systems(OnEnter(AppState::GameOver), setup_game_over)
            .add_systems(OnExit(AppState::GameOver), cleanup_game_over)
            .add_systems(
                Update,
                game_over_system.run_if(in_state(AppState::GameOver)),
            )
            // Pause toggle works in both Playing and Paused states
            .add_systems(
                Update,
                toggle_pause
                    .after(crate::systems::GameSystemSet::BuildInput)
                    .before(crate::systems::GameSystemSet::UiUpdate)
                    .run_if(in_state(AppState::Playing).or_else(in_state(AppState::Paused)))
                    .run_if(not(resource_exists::<SetupStep>)),
            );
    }
}

/// Marker component for main menu UI elements
#[derive(Component)]
pub struct MainMenuUI;

/// Marker component for character setup UI elements
#[derive(Component)]
pub struct CharacterSetupUI;

/// Marker component for day end UI elements
#[derive(Component)]
pub struct DayEndUI;

/// Continue to next day button marker for day end modal
#[derive(Component, Debug, Clone, Copy)]
pub struct DayEndContinueButton;

/// Toggle button between collapsed and expanded KPI views
#[derive(Component, Debug, Clone, Copy)]
pub struct KpiToggleButton;

/// Marker for the scrollable body of the day-end modal (used by test bridge).
#[derive(Component, Debug, Clone, Copy)]
pub struct DayEndScrollBody;

// ---------------------------------------------------------------------------
// Day-end cleanup systems (remain here since they don't belong to a specific
// sub-feature -- they clean up entities from many different systems)
// ---------------------------------------------------------------------------

/// Despawn all vehicles, robbers, and sprites when entering DayEnd.
fn cleanup_entities_on_day_end(
    mut commands: Commands,
    drivers: Query<Entity, With<crate::components::driver::Driver>>,
    ambient_vehicles: Query<Entity, With<crate::systems::ambient_traffic::AmbientVehicle>>,
    vehicle_sprites: Query<Entity, With<crate::systems::sprite::VehicleSprite>>,
    character_sprites: Query<Entity, With<crate::systems::sprite::DriverCharacterSprite>>,
    robbers: Query<Entity, With<crate::components::robber::Robber>>,
    theft_alarms: Query<Entity, With<crate::systems::sprite::TheftAlarmVfx>>,
    stealing_sparks: Query<Entity, With<crate::systems::sprite::StealingSparkVfx>>,
    loot_bubbles: Query<Entity, With<crate::systems::sprite::RobberLootBubble>>,
    stolen_cables: Query<Entity, With<crate::systems::sprite::StolenCableSprite>>,
    firetrucks: Query<Entity, With<crate::systems::power::EmergencyFiretruck>>,
    fire_vfx: Query<Entity, With<crate::systems::power::PixelFire>>,
    water_vfx: Query<Entity, With<crate::systems::power::TransformerWaterVfx>>,
) {
    for entity in &drivers {
        commands.entity(entity).try_despawn();
    }
    for entity in &ambient_vehicles {
        commands.entity(entity).try_despawn();
    }
    for entity in &vehicle_sprites {
        commands.entity(entity).try_despawn();
    }
    for entity in &character_sprites {
        commands.entity(entity).try_despawn();
    }
    for entity in &robbers {
        commands.entity(entity).try_despawn();
    }
    for entity in &theft_alarms {
        commands.entity(entity).try_despawn();
    }
    for entity in &stealing_sparks {
        commands.entity(entity).try_despawn();
    }
    for entity in &loot_bubbles {
        commands.entity(entity).try_despawn();
    }
    for entity in &stolen_cables {
        commands.entity(entity).try_despawn();
    }
    for entity in &firetrucks {
        commands.entity(entity).try_despawn();
    }
    for entity in &fire_vfx {
        commands.entity(entity).try_despawn();
    }
    for entity in &water_vfx {
        commands.entity(entity).try_despawn();
    }
}

/// Despawn hacker entities and cancel active hacker effects at day end.
fn cleanup_hacker_entities_on_day_end(
    mut commands: Commands,
    hackers: Query<Entity, With<crate::components::hacker::Hacker>>,
    hacker_glitch_vfx: Query<Entity, With<crate::systems::sprite::HackingGlitchVfx>>,
    hacker_loot_bubbles: Query<Entity, With<crate::systems::sprite::HackerLootBubble>>,
    mut multi_site: ResMut<crate::resources::MultiSiteManager>,
) {
    for entity in &hackers {
        commands.entity(entity).try_despawn();
    }
    for entity in &hacker_glitch_vfx {
        commands.entity(entity).try_despawn();
    }
    for entity in &hacker_loot_bubbles {
        commands.entity(entity).try_despawn();
    }

    for site_state in multi_site.owned_sites.values_mut() {
        site_state.hacker_overload_remaining_secs = 0.0;
        site_state.service_strategy.pricing.hacker_price_override = None;
        site_state
            .service_strategy
            .pricing
            .hacker_price_override_remaining_secs = 0.0;
    }
}

// ---------------------------------------------------------------------------
// Global UI scroll systems
// ---------------------------------------------------------------------------

const SCROLL_LINE_HEIGHT: f32 = 21.0;

fn ui_scroll_system(
    mut mouse_wheel: MessageReader<MouseWheel>,
    mut scrollable: Query<(&mut ScrollPosition, &Node, &ComputedNode)>,
) {
    let mut total_dy = 0.0_f32;
    for ev in mouse_wheel.read() {
        let dy = match ev.unit {
            MouseScrollUnit::Line => -ev.y * SCROLL_LINE_HEIGHT,
            MouseScrollUnit::Pixel => -ev.y,
        };
        total_dy += dy;
    }

    if total_dy == 0.0 {
        return;
    }

    for (mut scroll_pos, node, computed) in scrollable.iter_mut() {
        if node.overflow.y != OverflowAxis::Scroll {
            continue;
        }
        let content_h = computed.content_size().y;
        let visible_h = computed.size().y;
        let scale = computed.inverse_scale_factor();
        let max_scroll = ((content_h - visible_h) * scale).max(0.0);
        scroll_pos.y = (scroll_pos.y + total_dy).clamp(0.0, max_scroll);
    }
}

/// Tracks pointer-drag scroll gestures over UI scroll containers.
#[derive(Resource, Default)]
pub struct TouchScrollState {
    prev_y: Option<f32>,
    slider_start_x: Option<f32>,
    active_entity: Option<Entity>,
    cumulative_drag: f32,
    pub scrolling: bool,
}

const TOUCH_SCROLL_DEAD_ZONE: f32 = 8.0;

pub(crate) fn ui_touch_scroll_system(
    sliders: Query<&crate::ui::input::Interaction, With<crate::ui::SliderHandle>>,
    mut pointer: ResMut<crate::helpers::pointer::GamePointer>,
    mut state: ResMut<TouchScrollState>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut scrollable: Query<(
        Entity,
        &mut ScrollPosition,
        &Node,
        &ComputedNode,
        &bevy::ui::UiGlobalTransform,
    )>,
) {
    if !pointer.pressed && !pointer.just_pressed {
        if state.scrolling {
            pointer.just_released = false;
        }
        *state = TouchScrollState::default();
        return;
    }

    let Some(pos) = pointer.screen_position else {
        *state = TouchScrollState::default();
        return;
    };

    let dpr = windows
        .single()
        .map(|w: &Window| w.scale_factor())
        .unwrap_or(1.0);

    if pointer.just_pressed {
        let mut best: Option<(Entity, f32)> = None;
        for (entity, _scroll, node, computed, transform) in scrollable.iter() {
            // A compact HUD can enlarge just the charger panel. Hit-test
            // the same transformed surface as its buttons.
            if node.overflow.y != OverflowAxis::Scroll
                || !computed.contains_point(*transform, pos * dpr)
            {
                continue;
            }
            let area = computed.size().element_product() * transform.matrix2.determinant().abs();
            if best.is_none_or(|(_, a)| area < a) {
                best = Some((entity, area));
            }
        }

        *state = TouchScrollState {
            prev_y: Some(pos.y),
            slider_start_x: sliders
                .iter()
                .any(|i| *i == crate::ui::input::Interaction::Pressed)
                .then_some(pos.x),
            active_entity: best.map(|(e, _)| e),
            cumulative_drag: 0.0,
            scrolling: false,
        };
        return;
    }

    if state.scrolling {
        pointer.just_pressed = false;
        pointer.just_released = false;
    }

    let Some(prev_y) = state.prev_y else {
        return;
    };
    let Some(target) = state.active_entity else {
        state.prev_y = Some(pos.y);
        return;
    };

    let raw_dy = pos.y - prev_y;
    state.cumulative_drag += raw_dy;
    state.prev_y = Some(pos.y);

    // Lock the first deliberate gesture to one axis inside a scrollable panel.
    if !state.scrolling
        && let Some(x) = state.slider_start_x
    {
        let dx = (pos.x - x).abs();
        if dx >= TOUCH_SCROLL_DEAD_ZONE && dx > state.cumulative_drag.abs() {
            state.active_entity = None;
            return;
        }
    }
    if !state.scrolling && state.cumulative_drag.abs() < TOUCH_SCROLL_DEAD_ZONE {
        return;
    }
    state.scrolling = true;

    if let Ok((_entity, mut scroll_pos, _node, computed, transform)) = scrollable.get_mut(target)
        && let Some(inverse) = transform.try_inverse()
    {
        let isf = computed.inverse_scale_factor();
        let scroll_dy = inverse.transform_vector2(Vec2::new(0., -raw_dy * dpr)).y * isf;

        let content_h = computed.content_size().y;
        let visible_h = computed.size().y;
        let max_scroll = ((content_h - visible_h) * isf).max(0.0);
        scroll_pos.y = (scroll_pos.y + scroll_dy).clamp(0.0, max_scroll);
    }
}

#[cfg(test)]
#[test]
fn a_scaled_dock_scrolls_from_its_visible_edge_at_finger_speed() {
    use crate::helpers::pointer::GamePointer;
    use bevy::{math::Affine2, ui::UiGlobalTransform, window::PrimaryWindow};

    let mut app = App::new();
    app.init_resource::<TouchScrollState>()
        .add_systems(Update, ui_touch_scroll_system);
    let mut window = Window::default();
    window.resolution.set_scale_factor_override(Some(2.));
    app.world_mut().spawn((window, PrimaryWindow));
    let dock = app
        .world_mut()
        .spawn((
            Node {
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ComputedNode {
                size: vec2(200., 200.),
                content_size: vec2(200., 400.),
                inverse_scale_factor: 1.,
                ..default()
            },
            UiGlobalTransform::from(Affine2::from_scale_angle_translation(
                Vec2::splat(1.25),
                0.,
                vec2(400., 300.),
            )),
        ))
        .id();
    // At 2× the right edge moves from x=250 to x=262.5 on the phone.
    app.insert_resource(GamePointer {
        screen_position: Some(vec2(260., 175.)),
        just_pressed: true,
        pressed: true,
        is_touch: true,
        ..default()
    });
    app.update();
    let mut pointer = app.world_mut().resource_mut::<GamePointer>();
    pointer.just_pressed = false;
    pointer.screen_position = Some(vec2(260., 150.));
    app.update();
    // 25 logical pixels × 2 device pixels / 1.25 panel scale.
    let offset = app.world().get::<ScrollPosition>(dock).unwrap().y;
    assert!((offset - 40.).abs() < 0.001, "scroll offset {offset}");
}
