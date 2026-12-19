//! Exercise the customer queue through actual closing time without rendering.
//! Uses normal demand and real charge durations. Repeat all layouts with
//! `KW_TRAFFIC_RUNS=50 cargo v2-check -- queue_test:: --nocapture`. For a
//! sweep of all bay positions use `cargo v2-check -- queue_test --ignored --nocapture`.
mod closing;

use super::*;
use crate::components::Charger;
use crate::resources::{ChargerPadType, GameSpeed, SiteArchetype, SiteId, SiteState};
use crate::states::AppState;
use crate::systems::{AmbientTrafficTimer, AmbientVehicle, GameSystemSet, station};
pub(crate) use station::load_site;
use std::collections::{HashMap, HashSet};

type Unit = ((i32, i32), ChargerPadType);

// Cover starter lots as well as installations with several cabinets.
#[test]
fn first_street_clears() {
    check(SiteArchetype::ParkingLot, &[(4, 5), (8, 9)]);
}

#[test]
fn canal_street_clears() {
    check(SiteArchetype::Curbside, &[(6, 5), (9, 3), (6, 9), (9, 7)]);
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

#[test]
fn dirtworks_clears() {
    check(SiteArchetype::Dirtworks, &[(8, 10), (12, 10), (20, 10)]);
}

#[test]
fn frostpeak_resort_clears() {
    check(
        SiteArchetype::Frostpeak,
        &[(7, 7), (9, 12), (15, 7), (17, 12)],
    );
}

#[test]
fn frostpeak_sled_and_car_queues_stay_separate_even_at_capacity() {
    use crate::components::VehicleType::{Snowmobile, Suv};
    use crate::resources::TileContent::SnowTrail;
    let grid = load_site(SiteArchetype::Frostpeak).grid;
    assert_ne!(grid.vehicle_entry(Snowmobile), grid.vehicle_entry(Suv));
    assert_ne!(grid.vehicle_exit(Snowmobile), grid.vehicle_exit(Suv));
    let bays = grid.get_parking_bays();
    assert_eq!(bays.len(), 10);
    assert_eq!(grid.waiting_spaces.len(), 4);
    for (kind, expected) in [(Snowmobile, 4), (Suv, 6)] {
        let available: Vec<_> = bays
            .iter()
            .copied()
            .filter(|&(x, y)| grid.get_content(x, y).accepts_vehicle(kind))
            .collect();
        assert_eq!(available.len(), expected);
        let mut line = Vec::new();
        for _ in 0..2 {
            let (x, y) = grid
                .find_waiting_tile(&line, &available, &available)
                .unwrap();
            assert_eq!(grid.get_content(x, y) == SnowTrail, kind == Snowmobile);
            line.push((x, y));
        }
        // A full line may never spill into the other network, even if
        // both of its waiting spaces are available.
        assert_eq!(grid.find_waiting_tile(&line, &available, &available), None);
    }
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
    let runs = std::env::var("KW_TRAFFIC_RUNS").map_or(1, |n| {
        n.parse::<std::num::NonZeroUsize>()
            .expect("KW_TRAFFIC_RUNS must be a positive integer")
            .get()
    });
    // Smaller installations put pressure on the waiting areas.
    let starter = if kind == SiteArchetype::FleetDepot {
        2
    } else {
        1
    };
    for run in 1..=runs {
        let mut waiting = 0;
        for (size, fps) in [
            (units.len(), 30),
            (starter, 30),
            (starter, 24),
            (starter, 60),
        ] {
            let day = run_day(site.clone(), &units[..size], fps, GameSpeed::Fast);
            assert!(
                day.cleared,
                "{kind:?} run {run}/{runs} failed to clear at {fps} fps"
            );
            waiting += day.queued;
        }
        assert!(
            waiting > 0,
            "{kind:?} run {run}/{runs}: no vehicle reached a queue"
        );
    }
}

fn default_model(kind: SiteArchetype) -> ChargerPadType {
    if matches!(kind, SiteArchetype::ScooterHub | SiteArchetype::Curbside) {
        ChargerPadType::L2
    } else {
        ChargerPadType::DCFC150
    }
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
    for &kind in SiteArchetype::all_variants() {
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
        if kind == Dirtworks {
            for (i, pad) in pads.iter_mut().enumerate() {
                pad.1 = [DCFC350, DCFC50, DCFC100, DCFC150][i % 4];
            }
            layouts.push(vec![pads[0], *pads.last().unwrap()]);
            layouts.push(pads);
        } else if kind != ScooterHub {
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

pub(crate) fn station_app(site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> App {
    let mut app = station::station_app(site, units, fps, speed);
    app.init_resource::<BeforeMovement>().add_systems(
        Update,
        record_approaches
            .in_set(GameSystemSet::MovementUpdate)
            .before(northstar_move_vehicles),
    );
    app.init_resource::<Departures>().add_systems(
        Update,
        record_exits
            .in_set(GameSystemSet::MovementUpdate)
            .after(northstar_trigger_departure)
            .before(northstar_cleanup_exited),
    );
    app
}

// The 3D view uses four metres per tile. Raw simulation centres are a
// warning for overlapping traffic. Mesh clearances need a rendered test.
const METRES_PER_TILE: f32 = 4.;
const TRACE_DISTANCE_M: f32 = 1.6;

/// Capture the final cell before the real cleanup system despawns each driver.
#[derive(Default, Resource)]
struct Departures(Vec<(Entity, UVec3, crate::components::VehicleType)>);

fn record_exits(
    mut events: ResMut<Departures>,
    drivers: Query<(Entity, &Driver, &AgentPos, &VehicleMovement)>,
) {
    events.0.clear();
    for (e, driver, pos, movement) in &drivers {
        if movement.phase == MovementPhase::Exited {
            events.0.push((e, pos.0, driver.vehicle_type));
        }
    }
}

fn run_day(site: SiteState, units: &[Unit], fps: usize, speed: GameSpeed) -> Outcome {
    let file = site.name.clone();
    let site_id = site.id;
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
        }
        for &(e, pos, kind) in &world.resource::<Departures>().0 {
            if let Some(last) = visits.insert(e, pos) {
                skipped += usize::from((last.as_ivec3() - pos.as_ivec3()).abs().element_sum() > 1);
            }
            let target = world
                .resource::<MultiSiteManager>()
                .get_site(site_id)
                .unwrap()
                .grid
                .vehicle_exit(kind);
            if (pos.x as i32, pos.y as i32) != target {
                eprintln!("{file} {e:?} removed away from exit at {pos:?}");
                forced += 1;
            }
            exits.insert(e);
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
    for (e, driver, ambient, at, next, path, motion, transform, plan) in world
        .query::<(
            Entity,
            Option<&Driver>,
            Option<&AmbientVehicle>,
            &AgentPos,
            Option<&NextPos>,
            Option<&Path>,
            &VehicleMovement,
            &Transform,
            Option<&Pathfind>,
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
            "{e:?} {label} {:?} ({x}, {y}) +{progress:.3} reverse={} goal={:?} next={:?} -> {route:?}",
            motion.phase,
            motion.backing_out,
            plan.map(|p| xy(p.goal)),
            next.map(|n| xy(n.0))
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
