//! Replay a specific stuck queue with the real movement and closing systems.
//! Each route starts at the occupied tile, then the next tile and the rest of the path.
use super::*;
use crate::components::{DriverMood, VehicleFootprint, VehicleType};
use crate::systems::TrafficDirection;

// From a pair of Scooter Alley closing failures. A rider has started
// the last turn from the bay at (5,6). Cross traffic is stopped a full
// tile upstream but the riders behind have committed to the same turn.
#[test]
fn a_committed_scooter_can_finish_its_turn_with_traffic_on_the_stop_line() {
    use VehicleType::{Motorcycle, Scooter, Sedan};
    for (crossing, progress) in [(Sedan, 0.41), (Scooter, 0.97)] {
        let mut queue = ClosingQueue::scooter_alley(&[(5, 7)]);
        let exit = queue.exit;
        for (kind, x, y, advance) in [
            (crossing, 4, 2, 0.),
            (Scooter, 3, 2, 0.),
            (Scooter, 2, 2, 0.),
            (Motorcycle, 3, 3, 0.),
            (Scooter, 5, 3, progress),
            (Scooter, 5, 4, progress),
            (Scooter, 4, 4, progress),
        ] {
            // The rider crossing behind the queue heads east through
            // (5,4). It occupies the last rider's retreat without
            // joining the northbound line.
            let lane = if (x, y) == (4, 4) { 6 } else { x };
            let route = (x..lane)
                .map(|col| (col, y))
                .chain((exit.1..=y).rev().map(|row| (lane, row)))
                .chain((lane + 1..=exit.0).map(|col| (col, exit.1)));
            queue.add(
                Driver {
                    vehicle_type: kind,
                    state: DriverState::Leaving,
                    assigned_bay: (x == 5).then_some((5, 6)),
                    ..default()
                },
                VehicleMovement {
                    phase: MovementPhase::DepartingHappy,
                    progress: 1.,
                    backing_out: x == 5,
                    ..default()
                },
                route,
                advance,
            );
        }
        queue.assert_clears(GameSpeed::Fast, 8);
    }
}

// The last rider is halfway into its *final* tile. At closing nobody
// needs that waiting space, but it is still reserved until the rider
// reaches the centre of a tile and replans for the exit.
#[test]
fn a_cancelled_arrival_can_yield_on_its_last_step() {
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    use VehicleType::{Motorcycle, Scooter};
    let mut queue = ClosingQueue::scooter_alley(&[(3, 7), (5, 7)]);
    for (kind, phase, advance, steps) in [
        (Scooter, DepartingHappy, 0., &[(4, 2), (5, 2)][..]),
        (Scooter, DepartingHappy, 0., &[(3, 2), (4, 2)]),
        (Scooter, DepartingHappy, 0., &[(2, 2), (3, 2)]),
        (Motorcycle, DepartingHappy, 0., &[(3, 3), (3, 2)]),
        (Scooter, DepartingHappy, 0., &[(3, 4), (3, 3), (3, 2)]),
        (Scooter, DepartingHappy, 0.52, &[(5, 3), (5, 2)]),
        (Scooter, DepartingAngry, 0.52, &[(5, 4), (5, 3), (5, 2)]),
        (Scooter, Arriving, 0.52, &[(4, 4), (5, 4), (5, 5), (5, 6)]),
        (Scooter, Arriving, 0.52, &[(4, 3), (4, 4)]),
    ] {
        queue.road(kind, phase, advance, steps);
    }
    queue.assert_clears(GameSpeed::Fast, 8);
}

// This time the chain extends back to the edge of the road. A
// through driver has no side street available for a detour.
#[test]
fn a_queue_at_the_site_entry_can_make_space_for_a_turn() {
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    use VehicleType::{Compact, Scooter, Sedan};
    let mut queue = ClosingQueue::scooter_alley(&[(3, 7), (5, 7)]);
    queue.through(Scooter, 1, 0.315);
    let to_bay: Vec<_> = (3..=10)
        .map(|x| (x, 2))
        .chain([(10, 3), (10, 4), (11, 4), (11, 5), (11, 6)])
        .collect();
    queue.road(Scooter, Arriving, 0.315, &to_bay);
    for (kind, phase, advance, steps) in [
        (Scooter, DepartingHappy, 0.315, &[(2, 2), (3, 2)][..]),
        (Scooter, Arriving, 0.315, &[(4, 2), (4, 3), (4, 4)]),
        (
            Sedan,
            Arriving,
            0.815,
            &[(4, 3), (4, 4), (5, 4), (5, 5), (5, 6)],
        ),
        (
            Scooter,
            DepartingAngry,
            0.815,
            &[(4, 4), (5, 4), (5, 3), (5, 2)],
        ),
        (Scooter, DepartingHappy, 0.815, &[(5, 4), (5, 3), (5, 2)]),
        (Scooter, DepartingHappy, 0.815, &[(5, 3), (5, 2)]),
        (Scooter, DepartingAngry, 0., &[(3, 3), (3, 2)]),
        (Compact, DepartingHappy, 0., &[(3, 4), (3, 3), (3, 2)]),
        (
            Scooter,
            DepartingAngry,
            0.,
            &[(2, 4), (3, 4), (3, 3), (3, 2)],
        ),
    ] {
        queue.road(kind, phase, advance, steps);
    }
    queue.assert_clears(GameSpeed::Fast, 8);
}

// The through rider has room to roll back, but the sedan blocks the
// side street. Giving that rider the same lane must not restart the jam.
#[test]
fn a_through_rider_waits_for_the_leader_to_move_again() {
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    use VehicleType::{Motorcycle, Scooter, Sedan};
    let mut queue = ClosingQueue::scooter_alley(&[(3, 7), (5, 7)]);
    let at = 0.365;
    queue.through(Scooter, 1, 0.);
    queue.road(Scooter, DepartingHappy, 0., &[(2, 2), (3, 2)]);
    queue.through(Motorcycle, 3, at);
    queue.road(Scooter, Arriving, at, &[(4, 2), (4, 3), (4, 4)]);
    queue.road(
        Scooter,
        Arriving,
        at,
        &[(4, 3), (4, 4), (5, 4), (5, 5), (5, 6)],
    );
    queue.road(
        Scooter,
        DepartingAngry,
        at,
        &[(4, 4), (5, 4), (5, 3), (5, 2)],
    );
    queue.road(Scooter, DepartingHappy, at, &[(5, 4), (5, 3), (5, 2)]);
    queue.road(Scooter, DepartingHappy, at, &[(5, 3), (5, 2)]);
    queue.road(Sedan, DepartingHappy, 0.865, &[(3, 4), (3, 3), (3, 2)]);
    queue.road(Scooter, Arriving, at, &[(2, 4), (3, 4), (3, 5), (3, 6)]);
    queue.assert_clears(GameSpeed::Fast, 8);
}

// A departing motorcycle is still reversing. An arriving rider has
// already turned off the main lane. A drive-by occupies its retreat.
#[test]
fn a_drive_by_can_yield_to_a_crossing_behind_an_arrival() {
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    use VehicleType::{Motorcycle, Scooter};
    let mut queue = ClosingQueue::scooter_alley(&[(11, 7)]);
    queue.through(Motorcycle, 9, 0.3);
    queue.road(
        Scooter,
        Arriving,
        0.3,
        &[(10, 2), (10, 3), (10, 4), (11, 4), (11, 5), (11, 6)],
    );
    queue.road(Scooter, DepartingAngry, 0.3, &[(10, 3), (11, 3), (11, 2)]);
    queue.road(Motorcycle, DepartingHappy, 0.3, &[(11, 3), (11, 2)]);
    queue.assert_clears(GameSpeed::Fast, 8);
}

// Six vehicles hold the loop at closing. The rider heading west is
// outside that loop but already occupies the compact's only detour.
#[test]
fn scooter_queue_clears_the_exit_when_a_waiting_rider_leaves() {
    use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
    use VehicleType::{Compact, Scooter};
    let mut queue = ClosingQueue::scooter_alley(&[(5, 7)]);
    let exit = queue.exit;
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
        let mut route = path.to_vec();
        if phase != Arriving {
            route.extend((6..=exit.0).map(|x| (x, exit.1)));
        }
        let dest = *path.last().unwrap();
        let (state, assigned_bay, waiting_tile) = match phase {
            DepartingHappy => (DriverState::Leaving, Some((5, 6)), None),
            DepartingAngry => (DriverState::LeftAngry, None, None),
            _ if dest == (4, 4) => (DriverState::Arriving, None, Some(dest)),
            _ => (DriverState::Arriving, Some(dest), None),
        };
        let progress = if phase == DepartingHappy { 0. } else { 0.5 };
        queue.add(
            Driver {
                vehicle_type,
                state,
                assigned_bay,
                waiting_tile,
                ..default()
            },
            VehicleMovement { phase, ..default() },
            route,
            progress,
        );
    }
    queue.assert_clears(GameSpeed::Fast, 8);
}

// A full Scooter Alley can put two riders slightly past opposing stop
// lines, with another rider already following each into the approach.
#[test]
fn opposing_riders_clear_a_contested_exit_with_followers() {
    use MovementPhase::{Arriving, DepartingHappy};
    use VehicleType::{Motorcycle, Scooter};
    let mut queue = ClosingQueue::scooter_alley(&[(13, 11), (5, 16)]);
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
        queue.add(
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
            VehicleMovement { phase, ..default() },
            path,
            progress,
        );
    }
    queue.assert_clears(GameSpeed::Normal, 12);
}

// The final loader at bay 03 has to wait longer than the stall limit for
// the last convoy on the main road. It has a route and the road is moving.
#[test]
fn the_last_loader_waits_for_a_moving_convoy_at_dirtworks() {
    use VehicleType::{HaulTruck, WheelLoader};
    let mut queue = ClosingQueue::at(
        SiteArchetype::Dirtworks,
        &[((12, 10), ChargerPadType::DCFC150)],
    );
    for (x, progress) in [
        (3, 0.755),
        (7, 0.373),
        (14, 0.671),
        (18, 0.292),
        (21, 0.914),
        (25, 0.5),
    ] {
        queue.through(HaulTruck, x, progress);
    }
    queue.through(WheelLoader, 11, 0.);
    queue.add(
        Driver {
            vehicle_type: WheelLoader,
            state: DriverState::Leaving,
            ..default()
        },
        VehicleMovement {
            phase: MovementPhase::DepartingHappy,
            ..default()
        },
        [(26, 4), (26, 3), (27, 3), (28, 3), (29, 3)],
        0.,
    );
    queue.assert_clears(GameSpeed::Normal, 13);
}

struct ClosingQueue {
    app: App,
    site: SiteId,
    exit: (i32, i32),
    plans: Vec<(Entity, Vec<UVec3>)>,
}

fn cell((x, y): (i32, i32)) -> UVec3 {
    UVec3::new(x as u32, y as u32, 0)
}

impl ClosingQueue {
    const FPS: usize = 30;

    fn scooter_alley(pads: &[(i32, i32)]) -> Self {
        let units: Vec<_> = pads.iter().map(|&p| (p, ChargerPadType::L2)).collect();
        Self::at(SiteArchetype::ScooterHub, &units)
    }

    fn at(kind: SiteArchetype, units: &[Unit]) -> Self {
        let site = load_site(kind);
        let exit = site.grid.exit_pos;
        let id = site.id;
        let mut app = station_app(site, units, Self::FPS, GameSpeed::Paused);
        app.world_mut()
            .resource_mut::<AmbientTrafficTimer>()
            .timer
            .pause();
        Self {
            app,
            site: id,
            exit,
            plans: Vec::new(),
        }
    }

    fn through(&mut self, vehicle_type: VehicleType, x: i32, progress: f32) {
        let (exit, y) = self.exit;
        let speed = if vehicle_type.is_quarry() { 76. } else { 150. };
        self.add(
            (
                AmbientVehicle {
                    vehicle_type,
                    direction: TrafficDirection::LeftToRight,
                    mood: DriverMood::Neutral,
                    is_interested: false,
                    original_speed: speed,
                },
                VehicleFootprint {
                    length_tiles: vehicle_type.footprint_length_tiles(),
                },
            ),
            VehicleMovement {
                phase: MovementPhase::Arriving,
                speed,
                ..default()
            },
            (x..=exit).map(|x| (x, y)),
            progress,
        );
    }

    fn road(
        &mut self,
        kind: VehicleType,
        phase: MovementPhase,
        advance: f32,
        steps: &[(i32, i32)],
    ) {
        use MovementPhase::{Arriving, DepartingAngry, DepartingHappy};
        let mut route = steps.to_vec();
        let end = *steps.last().unwrap();
        let waiting_tile = (phase == Arriving && end == (4, 4)).then_some(end);
        let (state, assigned_bay) = match phase {
            Arriving => (DriverState::Arriving, waiting_tile.is_none().then_some(end)),
            DepartingAngry => (DriverState::LeftAngry, None),
            _ => (
                DriverState::Leaving,
                (steps[0].1 > 2).then_some((steps[0].0, 6)),
            ),
        };
        if phase != Arriving {
            route.extend((end.0 + 1..=self.exit.0).map(|x| (x, self.exit.1)));
        }
        self.add(
            Driver {
                vehicle_type: kind,
                state,
                assigned_bay,
                waiting_tile,
                ..default()
            },
            VehicleMovement {
                phase,
                progress: 1.,
                backing_out: phase == DepartingHappy && assigned_bay.is_some(),
                ..default()
            },
            route,
            advance,
        );
    }

    // Use the same coordinates and fractional progress printed by report_traffic.
    fn add(
        &mut self,
        vehicle: impl Bundle,
        motion: VehicleMovement,
        route: impl IntoIterator<Item = (i32, i32)>,
        progress: f32,
    ) {
        let route: Vec<_> = route.into_iter().map(cell).collect();
        let point = |p: UVec3| SiteGrid::grid_to_world(p.x as i32, p.y as i32);
        let at = point(route[0]).lerp(point(route[1]), progress);
        let car = self
            .app
            .world_mut()
            .spawn((
                vehicle,
                BelongsToSite::new(self.site),
                motion,
                Transform::from_translation(at.extend(0.)),
                AgentPos(route[0]),
                Pathfind::new(*route.last().unwrap()).mode(PathfindMode::AStar),
            ))
            .id();
        self.plans.push((car, route));
    }

    fn assert_clears(self, speed: GameSpeed, seconds: usize) {
        let Self {
            mut app,
            plans,
            exit,
            ..
        } = self;
        let mut cars: HashMap<_, _> = plans.iter().map(|(e, route)| (*e, route[0])).collect();
        // Ambient vehicles share the road, but only customers are
        // counted in the end-of-day report and departure events.
        let customers = cars
            .keys()
            .filter(|&&id| app.world().get::<Driver>(id).is_some())
            .count();
        // Seed the contested turns on the first live frame, after Northstar
        // resolves new requests and before any vehicle takes a step.

        app.add_systems(
            Update,
            (move |mut commands: Commands| {
                for (e, route) in &plans {
                    commands
                        .entity(*e)
                        .insert((NextPos(route[1]), Path::from_slice(&route[2..], 0)));
                }
            })
            .run_if(run_once)
            .in_set(GameSystemSet::MovementUpdate)
            .before(record_approaches),
        );
        let mut exits = HashSet::new();
        let mut clock = app.world_mut().resource_mut::<GameClock>();
        clock.day_ending = true;
        clock.set_speed(speed);
        for _ in 0..Self::FPS * seconds {
            app.update();
            let world = app.world();
            for &(e, pos, _) in &world.resource::<Departures>().0 {
                assert_eq!(pos, cell(exit));
                assert!(cars.contains_key(&e));
                exits.insert(e);
            }
            let mut centers = Vec::new();
            for (&e, last) in &mut cars {
                if let Some(pos) = world.get::<AgentPos>(e) {
                    assert!(
                        (pos.0.as_ivec3() - last.as_ivec3()).abs().element_sum() <= 1,
                        "{e:?} skipped a tile"
                    );
                    *last = pos.0;
                }
                if let Some(transform) = world.get::<Transform>(e) {
                    let p = transform.translation;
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
        if exits.len() != customers {
            report_traffic(app.world_mut());
        }
        assert_eq!(exits.len(), customers, "customers stranded at closing");
    }
}
