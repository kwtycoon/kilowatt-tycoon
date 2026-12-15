//! Resolve circular waits without teleporting, timing out a customer, or
//! sending ordinary traffic on a detour every time it joins a moving line.
use super::*;
use bevy::platform::collections::HashMap;

#[derive(Default)]
pub struct Junction {
    stopped: HashMap<Entity, f32>,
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
        plans: &Query<&Pathfind>,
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
        let Some(grid) = grid else { return limits };
        if self
            .stopped
            .values()
            .filter(|&&t| t >= GIVE_WAY_AFTER)
            .count()
            < 2
        {
            return limits;
        }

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
            .partition(|&i| in_cycle(i, &candidates, cars, &merging));
        // A stopped rider entering a gridlocked crossing can reserve its
        // only escape lane. If nobody in the cycle can safely turn around,
        // let that rider yield first. Never reroute a moving approach or
        // the rest of a waiting line.
        let approaches = queue.into_iter().filter(|&i| {
            let incoming = &cars[i];
            incoming.reserved().is_some()
                && cycle.iter().any(|&j| {
                    let trapped = &cars[j];
                    trapped.site == incoming.site && incoming.cells[2] == trapped.cells[0]
                })
        });
        for i in cycle.iter().copied().chain(approaches) {
            let car = &cars[i];
            let (Ok(plan), Some(start), Some(next)) =
                (plans.get(car.entity), car.cells[0], car.cells[1])
            else {
                continue;
            };
            if next == plan.goal {
                continue;
            }
            // Preserve the approach reservation during the entire retreat.
            if car.progress > 0.
                && cars.iter().enumerate().any(|(k, other)| {
                    other.entity != car.entity
                        && other.site == car.site
                        && other.reserved() == Some(start)
                        && !(candidates.contains(&k) && room_to_reverse(car, other, start, next))
                })
            {
                continue;
            }
            let mut blocked = parked.map(|p| p.0.clone()).unwrap_or_default();
            for other in cars {
                if other.site == car.site
                    && other.entity != car.entity
                    && let Some(cell) = other.cells[0]
                {
                    blocked.insert(cell, other.entity);
                    if let Some(next) = other.reserved() {
                        blocked.insert(next, other.entity);
                    }
                }
            }
            blocked.remove(&start);
            blocked.insert(next, car.entity);
            let Some(route) = grid.pathfind(
                &mut PathfindArgs::new(start, plan.goal)
                    .astar()
                    .blocking(&blocked),
            ) else {
                continue;
            };
            if route.path().first().is_none_or(|&p| p == next) {
                continue;
            }
            // Keep the same Pathfind goal, driver, bay and meter. Return
            // along the current segment before taking the new first step.
            commands
                .entity(car.entity)
                .try_insert((route, NextPos(start)));
            self.stopped.clear();
            break;
        }
        limits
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

    #[test]
    fn blocked_triangle_yields_once_and_keeps_its_three_reserved_bays() {
        let site = SiteId(1);
        let mut map = SiteGrid::new(8, 8);
        for x in 0..8 {
            for y in 0..8 {
                map.set_tile_content(x, y, TileContent::Lot);
            }
        }
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f32(1. / 30.));
        let mut app = App::new();
        app.insert_resource(time)
            .init_resource::<GameClock>()
            .add_systems(Update, northstar_move_vehicles);
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);
        app.world_mut().spawn(create_northstar_grid(&map));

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
