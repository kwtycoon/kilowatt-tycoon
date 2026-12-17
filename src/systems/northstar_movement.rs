//! Vehicle movement using bevy_northstar pathfinding.
//!
//! This module provides smooth movement for vehicles using bevy_northstar's
//! pathfinding system. Vehicles move from their current position to the
//! next position in their path (NextPos) with smooth interpolation.

use bevy::prelude::*;
use bevy_northstar::prelude::*;

mod junction;
mod sweep;

use crate::components::BelongsToSite;
use crate::components::driver::{Driver, DriverState, MovementPhase, VehicleMovement};
use crate::resources::game_clock::GameClock;
use crate::resources::site_grid::SiteGrid;
use crate::resources::{MultiSiteManager, TILE_SIZE};

/// Cooldown timer for vehicles that failed to reroute.
/// This prevents rapid retry loops that can cause stuttering and stuck vehicles.
#[derive(Component)]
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
#[derive(Component)]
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

/// A moving truck is a leader to follow, not a wall. Keep parked vehicles
/// blocking and let the shared motion step maintain a rolling gap in transit.
/// At a two-sided depot prefer entering the rear apron from the entry end of
/// the lot and returning via the exit end. The opposite gate remains usable.
pub fn vehicle_lane_preferences(
    mut commands: Commands,
    sites: Res<MultiSiteManager>,
    grid: Query<&CardinalGrid>,
    vehicles: Query<
        (Entity, &Driver, &BelongsToSite, &VehicleMovement, &AgentPos),
        Changed<Pathfind>,
    >,
) {
    let Ok(grid) = grid.single() else { return };
    use crate::resources::SiteArchetype;
    for (e, driver, owner, motion, pos) in &vehicles {
        commands.entity(e).try_remove::<Blocking>();
        let Some(site) = sites.get_site(owner.site_id) else {
            continue;
        };
        let mut mask = NavMask::new();
        let inbound = motion.phase == MovementPhase::Arriving;
        // A queue space needs the same access rules as a charging bay.
        // Patience and day-end release the space before requesting an exit.
        let destination = if inbound {
            driver.assigned_bay.or(driver.waiting_tile)
        } else {
            Some((pos.0.x as i32, pos.0.y as i32))
        };
        if let Some((x, y)) = destination {
            let barrier = NavMaskLayer::new();
            let discourage = |x: i32, y: i32| {
                if site.grid.get_content(x, y).is_driveable() {
                    barrier
                        .insert_mask(
                            grid,
                            UVec3::new(x as u32, y as u32, 0),
                            NavCellMask::ModifyCost(192),
                        )
                        .expect("fresh navigation layer");
                }
            };
            // A customer called forward from a waiting space (or moving
            // to another charger) should circulate inside the site. A*
            // otherwise shortcuts via the cheap public road, travelling
            // against the flow of arrivals on its way to an earlier bay.
            let circulating = inbound && pos.0.y as i32 != site.grid.entry_pos.1;
            if circulating {
                for lane in 0..site.grid.width {
                    discourage(lane, site.grid.entry_pos.1);
                }
                // Move along a parallel aisle before turning into the
                // stall. Crossing through a line of pull-offs can pin a
                // customer between two others called forward at once.
                let road = site.grid.entry_pos.1;
                let from = pos.0.x as i32;
                let far_side = site.grid.get_content(x, y).charger_offset() == Some((0, -1));
                let aisle = match site.archetype {
                    SiteArchetype::FleetDepot => Some(if far_side || x < from {
                        road + 1
                    } else {
                        road + 2
                    }),
                    SiteArchetype::ScooterHub => Some(if x < from { road + 1 } else { road + 3 }),
                    SiteArchetype::ParkingLot => Some(if x < from { road - 4 } else { road - 5 }),
                    _ => None,
                };
                if let Some(aisle) = aisle {
                    let approach = match site.archetype {
                        SiteArchetype::FleetDepot if far_side => site.grid.entry_pos.0,
                        SiteArchetype::ParkingLot if y < aisle => x - 1,
                        _ => x,
                    };
                    for lane in from.min(approach) + 1..from.max(approach) {
                        for row in road.min(aisle).min(pos.0.y as i32).min(y)
                            ..=road.max(aisle).max(pos.0.y as i32).max(y)
                        {
                            if row != aisle {
                                discourage(lane, row);
                            }
                        }
                    }
                }
            }
            if site.archetype == SiteArchetype::Dirtworks
                && site.grid.get_content(x, y) == crate::resources::TileContent::QuarryBay
            {
                // Give a three-cell chassis a full straight run on both sides
                // of the island. Return east along the upper haul road and
                // turn down the outside of the last lane to rejoin the exit.
                let gate = site.grid.exit_pos.0;
                for lane in 0..site.grid.width {
                    if lane == x || (!inbound && lane == gate) {
                        continue;
                    }
                    for row in y - 3..=y + 4 {
                        discourage(lane, row);
                    }
                }
                discourage(x, if inbound { y + 1 } else { y - 1 });
            } else if site.archetype == SiteArchetype::Marina {
                // The fairway has one navigable spine. A slip is a dead end
                // on purpose: back clear of the fingers before turning.
                // The shoreside RV rows are pull-through. Stay on the bay
                // axis until clear of the two-tile vehicle, then turn right.
                if site.grid.get_content(x, y) == crate::resources::TileContent::CamperBay {
                    let approach = if inbound { -1 } else { 1 };
                    for dx in [-1, 1] {
                        for dy in 1..=2 {
                            discourage(x + dx, y + dy * approach);
                        }
                    }
                    discourage(x, y - approach);
                    if !inbound {
                        for lane in 0..site.grid.width {
                            if lane != x && lane != site.grid.exit_pos.0 {
                                discourage(lane, y + 2);
                            }
                        }
                    }
                }
            } else if site.archetype == SiteArchetype::FleetDepot {
                if let Some((_, dy)) = site.grid.get_content(x, y).charger_offset()
                    && (y - site.grid.entry_pos.1) * dy < 0
                {
                    let gate = if inbound {
                        site.grid.entry_pos.0
                    } else {
                        site.grid.exit_pos.0
                    };
                    for lane in 0..site.grid.width {
                        if (lane - gate).abs() > 2 {
                            discourage(lane, y + dy);
                        }
                    }
                }
            } else if site.archetype == SiteArchetype::GasStation {
                // The two curbside chargers at Express face the same
                // narrow approach. Arrive along the waiting strip, leave
                // past the shop. A queueing car can pull off at any point.
                if let Some((curb, stop)) = site.grid.waiting_spaces.first().copied() {
                    for lane in 0..site.grid.width {
                        if (inbound && lane != curb + 1) || (!inbound && lane <= curb + 2) {
                            discourage(lane, stop - 1);
                            discourage(lane, site.grid.entry_pos.1 - 1);
                        }
                    }
                    // Do not drive through the waiting spaces to get
                    // to another one. Pull in from the adjacent lane.
                    for &(sx, sy) in &site.grid.waiting_spaces {
                        if (sx, sy) != (x, y) {
                            discourage(sx, sy);
                        }
                    }
                }
            } else {
                // Enter from the road's upstream side and leave downstream.
                // Keep a soft preference so obstacles can still be bypassed.
                let divider = x
                    + (site.grid.exit_pos.0 - site.grid.entry_pos.0).signum()
                        * if inbound { 1 } else { -1 };
                if !circulating {
                    for row in 0..site.grid.height {
                        discourage(divider, row);
                    }
                }
                // The forecourt in Scooter Alley has a continuous apron.
                // Use different gaps between the road and the front row
                // to approach and leave. Otherwise even the *same bay*
                // sends its incoming and outgoing riders head to head.
                if site.archetype == SiteArchetype::ScooterHub
                    && !circulating
                    && y > site.grid.entry_pos.1 + 1
                {
                    for lane in 0..site.grid.width {
                        if (lane % 2 == 0) != inbound {
                            discourage(lane, site.grid.entry_pos.1 + 1);
                        }
                    }
                }
            }
            mask.add_layer(barrier).expect("fresh navigation mask");
            mask.flatten().expect("independent navigation mask");
        }
        commands.entity(e).try_insert(AgentMask(mask));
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
    site: crate::resources::SiteId,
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
                        && other.entity < self.entity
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
                    if (mine, self.entity) > (theirs, other.entity) {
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
    let afloat = driver.vehicle_type == crate::components::VehicleType::Speedboat;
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
pub fn northstar_move_vehicles(
    mut commands: Commands,
    grid: Query<&CardinalGrid>,
    parked: Option<Res<BlockingMap>>,
    mut junction: Local<junction::Junction>,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(
        Entity,
        &mut AgentPos,
        Option<&NextPos>,
        &mut Transform,
        &mut VehicleMovement,
        Option<&BelongsToSite>,
        Option<&mut Path>,
        Option<&mut Driver>,
        Option<&crate::components::VehicleFootprint>,
        Option<&Pathfind>,
    )>,
) {
    if game_clock.is_paused() {
        return;
    }

    let speed_multiplier = game_clock.speed.visual_multiplier();
    // A dismissed arrival replans at the next cell centre. Keep its
    // current approach reserved but ignore the aisle it will never use.
    let turning_away = |phase: MovementPhase, d: &Driver| {
        phase == MovementPhase::Arriving
            && (d.state == DriverState::LeftAngry
                || game_clock.day_ending && d.state == DriverState::Arriving)
    };

    let traffic: Vec<_> = query
        .iter()
        .filter_map(
            |(entity, pos, next, transform, movement, owner, path, driver, footprint, plan)| {
                if movement.phase == MovementPhase::Exited {
                    return None;
                }
                let start = SiteGrid::grid_to_world(pos.0.x as i32, pos.0.y as i32);
                let progress = (transform.translation.truncate().distance(start)
                    / crate::resources::TILE_SIZE)
                    .min(1.);
                let backing_from = next.filter(|n| n.0 == pos.0 && progress > 0.).map(|_| {
                    let direction = (transform.translation.truncate() - start).normalize_or_zero();
                    let (x, y) = SiteGrid::world_to_grid(start + direction * TILE_SIZE);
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
                    let boat = d.vehicle_type == crate::components::VehicleType::Speedboat;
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

    let limits = junction.limits(
        &traffic,
        speed_multiplier * time.delta_secs(),
        grid.single().ok(),
        parked.as_deref(),
        &mut commands,
    );
    for (entity, mut agent_pos, next_pos, mut transform, mut movement, _, path, mut driver, _, _) in
        query.iter_mut()
    {
        // Handover is physical, not electrical. When the leading cell has
        // advanced by two tiles on the fairway the stern has cleared the
        // slip entrance. All dispatchers share Driver::reserves_bay.
        if matches!(
            movement.phase,
            MovementPhase::DepartingHappy | MovementPhase::DepartingAngry
        ) && let Some(boat) = driver.as_deref_mut()
            && boat.vehicle_type == crate::components::VehicleType::Speedboat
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
                == SiteGrid::grid_to_world(agent_pos.0.x as i32, agent_pos.0.y as i32)
        {
            // Changing direction with the stern still across the fairway
            // traps the next boat. Allow one more step into the slip to
            // clear the through lane before requesting an exit route.
            let clearing_fairway = d.vehicle_type == crate::components::VehicleType::Speedboat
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
        let target_world = SiteGrid::grid_to_world(next_pos.0.x as i32, next_pos.0.y as i32);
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
                && !(game_clock.day_ending && movement.phase == MovementPhase::Arriving)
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
pub fn northstar_arrival_detection(
    mut commands: Commands,
    mut query: Query<
        (
            Entity,
            &AgentPos,
            &Driver,
            &mut VehicleMovement,
            &BelongsToSite,
        ),
        (Without<NextPos>, Without<Pathfind>, Without<Path>),
    >,
    multi_site: Res<MultiSiteManager>,
) {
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
                let exit_pos = multi_site
                    .get_site(belongs.site_id)
                    .map(|site| site.grid.vehicle_exit(driver.vehicle_type))
                    .unwrap_or((15, 11));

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

/// System that triggers pathfinding when vehicles need to depart.
///
/// When a driver's state changes to Leaving or LeftAngry, insert a Pathfind
/// component to route them to the exit.
pub fn northstar_trigger_departure(
    mut commands: Commands,
    mut query: Query<
        (
            Entity,
            &Driver,
            &AgentPos,
            &mut VehicleMovement,
            &BelongsToSite,
        ),
        (
            Without<Pathfind>,
            Without<Path>,
            Without<crate::components::ConnectorOperation>,
        ),
    >,
    multi_site: Res<MultiSiteManager>,
) {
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
        let exit_pos = multi_site
            .get_site(belongs.site_id)
            .map(|site| site.grid.vehicle_exit(driver.vehicle_type))
            .unwrap_or((15, 11)); // Fallback to default if site not found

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
pub fn northstar_handle_pathfinding_failed(
    mut commands: Commands,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(
        Entity,
        Option<&mut Driver>,
        Option<&mut VehicleMovement>,
        &PathfindingFailed,
        Option<&mut PathfindCooldown>,
        Option<&Pathfind>,
    )>,
) {
    if game_clock.is_paused() {
        return;
    }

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

/// System that handles reroute failures with cooldown.
///
/// When a vehicle fails to reroute, we add a cooldown timer to prevent
/// rapid retry loops. For drivers, if stuck too long they become frustrated
/// and leave. For ambient vehicles, they just retry until they can move.
pub fn northstar_handle_reroute_failed(
    mut commands: Commands,
    time: Res<Time>,
    game_clock: Res<GameClock>,
    mut query: Query<(
        Entity,
        Option<&mut Driver>,
        &RerouteFailed,
        Option<&mut RerouteCooldown>,
    )>,
) {
    if game_clock.is_paused() {
        return;
    }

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

/// System that cleans up ambient vehicles that have reached their destination.
///
/// Ambient vehicles pathfind from entry to exit (or exit to entry). When they
/// reach their goal and have no more path, despawn them.
pub fn northstar_cleanup_ambient(
    mut commands: Commands,
    query: Query<
        (
            Entity,
            &AgentPos,
            &crate::systems::ambient_traffic::AmbientVehicle,
            &BelongsToSite,
        ),
        (Without<NextPos>, Without<Pathfind>, Without<Path>),
    >,
    multi_site: Res<MultiSiteManager>,
) {
    use crate::systems::ambient_traffic::TrafficDirection;

    for (entity, agent_pos, ambient, belongs) in query.iter() {
        // Get the expected exit position based on direction
        let Some(site) = multi_site.get_site(belongs.site_id) else {
            continue;
        };

        let goal_pos = match ambient.direction {
            TrafficDirection::LeftToRight => site.grid.exit_pos,
            TrafficDirection::RightToLeft => site.grid.entry_pos,
        };

        let at_goal = agent_pos.0.x == goal_pos.0 as u32 && agent_pos.0.y == goal_pos.1 as u32;

        if at_goal {
            // Reached destination, despawn
            commands.entity(entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{MultiSiteManager, SiteArchetype, SiteId, SiteState};

    fn forecast(tiles: &[UVec3]) -> [Option<UVec3>; 10] {
        std::array::from_fn(|i| tiles.get(i).copied())
    }

    #[test]
    fn first_street_leaves_the_narrow_aisle_free_for_an_oncoming_driver() {
        let north = UVec3::new(7, 5, 0);
        let south = north - UVec3::Y;
        let inbound = TrafficPosition {
            entity: Entity::from_raw_u32(2).unwrap(),
            site: SiteId(1),
            gap: 1.5,
            progress: 0.05,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
            cells: forecast(&[north, south, south + UVec3::X]),
        };
        let outbound = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            cells: forecast(&[south - UVec3::X, south, north, north + UVec3::Y]),
            progress: 0.,
            ..inbound
        };
        assert!(inbound.step_limit(&[outbound]).is_infinite());
        assert_eq!(outbound.step_limit(&[inbound]), 0.);
        let turning = TrafficPosition {
            cells: forecast(&[south, south + UVec3::X]),
            progress: 0.9,
            ..inbound
        };
        assert!(turning.step_limit(&[outbound]).is_infinite());
        assert!(outbound.step_limit(&[turning]) > 0.);
    }

    #[test]
    fn straight_through_traffic_cannot_coast_into_a_reserved_exit() {
        // At the Fleet Plaza exit the through truck already owns the lane
        // a new driver wants. It can reach the next centre, but the turn
        // into the exit beyond it needs a new right-of-way decision.
        let exit = UVec3::new(28, 10, 0);
        let lane = [exit - UVec3::X * 2, exit - UVec3::X, exit];
        let truck = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            site: SiteId(1),
            gap: 2.5,
            progress: 0.98,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
            cells: forecast(&lane),
        };
        let inbound = TrafficPosition {
            entity: Entity::from_raw_u32(2).unwrap(),
            cells: forecast(&[exit + UVec3::Y, exit, lane[1], lane[0]]),
            progress: 0.03,
            ..truck
        };
        let cars = [truck, inbound];
        let allowed = TrafficPosition::allowed_to_merge(&cars);
        assert_eq!(
            truck.clearance(&cars, Some(&allowed)),
            (1. - truck.progress) * TILE_SIZE
        );
        assert_eq!(inbound.clearance(&cars, Some(&allowed)), 0.);
        assert!(truck.step_limit(&[]).is_infinite());
    }

    #[test]
    fn a_retreating_driver_owns_the_cell_it_is_returning_to() {
        // Fleet Plaza entry. A pickup is reversing into its original cell.
        // Its new route doubles back through the following semi's origin.
        // That future turn cannot make the occupied cell available now.
        let start = UVec3::new(0, 18, 0);
        let held = start + UVec3::Y;
        let truck = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            site: SiteId(1),
            cells: forecast(&[start, held, held + UVec3::Y]),
            gap: 3.5,
            progress: 0.,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
        };
        for progress in [0.76, 0.] {
            let truck = TrafficPosition { progress, ..truck };
            for reverse in [0.4, 0.] {
                let pickup = TrafficPosition {
                    entity: Entity::from_raw_u32(2).unwrap(),
                    cells: forecast(&[held, held, start, start + UVec3::X]),
                    gap: 1.5,
                    progress: reverse,
                    backing_from: (reverse > 0.).then_some(held + UVec3::X),
                    ..truck
                };
                let cars = [truck, pickup];
                assert_eq!(
                    truck.clearance(&cars, Some(&TrafficPosition::allowed_to_merge(&cars))),
                    0.
                );
            }
        }
    }

    #[test]
    fn scooter_crossing_is_reserved_through_the_end_of_a_retreat() {
        let crossing = UVec3::new(5, 3, 0);
        let east = crossing + UVec3::X;
        let north = crossing + UVec3::Y;
        let arrival = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            site: SiteId(1),
            cells: forecast(&[east, crossing, north, north - UVec3::X]),
            gap: 1.,
            progress: 0.95,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
        };
        let departure = TrafficPosition {
            entity: Entity::from_raw_u32(2).unwrap(),
            cells: forecast(&[north, crossing, crossing - UVec3::Y]),
            progress: 0.,
            ..arrival
        };
        let limit = |car: TrafficPosition, other: TrafficPosition| {
            let pair = [car, other];
            car.clearance(&pair, Some(&TrafficPosition::allowed_to_merge(&pair)))
        };
        // The path to the exit opens just as a customer turns toward the
        // occupied staging space. Both must wait for a detour.
        assert_eq!(limit(arrival, departure), 0.);
        assert_eq!(limit(departure, arrival), 0.);
        let retreat = TrafficPosition {
            cells: forecast(&[east, east, east + UVec3::Y]),
            backing_from: Some(crossing),
            ..arrival
        };
        assert_eq!(limit(departure, retreat), 0.);
        let following = TrafficPosition {
            cells: forecast(&[east + UVec3::X, east, crossing]),
            ..departure
        };
        assert_eq!(limit(following, retreat), 0.);
        assert!(
            limit(
                departure,
                TrafficPosition {
                    cells: forecast(&[east, east + UVec3::Y]),
                    progress: 0.,
                    ..arrival
                }
            )
            .is_infinite()
        );
        // Before the arrival commits, the vehicle already inside this
        // one-lane section is the only one that can enter the crossing.
        assert!(
            limit(
                departure,
                TrafficPosition {
                    progress: 0.,
                    ..arrival
                }
            )
            .is_infinite()
        );
    }

    #[test]
    fn near_turn_precedes_a_later_intersection_of_the_same_routes() {
        let x = UVec3::new(5, 3, 0);
        let arrival = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            site: SiteId(1),
            cells: forecast(&[
                x + UVec3::X,
                x,
                x - UVec3::X,
                x - UVec3::X + UVec3::Y,
                x + UVec3::Y,
            ]),
            gap: 1.,
            progress: 0.,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
        };
        let departure = TrafficPosition {
            entity: Entity::from_raw_u32(2).unwrap(),
            cells: forecast(&[x + UVec3::Y, x, x - UVec3::Y]),
            ..arrival
        };
        for pair in [[arrival, departure], [departure, arrival]] {
            let eligible = TrafficPosition::allowed_to_merge(&pair);
            let limits = pair.map(|c| c.clearance(&pair, Some(&eligible)));
            assert_eq!(limits.iter().filter(|&&v| v > 0.).count(), 1);
            assert_eq!(limits[0] > 0., pair[0].entity < pair[1].entity);
        }
    }

    #[test]
    fn merging_departures_yield_without_blocking_the_leader() {
        let junction = UVec3::new(5, 5, 0);
        let first = TrafficPosition {
            entity: Entity::from_raw_u32(1).unwrap(),
            site: SiteId(1),
            gap: 1.5,
            cells: forecast(&[junction - UVec3::X, junction, junction + UVec3::X]),
            progress: 0.,
            destination: Destination::Idle,
            backing_from: None,
            sweep: None,
            tail: [None; 2],
        };
        let second = TrafficPosition {
            entity: Entity::from_raw_u32(2).unwrap(),
            cells: forecast(&[junction - UVec3::Y, junction, junction + UVec3::X]),
            ..first
        };
        let pair = [first, second];
        let limits = pair.map(|car| car.step_limit(&pair));
        assert_eq!(limits.iter().filter(|s| s.is_infinite()).count(), 1);
        assert_eq!(limits.iter().filter(|s| **s == 0.).count(), 1);
        let leader = TrafficPosition {
            cells: forecast(&[junction, junction + UVec3::X]),
            progress: 0.75,
            ..first
        };
        assert_eq!(
            second.step_limit(&[leader]),
            crate::resources::TILE_SIZE * 0.25
        );
        assert_eq!(
            second.step_limit(&[TrafficPosition { gap: 3.5, ..leader }]),
            0.
        );
        assert!(
            second
                .step_limit(&[TrafficPosition {
                    site: SiteId(2),
                    ..first
                }])
                .is_infinite()
        );
    }

    #[test]
    fn a_straight_cruise_keeps_its_speed_across_cells_but_respects_a_queue() {
        use crate::resources::GameSpeed;
        for queued in [false, true] {
            let mut app = App::new();
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f64(1. / 18.));
            app.insert_resource(time)
                .init_resource::<GameClock>()
                .add_systems(Update, northstar_move_vehicles);
            app.world_mut()
                .resource_mut::<GameClock>()
                .set_speed(GameSpeed::Fast);
            let tile = |x| UVec3::new(x, 1, 0);
            let world = |x| SiteGrid::grid_to_world(x, 1).extend(0.);
            let speed = 150.;
            let id = app
                .world_mut()
                .spawn((
                    Driver::default(),
                    AgentPos(tile(0)),
                    NextPos(tile(1)),
                    Path::new((2..=10).map(tile).collect(), 9),
                    BelongsToSite::new(SiteId(1)),
                    VehicleMovement {
                        speed,
                        rolling_speed: speed,
                        ..default()
                    },
                    Transform::from_translation(world(0)),
                ))
                .id();
            if queued {
                app.world_mut().spawn((
                    Driver::default(),
                    AgentPos(tile(3)),
                    BelongsToSite::new(SiteId(1)),
                    VehicleMovement::default(),
                    Transform::from_translation(world(3)),
                ));
            }
            for frame in 1..=6 {
                app.update();
                let car = app.world().entity(id);
                let mut travel = frame as f32 * speed * GameSpeed::Fast.visual_multiplier() / 18.;
                if queued {
                    travel = travel.min(1.5 * TILE_SIZE);
                }
                let x = (travel / TILE_SIZE) as u32;
                assert_eq!(car.get::<AgentPos>().unwrap().0, tile(x));
                assert_eq!(car.get::<NextPos>().unwrap().0, tile(x + 1));
                assert_eq!(car.get::<Path>().unwrap().next(), Some(tile(x + 2)));
                let pos = car.get::<Transform>().unwrap().translation;
                assert!(
                    (pos.x - world(0).x - travel).abs() < 0.001,
                    "step {frame} at {pos:?}"
                );
            }
        }
    }

    #[test]
    fn rerouted_sedan_backs_up_then_clears_the_turn_before_accelerating() {
        use crate::resources::GameSpeed;
        let mut app = App::new();
        let mut time = Time::<()>::default();
        time.advance_by(std::time::Duration::from_secs_f64(1. / 24.));
        app.insert_resource(time)
            .init_resource::<GameClock>()
            .add_systems(Update, northstar_move_vehicles);
        app.world_mut()
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Normal);

        // First Street, headed south toward (8, 4). Another driver blocks
        // the entrance. Retreat north and cross to the next approach.
        let start = UVec3::new(7, 5, 0);
        let corner = start + UVec3::Y;
        let next = corner + UVec3::X;
        let far = next + UVec3::X;
        let sedan = app
            .world_mut()
            .spawn((
                Driver {
                    vehicle_type: crate::components::VehicleType::Sedan,
                    assigned_bay: Some((8, 4)),
                    ..default()
                },
                AgentPos(start),
                BelongsToSite::new(SiteId(1)),
                VehicleMovement {
                    progress: 1.,
                    target_rotation: std::f32::consts::PI,
                    ..default()
                },
                Transform::from_translation(SiteGrid::grid_to_world(7, 5).extend(0.))
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::PI)),
            ))
            .id();
        for (to, path) in [
            (corner, vec![next, far, far - UVec3::Y]),
            (next, vec![far, far - UVec3::Y]),
        ] {
            app.world_mut()
                .entity_mut(sedan)
                .insert((NextPos(to), Path::new(path, 3)));
            for _ in 0..24 {
                app.update();
                let car = app.world().entity(sedan);
                let m = car.get::<VehicleMovement>().unwrap();
                assert!(m.rolling_speed <= 36.);
                let nose = car.get::<Transform>().unwrap().rotation * Vec3::Y;
                assert!(nose.dot(if to == corner { Vec3::NEG_Y } else { Vec3::X }) > 0.99);
                if car.get::<NextPos>().is_none() {
                    break;
                }
            }
            let car = app.world().entity(sedan);
            assert_eq!(car.get::<AgentPos>().unwrap().0, to);
            assert_eq!(
                car.get::<VehicleMovement>().unwrap().backing_out,
                to == corner
            );
        }
        app.world_mut()
            .entity_mut(sedan)
            .insert((NextPos(far), Path::new(vec![far - UVec3::Y], 1)));
        app.update();
        assert!(
            app.world()
                .get::<VehicleMovement>(sedan)
                .unwrap()
                .rolling_speed
                > 36.
        );
    }

    #[test]
    fn hold_side_entry_speed_until_clear_of_the_charger() {
        let driver = Driver {
            assigned_bay: Some((4, 4)),
            ..default()
        };
        let bay = UVec3::new(4, 4, 0);
        for curb in [bay - UVec3::X, bay + UVec3::X] {
            let lane = curb + UVec3::Y;
            let mut movement = VehicleMovement {
                speed: 150.,
                rolling_speed: 150.,
                phase: MovementPhase::Arriving,
                ..default()
            };
            for (a, b, rest) in [(lane, curb, vec![bay]), (curb, bay, vec![])] {
                assert_eq!(
                    driving_speed(&movement, &driver, a, b, 64., &rest, 0.05),
                    22.
                );
            }
            movement.phase = MovementPhase::DepartingHappy;
            for (a, b) in [(bay, curb), (curb, lane)] {
                assert_eq!(
                    driving_speed(&movement, &driver, a, b, 64., &[lane + UVec3::Y], 0.05),
                    22.
                );
            }
            assert!(driving_speed(&movement, &driver, lane, lane + UVec3::Y, 64., &[], 0.05) > 22.);
        }
    }

    #[test]
    fn slow_at_bends_and_stops_and_accelerate_out_of_the_lane() {
        let moving = VehicleMovement {
            speed: 150.,
            rolling_speed: 150.,
            ..default()
        };
        let (x, y) = (UVec3::X, UVec3::Y);
        let straight = [2 * x, 3 * x, 4 * x, 5 * x];
        let truck = Driver {
            vehicle_type: crate::components::VehicleType::Semi,
            assigned_bay: Some((0, 3)),
            ..default()
        };
        let speed = |m: &VehicleMovement, path: &[UVec3]| {
            driving_speed(m, &truck, UVec3::ZERO, x, 40., path, 0.05)
        };
        let cruise = speed(&moving, &straight);
        let corner = speed(&moving, &[x + y, x + 2 * y]);
        let approach = speed(&moving, &[2 * x, 2 * x + y]);
        let parking = speed(&moving, &[]);
        assert!(cruise > approach && approach > corner && corner > parking);
        let departing = VehicleMovement {
            phase: MovementPhase::DepartingHappy,
            ..moving.clone()
        };
        assert_eq!(speed(&departing, &straight), corner);
        assert_eq!(
            driving_speed(&departing, &truck, 2 * x, 3 * x, 40., &[4 * x, 5 * x], 0.05),
            cruise
        );
        let stopped = VehicleMovement {
            rolling_speed: 0.,
            ..moving
        };
        let roll = speed(&stopped, &straight);
        assert!(roll > 0. && roll < parking);
    }

    #[test]
    fn a_turned_away_scooter_finishes_only_the_segment_it_has_entered() {
        use crate::components::VehicleType;
        use crate::resources::GameSpeed;
        // At the Scooter Alley exit the inbound rider has already crossed
        // the stop line. The sedan is waiting on the now-cancelled route.
        for state in [DriverState::LeftAngry, DriverState::Arriving] {
            let mut app = App::new();
            let mut time = Time::<()>::default();
            time.advance_by(std::time::Duration::from_secs_f32(1. / 30.));
            app.insert_resource(time)
                .init_resource::<GameClock>()
                .add_systems(Update, northstar_move_vehicles);
            let mut clock = app.world_mut().resource_mut::<GameClock>();
            clock.set_speed(GameSpeed::Normal);
            clock.day_ending = state == DriverState::Arriving;
            let exit = UVec3::new(28, 2, 0);
            let spawn = |p| Transform::from_translation(SiteGrid::grid_to_world(p, 2).extend(0.));
            let mut rider = spawn(27);
            rider.translation.x += 0.5 * TILE_SIZE;
            let owner = || BelongsToSite::new(SiteId(1));
            let id = app
                .world_mut()
                .spawn((
                    Driver {
                        state,
                        vehicle_type: VehicleType::Scooter,
                        assigned_bay: Some((5, 15)),
                        ..default()
                    },
                    AgentPos(exit - UVec3::X),
                    NextPos(exit),
                    Path::new(vec![exit + UVec3::Y, exit + UVec3::Y * 2], 2),
                    owner(),
                    VehicleMovement {
                        speed: 180.,
                        ..default()
                    },
                    rider,
                ))
                .id();
            app.world_mut().spawn((
                Driver {
                    state: DriverState::Leaving,
                    vehicle_type: VehicleType::Sedan,
                    ..default()
                },
                AgentPos(exit + UVec3::Y),
                NextPos(exit),
                owner(),
                VehicleMovement {
                    phase: MovementPhase::DepartingHappy,
                    speed: 180.,
                    ..default()
                },
                Transform::from_translation(SiteGrid::grid_to_world(28, 3).extend(0.)),
            ));
            for _ in 0..30 {
                app.update();
            }
            let rider = app.world().entity(id);
            assert_eq!(rider.get::<AgentPos>().unwrap().0, exit);
            assert_eq!(
                rider.get::<Transform>().unwrap().translation,
                spawn(28).translation
            );
            assert!(rider.get::<Path>().is_none());
            assert!(rider.get::<Driver>().unwrap().assigned_bay.is_none());
        }
    }

    #[test]
    fn left_angry_arriving_driver_gets_exit_path() {
        let site_id = SiteId(2);
        let exit_pos = (7, 5);
        let mut multi_site = MultiSiteManager::default();
        let mut site_state = SiteState::new(
            site_id,
            SiteArchetype::ParkingLot,
            "Test Site".to_string(),
            500.0,
            1.0,
            1,
            (16, 12),
        );
        site_state.grid.exit_pos = exit_pos;
        multi_site.owned_sites.insert(site_id, site_state);

        let mut app = App::new();
        app.insert_resource(multi_site);
        app.add_systems(Update, northstar_trigger_departure);

        let entity = app
            .world_mut()
            .spawn((
                Driver {
                    id: "stuck_driver".to_string(),
                    state: DriverState::LeftAngry,
                    ..default()
                },
                AgentPos(UVec3::new(2, 2, 0)),
                VehicleMovement {
                    phase: MovementPhase::Arriving,
                    speed: 60.0,
                    ..default()
                },
                BelongsToSite::new(site_id),
                Blocking,
            ))
            .id();

        app.update();

        let world = app.world();
        let movement = world
            .get::<VehicleMovement>(entity)
            .expect("driver should keep movement component");
        assert_eq!(movement.phase, MovementPhase::DepartingAngry);
        assert!((movement.speed - 280.0).abs() < f32::EPSILON);
        assert!(
            world.get::<Pathfind>(entity).is_some(),
            "driver should get a new exit path"
        );
        assert!(
            world.get::<Blocking>(entity).is_none(),
            "departing driver should stop blocking the lane"
        );
    }
}

#[cfg(test)]
pub(crate) mod queue_test;
#[cfg(test)]
mod traffic_test;
