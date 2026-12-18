//! Windowless campaign fixture for traffic, Dirtworks and engine parity tests.
use crate::components::Charger;
use crate::resources::MultiSiteManager;
use crate::resources::{
    BuildState, EnvironmentState, FleetContractManager, GameSpeed, GameState, PlayerProfile,
    SiteArchetype, SiteConfig, SiteId, SiteState,
};
use crate::states::AppState;
use crate::systems::{
    AmbientTrafficTimer, GameSystemSet, charger_cooldown_system, charger_state_system,
    day_ending_system, frustrated_driver_system, patience_system,
    scene::{ChargerSyncRevision, sync_chargers_with_grid},
    schedule, spawn_missing_site_roots, sync_site_pathfinding, time_system,
};
use bevy::prelude::*;
use kwt_engine::headless;
pub(crate) use kwt_engine::headless::Unit;

pub(crate) fn maps() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps")
}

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
    let (template, grid) =
        headless::load_grid(&maps().join(format!("{file}.tmx")), transformer).unwrap();
    from_grid(kind, template, grid)
}

pub(crate) fn from_grid(
    kind: SiteArchetype,
    t: kwt_engine::grid::layout::SiteTemplateData,
    grid: kwt_engine::grid::SiteGrid,
) -> SiteState {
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
    site.grid = grid;
    site
}

pub(crate) fn station_app(site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> App {
    let mut app = site_app(site, units, speed);
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f64(1. / fps as f64));
    app.add_systems(
        Update,
        (
            time_system.in_set(GameSystemSet::TimeUpdate),
            day_ending_system.in_set(GameSystemSet::EndOfShift),
        ),
    );
    app
}

fn site_app(mut site: SiteState, units: &[Unit], speed: GameSpeed) -> App {
    let mut app =
        headless::app::<crate::resources::CharacterKind, crate::resources::marina::Lake>(speed);
    crate::hooks::register_power_hooks(&mut app);
    let id = site.id;
    site.root_entity = None;
    headless::prepare(&mut site.grid, units).unwrap();
    use GameSystemSet::*;
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    sites.switch_to_site(id).unwrap();
    app.insert_resource(sites)
        .insert_resource(State::new(AppState::Playing))
        .init_resource::<NextState<AppState>>()
        .init_resource::<FleetContractManager>()
        .init_resource::<SiteConfig>()
        .init_resource::<GameState>()
        .init_resource::<BuildState>()
        .init_resource::<EnvironmentState>()
        .init_resource::<PlayerProfile>()
        .init_resource::<AmbientTrafficTimer>()
        .init_resource::<ChargerSyncRevision>()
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
    app
}

#[cfg(test)]
mod parity;
