//! Resolve circular waits without teleporting, timing out a customer, or
//! sending ordinary traffic on a detour every time it joins a moving line.
use super::*;
use bevy::platform::collections::HashMap;

#[derive(Resource, Default)]
pub struct Junction {
    pub(crate) stopped: HashMap<Entity, f32>,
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
                .then_with(|| cars[a].order().cmp(&cars[b].order()))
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
                priority: None,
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
}
