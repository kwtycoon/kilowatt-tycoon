use super::*;
use crate::resources::*;
use crate::systems::northstar_movement::queue_test::load_site;
use bevy_ecs_tiled::prelude::TiledMapAsset;

#[derive(Resource, Default)]
struct Views(u32);

fn enter(app: &mut App, state: AppState) {
    app.world_mut()
        .resource_mut::<NextState<AppState>>()
        .set(state);
    app.update();
    assert_eq!(app.world().resource::<State<AppState>>().get(), &state);
}

#[test]
fn pause_keeps_the_shift_and_next_day_takes_a_new_baseline() {
    // Use a restored lot, and no UI plugin. Equipment must have a parent
    // by the time a renderer attaches to the world.
    let mut app = App::new();
    app.add_plugins(bevy::state::app::StatesPlugin)
        .init_state::<AppState>()
        .init_resource::<MultiSiteManager>()
        .init_resource::<SiteTemplateCache>()
        .init_resource::<GameDataAssets>()
        .init_resource::<Assets<TiledMapAsset>>()
        .init_resource::<Assets<Image>>()
        .init_resource::<ImageAssets>()
        .init_resource::<BuildState>()
        .init_resource::<GameClock>()
        .init_resource::<GameState>()
        .init_resource::<AchievementState>()
        .init_resource::<FleetContractManager>()
        .init_resource::<Views>();
    install_entry(&mut app);
    app.add_systems(
        OnEnter(AppState::Playing),
        (|sites: Res<MultiSiteManager>, mut views: ResMut<Views>| {
            assert!(sites.active_site().unwrap().root_entity.is_some());
            views.0 += 1;
        })
        .in_set(PlayingEntry::View),
    );
    app.update();
    let lot = load_site(SiteArchetype::Marina);
    let id = lot.id;
    let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
    sites.owned_sites.insert(id, lot);
    sites.switch_to_site(id).unwrap();
    enter(&mut app, AppState::Playing);
    let world = app.world_mut();
    let root = world
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
        .root_entity;
    let mut fleet = world.resource_mut::<FleetContractManager>();
    assert!(!fleet.available.is_empty());
    fleet.available.clear();
    world
        .resource_mut::<AchievementState>()
        .unlock(AchievementKind::PlugAndPlay);
    world.resource_mut::<GameState>().add_charging_revenue(41.);
    let cash = world.resource::<GameState>().cash;
    for _ in 0..2 {
        enter(&mut app, AppState::Paused);
        enter(&mut app, AppState::Playing);
        let world = app.world();
        assert_eq!(world.resource::<Views>().0, 1);
        assert!(
            world
                .resource::<FleetContractManager>()
                .available
                .is_empty()
        );
        assert!(
            world
                .resource::<AchievementSnapshot>()
                .unlocked_at_day_start
                .is_empty()
        );
        assert_eq!(world.resource::<GameState>().cash, cash);
    }

    enter(&mut app, AppState::DayEnd);
    app.world_mut().resource_mut::<GameClock>().start_new_day();
    enter(&mut app, AppState::Playing);
    let world = app.world();
    assert_eq!(world.resource::<Views>().0, 1);
    assert_eq!(
        world.resource::<GameState>().ledger.current_date,
        world.resource::<GameClock>().ledger_date()
    );
    assert_eq!(
        world
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .root_entity,
        root
    );
    assert!(
        world
            .resource::<AchievementSnapshot>()
            .unlocked_at_day_start
            .contains(&AchievementKind::PlugAndPlay)
    );
}
