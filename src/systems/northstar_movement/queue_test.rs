//! Exercise the customer queue through actual closing time without rendering.
//! Uses normal demand and real charge durations. Run the extended sweep with
//! `cargo test --locked --features v2 --lib queue_test -- --ignored --nocapture`.
use super::*;
use crate::components::Charger;
use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
use crate::events::{
    ChargerFaultEvent, ChargingCompleteEvent, DriverArrivedEvent, DriverLeftEvent,
};
use crate::hooks::HooksPlugin;
use crate::resources::{
    BuildState, ChargerPadType, EnvironmentState, GameSpeed, GameState, ImageAssets, PlayerProfile,
    SiteArchetype, SiteConfig, SiteId, SiteState, TechnicianState, create_northstar_grid,
};
use crate::states::AppState;
use crate::systems::{
    AmbientTrafficTimer, AmbientVehicle, ambient_to_customer_system, charger_cooldown_system,
    charger_state_system, charging_system, day_ending_system, driver_arrival_system,
    driver_spawn_system, frustrated_driver_system, patience_system, power_dispatch_system,
    queue_assignment_system,
    scene::{ChargerSyncRevision, sync_chargers_with_grid},
    spawn_ambient_traffic, time_system,
};
use bevy_ecs_tiled::prelude::tiled;
use std::collections::{HashMap, HashSet};

type Unit = ((i32, i32), ChargerPadType);

// Use the same pads as the four-day native playtest.
#[test]
fn first_street_clears() {
    check(SiteArchetype::ParkingLot, &[(4, 5), (8, 9)]);
}

#[test]
fn quick_charge_express_clears() {
    check(SiteArchetype::GasStation, &[(2, 1), (4, 1)]);
}

#[test]
fn central_fleet_plaza_clears() {
    check(SiteArchetype::FleetDepot, &[(6, 16), (17, 17), (21, 16)]);
}

#[test]
fn scooter_alley_clears() {
    check(
        SiteArchetype::ScooterHub,
        &[(3, 7), (5, 7), (9, 7), (11, 7), (16, 7), (20, 7)],
    );
}

// Six vehicles hold the loop at closing. The rider heading west is
// outside that loop but already occupies the compact's only detour.
#[test]
fn scooter_queue_clears_the_exit_when_a_waiting_rider_leaves() {
    use crate::components::VehicleType::{Compact, Scooter};
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    let site = load_site(SiteArchetype::ScooterHub);
    let exit = site.grid.exit_pos;
    let id = site.id;
    let mut app = station_app(site, &[((5, 7), ChargerPadType::L2)], 30, GameSpeed::Paused);
    let world = app.world_mut();
    world.resource_mut::<BuildState>().is_open = false;
    world.resource_mut::<AmbientTrafficTimer>().timer.pause();
    let mut plans = Vec::new();
    let cell = |(x, y): (i32, i32)| UVec3::new(x as u32, y as u32, 0);
    let point = |(x, y)| SiteGrid::grid_to_world(x, y);
    for (vehicle_type, phase, path) in [
        (Compact, DepartingHappy, &[(5, 3), (5, 2)][..]),
        (Scooter, DepartingHappy, &[(5, 5), (5, 4), (5, 3), (5, 2)]),
        (Scooter, DepartingAngry, &[(4, 4), (5, 4), (5, 3), (5, 2)]),
        (Scooter, Arriving, &[(4, 3), (4, 4), (5, 4), (5, 5), (5, 6)]),
        (Scooter, Arriving, &[(4, 2), (4, 3), (4, 4)]),
        (
            Scooter,
            Arriving,
            &[
                (7, 3),
                (6, 3),
                (5, 3),
                (4, 3),
                (3, 3),
                (3, 4),
                (3, 5),
                (3, 6),
            ],
        ),
    ] {
        let mut route: Vec<_> = path.iter().copied().map(cell).collect();
        if phase != Arriving {
            route.extend((6..=exit.0).map(|x| cell((x, exit.1))));
        }
        let dest = *path.last().unwrap();
        let (state, assigned_bay, waiting_tile) = match phase {
            DepartingHappy => (DriverState::Leaving, Some((5, 6)), None),
            DepartingAngry => (DriverState::LeftAngry, None, None),
            _ if dest == (4, 4) => (DriverState::Arriving, None, Some(dest)),
            _ => (DriverState::Arriving, Some(dest), None),
        };
        let progress = if phase == DepartingHappy { 0. } else { 0.5 };
        let p = point(path[0]).lerp(point(path[1]), progress);
        let actor = world
            .spawn((
                Driver {
                    vehicle_type,
                    state,
                    assigned_bay,
                    waiting_tile,
                    ..default()
                },
                BelongsToSite::new(id),
                VehicleMovement { phase, ..default() },
                Transform::from_translation(p.extend(0.)),
                AgentPos(route[0]),
                Pathfind::new(*route.last().unwrap()).mode(PathfindMode::AStar),
            ))
            .id();
        plans.push((actor, route));
    }
    check_closing_queue(&mut app, &plans, cell(exit), GameSpeed::Fast, 8);
}

// A full Scooter Alley can put two riders slightly past opposing stop
// lines, with another rider already following each into the approach.
#[test]
fn opposing_riders_clear_a_contested_exit_with_followers() {
    use crate::components::VehicleType::{Motorcycle, Scooter};
    use MovementPhase::{Arriving, DepartingHappy};
    let site = load_site(SiteArchetype::ScooterHub);
    let id = site.id;
    let mut app = station_app(
        site,
        &[
            ((13, 11), ChargerPadType::L2),
            ((5, 16), ChargerPadType::L2),
        ],
        30,
        GameSpeed::Paused,
    );
    let world = app.world_mut();
    world.resource_mut::<BuildState>().is_open = false;
    world.resource_mut::<AmbientTrafficTimer>().timer.pause();
    let mut vehicles = Vec::new();
    for (kind, y, phase, bay, progress) in [
        (Scooter, 3, Arriving, (13, 10), 0.05),
        (Motorcycle, 2, Arriving, (5, 15), 0.05),
        (Scooter, 5, DepartingHappy, (11, 10), 0.13),
        (Scooter, 6, DepartingHappy, (9, 10), 0.13),
        (Scooter, 7, DepartingHappy, (20, 10), 0.13),
    ] {
        let arriving = phase == Arriving;
        let path: Vec<_> = if arriving {
            ((y..=8).map(|row| (28, row)))
                .chain((bay.0..28).rev().map(|x| (x, 8)))
                .chain((9..=bay.1).map(|row| (bay.0, row)))
                .collect()
        } else {
            (4..=y)
                .rev()
                .map(|row| (28, row))
                .chain([(27, 4), (27, 3), (27, 2), (28, 2)])
                .collect()
        };
        let at = |i: usize| SiteGrid::grid_to_world(path[i].0, path[i].1);
        let position = at(0).lerp(at(1), progress);
        let route: Vec<_> = path
            .into_iter()
            .map(|(x, y)| UVec3::new(x as u32, y as u32, 0))
            .collect();
        let car = world
            .spawn((
                Driver {
                    vehicle_type: kind,
                    state: if arriving {
                        DriverState::Arriving
                    } else {
                        DriverState::Leaving
                    },
                    assigned_bay: Some(bay),
                    ..default()
                },
                BelongsToSite::new(id),
                VehicleMovement { phase, ..default() },
                Transform::from_translation(position.extend(0.)),
                AgentPos(route[0]),
                Pathfind::new(*route.last().unwrap()).mode(PathfindMode::AStar),
            ))
            .id();
        vehicles.push((car, route));
    }
    check_closing_queue(
        &mut app,
        &vehicles,
        UVec3::new(28, 2, 0),
        GameSpeed::Normal,
        12,
    );
}

fn check_closing_queue(
    app: &mut App,
    plans: &[(Entity, Vec<UVec3>)],
    exit: UVec3,
    speed: GameSpeed,
    seconds: usize,
) {
    // Restore the half-finished turns after Northstar processes new requests.
    app.update();
    let mut exits = HashSet::new();
    for (e, route) in plans {
        app.world_mut()
            .entity_mut(*e)
            .insert((NextPos(route[1]), Path::from_slice(&route[2..], 0)));
    }
    let mut clock = app.world_mut().resource_mut::<GameClock>();
    clock.day_ending = true;
    clock.set_speed(speed);
    for _ in 0..30 * seconds {
        app.update();
        let world = app.world();
        let mut centers = Vec::new();
        for &(e, _) in plans {
            let Some(motion) = world.get::<VehicleMovement>(e) else {
                continue;
            };
            if motion.phase == MovementPhase::Exited {
                assert_eq!(world.get::<AgentPos>(e).unwrap().0, exit);
                exits.insert(e);
            } else {
                let p = world.get::<Transform>(e).unwrap().translation;
                assert!(
                    centers
                        .iter()
                        .all(|&q| p.distance(q) >= TILE_SIZE / METRES_PER_TILE)
                );
                centers.push(p);
            }
        }
        if matches!(
            world.resource::<NextState<AppState>>(),
            NextState::Pending(AppState::DayEnd)
        ) {
            break;
        }
    }
    assert_eq!(exits.len(), plans.len(), "customers stranded at closing");
}

#[test]
fn breakwater_marina_clears() {
    check(SiteArchetype::Marina, &[(10, 13), (11, 8), (4, 13), (8, 8)]);
}

fn check(kind: SiteArchetype, pads: &[(i32, i32)]) {
    let site = load_site(kind);
    let units = pads
        .iter()
        .map(|&p| (p, default_model(kind)))
        .collect::<Vec<_>>();
    let mut waiting = 0;
    // Smaller installations put pressure on the waiting areas.
    let starter = if kind == SiteArchetype::FleetDepot {
        2
    } else {
        1
    };
    for (size, fps) in [
        (units.len(), 30),
        (starter, 30),
        (starter, 24),
        (starter, 60),
    ] {
        let day = run_day(site.clone(), &units[..size], fps, GameSpeed::Fast);
        assert!(day.cleared, "{kind:?} failed to clear at {fps} fps");
        waiting += day.queued;
    }
    assert!(waiting > 0, "{kind:?}: no vehicle reached a queue");
}

fn default_model(kind: SiteArchetype) -> ChargerPadType {
    if kind == SiteArchetype::ScooterHub {
        ChargerPadType::L2
    } else {
        ChargerPadType::DCFC150
    }
}

pub(crate) fn load_site(kind: SiteArchetype) -> SiteState {
    use SiteArchetype::*;
    let (file, transformer) = match kind {
        ParkingLot => ("01_first_street", Some((13, 1))),
        GasStation => ("02_quick_charge_express", Some((14, 1))),
        FleetDepot => ("03_central_fleet_plaza", Some((4, 6))),
        ScooterHub => ("04_scooter_alley", None),
        Marina => ("05_breakwater_marina", Some((2, 9))),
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

// Full-day exploratory sweep. Hardware and time steps are reproducible,
// while customer mix and behavior deliberately use live random draws.
#[test]
#[ignore = "long randomized traffic sweep across all bay positions"]
fn every_single_bay_and_mixed_installation() {
    use ChargerPadType::*;
    use SiteArchetype::*;
    let mut failures = 0;
    let mut days = 0;
    for kind in [ParkingLot, GasStation, FleetDepot, ScooterHub, Marina] {
        let site = load_site(kind);
        let mut pads: Vec<_> = site
            .grid
            .get_parking_bays()
            .into_iter()
            .map(|(x, y)| {
                let (dx, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
                ((x + dx, y + dy), default_model(kind))
            })
            .collect();
        pads.sort_by_key(|p| p.0);
        let mut layouts: Vec<_> = pads.iter().map(|p| vec![*p]).collect();
        layouts.push(pads.clone());
        if kind != ScooterHub {
            for (i, pad) in pads.iter_mut().enumerate() {
                pad.1 = [L2, DCFC350, L2, DCFC50, L2, DCFC100, L2, DCFC150][i % 8];
            }
            layouts.push(vec![(pads[0].0, DCFC50), (pads.last().unwrap().0, L2)]);
            layouts.push(pads);
        }
        for units in layouts {
            for speed in [GameSpeed::Fast, GameSpeed::Normal] {
                let day = run_day(site.clone(), &units, 30, speed);
                failures += usize::from(!day.cleared || day.nearest_m < 1.);
                days += 1;
            }
        }
    }
    assert_eq!(failures, 0, "{failures} of {days} cases failed");
}

struct Outcome {
    queued: usize,
    cleared: bool,
    nearest_m: f32,
}

pub(crate) fn station_app(
    mut site: SiteState,
    units: &[Unit],
    fps: usize,
    speed: GameSpeed,
) -> App {
    let mut app = App::new();
    let id = site.id;
    site.root_entity = Some(app.world_mut().spawn_empty().id());
    for &((x, y), model) in units {
        let (x, y) = site.grid.charger_bay_for_pad(x, y).unwrap();
        site.grid.place_charger(x, y, model).unwrap();
    }
    assert!(site.grid.validate_for_open().can_open);
    let grid = create_northstar_grid(&site.grid);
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
    .init_resource::<NextState<AppState>>()
    .init_resource::<SiteConfig>()
    .init_resource::<GameState>()
    .init_resource::<GameClock>()
    .init_resource::<BuildState>()
    .init_resource::<EnvironmentState>()
    .init_resource::<PlayerProfile>()
    .init_resource::<TechnicianState>()
    .init_resource::<AmbientTrafficTimer>()
    .init_resource::<BeforeMovement>()
    .init_resource::<ChargerSyncRevision>()
    .init_resource::<Assets<Image>>()
    .init_resource::<ImageAssets>()
    .add_message::<DriverArrivedEvent>()
    .add_message::<ChargerFaultEvent>()
    .add_message::<ChargingCompleteEvent>()
    .add_message::<DriverLeftEvent>()
    .add_systems(
        Startup,
        (sync_chargers_with_grid, |mut units: Query<&mut Charger>| {
            for mut unit in &mut units {
                unit.connector_jam_chance = 0.;
            }
        })
            .chain(),
    )
    .add_systems(
        Update,
        (
            time_system,
            driver_spawn_system,
            ambient_to_customer_system,
            driver_arrival_system,
            spawn_ambient_traffic,
            vehicle_lane_preferences,
        )
            .chain()
            .before(PathingSet),
    )
    .add_systems(
        Update,
        (
            charger_state_system,
            charger_cooldown_system,
            power_dispatch_system,
            charging_system,
            queue_assignment_system,
            patience_system,
            frustrated_driver_system,
            record_approaches,
            northstar_move_vehicles,
            northstar_arrival_detection,
            northstar_trigger_departure,
            northstar_cleanup_ambient,
            northstar_handle_pathfinding_failed,
            northstar_handle_reroute_failed,
            northstar_clear_cooldown_on_success,
            day_ending_system,
        )
            .chain()
            .after(PathingSet),
    )
    // Inspect the last cell before normal exit cleanup.
    .add_systems(First, northstar_cleanup_exited);
    let world = app.world_mut();
    world.resource_mut::<BuildState>().is_open = true;
    world.resource_mut::<GameClock>().set_speed(speed);
    world.spawn(grid);
    app
}

// The 3D view uses four metres per tile. Raw simulation centres are a
// warning for overlapping traffic. Mesh clearances need a rendered test.
const METRES_PER_TILE: f32 = 4.;
const TRACE_DISTANCE_M: f32 = 1.6;

fn run_day(site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> Outcome {
    let file = site.name.clone();
    let exit = site.grid.exit_pos;
    let fairway = site
        .grid
        .vehicle_exit(crate::components::VehicleType::Speedboat);
    let mut app = station_app(site, units, fps, speed);
    let mut visits = HashMap::new();
    let mut queued = HashSet::new();
    let mut active = [HashSet::new(), HashSet::new()];
    let mut exits = HashSet::new();
    let mut forced = 0;
    let mut skipped = 0;
    let mut nearest_m = f32::INFINITY;
    let mut close = String::new();
    let mut transition = None;
    let mut positions = Vec::new();
    let mut agents = app.world_mut().query::<(
        Entity,
        Option<&Driver>,
        &AgentPos,
        &VehicleMovement,
        &Transform,
    )>();
    let duration = (86400. / speed.multiplier()) as usize;
    for frame in 0..(fps * (duration + 47)) {
        app.update();
        let world = app.world_mut();
        positions.clear();
        for (e, driver, pos, movement, transform) in agents.iter(world) {
            if movement.phase != MovementPhase::Exited {
                let here = transform.translation.truncate();
                for &(other, point) in &positions {
                    let separation = here.distance(point) * METRES_PER_TILE / TILE_SIZE;
                    if separation < nearest_m {
                        nearest_m = separation;
                        if nearest_m < TRACE_DISTANCE_M {
                            close = format!(
                                "frame={frame} {} vs {}",
                                describe(world, e),
                                describe(world, other)
                            );
                        }
                    }
                }
                positions.push((e, here));
            }
            let Some(driver) = driver else { continue };
            if let Some(last) = visits.insert(e, pos.0) {
                skipped +=
                    usize::from((last.as_ivec3() - pos.0.as_ivec3()).abs().element_sum() > 1);
            }
            if driver.state == DriverState::Queued {
                queued.insert(e);
            }
            if driver.state == DriverState::Charging {
                let c = world
                    .get::<Charger>(driver.assigned_charger.unwrap())
                    .unwrap();
                assert!(driver.vehicle_type.is_compatible_with(c.charger_type));
                active[usize::from(c.charger_type == crate::components::ChargerType::DcFast)]
                    .insert(e);
            }
            if movement.phase == MovementPhase::Exited {
                let exit = if driver.vehicle_type == crate::components::VehicleType::Speedboat {
                    fairway
                } else {
                    exit
                };
                if (pos.0.x as i32, pos.0.y as i32) != exit {
                    eprintln!("{file} {} removed away from exit at {:?}", driver.id, pos.0);
                    forced += 1;
                }
                exits.insert(e);
            }
        }
        if !matches!(
            world.resource::<NextState<AppState>>(),
            NextState::Pending(AppState::DayEnd)
        ) {
            continue;
        }
        let clock = world.resource::<GameClock>();
        assert!(clock.day_ending);
        let clearing = clock.total_real_time - clock.day_ending_since;
        // The headless app records the request but never enters DayEnd.
        // A failed request remains a test failure even if traffic eventually
        // drains. Measure how much time moving customers would have needed.
        let remaining = visits.len() - exits.len();
        let (requested, stranded) = *transition.get_or_insert((clearing, remaining));
        if remaining > 0 && clearing < 45. {
            continue;
        }
        let site = world.resource::<MultiSiteManager>().active_site().unwrap();
        let cleared = stranded == 0
            && forced == 0
            && skipped == 0
            && site.sessions_today > 0
            && site.charger_queue.total_waiting() == 0;
        eprintln!(
            "{file} {speed:?}/{fps}fps bays={} visited={} queued={} AC={} DC={} served={} exited={} stranded={stranded} forced={forced} skipped={skipped} requested={requested:.2}s remaining={remaining} clearing={clearing:.2}s nearest={nearest_m:.3}m",
            units.len(),
            visits.len(),
            queued.len(),
            active[0].len(),
            active[1].len(),
            site.sessions_today,
            exits.len()
        );
        if !cleared || nearest_m < TRACE_DISTANCE_M {
            eprintln!("pads={units:?} {close}");
        }
        if !cleared {
            report_traffic(world);
        }
        return Outcome {
            queued: queued.len(),
            cleared,
            nearest_m,
        };
    }
    panic!("{file} never reached day-end");
}

// Include the same progress and entity tie breaker used to arbitrate a
// contested lane. Ambient vehicles can block customers even at closing.
fn report_traffic(world: &mut World) {
    let xy = |v: UVec3| (v.x as i32, v.y as i32);
    for (e, driver, ambient, at, next, path, motion, transform) in world
        .query::<(
            Entity,
            Option<&Driver>,
            Option<&AmbientVehicle>,
            &AgentPos,
            Option<&NextPos>,
            Option<&Path>,
            &VehicleMovement,
            &Transform,
        )>()
        .iter(world)
    {
        let (x, y) = xy(at.0);
        let progress = transform
            .translation
            .truncate()
            .distance(SiteGrid::grid_to_world(x, y))
            / TILE_SIZE;
        let route: Vec<_> = next
            .into_iter()
            .map(|n| n.0)
            .chain(path.into_iter().flat_map(|p| p.path().iter().copied()))
            .take(9)
            .map(xy)
            .collect();
        let label = if let Some(d) = driver {
            format!(
                "{} {:?} {:?} target {:?}",
                d.id,
                d.vehicle_type,
                d.state,
                d.assigned_bay.or(d.waiting_tile)
            )
        } else {
            format!("drive-by {:?}", ambient.map(|v| v.vehicle_type))
        };
        eprintln!(
            "{e:?} {label} {:?} ({x}, {y}) +{progress:.2} -> {route:?}",
            motion.phase
        );
    }
}

#[derive(Resource, Default)]
struct BeforeMovement(HashMap<Entity, (UVec3, Option<UVec3>, MovementPhase, f32)>);

fn record_approaches(
    mut record: ResMut<BeforeMovement>,
    query: Query<(
        Entity,
        &AgentPos,
        Option<&NextPos>,
        &VehicleMovement,
        &Transform,
    )>,
) {
    record.0.clear();
    for (e, p, n, m, t) in &query {
        let progress = t
            .translation
            .truncate()
            .distance(SiteGrid::grid_to_world(p.0.x as i32, p.0.y as i32))
            / TILE_SIZE;
        record.0.insert(e, (p.0, n.map(|n| n.0), m.phase, progress));
    }
}

fn describe(world: &World, id: Entity) -> String {
    let label = world
        .get::<Driver>(id)
        .map(|d| format!("{}-{:?}-{:?}", d.id, d.vehicle_type, d.state))
        .unwrap_or_else(|| "drive-by".to_owned());
    let (p, n, phase, progress) = world.resource::<BeforeMovement>().0[&id];
    let q = n
        .map(|p| format!("({},{})", p.x, p.y))
        .unwrap_or_else(|| "none".into());
    format!("{label} {phase:?} ({},{})+{progress:.2}→{q}", p.x, p.y)
}
