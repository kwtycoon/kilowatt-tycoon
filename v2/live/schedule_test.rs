//! Validate Bevy's actual plugin composition in CI without opening a
//! window, creating a renderer, starting audio, or running a saved company.
use bevy::prelude::*;
use kilowatt_tycoon::{ChargeOpsPlugin, states::AppState};

fn client() -> App {
    let mut app = App::new();
    // Tiled registers render systems during build. Give it a destination
    // without creating a device or running the extraction pipeline.
    app.insert_sub_app(bevy::render::RenderApp, bevy::app::SubApp::new());
    super::register_assets(&mut app);
    app.add_plugins((
        MinimalPlugins,
        bevy::state::app::StatesPlugin,
        AssetPlugin::default(),
        bevy::input::InputPlugin,
        TransformPlugin,
    ))
    .init_asset::<Image>()
    .init_asset::<Mesh>()
    .init_asset::<StandardMaterial>()
    .init_asset::<Gltf>()
    .init_asset::<Font>()
    .init_asset::<bevy::gltf::GltfMaterial>()
    .init_asset::<Shader>();
    // Material plugins resolve their shader paths from the render world.
    let assets = app.world().resource::<AssetServer>().clone();
    app.sub_app_mut(bevy::render::RenderApp)
        .insert_resource(assets);
    app
}

#[test]
fn live_schedules_initialize_without_a_gpu() {
    let mut app = client();
    app.add_plugins((ChargeOpsPlugin, super::LivePlugin));
    check_schedules(app);
}

#[test]
fn frostpeak_rehearsal_initializes_with_the_game_hud() {
    let mut app = client();
    app.add_plugins((ChargeOpsPlugin, super::LivePlugin));
    super::frostpeak::takeoff::install(&mut app);
    check_schedules(app);
}

#[test]
fn connected_game_shares_the_scene_without_campaign_or_simulation_plugins() {
    let mut app = client();
    app.init_resource::<kilowatt_tycoon::network::Session>()
        .add_plugins((ChargeOpsPlugin, super::LivePlugin));
    assert!(!app.is_plugin_added::<kilowatt_tycoon::systems::SystemsPlugin>());
    assert!(!app.is_plugin_added::<kilowatt_tycoon::save::SavePlugin>());
    assert!(!app.is_plugin_added::<kilowatt_tycoon::api::ApiPlugin>());
    use kilowatt_tycoon::resources::{BuildState, BuildTool};
    assert_eq!(
        app.world().resource::<BuildState>().selected_tool,
        BuildTool::Select
    );
    assert!(app.world().contains_resource::<super::Scene>());
    assert!(app.world().contains_resource::<super::traffic::Poses>());
    assert!(app.world().contains_resource::<super::handling::Handling>());
    assert!(
        !app.world()
            .contains_resource::<kilowatt_tycoon::systems::PhysicalConnections>()
    );
    check_schedules(app);
}

#[test]
fn imported_lot_uses_the_game_plugins_and_temporary_company() {
    let mut app = client();
    app.add_plugins((ChargeOpsPlugin, super::LivePlugin));
    let seed = serde_json::from_value(serde_json::json!({
        "name": "Pier", "layout": "marina", "hero": "Mallard", "rows": []
    }))
    .unwrap();
    super::preview::site::install(&mut app, seed);
    assert!(app.is_plugin_added::<kilowatt_tycoon::save::SavePlugin>());
    assert!(
        !app.world()
            .contains_resource::<kilowatt_tycoon::api::LeaderboardService>()
    );
    let clock = app
        .world()
        .resource::<kilowatt_tycoon::resources::GameClock>();
    assert_eq!(clock.speed.multiplier(), 1.);
    assert!(!clock.in_service());
    check_schedules(app);
}

fn check_schedules(mut app: App) {
    fn check(app: &mut App, label: impl bevy::ecs::schedule::ScheduleLabel) {
        app.world_mut().schedule_scope(label, |world, schedule| {
            schedule.initialize(world).unwrap();
        });
    }
    check(&mut app, Startup);
    check(&mut app, OnExit(AppState::Loading));
    check(&mut app, PreUpdate);
    check(&mut app, Update);
    check(&mut app, PostUpdate);
    check(&mut app, Last);
    if app.is_plugin_added::<kilowatt_tycoon::states::StatesPlugin>() {
        check(&mut app, OnEnter(AppState::Playing));
        check(&mut app, OnEnter(AppState::DayEnd));
        check(&mut app, OnExit(AppState::DayEnd));
    }
}
