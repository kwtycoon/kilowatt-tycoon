//! Exercise the actual movement and routing plugins without a render loop.
//! The full native campaign separately verifies billing and charger state.
use super::*;
use crate::components::VehicleType;
use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
use crate::resources::{SiteArchetype, SiteId, SiteState, create_northstar_grid};
use bevy_ecs_tiled::prelude::tiled;

#[test]
fn every_bay_clears_in_multiple_orders_at_both_clock_speeds() {
    use SiteArchetype::*;
    use VehicleType::*;
    for (file, kind, types, spacing) in [
        (
            "01_first_street",
            ParkingLot,
            &[Compact, Sedan, Suv][..],
            2150,
        ),
        (
            "02_quick_charge_express",
            GasStation,
            &[Crossover, Pickup],
            2150,
        ),
        (
            "03_central_fleet_plaza",
            FleetDepot,
            &[Semi, Bus, Tractor, Firetruck],
            2150,
        ),
        (
            "08_canal_street",
            Curbside,
            &[Compact, Sedan, Crossover],
            2150,
        ),
        ("04_scooter_alley", ScooterHub, &[Scooter, Motorcycle], 1410),
        (
            "05_breakwater_marina",
            Marina,
            &[Speedboat, CamperVan],
            2150,
        ),
        (
            "07_frostpeak_resort",
            Frostpeak,
            &[Suv, Crossover, Sedan],
            1410,
        ),
        (
            "06_dirtworks_depot",
            Dirtworks,
            &VehicleType::QUARRY_FLEET,
            3000,
        ),
    ] {
        for wave in 0..24 {
            check_site(file, kind, types, spacing, wave);
        }
    }
}

fn check_site(file: &str, kind: SiteArchetype, types: &[VehicleType], spacing: usize, wave: u64) {
    use crate::resources::GameSpeed;
    let speed = if wave.is_multiple_of(2) {
        GameSpeed::Normal
    } else {
        GameSpeed::Fast
    };
    let fps = [24, 30, 60][wave as usize % 3];
    let seconds = speed.multiplier() as usize / fps;
    let map = tiled::Loader::new()
        .load_tmx_map(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("assets/maps/{file}.tmx")),
        )
        .unwrap();
    let layout = extract_template_from_map(&map)
        .unwrap()
        .initial_layout
        .unwrap();
    let entry = layout.entry_pos.unwrap();
    let exit = layout.exit_pos.unwrap();
    let mut sites = MultiSiteManager::default();
    let id = SiteId(1);
    let mut site = SiteState::new(id, kind, file.into(), 3000., 1., 3, (30, 21));
    site.grid = build_site_grid_from_map(&map, entry, exit);
    let mut bays = site.grid.get_parking_bays();
    bays.sort();
    if wave >= 6 {
        use rand::prelude::*;
        bays.shuffle(&mut StdRng::seed_from_u64(wave));
    }
    let grid = create_northstar_grid(&site.grid);
    sites.owned_sites.insert(id, site);
    sites.viewed_site_id = Some(id);
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f64(1. / fps as f64));
    let mut app = App::new();
    app.add_plugins(NorthstarPlugin::<CardinalNeighborhood>::default())
        .insert_resource(time)
        .insert_resource(sites)
        .init_resource::<GameClock>()
        .add_systems(Update, vehicle_lane_preferences.before(PathingSet))
        .add_systems(
            Update,
            (
                northstar_move_vehicles,
                northstar_arrival_detection,
                northstar_trigger_departure,
                northstar_handle_pathfinding_failed,
                northstar_handle_reroute_failed,
                northstar_clear_cooldown_on_success,
            )
                .chain()
                .after(PathingSet),
        );
    app.world_mut().spawn(grid);
    let cell = |(x, y): (i32, i32)| UVec3::new(x as u32, y as u32, 0);
    app.world_mut().resource_mut::<GameClock>().set_speed(speed);
    let mut visits = Vec::new();
    let mut served = 0;
    let mut departed = 0;
    for now in (0..86400).step_by(seconds) {
        if visits.len() < bays.len() && now >= visits.len() * spacing {
            let i = visits.len();
            let bay = bays[i];
            let grid = &app
                .world()
                .resource::<MultiSiteManager>()
                .get_site(id)
                .unwrap()
                .grid;
            let kind = match grid.get_content(bay.0, bay.1) {
                crate::resources::TileContent::BoatSlip => VehicleType::Speedboat,
                crate::resources::TileContent::CamperBay => VehicleType::CamperVan,
                crate::resources::TileContent::SledBay => VehicleType::Snowmobile,
                _ => types[i % types.len()],
            };
            let entry = grid.vehicle_entry(kind);
            let spawn_point = SiteGrid::grid_to_world(entry.0, entry.1);
            let entity = app
                .world_mut()
                .spawn((
                    Driver {
                        id: format!("Visit-{i}"),
                        vehicle_type: kind,
                        assigned_bay: Some(bay),
                        ..default()
                    },
                    BelongsToSite::new(id),
                    AgentPos(cell(entry)),
                    Blocking,
                    Pathfind::new(cell(bay)).mode(PathfindMode::AStar),
                    Transform::from_translation(spawn_point.extend(0.)),
                    VehicleMovement {
                        speed: if i < 10 { 145. } else { 150. },
                        ..default()
                    },
                ))
                .id();
            visits.push((entity, None, cell(entry)));
        }
        app.update();
        let world = app.world_mut();
        for (e, arrival, last) in &mut visits {
            let Some(agent) = world.get::<AgentPos>(*e) else {
                continue;
            };
            let pos = agent.0;
            let delta = pos.as_ivec3() - last.as_ivec3();
            assert!(
                delta.abs().element_sum() <= 1,
                "{file} skipped a cell at {pos:?}"
            );
            *last = pos;
            match world.get::<VehicleMovement>(*e).unwrap().phase {
                MovementPhase::Parked => {
                    if arrival.is_none() {
                        *arrival = Some(now);
                        served += 1;
                    }
                    let mut d = world.get_mut::<Driver>(*e).unwrap();
                    assert_eq!(pos, cell(d.assigned_bay.unwrap()));
                    d.state = if now >= arrival.unwrap() + 990 + 90 * (wave as usize % 6) {
                        DriverState::Leaving
                    } else {
                        DriverState::Charging
                    };
                }
                MovementPhase::Exited => {
                    assert!(arrival.is_some());
                    let vehicle = world.get::<Driver>(*e).unwrap().vehicle_type;
                    let exit = world
                        .resource::<MultiSiteManager>()
                        .get_site(id)
                        .unwrap()
                        .grid
                        .vehicle_exit(vehicle);
                    assert_eq!(pos, cell(exit));
                    departed += 1;
                    world.despawn(*e);
                }
                MovementPhase::DepartingAngry => panic!("{file} lost a driver at {pos:?}"),
                _ => {}
            }
        }
        if departed == bays.len() {
            break;
        }
    }
    assert_eq!(
        (served, departed),
        (bays.len(), bays.len()),
        "{file} at {fps} fps, {speed:?}, wave {wave}"
    );
}
