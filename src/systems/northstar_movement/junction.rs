//! Resolve circular waits without teleporting, timing out a customer, or
//! sending ordinary traffic on a detour every time it joins a moving line.
use super::*;
use bevy::platform::collections::HashMap;

#[derive(Default)]
pub struct Junction {
    stopped: HashMap<Entity, f32>,
}

/// One decision per snapshot. A cancelled arrival needs only to reach
/// its current cell centre. Other drivers need a route to their original goal.
struct Retreat {
    entity: Entity,
    origin: UVec3,
    detour: Option<Path>,
}

/// When no complete route avoids every vehicle, only these limited
/// moves may help. Normal clearance still applies on each forward step.
enum Fallback {
    None,
    SideLane,
    WaitBehindLeader,
}

// A real pause at a crossing, measured on the same clock as movement.
const GIVE_WAY_AFTER: f32 = 0.55;

impl Junction {
    /// All decisions use one snapshot, so the ordering of the ECS query
    /// cannot give a driver a second movement in the same frame.
    pub(super) fn limits(
        &mut self,
        cars: &[TrafficPosition],
        dt: f32,
        grid: Option<&CardinalGrid>,
        parked: Option<&BlockingMap>,
        commands: &mut Commands,
    ) -> Vec<f32> {
        self.stopped
            .retain(|id, _| cars.iter().any(|car| car.entity == *id));
        let merging = TrafficPosition::allowed_to_merge(cars);
        let limits: Vec<_> = cars
            .iter()
            .map(|car| {
                let clearance = if car.cells[1] == car.cells[0] {
                    // Backing into the cell we still hold.
                    f32::INFINITY
                } else {
                    car.clearance(cars, Some(&merging))
                };
                if clearance <= 0. {
                    *self.stopped.entry(car.entity).or_default() += dt;
                } else {
                    self.stopped.remove(&car.entity);
                }
                clearance
            })
            .collect();
        if let Some(grid) = grid
            && self
                .stopped
                .values()
                .filter(|&&t| t >= GIVE_WAY_AFTER)
                .count()
                >= 2
            && let Some(retreat) = self.find_retreat(cars, &merging, grid, parked)
        {
            let mut car = commands.entity(retreat.entity);
            let next = NextPos(retreat.origin);
            if let Some(route) = retreat.detour {
                car.try_insert((route, next));
            } else {
                car.try_insert(next);
            }
            self.stopped.clear();
        }
        limits
    }

    fn find_retreat(
        &self,
        cars: &[TrafficPosition],
        merging: &[bool],
        grid: &CardinalGrid,
        parked: Option<&BlockingMap>,
    ) -> Option<Retreat> {
        // Only break actual cycles. The tail of a long queue must wait
        // even if the lead bus takes several seconds to complete a turn.
        let mut candidates: Vec<_> = cars
            .iter()
            .enumerate()
            .filter(|(_, car)| {
                self.stopped
                    .get(&car.entity)
                    .is_some_and(|&t| t >= GIVE_WAY_AFTER)
            })
            .map(|(i, _)| i)
            .collect();
        candidates.sort_by(|&a, &b| {
            cars[a]
                .progress
                .total_cmp(&cars[b].progress)
                .then_with(|| cars[a].entity.cmp(&cars[b].entity))
        });
        let (cycle, queue): (Vec<_>, Vec<_>) = candidates
            .iter()
            .copied()
            .partition(|&i| in_cycle(i, &candidates, cars, merging));
        if cycle.is_empty() {
            return None;
        }
        // A stopped rider entering a gridlocked crossing can reserve its
        // only escape lane. If nobody in the cycle can safely turn around,
        // let that rider yield first. Never reroute a moving approach or
        // the rest of a waiting line.
        let mut give_way = cycle.clone();
        give_way.extend(queue.iter().copied().filter(|&i| {
            let incoming = &cars[i];
            incoming.reserved().is_some()
                && cycle.iter().any(|&j| {
                    let trapped = &cars[j];
                    trapped.site == incoming.site && incoming.cells[2] == trapped.cells[0]
                })
        }));
        let mut cursor = 0;
        while let Some(&i) = give_way.get(cursor) {
            cursor += 1;
            let car = &cars[i];
            let (Some(start), Some(next)) = (car.cells[0], car.cells[1]) else {
                continue;
            };
            let goal = match car.destination {
                Destination::Reach(goal) if goal != next => Some(goal),
                Destination::ReplanAtCenter if car.progress > 0. => None,
                _ => continue,
            };
            // A follower can itself be pinned by a crossing rider. Trace
            // actual reservations back to the first safe retreat. Only
            // stopped contenders may yield, once each and one per frame.
            if car.progress > 0. {
                let mut pinned = false;
                for (k, other) in cars.iter().enumerate() {
                    if other.entity == car.entity
                        || other.site != car.site
                        || other.reserved() != Some(start)
                        || (candidates.contains(&k) && room_to_reverse(car, other, start, next))
                    {
                        continue;
                    }
                    pinned = true;
                    if queue.contains(&k) && !give_way.contains(&k) {
                        give_way.push(k);
                    }
                }
                if pinned {
                    continue;
                }
            }
            let detour = if let Some(goal) = goal {
                let in_cycle = cycle.contains(&i);
                let fallback = if in_cycle && car.progress == 0. {
                    Fallback::SideLane
                } else if !in_cycle
                    && car.progress > 0.
                    && give_way.iter().any(|&leader| {
                        let front = &cars[leader];
                        front.site == car.site
                            && front.progress > 0.
                            && front.cells[0] == Some(next)
                    })
                {
                    Fallback::WaitBehindLeader
                } else {
                    Fallback::None
                };
                let Some(route) = car.retreat_route(cars, grid, parked, goal, fallback) else {
                    continue;
                };
                Some(route)
            } else {
                // The original bay is no longer required. The normal
                // departure logic takes over once we reach the centre.
                None
            };
            return Some(Retreat {
                entity: car.entity,
                origin: start,
                detour,
            });
        }
        None
    }
}

impl TrafficPosition {
    // Return along the current segment before taking a new first step.
    // Keep the original Pathfind goal, driver, bay and meter.
    fn retreat_route(
        &self,
        cars: &[Self],
        grid: &CardinalGrid,
        parked: Option<&BlockingMap>,
        goal: UVec3,
        fallback: Fallback,
    ) -> Option<Path> {
        let (start, next) = (self.cells[0]?, self.cells[1]?);
        let mut blocked = parked.map(|p| p.0.clone()).unwrap_or_default();
        for other in cars {
            if other.site == self.site
                && other.entity != self.entity
                && let Some(cell) = other.cells[0]
            {
                blocked.insert(cell, other.entity);
                // Use the same overhang as the movement checks. A
                // bus otherwise backs between two lanes that are
                // both blocked by the tail of the same crossing rig.
                for tile in other.tail.into_iter().flatten() {
                    blocked.insert(tile, other.entity);
                }
                if let Some(next) = other.reserved() {
                    blocked.insert(next, other.entity);
                }
            }
        }
        blocked.remove(&start);
        blocked.insert(next, self.entity);
        let plan_route =
            |avoid: &_| grid.pathfind(&mut PathfindArgs::new(start, goal).astar().blocking(avoid));
        if let Some(route) = plan_route(&blocked) {
            return route
                .path()
                .first()
                .is_some_and(|&p| p != next)
                .then_some(route);
        }
        if matches!(fallback, Fallback::None) {
            return None;
        }
        let mut fixed = parked.map(|p| p.0.clone()).unwrap_or_default();
        fixed.remove(&start);
        if matches!(fallback, Fallback::WaitBehindLeader) {
            // A single-lane approach may have no side street. Retrace
            // this partial step, then wait on the same approach.
            return plan_route(&fixed).filter(|p| p.path().first() == Some(&next));
        }
        // A stopped driver in the cycle can still clear the bay into a
        // side lane. Leave at least one vehicle length of open road.
        fixed.insert(next, self.entity);
        let bypass = plan_route(&fixed)?;
        let room = (self.gap.ceil() as usize).max(2);
        (!bypass.path().is_empty()
            && bypass
                .path()
                .iter()
                .take(room)
                .all(|p| !blocked.contains_key(p)))
        .then_some(bypass)
    }
}

// Both scooters can stop just past the line. In a straight, stationary
// queue the leader can roll back at most 1 m with at least 3 m still
// between centres. Keep the full exclusion on turns and for longer vehicles.
fn room_to_reverse(
    leader: &TrafficPosition,
    follower: &TrafficPosition,
    start: UVec3,
    next: UVec3,
) -> bool {
    leader.gap == 1.
        && follower.gap == 1.
        && leader.progress <= 0.25
        && follower.progress <= 0.25
        && follower.backing_from.is_none()
        && follower.cells[0].is_some_and(|behind| behind + next == start + start)
}

fn in_cycle(i: usize, waiting: &[usize], cars: &[TrafficPosition], merging: &[bool]) -> bool {
    let mut open = vec![i];
    let mut visited = vec![false; cars.len()];
    visited[i] = true;
    while let Some(id) = open.pop() {
        for &other in waiting {
            if cars[id].clearance(&cars[other..=other], Some(&merging[other..=other])) > 0. {
                continue;
            }
            if other == i {
                return true;
            }
            if !visited[other] {
                visited[other] = true;
                open.push(other);
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::VehicleType;
    use crate::resources::{GameSpeed, SiteId, TileContent, create_northstar_grid};

    #[test]
    fn short_rollback_keeps_clear_of_turns_long_vehicles_and_tight_followers() {
        let start = UVec3::new(28, 3, 0);
        let next = start + UVec3::Y;
        let rider = |at| {
            let mut cells = [None; 10];
            cells[0] = Some(at);
            cells[1] = Some(at + UVec3::Y);
            TrafficPosition {
                entity: Entity::PLACEHOLDER,
                site: SiteId(1),
                cells,
                gap: 1.,
                progress: 0.25,
                destination: Destination::Idle,
                backing_from: None,
                sweep: None,
                tail: [None; 2],
            }
        };
        let mut front = rider(start);
        let mut back = rider(start - UVec3::Y);
        assert!(room_to_reverse(&front, &back, start, next));
        assert!(!room_to_reverse(&front, &back, start, start + UVec3::X));
        back.progress = 0.26;
        assert!(!room_to_reverse(&front, &back, start, next));
        back.progress = 0.12;
        back.gap = 1.5;
        assert!(!room_to_reverse(&front, &back, start, next));
        back.gap = 1.;
        front.gap = 1.5;
        assert!(!room_to_reverse(&front, &back, start, next));
    }

    fn traffic_app(map: &SiteGrid) -> App {
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(1. / 30.));
        let mut app = App::new();
        app.insert_resource(time)
            .init_resource::<GameClock>()
            .add_systems(Update, northstar_move_vehicles);
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);
        app.world_mut().spawn(create_northstar_grid(map));
        app
    }

    fn driver(
        app: &mut App,
        kind: VehicleType,
        route: &[(i32, i32)],
        progress: f32,
        facing: Vec2,
        phase: MovementPhase,
    ) -> Entity {
        let cells: Vec<_> = route
            .iter()
            .map(|&(x, y)| UVec3::new(x as u32, y as u32, 0))
            .collect();
        let world = |(x, y)| SiteGrid::grid_to_world(x, y);
        let position = world(route[0]).lerp(world(route[1]), progress);
        let arriving = phase == MovementPhase::Arriving;
        app.world_mut()
            .spawn((
                AgentPos(cells[0]),
                NextPos(cells[1]),
                Pathfind::new(*cells.last().unwrap()).mode(PathfindMode::AStar),
                Path::new(cells[2..].to_vec(), 2),
                BelongsToSite::new(SiteId(1)),
                Driver {
                    vehicle_type: kind,
                    state: if arriving {
                        DriverState::Arriving
                    } else {
                        DriverState::Leaving
                    },
                    assigned_bay: arriving.then(|| *route.last().unwrap()),
                    ..default()
                },
                VehicleMovement {
                    progress: 1.,
                    phase,
                    ..default()
                },
                Transform::from_translation(position.extend(0.))
                    .with_rotation(Quat::from_rotation_z((-facing.x).atan2(facing.y))),
            ))
            .id()
    }

    #[test]
    fn a_backed_up_exit_does_not_prevent_a_driver_from_vacating_the_bay() {
        // First Street's rear row. The incoming firetruck's tail stops
        // the exit queue. The car in the bay has to turn into the empty
        // side lane before the first queue reservation can be released.
        let mut map = SiteGrid::new(14, 9);
        for x in 8..=12 {
            for y in [4, 6] {
                map.set_tile_content(x, y, TileContent::Lot);
            }
        }
        for x in [9, 11, 12] {
            map.set_tile_content(x, 5, TileContent::Lot);
        }
        let mut app = traffic_app(&map);
        use MovementPhase::{Arriving, DepartingHappy};
        let car = driver(
            &mut app,
            VehicleType::Crossover,
            &[(10, 4), (11, 4), (12, 4), (12, 5), (12, 6)],
            0.,
            Vec2::X,
            DepartingHappy,
        );
        driver(
            &mut app,
            VehicleType::Firetruck,
            &[(11, 5), (11, 4), (10, 4), (9, 4), (8, 4)],
            0.62,
            Vec2::NEG_Y,
            Arriving,
        );
        driver(
            &mut app,
            VehicleType::Compact,
            &[(8, 6), (9, 6), (10, 6), (11, 6), (12, 6)],
            0.5,
            Vec2::X,
            DepartingHappy,
        );
        driver(
            &mut app,
            VehicleType::Sedan,
            &[(10, 6), (11, 6), (12, 6)],
            0.,
            Vec2::X,
            DepartingHappy,
        );
        for _ in 0..7 {
            app.update();
        }
        let car = app.world().entity(car);
        let path = car.get::<Path>().unwrap().path();
        assert_eq!(path.first(), Some(&UVec3::new(9, 4, 0)));
        assert_eq!(path.last(), Some(&UVec3::new(12, 6, 0)));
        assert_eq!(car.get::<AgentPos>().unwrap().0, UVec3::new(10, 4, 0));
    }

    #[test]
    fn closing_boat_clears_the_fairway_before_changing_direction() {
        // A boat one tile into the slip still has its stern in the lane.
        // Reversing here would trap the next boat against that stern.
        let mut map = SiteGrid::new(24, 21);
        for x in 0..24 {
            map.set_tile_content(x, 19, TileContent::Fairway);
        }
        for y in 15..19 {
            map.set_tile_content(7, y, TileContent::Fairway);
        }
        map.set_tile_content(7, 14, TileContent::BoatSlip);
        let mut app = traffic_app(&map);
        app.world_mut().resource_mut::<GameClock>().day_ending = true;
        let boat = driver(
            &mut app,
            VehicleType::Speedboat,
            &[(7, 18), (7, 17), (7, 16), (7, 15), (7, 14)],
            0.,
            Vec2::NEG_Y,
            MovementPhase::Arriving,
        );
        let y = |app: &App| app.world().get::<Transform>(boat).unwrap().translation.y;
        let before = y(&app);
        app.update();
        assert!(y(&app) < before);
        for _ in 0..120 {
            app.update();
            if app.world().get::<Driver>(boat).unwrap().state == DriverState::Leaving {
                break;
            }
        }
        assert_eq!(
            app.world().get::<Driver>(boat).unwrap().state,
            DriverState::Leaving
        );
        assert_eq!(
            app.world().get::<AgentPos>(boat).unwrap().0,
            UVec3::new(7, 17, 0)
        );
        assert!(app.world().get::<Path>(boat).is_none());
    }

    #[test]
    fn cancelled_boat_still_holds_outside_a_reversing_stern() {
        // Breakwater Marina has one through lane. Closing the property
        // cancels the visit, but this boat still has to use that fairway.
        let mut app = traffic_app(&SiteGrid::new(24, 21));
        app.world_mut().resource_mut::<GameClock>().day_ending = true;
        let passing = driver(
            &mut app,
            VehicleType::Speedboat,
            &[
                (1, 19),
                (2, 19),
                (3, 19),
                (4, 19),
                (5, 19),
                (6, 19),
                (7, 19),
                (7, 18),
            ],
            0.62,
            Vec2::X,
            MovementPhase::Arriving,
        );
        let reversing = driver(
            &mut app,
            VehicleType::Speedboat,
            &[(4, 18), (4, 19), (5, 19), (6, 19), (7, 19)],
            0.9,
            Vec2::NEG_Y,
            MovementPhase::DepartingHappy,
        );
        let at = |app: &App, id| app.world().get::<Transform>(id).unwrap().translation;
        let stop = at(&app, passing);
        let stern = at(&app, reversing);
        app.update();
        assert_eq!(at(&app, passing), stop);
        assert!(at(&app, reversing).y > stern.y);
    }

    #[test]
    fn a_truck_tail_over_both_exit_lanes_is_not_a_detour() {
        // Central Fleet Plaza. A westbound semi stopped at the mouth of
        // the aisle has its tail across both exit lanes. The semi has a
        // clear path ahead. The bus has no room to pass behind it.
        let mut map = SiteGrid::new(30, 21);
        for x in 23..=27 {
            for y in 16..=20 {
                map.set_tile_content(x, y, TileContent::Lot);
            }
        }
        let mut app = traffic_app(&map);
        let mut depart = |kind, route: &[(i32, i32)], facing| {
            driver(
                &mut app,
                kind,
                route,
                0.,
                facing,
                MovementPhase::DepartingHappy,
            )
        };
        let through = [
            (25, 19),
            (25, 20),
            (26, 20),
            (27, 20),
            (27, 19),
            (27, 18),
            (27, 17),
            (27, 16),
        ];
        let semi = depart(VehicleType::Semi, &through, Vec2::NEG_X);
        let firetruck = depart(VehicleType::Firetruck, &through[1..], Vec2::X);
        let bus = depart(VehicleType::Bus, &through[3..], Vec2::X);
        // Stop on the first replan. Either truck can safely yield into
        // the open aisle, independent of which one is considered first.
        for _ in 0..15 {
            app.update();
            let world = app.world();
            assert_eq!(world.get::<NextPos>(bus).unwrap().0, UVec3::new(27, 19, 0));
            for truck in [semi, firetruck] {
                if world
                    .get::<NextPos>(truck)
                    .is_some_and(|next| next.0 == world.get::<AgentPos>(truck).unwrap().0)
                {
                    let bypass = world.get::<Path>(truck).unwrap().path();
                    assert_eq!(bypass.last(), Some(&UVec3::new(27, 16, 0)));
                    if truck == firetruck {
                        assert!(!bypass.contains(&UVec3::new(26, 19, 0)));
                        assert!(!bypass.contains(&UVec3::new(27, 19, 0)));
                    }
                    return;
                }
            }
        }
        panic!("neither truck yielded into the open aisle");
    }

    #[test]
    fn blocked_triangle_yields_once_and_keeps_its_three_reserved_bays() {
        let site = SiteId(1);
        let mut map = SiteGrid::new(8, 8);
        for x in 0..8 {
            for y in 0..8 {
                map.set_tile_content(x, y, TileContent::Lot);
            }
        }
        let mut app = traffic_app(&map);

        // The First Street jam: each driver holds the exit of another's
        // two-cell turn while all three approach the same empty centre.
        let center = UVec3::new(3, 3, 0);
        let east = center + UVec3::X;
        let north = center + UVec3::Y;
        let west = center - UVec3::X;
        let mut agents = Vec::new();
        for (at, crossing) in [(east, west), (west, north), (north, east)] {
            let goal = crossing + crossing - center;
            let car = app
                .world_mut()
                .spawn((
                    Driver {
                        assigned_bay: Some((goal.x as i32, goal.y as i32)),
                        ..default()
                    },
                    AgentPos(at),
                    NextPos(center),
                    Pathfind::new(goal).mode(PathfindMode::AStar),
                    Path::new(vec![crossing, goal], 2),
                    BelongsToSite::new(site),
                    VehicleMovement::default(),
                    Transform::from_translation(
                        SiteGrid::grid_to_world(at.x as i32, at.y as i32).extend(0.),
                    ),
                ))
                .id();
            agents.push((car, at, goal));
        }
        for _ in 0..18 {
            app.update();
        }
        let mut changed = 0;
        for (car, start, goal) in agents {
            let agent = app.world().entity(car);
            let path = agent.get::<Path>().unwrap().path();
            assert_eq!(path.last(), Some(&goal));
            assert_eq!(agent.get::<AgentPos>().unwrap().0, start);
            assert_eq!(agent.get::<Pathfind>().unwrap().goal, goal);
            if agent.get::<NextPos>().is_none_or(|next| next.0 == start) {
                assert!(!path.contains(&center));
                changed += 1;
            }
        }
        assert_eq!(changed, 1);
    }
}
