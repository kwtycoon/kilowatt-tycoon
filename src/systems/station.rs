//! Windowless Bevy station shared by traffic tests, Dirtworks and the real-time host.
use crate::components::Charger;
use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
use crate::events::{
    ChargerFaultEvent, ChargingCompleteEvent, DriverArrivedEvent, DriverLeftEvent,
};
use crate::hooks::HooksPlugin;
use crate::resources::{
    BuildState, ChargerPadType, EnvironmentState, FleetContractManager, GameSpeed, GameState,
    ImageAssets, PlayerProfile, SiteArchetype, SiteConfig, SiteId, SiteState, TechnicianState,
};
use crate::resources::{GameClock, MultiSiteManager};
use crate::states::AppState;
use crate::systems::{
    AmbientTrafficTimer, GameSystemSet, charger_cooldown_system, charger_state_system,
    day_ending_system, frustrated_driver_system, patience_system,
    scene::{ChargerSyncRevision, sync_chargers_with_grid},
    schedule, spawn_missing_site_roots, sync_site_pathfinding, time_system,
};
use bevy::prelude::*;
use bevy_ecs_tiled::prelude::tiled;
use bevy_northstar::prelude::{CardinalNeighborhood, NorthstarPlugin};

pub(crate) type Unit = ((i32, i32), ChargerPadType);

pub(crate) fn load_site(kind: SiteArchetype) -> SiteState {
    use SiteArchetype::*;
    let (file, transformer) = match kind {
        ParkingLot => ("01_first_street", Some((13, 1))),
        GasStation => ("02_quick_charge_express", Some((14, 1))),
        FleetDepot => ("03_central_fleet_plaza", Some((4, 6))),
        ScooterHub => ("04_scooter_alley", None),
        Marina => ("05_breakwater_marina", Some((2, 9))),
        Frostpeak => ("07_frostpeak_resort", Some((1, 7))),
        Dirtworks => ("06_dirtworks_depot", Some((1, 9))),
    };
    let map = tiled::Loader::new()
        .load_tmx_map(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("assets/maps/{file}.tmx")),
        )
        .unwrap();
    let t = extract_template_from_map(&map).unwrap();
    let layout = t.initial_layout.unwrap();
    let exit = layout.exit_pos.unwrap();
    let id = SiteId(1);
    let mut site = SiteState::new(
        id,
        kind,
        t.name,
        t.grid_capacity_kva,
        t.popularity,
        t.challenge_level,
        t.grid_size.into(),
    );
    site.grid = build_site_grid_from_map(&map, layout.entry_pos.unwrap(), exit);
    if let Some((x, y)) = transformer {
        site.grid.place_transformer(x, y, 500.).unwrap();
    }
    site
}

pub(crate) fn station_app(site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> App {
    let mut app = site_app(site, units, fps, speed);
    app.add_systems(
        Update,
        (
            time_system.in_set(GameSystemSet::TimeUpdate),
            day_ending_system.in_set(GameSystemSet::EndOfShift),
        ),
    );
    app
}

pub(crate) fn site_app(mut site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> App {
    let mut app = App::new();
    let id = site.id;
    site.root_entity = None;
    for &((x, y), model) in units {
        let (x, y) = site.grid.charger_bay_for_pad(x, y).unwrap();
        site.grid.place_charger(x, y, model).unwrap();
    }
    assert!(site.grid.validate_for_open().can_open);
    use GameSystemSet::*;
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    sites.switch_to_site(id).unwrap();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f64(1. / fps as f64));
    app.add_plugins((
        HooksPlugin,
        NorthstarPlugin::<CardinalNeighborhood>::default(),
    ))
    .insert_resource(time)
    .insert_resource(sites)
    .insert_resource(State::new(AppState::Playing))
    .init_resource::<NextState<AppState>>()
    .init_resource::<FleetContractManager>()
    .init_resource::<SiteConfig>()
    .init_resource::<GameState>()
    .init_resource::<GameClock>()
    .init_resource::<BuildState>()
    .init_resource::<EnvironmentState>()
    .init_resource::<PlayerProfile>()
    .init_resource::<TechnicianState>()
    .init_resource::<AmbientTrafficTimer>()
    .init_resource::<ChargerSyncRevision>()
    .init_resource::<Assets<Image>>()
    .init_resource::<ImageAssets>()
    .add_message::<DriverArrivedEvent>()
    .add_message::<ChargerFaultEvent>()
    .add_message::<ChargingCompleteEvent>()
    .add_message::<DriverLeftEvent>()
    .add_systems(
        Startup,
        (
            spawn_missing_site_roots,
            sync_chargers_with_grid,
            |mut units: Query<&mut Charger>| {
                for mut unit in &mut units {
                    unit.connector_jam_chance = 0.;
                }
            },
        )
            .chain(),
    )
    .add_systems(
        Update,
        (
            sync_site_pathfinding.in_set(GridSync),
            (charger_state_system, charger_cooldown_system)
                .chain()
                .in_set(ChargerUpdate),
            (patience_system, frustrated_driver_system)
                .chain()
                .in_set(PatienceUpdate),
        ),
    );
    // Share the real dispatch, pathfinding, movement and arrival schedule.
    // The probe only substitutes a fixed clock and omits unrelated features.
    schedule::configure(&mut app);
    schedule::vehicles(&mut app);
    schedule::station_energy(&mut app);
    let world = app.world_mut();
    world.resource_mut::<BuildState>().is_open = true;
    world.resource_mut::<GameClock>().set_speed(speed);
    app
}
