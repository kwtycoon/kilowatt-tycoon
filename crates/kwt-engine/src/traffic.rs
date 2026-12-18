//! Vehicle movement using bevy_northstar pathfinding.
//!
//! This module provides smooth movement for vehicles using bevy_northstar's
//! pathfinding system. Vehicles move from their current position to the
//! next position in their path (NextPos) with smooth interpolation.

#![allow(clippy::type_complexity)]
use crate::{
    driver::{Driver, DriverState, MovementPhase, VehicleMovement, VehicleType},
    site::{BelongsToSite, SiteId, TILE_SIZE},
};
use bevy::{ecs::system::SystemParam, prelude::*};
mod junction;
pub(crate) use junction::Junction;
mod sweep;
#[cfg(test)]
mod tests;
use bevy_northstar::prelude::*;

/// Size of a vehicle in grid tiles, along its travel direction.
#[derive(Component, Debug, Clone, Copy)]
pub struct VehicleFootprint {
    pub length_tiles: u8,
}

/// Grid tiles corresponding to each `VehicleMovement.waypoints` entry.
///
/// - `Some((x,y))` means the waypoint is the center of a grid tile.
/// - `None` means the waypoint is off-grid (e.g., padding before entry / after exit).
#[derive(Component, Debug, Clone)]
pub struct VehicleTileRoute {
    pub waypoint_tiles: Vec<Option<(i32, i32)>>,
}
/// Cooldown timer for vehicles that failed to reroute.
/// This prevents rapid retry loops that can cause stuttering and stuck vehicles.
#[derive(serde::Serialize, serde::Deserialize, Clone, Component)]
pub struct RerouteCooldown {
    /// Time remaining before retry (in real seconds)
    pub timer: f32,
    /// Total time spent stuck (accumulates across retries)
    pub total_stuck_time: f32,
}

impl Default for RerouteCooldown {
    fn default() -> Self {
        Self {
            timer: 0.5, // Wait 0.5 seconds before retrying
            total_stuck_time: 0.0,
        }
    }
}

/// Maximum time a vehicle can be stuck before being forced to leave (in real seconds)
const MAX_STUCK_TIME: f32 = 5.0;

/// Cooldown timer for pathfinding failures (no path found).
#[derive(serde::Serialize, serde::Deserialize, Clone, Component)]
pub struct PathfindCooldown {
    pub timer: f32,
    pub total_stuck_time: f32,
}

impl Default for PathfindCooldown {
    fn default() -> Self {
        Self {
            timer: 0.5,
            total_stuck_time: 0.0,
        }
    }
}

/// A cancelled road arrival needs a cell centre to turn around, even
/// when the last cell in its old route is no longer reachable.
#[derive(Clone, Copy)]
enum Destination {
    Idle,
    Reach(UVec3),
    ReplanAtCenter,
}

#[derive(Clone, Copy)]
struct TrafficPosition {
    entity: Entity,
    priority: Option<usize>,
    site: SiteId,
    destination: Destination,
    cells: [Option<UVec3>; 10],
    gap: f32,
    progress: f32,
    // NextPos points home during a reversing detour, but until the
    // vehicle is back at its origin it still occupies the approach.
    backing_from: Option<UVec3>,
    sweep: Option<sweep::Sweep>,
    tail: [Option<UVec3>; 2],
}

impl TrafficPosition {
    fn order(&self) -> (Option<usize>, Entity) {
        (self.priority, self.entity)
    }

    fn reserved(&self) -> Option<UVec3> {
        self.backing_from
            .or_else(|| self.cells[1].filter(|_| self.progress > 0.))
    }

    #[cfg(test)]
    fn step_limit(&self, traffic: &[Self]) -> f32 {
        self.clearance(traffic, Some(&vec![true; traffic.len()]))
    }

    /// Reserve occupied lanes before giving way at new junctions. A
    /// stopped driver cannot claim priority on a crossing they cannot
    /// enter. Otherwise the outgoing car that would free up the aisle
    /// can spend the day waiting for its own queue.
    fn allowed_to_merge(traffic: &[Self]) -> Vec<bool> {
        traffic
            .iter()
            .map(|car| car.clearance(traffic, None) > 0.)
            .collect()
    }

    fn clearance(&self, traffic: &[Self], merging: Option<&[bool]>) -> f32 {
        let mut limit = f32::INFINITY;
        for (id, other) in traffic.iter().enumerate() {
            if self.site != other.site || self.entity == other.entity {
                continue;
            }
            if let Some(room) = self.occupied_turn(other) {
                limit = limit.min(room * TILE_SIZE);
            }
            // The lead cell has turned into a stall, so the two routes no
            // longer intersect. Its rear wheels are still in our lane.
            for tail in other.tail.into_iter().flatten() {
                if let Some(i) = self.cells.iter().position(|&p| p == Some(tail))
                    && i > 0
                    && let (Some(a), Some(b)) = (self.cells[i - 1], other.cells[0])
                    && (a.x == tail.x) != (b.x == tail.x)
                {
                    limit = limit.min((i as f32 - 1. - self.progress).max(0.) * TILE_SIZE);
                }
            }
            // A straight leg can carry the remainder of this frame into
            // the following cell. Stop at the centre first if that would
            // enter another approach, even when we have right of way
            // further upstream in the same lane.
            if let Some(ahead) = self.cells[2]
                && (other.cells[1] == Some(ahead) || other.backing_from == Some(ahead))
            {
                limit = limit.min((1. - self.progress) * TILE_SIZE);
            }
            // An immediate crossing takes precedence over a later visit
            // to our origin in the other vehicle's forecast. Respect a
            // committed driver even while they are braking or backing out.
            // At a simultaneous start, only a car that can actually enter
            // may win the tie. Use the same rule for cycle detection.
            if let Some(next) = self.cells[1]
                && Some(next) != self.cells[0]
                && (other.reserved() == Some(next)
                    // A stopped queue can make room by rolling back. Don't
                    // reclaim that space until the leader can move again.
                    || (self.progress == 0.
                        && other.cells[0] == Some(next)
                        && merging.is_some_and(|able| !able[id]))
                    // The driver reversing home owns both ends until the
                    // centre is reached, even if its detour leads back
                    // through our origin later in the forecast.
                    || (other.cells[0] == Some(next) && other.cells[1] == Some(next))
                    || (self.progress == 0.
                        && other.cells[1] == Some(next)
                        && self.merge_room(other, 1, 1).is_none()
                        && other.order() < self.order()
                        && merging.is_some_and(|able| able[id])))
            {
                return 0.;
            }
            // Northstar tracks the leading cell. Reserve the rest of a
            // truck and half a tile for the swing as it clears the merge.
            let gap = other.gap;
            for i in 0..self.cells.len() {
                let Some(tile) = self.cells[i] else { break };
                if let Some(j) = other.cells.iter().position(|c| *c == Some(tile)) {
                    // Two drivers can approach opposite ends of a narrow
                    // aisle. Compare distance to *their own entrance* to
                    // the shared section. Otherwise each sees the other's
                    // exit as empty, drives in, and they jam nose to nose.
                    let mut entrance = j;
                    while entrance > 0
                        && i + j - entrance + 1 < self.cells.len()
                        && self.cells[i + j - entrance + 1].is_some()
                        && self.cells[i + j - entrance + 1] == other.cells[entrance - 1]
                    {
                        entrance -= 1;
                    }
                    // Releasing a queue space can create a new route into
                    // an already occupied one-lane section. Both ends are
                    // held. Neither car may drive through the other. The
                    // junction will find a detour for one of them.
                    if i == 0 && entrance == 0 && j > 0 {
                        return 0.;
                    }
                    // Braking after committing to a junction does not
                    // release it. Only yield the turn while still behind
                    // its stop line.
                    let entering = entrance == 1 && other.progress > 0.;
                    if entrance > 0 && !entering && !merging.is_some_and(|may_enter| may_enter[id])
                    {
                        break;
                    }
                    let mine = i as f32 - self.progress;
                    // Reversing makes the gap behind the lead vehicle
                    // smaller. Keep its home tile clear until it returns.
                    let theirs = entrance as f32
                        - if other.backing_from.is_some() {
                            0.
                        } else {
                            other.progress
                        };
                    if entrance == j
                        && let Some(room) = self.merge_room(other, i, j)
                    {
                        limit = limit.min(room * TILE_SIZE);
                        break;
                    }
                    if (mine, self.order()) > (theirs, other.order()) {
                        let room = if entrance < j {
                            mine - 1.
                        } else if i > 0 && j > 0 {
                            // Approaching from different directions. Keep
                            // the junction clear, but don't halt both queues
                            // several bends away from a distant merge.
                            (mine - 1.).max(mine - theirs - gap)
                        } else {
                            // Follow a leader through a shared turn with
                            // room for its rear wheels to clear the merge.
                            mine - theirs - gap
                        };
                        limit = limit.min(room.max(0.) * TILE_SIZE);
                    }
                    break;
                }
            }
        }
        // World transforms are stored in pixels. A sub-pixel rounding
        // remainder can be positive yet too small to change the transform
        // at this coordinate. Treat it as stopped for right-of-way too.
        if limit < 0.001 { 0. } else { limit }
    }
}

/// Brake ahead of a turn or a parking stop. Use the same time scale for
/// acceleration and travel, so speeding up the clock preserves the line.
fn driving_speed(
    movement: &VehicleMovement,
    driver: &Driver,
    start: UVec3,
    next: UVec3,
    distance: f32,
    path: &[UVec3],
    dt: f32,
) -> f32 {
    let long = driver.vehicle_type.footprint_length_tiles() > 1;
    let afloat = driver.vehicle_type == VehicleType::Speedboat;
    let (cruise, corner, acceleration): (f32, f32, f32) = if afloat {
        (64., 24., 42.)
    } else if driver.vehicle_type.is_quarry() {
        (102., 32., 59.)
    } else if long {
        (155., 40., 94.)
    } else {
        (180., 36., 112.)
    };
    let departure = matches!(
        movement.phase,
        MovementPhase::DepartingHappy | MovementPhase::DepartingAngry
    );
    let travel = next.as_ivec3() - start.as_ivec3();
    let mut from = next;
    let straight = path
        .iter()
        .take(3)
        .take_while(|&&p| {
            let aligned = p.as_ivec3() - from.as_ivec3() == travel;
            from = p;
            aligned
        })
        .count();
    let mut limit = movement.speed.min(cruise);
    // A side-entry bay takes an extra pull-ahead and gear change. Keep
    // the manoeuvring limit through *both* cells, including the second
    // leg of the return to the aisle. Accelerating halfway through the
    // turn would also release the cell behind the rear axle too early.
    if !long && let Some((x, y)) = driver.assigned_bay {
        let bay = IVec2::new(x, y);
        let first = start.xy().as_ivec2();
        let last = next.xy().as_ivec2();
        let beside = |at: IVec2| at.y == y && at.x.abs_diff(x) == 1;
        let side_turn = if departure {
            (first == bay && beside(last)) || (beside(first) && first.x == last.x)
        } else {
            (last == bay && beside(first))
                || (beside(last) && path.first().is_some_and(|p| p.xy().as_ivec2() == bay))
        };
        if side_turn {
            limit = limit.min(22.);
        }
    }
    // The first turn out of a perpendicular bay includes a gear change.
    // The first turn can be in the next aisle when exiting a side-entry
    // space. Hold manoeuvring speed until the rear axle clears the bay.
    if movement.backing_out
        || (departure
            && start.x != next.x
            && driver
                .assigned_bay
                .is_some_and(|(x, y)| (start.x as i32).abs_diff(x) <= 1 && start.y as i32 != y))
    {
        limit = limit.min(corner);
    }
    if straight < path.len() || !departure {
        let ahead = distance + straight as f32 * TILE_SIZE;
        let parking = straight == path.len() && !departure;
        let margin = if parking || long {
            TILE_SIZE
        } else {
            TILE_SIZE * 0.65
        };
        let end_speed = if parking {
            if afloat { 14. } else { 26. }
        } else {
            corner
        };
        // v² = u² + 2as, in unscaled world pixels.
        let brake = if afloat { 42. } else { 118. };
        let safe = (end_speed * end_speed + 2. * brake * (ahead - margin).max(0.)).sqrt();
        limit = limit.min(safe);
    }
    limit.min(movement.rolling_speed + acceleration * dt)
}

/// System that moves vehicles smoothly towards their NextPos.
///
/// This system:
/// 1. Reads the NextPos component inserted by bevy_northstar
/// 2. Smoothly interpolates the vehicle's Transform towards the target
/// 3. Updates AgentPos when the vehicle reaches the target
/// 4. Carries travel through a clear straight join, or releases NextPos
///    to request another step from the planner.
#[derive(SystemParam)]
pub struct MovingVehicles<'w, 's> {
    commands: Commands<'w, 's>,
    grid: Query<'w, 's, &'static CardinalGrid>,
    parked: Option<Res<'w, BlockingMap>>,
    junction: Local<'s, Junction>,
    saved_junction: Option<ResMut<'w, Junction>>,
    time: Res<'w, Time>,
    query: Query<
        'w,
        's,
        (
            Entity,
            &'static mut AgentPos,
            Option<&'static NextPos>,
            &'static mut Transform,
            &'static mut VehicleMovement,
            Option<&'static BelongsToSite>,
            Option<&'static mut Path>,
            Option<&'static mut Driver>,
            Option<&'static VehicleFootprint>,
            Option<&'static Pathfind>,
        ),
    >,
}
impl MovingVehicles<'_, '_> {
    pub fn advance(self, speed_multiplier: f32, day_ending: bool) {
        let Self {
            mut commands,
            grid,
            parked,
            mut junction,
            mut saved_junction,
            time,
            mut query,
        } = self;

        // World-local entity allocation can change after a checkpoint.
        // Use the same visit-ID order for every headless tie at a merge.
        let mut order = Vec::new();
        if saved_junction.is_some() {
            order.extend(query.iter().filter_map(|row| row.7.map(|d| d.id.as_str())));
            order.sort_unstable();
        }
        let junction = saved_junction.as_deref_mut().unwrap_or(&mut junction);
        // A dismissed arrival replans at the next cell centre. Keep its
        // current approach reserved but ignore the aisle it will never use.
        let turning_away = |phase: MovementPhase, d: &Driver| {
            phase == MovementPhase::Arriving
                && (d.state == DriverState::LeftAngry
                    || day_ending && d.state == DriverState::Arriving)
        };

        let traffic: Vec<_> = query
            .iter()
            .filter_map(
                |(entity, pos, next, transform, movement, owner, path, driver, footprint, plan)| {
                    if movement.phase == MovementPhase::Exited {
                        return None;
                    }
                    let start = crate::site::grid_to_world(pos.0.x as i32, pos.0.y as i32);
                    let progress =
                        (transform.translation.truncate().distance(start) / TILE_SIZE).min(1.);
                    let backing_from = next.filter(|n| n.0 == pos.0 && progress > 0.).map(|_| {
                        let direction =
                            (transform.translation.truncate() - start).normalize_or_zero();
                        let (x, y) = crate::site::world_to_grid(start + direction * TILE_SIZE);
                        UVec3::new(x as u32, y as u32, pos.0.z)
                    });
                    // Occupy the cell even between two plans. A stationary
                    // queued driver must still be visible to through traffic.
                    // NextPos is empty for the frame between two waypoints.
                    // The remaining path still approaches the same junction.
                    // Dropping it here can admit another vehicle into a turn
                    // while a through driver is already inside the swept area.
                    let mut route = path.map_or(&[][..], Path::path);
                    let mut destination =
                        plan.map_or(Destination::Idle, |p| Destination::Reach(p.goal));
                    if let Some(d) = driver.filter(|d| turning_away(movement.phase, d)) {
                        // A cancelled boat still takes the same one-way fairway
                        // to the exit. Keep yielding to reversing sterns along
                        // that stretch, but drop the old turn into the slip.
                        let boat = d.vehicle_type == VehicleType::Speedboat;
                        if !boat {
                            destination = Destination::ReplanAtCenter;
                        }
                        let keep = if boat && next.is_some_and(|n| n.0.x > pos.0.x) {
                            route.iter().take_while(|p| p.y == pos.0.y).count()
                        } else {
                            0
                        };
                        route = &route[..keep];
                    }
                    let mut ahead = std::iter::once(pos.0)
                        .chain(next.map(|n| n.0))
                        .chain(route.iter().copied());
                    let cells = std::array::from_fn(|_| ahead.next());
                    Some(TrafficPosition {
                        entity,
                        priority: driver.and_then(|d| order.binary_search(&d.id.as_str()).ok()),
                        site: owner?.site_id,
                        destination,
                        cells,
                        gap: driver.map_or_else(
                            || footprint.map_or(1.5, |v| f32::from(v.length_tiles) + 0.5),
                            |d| d.vehicle_type.following_gap_tiles(),
                        ),
                        progress,
                        backing_from,
                        sweep: driver.and_then(|d| sweep::Sweep::upcoming(movement, d, &cells)),
                        tail: sweep::tail(driver, movement, transform, pos.0, progress),
                    })
                },
            )
            .collect();
        drop(order);

        let limits = junction.limits(
            &traffic,
            speed_multiplier * time.delta_secs(),
            grid.single().ok(),
            parked.as_deref(),
            &mut commands,
        );
        for (
            entity,
            mut agent_pos,
            next_pos,
            mut transform,
            mut movement,
            _,
            path,
            mut driver,
            _,
            _,
        ) in query.iter_mut()
        {
            // Handover is physical, not electrical. When the leading cell has
            // advanced by two tiles on the fairway the stern has cleared the
            // slip entrance. All dispatchers share Driver::reserves_bay.
            if matches!(
                movement.phase,
                MovementPhase::DepartingHappy | MovementPhase::DepartingAngry
            ) && let Some(boat) = driver.as_deref_mut()
                && boat.vehicle_type == VehicleType::Speedboat
                && let Some((bx, _)) = boat.assigned_bay
                && (agent_pos.0.x as i32).abs_diff(bx)
                    >= u32::from(boat.vehicle_type.footprint_length_tiles())
            {
                boat.assigned_bay = None;
            }
            // A driver turned away by the Garage or closing time finishes
            // the current segment before changing route. Never turn halfway
            // between cells or drive all the way into a reserved work area.
            let turn_away = driver
                .as_deref()
                .is_some_and(|d| turning_away(movement.phase, d));
            if turn_away
                && let Some(d) = driver.as_deref_mut()
                && transform.translation.truncate()
                    == crate::site::grid_to_world(agent_pos.0.x as i32, agent_pos.0.y as i32)
            {
                // Changing direction with the stern still across the fairway
                // traps the next boat. Allow one more step into the slip to
                // clear the through lane before requesting an exit route.
                let clearing_fairway = d.vehicle_type == VehicleType::Speedboat
                    && next_pos
                        .map(|n| n.0)
                        .or_else(|| path.as_deref().and_then(Path::next))
                        .is_some_and(|step| step.y < agent_pos.0.y)
                    && sweep::tail(Some(d), &movement, &transform, agent_pos.0, 0.)[0].is_some_and(
                        |stern| {
                            stern.y > agent_pos.0.y
                                && grid.single().is_ok_and(|g| g.is_passable(stern + UVec3::X))
                        },
                    );
                if !clearing_fairway {
                    if d.state == DriverState::Arriving {
                        d.state = DriverState::Leaving;
                    }
                    d.waiting_tile = None;
                    d.assigned_bay = None;
                    d.assigned_charger = None;
                    commands.entity(entity).try_remove::<(
                        Pathfind,
                        Path,
                        NextPos,
                        PathfindingFailed,
                        PathfindCooldown,
                    )>();
                    continue;
                }
            }
            let Some(next_pos) = next_pos else { continue };
            // Calculate world position from grid position
            let target_world = crate::site::grid_to_world(next_pos.0.x as i32, next_pos.0.y as i32);
            let current = transform.translation.truncate();

            let distance = current.distance(target_world);
            // A detour may send an arriving driver back down the lane they
            // entered. Keep the nose facing forward while backing, including
            // when the driver pauses or needs more than one cell in reverse.
            let retreat = next_pos.0 == agent_pos.0;
            let direction = (target_world - current).normalize_or_zero();
            let backwards = driver.is_some()
                && movement.progress > 0.
                && direction.dot((transform.rotation * Vec3::Y).truncate()) < -0.75;
            if backwards {
                movement.backing_out = true;
            }
            let dt = speed_multiplier * time.delta_secs();
            let speed = driver.as_deref().map_or(movement.speed, |d| {
                driving_speed(
                    &movement,
                    d,
                    agent_pos.0,
                    next_pos.0,
                    distance,
                    path.as_deref().map_or(&[], Path::path),
                    dt,
                )
            });
            // Never consume more than one leading cell per traffic snapshot.
            let mut step = (speed * dt).min(TILE_SIZE);
            if retreat {
                step = step.min(40. * dt);
            } else if traffic.len() > 1
                && let Some(i) = traffic.iter().position(|car| car.entity == entity)
            {
                step = step.min(limits[i]);
            }
            if step <= 0. {
                movement.rolling_speed = 0.;
                continue;
            }
            movement.rolling_speed = speed.min(step / dt);
            if distance <= step || distance < 0.001 {
                // A frame can straddle a tile boundary. Carry only the part
                // already cleared by the same junction snapshot and only on
                // a collinear leg. Keep bends, parking, reroutes and last-day
                // turnarounds on the exact cell centre. At 2x on a slow GPU
                // dropping this remainder can halve the speed of a convoy.
                let before = agent_pos.0;
                agent_pos.0 = next_pos.0;
                let mut at = target_world;
                if step > distance + 0.001
                    && distance > 0.001
                    && !retreat
                    && !backwards
                    && !movement.backing_out
                    && !turn_away
                    && !(day_ending && movement.phase == MovementPhase::Arriving)
                    && let Some(mut route) = path
                    && let Some(ahead) = route.next()
                    && ahead.as_ivec3() - agent_pos.0.as_ivec3()
                        == agent_pos.0.as_ivec3() - before.as_ivec3()
                {
                    at += direction * (step - distance);
                    route.pop();
                    commands.entity(entity).try_insert(NextPos(ahead));
                } else {
                    commands.entity(entity).try_remove::<NextPos>();
                }
                transform.translation.x = at.x;
                transform.translation.y = at.y;

                // Update waypoints for debug overlay compatibility
                // (VehicleMovement waypoint fields are not used for actual pathfinding -
                // that's handled by bevy_northstar)
                movement.waypoints = vec![target_world];
                movement.current_waypoint = 0;
                movement.progress = 1.0;
                if !backwards && !retreat {
                    movement.backing_out = false;
                }
            } else {
                // Move towards target
                transform.translation.x += direction.x * step;
                transform.translation.y += direction.y * step;
            }

            // Update rotation to face movement direction
            if distance > 1.0 && !retreat && !backwards {
                // Snap to cardinal direction (0, 90, 180, 270 degrees)
                let angle = snap_to_cardinal_angle(direction);
                movement.target_rotation = angle;
                transform.rotation = Quat::from_rotation_z(angle);
            }
        }
    }
}

/// Snap a direction vector to the nearest cardinal angle for sprite rotation.
///
/// Vehicle sprites are drawn facing North (up) in the SVG files.
/// Returns the rotation angle to make the sprite face the movement direction.
fn snap_to_cardinal_angle(direction: Vec2) -> f32 {
    use std::f32::consts::{FRAC_PI_2, PI};
    // Sprite faces North (up) by default, so:
    // - North (up):    0° rotation
    // - East (right): -90° rotation (90° clockwise)
    // - South (down): 180° rotation
    // - West (left):   90° rotation (90° counter-clockwise)
    if direction.x.abs() > direction.y.abs() {
        // Horizontal movement
        if direction.x > 0.0 {
            -FRAC_PI_2 // East
        } else {
            FRAC_PI_2 // West
        }
    } else {
        // Vertical movement
        if direction.y > 0.0 {
            0.0 // North
        } else {
            PI // South
        }
    }
}

/// System that detects when vehicles have reached their goal.
///
/// When a vehicle reaches its destination (no more path), update its movement phase.
#[derive(SystemParam)]
pub struct Arrivals<'w, 's> {
    commands: Commands<'w, 's>,
    query: Query<
        'w,
        's,
        (
            Entity,
            &'static AgentPos,
            &'static Driver,
            &'static mut VehicleMovement,
            &'static BelongsToSite,
        ),
        (Without<NextPos>, Without<Pathfind>, Without<Path>),
    >,
}
impl Arrivals<'_, '_> {
    pub fn detect(self, exit: impl Fn(SiteId, VehicleType) -> (i32, i32)) {
        let Self {
            mut commands,
            mut query,
        } = self;

        for (entity, agent_pos, driver, mut movement, belongs) in query.iter_mut() {
            match movement.phase {
                MovementPhase::Arriving => {
                    if let Some((bay_x, bay_y)) = driver.assigned_bay {
                        let at_bay = agent_pos.0.x == bay_x as u32 && agent_pos.0.y == bay_y as u32;
                        if at_bay {
                            movement.phase = MovementPhase::Parked;
                            movement.rolling_speed = 0.;
                            movement.backing_out = false;
                            commands.entity(entity).try_insert(Blocking);
                            info!("Vehicle {} arrived at bay and parked", driver.id);
                        }
                    } else if let Some((wx, wy)) = driver.waiting_tile {
                        let at_wait = agent_pos.0.x == wx as u32 && agent_pos.0.y == wy as u32;
                        if at_wait {
                            movement.phase = MovementPhase::Parked;
                            movement.rolling_speed = 0.;
                            movement.backing_out = false;
                            commands.entity(entity).try_insert(Blocking);
                            info!(
                                "Vehicle {} arrived at waiting tile ({}, {})",
                                driver.id, wx, wy
                            );
                        }
                    }
                }
                MovementPhase::DepartingHappy | MovementPhase::DepartingAngry => {
                    // Check if we've reached the exit position for this site
                    let exit_pos = exit(belongs.site_id, driver.vehicle_type);

                    let at_exit =
                        agent_pos.0.x == exit_pos.0 as u32 && agent_pos.0.y == exit_pos.1 as u32;

                    if at_exit {
                        movement.phase = MovementPhase::Exited;
                        info!("Vehicle {} exited the lot", driver.id);
                    }
                }
                _ => {}
            }
        }
    }
}

/// System that triggers pathfinding when vehicles need to depart.
///
/// When a driver's state changes to Leaving or LeftAngry, insert a Pathfind
/// component to route them to the exit.
#[derive(SystemParam)]
pub struct Departures<'w, 's> {
    commands: Commands<'w, 's>,
    query: Query<
        'w,
        's,
        (
            Entity,
            &'static Driver,
            &'static AgentPos,
            &'static mut VehicleMovement,
            &'static BelongsToSite,
        ),
        (
            Without<Pathfind>,
            Without<Path>,
            Without<crate::handling::ConnectorOperation>,
        ),
    >,
}
impl Departures<'_, '_> {
    pub fn route(self, exit: impl Fn(SiteId, VehicleType) -> (i32, i32)) {
        let Self {
            mut commands,
            mut query,
        } = self;

        for (entity, driver, _agent_pos, mut movement, belongs) in query.iter_mut() {
            let is_departing_driver = matches!(
                driver.state,
                DriverState::Leaving | DriverState::LeftAngry | DriverState::Complete
            );
            let is_already_departing = matches!(
                movement.phase,
                MovementPhase::DepartingHappy | MovementPhase::DepartingAngry
            );
            let should_depart = is_departing_driver
                && !matches!(movement.phase, MovementPhase::Exited)
                && !is_already_departing;

            // Drive-through cars (and any stuck departing car) are spawned/transitioned into
            // DepartingHappy/DepartingAngry with a Pathfind, but if that Pathfind is stripped
            // by the reroute-failure timeout they end up with no path. Detect that case and
            // re-insert a Pathfind so they can eventually reach the exit instead of blocking
            // the entry or a charger bay forever.
            let needs_repath = is_already_departing;

            if !should_depart && !needs_repath {
                continue;
            }

            if should_depart {
                // Update movement phase and speed
                movement.phase = if driver.state == DriverState::LeftAngry {
                    movement.speed = 280.0; // Angry drivers are faster
                    MovementPhase::DepartingAngry
                } else {
                    movement.speed = 180.0; // Normal departure speed
                    MovementPhase::DepartingHappy
                };
            }
            // For needs_repath: phase/speed are already set correctly; just re-add Pathfind below.

            // Remove Blocking so departing vehicles don't deadlock on single-lane exits.
            // They still pathfind around static obstacles; this just relaxes local avoidance.
            commands.entity(entity).try_remove::<Blocking>();

            // Get the exit position from the site's grid
            let exit_pos = exit(belongs.site_id, driver.vehicle_type);

            let exit_uvec = UVec3::new(exit_pos.0 as u32, exit_pos.1 as u32, 0);

            // Insert Pathfind to route to exit
            commands
                .entity(entity)
                .try_insert(Pathfind::new(exit_uvec).mode(PathfindMode::AStar));

            if should_depart {
                info!(
                    "Vehicle {} departing to exit at ({}, {})",
                    driver.id, exit_uvec.x, exit_uvec.y
                );
            } else {
                info!(
                    "Vehicle {} re-pathing to exit after reroute timeout ({}, {})",
                    driver.id, exit_uvec.x, exit_uvec.y
                );
            }
        }
    }
}

/// System that cleans up exited vehicles.
pub fn northstar_cleanup_exited(
    mut commands: Commands,
    query: Query<(Entity, &VehicleMovement, &Driver)>,
) {
    for (entity, movement, driver) in query.iter() {
        if movement.phase == MovementPhase::Exited {
            info!("Despawning exited vehicle {}", driver.id);
            commands.entity(entity).try_despawn();
        }
    }
}

/// System that handles pathfinding failures.
///
/// If a vehicle can't find a path, log a warning and potentially retry.
/// Works for both Driver and AmbientVehicle entities.
#[derive(SystemParam)]
pub struct FailedPaths<'w, 's> {
    commands: Commands<'w, 's>,
    time: Res<'w, Time>,
    query: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static mut Driver>,
            Option<&'static mut VehicleMovement>,
            &'static PathfindingFailed,
            Option<&'static mut PathfindCooldown>,
            Option<&'static Pathfind>,
        ),
    >,
}
impl FailedPaths<'_, '_> {
    pub fn retry(self) {
        let Self {
            mut commands,
            time,
            mut query,
        } = self;

        let dt = time.delta_secs();

        for (entity, driver, movement, _pathfind_failed, cooldown, pathfind) in query.iter_mut() {
            if let Some(mut cooldown) = cooldown {
                cooldown.timer -= dt;
                cooldown.total_stuck_time += dt;

                if cooldown.total_stuck_time >= MAX_STUCK_TIME {
                    if let Some(mut driver) = driver {
                        warn!(
                            "Vehicle {} stuck on pathfinding for {:.1}s - forcing exit",
                            driver.id, cooldown.total_stuck_time
                        );
                        driver.state = DriverState::LeftAngry;
                        driver.patience = 0.0;
                    }

                    if let Some(mut movement) = movement {
                        movement.phase = MovementPhase::Exited;
                    }

                    commands
                        .entity(entity)
                        .try_remove::<Pathfind>()
                        .try_remove::<Path>()
                        .try_remove::<PathfindingFailed>()
                        .try_remove::<PathfindCooldown>();
                    continue;
                }

                if cooldown.timer <= 0.0 {
                    if let Some(pathfind) = pathfind {
                        commands.entity(entity).try_insert(pathfind.clone());
                    }
                    cooldown.timer = 0.5;
                }
            } else {
                if let Some(driver) = driver.as_ref() {
                    warn!(
                        "Pathfinding failed for driver {} - starting cooldown",
                        driver.id
                    );
                } else {
                    trace!(
                        "Pathfinding failed for ambient {:?} - starting cooldown",
                        entity
                    );
                }
                commands
                    .entity(entity)
                    .try_insert(PathfindCooldown::default());
            }
        }
    }
}

/// System that handles reroute failures with cooldown.
///
/// When a vehicle fails to reroute, we add a cooldown timer to prevent
/// rapid retry loops. For drivers, if stuck too long they become frustrated
/// and leave. For ambient vehicles, they just retry until they can move.
#[derive(SystemParam)]
pub struct FailedReroutes<'w, 's> {
    commands: Commands<'w, 's>,
    time: Res<'w, Time>,
    query: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static mut Driver>,
            &'static RerouteFailed,
            Option<&'static mut RerouteCooldown>,
        ),
    >,
}
impl FailedReroutes<'_, '_> {
    pub fn retry(self) {
        let Self {
            mut commands,
            time,
            mut query,
        } = self;

        let dt = time.delta_secs();

        for (entity, driver, _reroute_failed, cooldown) in query.iter_mut() {
            let is_driver = driver.is_some();
            let driver_id = driver.as_ref().map(|d| d.id.clone());

            if let Some(mut cooldown) = cooldown {
                // Tick the cooldown timer
                cooldown.timer -= dt;
                cooldown.total_stuck_time += dt;

                // Check if stuck too long - force driver to leave (ambient vehicles just keep waiting)
                if is_driver
                    && cooldown.total_stuck_time >= MAX_STUCK_TIME
                    && let Some(mut driver) = driver
                {
                    warn!(
                        "Vehicle {} stuck for {:.1}s - forcing departure",
                        driver.id, cooldown.total_stuck_time
                    );

                    // Make driver leave (mood set by emotion system based on state)
                    driver.state = DriverState::LeftAngry;
                    driver.patience = 0.0;

                    // Remove pathfinding components so departure system can take over
                    commands
                        .entity(entity)
                        .try_remove::<RerouteFailed>()
                        .try_remove::<RerouteCooldown>()
                        .try_remove::<Path>()
                        .try_remove::<Pathfind>();

                    continue;
                }

                // Check if cooldown expired - retry pathfinding
                if cooldown.timer <= 0.0 {
                    if let Some(id) = &driver_id {
                        info!(
                            "Vehicle {} cooldown expired, retrying pathfind (stuck {:.1}s)",
                            id, cooldown.total_stuck_time
                        );
                    } else {
                        trace!(
                            "Ambient {:?} cooldown expired, retrying pathfind (stuck {:.1}s)",
                            entity, cooldown.total_stuck_time
                        );
                    }

                    // Keep total_stuck_time but reset timer for next potential failure
                    let total_stuck = cooldown.total_stuck_time;

                    // Remove RerouteFailed to allow bevy_northstar to retry
                    // Keep RerouteCooldown with updated total_stuck_time in case it fails again
                    commands.entity(entity).try_remove::<RerouteFailed>();

                    // Update cooldown for potential next failure
                    commands.entity(entity).try_insert(RerouteCooldown {
                        timer: 0.5, // Reset timer for next potential failure
                        total_stuck_time: total_stuck,
                    });
                }
            } else {
                // No cooldown yet - add one
                if let Some(id) = &driver_id {
                    warn!("Reroute failed for vehicle {} - adding cooldown", id);
                } else {
                    trace!("Reroute failed for ambient {:?} - adding cooldown", entity);
                }
                commands
                    .entity(entity)
                    .try_insert(RerouteCooldown::default());
            }
        }
    }
}

/// System that clears reroute cooldown when pathfinding succeeds.
///
/// If a vehicle has a cooldown but no longer has RerouteFailed, it means
/// pathfinding succeeded and we should clear the cooldown.
pub fn northstar_clear_cooldown_on_success(
    mut commands: Commands,
    query: Query<Entity, (With<RerouteCooldown>, Without<RerouteFailed>, With<Path>)>,
) {
    for entity in query.iter() {
        commands.entity(entity).try_remove::<RerouteCooldown>();
    }
}
