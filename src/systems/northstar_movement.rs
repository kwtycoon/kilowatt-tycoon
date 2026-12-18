//! Vehicle movement using bevy_northstar pathfinding.
//!
//! This module provides smooth movement for vehicles using bevy_northstar's
//! pathfinding system. Vehicles move from their current position to the
//! next position in their path (NextPos) with smooth interpolation.

use bevy::prelude::*;
use bevy_northstar::prelude::*;

#[cfg(test)]
mod junction;

use crate::components::BelongsToSite;
use crate::components::driver::{Driver, MovementPhase, VehicleMovement};
use crate::resources::MultiSiteManager;
use crate::resources::game_clock::GameClock;
#[cfg(test)]
use crate::{
    components::DriverState,
    resources::{SiteGrid, TILE_SIZE},
};
use kwt_engine::traffic::{Arrivals, Departures, FailedPaths, FailedReroutes, MovingVehicles};
pub use kwt_engine::traffic::{
    PathfindCooldown, RerouteCooldown, northstar_cleanup_exited,
    northstar_clear_cooldown_on_success,
};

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

// Keep the public Bevy systems and the schedule's ordering edges stable.
// The host supplies the clock and the exit for each site and vehicle type.
pub fn northstar_move_vehicles(vehicles: MovingVehicles, clock: Res<GameClock>) {
    if !clock.is_paused() {
        vehicles.advance(clock.speed.visual_multiplier(), clock.day_ending);
    }
}

fn exit(
    sites: &MultiSiteManager,
    id: crate::resources::SiteId,
    kind: crate::components::VehicleType,
) -> (i32, i32) {
    sites
        .get_site(id)
        .map(|site| site.grid.vehicle_exit(kind))
        .unwrap_or((15, 11))
}

pub fn northstar_arrival_detection(vehicles: Arrivals, sites: Res<MultiSiteManager>) {
    vehicles.detect(|id, kind| exit(&sites, id, kind));
}

pub fn northstar_trigger_departure(vehicles: Departures, sites: Res<MultiSiteManager>) {
    vehicles.route(|id, kind| exit(&sites, id, kind));
}

pub fn northstar_handle_pathfinding_failed(vehicles: FailedPaths, clock: Res<GameClock>) {
    if !clock.is_paused() {
        vehicles.retry();
    }
}

pub fn northstar_handle_reroute_failed(vehicles: FailedReroutes, clock: Res<GameClock>) {
    if !clock.is_paused() {
        vehicles.retry();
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
