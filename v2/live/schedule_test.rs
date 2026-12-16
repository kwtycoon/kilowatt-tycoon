//! Validate Bevy's actual plugin composition in CI without opening a
//! window, creating a renderer, starting audio, or running a saved company.
use bevy::prelude::*;
use kilowatt_tycoon::{ChargeOpsPlugin, states::AppState};

#[test]
fn live_schedules_initialize_without_a_gpu() {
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
    .init_asset::<Scene>()
    .init_asset::<Shader>()
    .add_plugins((ChargeOpsPlugin, super::LivePlugin));

    fn check(app: &mut App, label: impl bevy::ecs::schedule::ScheduleLabel) {
        app.world_mut().schedule_scope(label, |world, schedule| {
            schedule.initialize(world).unwrap();
        });
    }
    check(&mut app, Startup);
    check(&mut app, OnExit(AppState::Loading));
    check(&mut app, OnEnter(AppState::Playing));
    check(&mut app, PreUpdate);
    check(&mut app, Update);
    check(&mut app, PostUpdate);
    check(&mut app, Last);
    check(&mut app, OnEnter(AppState::DayEnd));
    check(&mut app, OnExit(AppState::DayEnd));
}
