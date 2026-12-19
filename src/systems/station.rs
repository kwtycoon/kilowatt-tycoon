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

#[cfg(test)]
fn maps() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps")
}

pub(crate) fn load_site(kind: SiteArchetype) -> SiteState {
    use SiteArchetype::*;
    let transformer = match kind {
        ParkingLot | Curbside => Some((13, 1)),
        GasStation => Some((14, 1)),
        FleetDepot => Some((4, 6)),
        ScooterHub => None,
        Marina => Some((2, 9)),
        Frostpeak => Some((1, 7)),
        Dirtworks => Some((1, 9)),
    };
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(kind.map_path());
    let (template, grid) = headless::load_grid(&path, transformer).unwrap();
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
    if fps == kwt_engine::period::HZ as usize
        && matches!(speed, GameSpeed::Service | GameSpeed::RealTime)
    {
        // Drive the campaign schedule with the same nanosecond boundaries
        // as a fixed-step station, including the extra ns every third tick.
        app.add_systems(First, |mut time: ResMut<Time>, mut tick: Local<u64>| {
            *tick += 1;
            time.advance_to(kwt_engine::period::elapsed(*tick));
        });
    } else {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f64(1. / fps as f64));
    }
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
