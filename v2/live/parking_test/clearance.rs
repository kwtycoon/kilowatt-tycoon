//! Check projected bodies and axles, including the separately pivoted
//! trailer. Grid-centre distances alone can miss a reversing rear bumper.
use crate::live::{
    Scene, bay,
    traffic::{self, Poses},
};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{Driver, VehicleType},
    resources::{MultiSiteManager, SiteGrid, TileContent},
};

#[derive(Clone, Copy)]
struct Rect {
    center: Vec2,
    along: Vec2,
    half: Vec2,
}

impl Rect {
    fn body(pose: Transform, front: f32, back: f32, width: f32) -> Self {
        let along = pose.back().xz();
        Self {
            center: pose.translation.xz() + along * ((front + back) * 0.5),
            along,
            half: vec2(width, back - front) * 0.5,
        }
    }

    fn side(self) -> Vec2 {
        vec2(self.along.y, -self.along.x)
    }

    fn projection(self, v: Vec2) -> Vec2 {
        vec2(self.side().dot(v), self.along.dot(v)).abs()
    }

    fn post(self, p: Vec2) -> f32 {
        (self.projection(p - self.center) - self.half)
            .max(Vec2::ZERO)
            .length()
    }

    fn clearance(self, b: Self) -> f32 {
        let separation = self.center - b.center;
        [self.along, self.side(), b.along, b.side()]
            .into_iter()
            .map(|n| {
                separation.dot(n).abs()
                    - self.projection(n).dot(self.half)
                    - b.projection(n).dot(b.half)
            })
            .fold(f32::NEG_INFINITY, f32::max)
    }
}

struct Island {
    center: Vec2,
    posts: [Vec2; 2],
    stop: Option<Rect>,
}

impl Island {
    fn new(center: Vec2, toward: Vec2, pull_through: bool) -> Self {
        let pad = center + toward * bay::PITCH;
        let across = vec2(toward.y, -toward.x);
        Self {
            center,
            posts: [-1., 1.].map(|s| pad + across * s * bay::POST.x - toward * bay::POST.y),
            stop: (!pull_through).then_some(Rect {
                center: center + toward * bay::STOP,
                along: toward,
                half: vec2(bay::HALF_SPAN, bay::RUBBER[3].0),
            }),
        }
    }
}

/// Run only on the offline campaign, where the active layout is fixed for
/// each day. A car can approach a different island on its way to its own.
pub(super) fn inspect(
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    poses: Res<Poses>,
    drivers: Query<(Entity, &Driver)>,
    mut frame: Local<usize>,
) {
    *frame += 1;
    let Some(site) = sites.active_site() else {
        return;
    };
    if !scene.active || drivers.is_empty() {
        return;
    }
    let mut floats = Vec::new();
    let obstacles = site
        .grid
        .get_parking_bays()
        .into_iter()
        .filter_map(|(x, y)| {
            let center = scene
                .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                .xz();
            let tile = site.grid.get_content(x, y);
            if tile == TileContent::BoatSlip {
                // The fixed head pier is two metres ahead of the berth centre.
                // The finger runs 8.12 m down the starboard side of the hull.
                floats.push(Rect {
                    center: center - vec2(2.19, 2.06),
                    along: Vec2::Y,
                    half: vec2(0.92, 4.06),
                });
                floats.push(Rect {
                    center: center + vec2(0., 4.),
                    along: Vec2::Y,
                    half: vec2(6., 2.),
                });
                return None;
            }
            let (dx, dy) = tile.charger_offset().unwrap();
            Some(Island::new(
                center,
                vec2(dx as f32, -dy as f32),
                tile.pulls_through(),
            ))
        })
        .collect::<Vec<_>>();
    let mut bodies = Vec::<(&str, Rect)>::new();
    for (id, d) in &drivers {
        let Some(&pose) = poses.body.get(&id) else {
            continue;
        };
        let kind = d.vehicle_type;
        let (front, back, width) = traffic::bounds(kind);
        let cab = if kind == VehicleType::Semi {
            traffic::TRACTOR_END
        } else {
            back
        };
        let body = Rect::body(pose, front, cab, width);
        let trailer = poses
            .trailers
            .get(&id)
            .map(|&pose| Rect::body(pose, traffic::TRAILER_FRONT, back, width));
        let fit = traffic::fit(kind, traffic::passenger(kind, id));
        let parts = [Some(body), trailer];
        for other in parts.into_iter().flatten() {
            for &(driver, part) in &bodies {
                if other.center.distance_squared(part.center) < 100. {
                    let gap = other.clearance(part);
                    assert!(
                        gap >= 0.,
                        "Body overlap at frame {} between {} and {driver}, {gap:.3} m. Centres {:?}, {:?}, axes {:?}, {:?}",
                        *frame,
                        d.id,
                        other.center,
                        part.center,
                        other.along,
                        part.along
                    );
                }
            }
            for pier in &floats {
                let gap = other.clearance(*pier);
                assert!(
                    gap >= 0.,
                    "Pier strike at frame {} by {} near {:?}, {gap:.3} m",
                    *frame,
                    d.id,
                    pier.center
                );
            }
            for obstacle in &obstacles {
                if other.center.distance_squared(obstacle.center) < 100. {
                    for post in obstacle.posts {
                        let gap = other.post(post) - 0.093;
                        assert!(
                            gap >= 0.,
                            "Bollard strike at frame {} by {} at {post:?}, {gap:.3} m",
                            *frame,
                            d.id
                        );
                    }
                }
            }
        }
        bodies.extend(parts.into_iter().flatten().map(|p| (d.id.as_str(), p)));
        if kind == VehicleType::Speedboat {
            continue;
        }
        let tandem = poses.trailers.get(&id).copied().unwrap_or(pose);
        let axles = [fit.front, fit.rear]
            .into_iter()
            .map(|hub| (pose, hub, hub.y * 0.70))
            .chain(traffic::tandem(kind).map(|(hub, width)| (tandem, hub, width)));
        for (index, (anchor, hub, width)) in axles.enumerate() {
            let reach = bay::rolling_clearance(hub.y);
            let midpoint = anchor.translation.xz() + anchor.back().xz() * hub.z;
            for obstacle in &obstacles {
                let Some(stop) = obstacle.stop else {
                    continue;
                };
                if midpoint.distance_squared(stop.center) > 16. {
                    continue;
                }
                for sign in [-1., 1.] {
                    let x = sign * hub.x;
                    let course = if index == 0 {
                        traffic::steer(poses.steering[&id], x, fit.rear.z - fit.front.z)
                    } else {
                        0.
                    };
                    let wheel = Rect {
                        center: midpoint + anchor.right().xz() * x,
                        along: (anchor.rotation * Quat::from_rotation_y(course) * Vec3::Z).xz(),
                        half: vec2(0.5 * width, reach - stop.half.y),
                    };
                    let gap = wheel.clearance(stop);
                    assert!(
                        gap >= -0.001,
                        "Wheel stop strike at frame {} by {} axle {index} at {:?}, {gap:.3} m",
                        *frame,
                        d.id,
                        obstacle.center
                    );
                }
            }
        }
    }
}

// Two machines can be well separated along the haul road and still touch
// as the leader's rear axle swings through the right turn at the exit.
#[test]
fn quarry_convoys_clear_the_exit_bend_at_their_minimum_following_gap() {
    use crate::live::bends::{Guide, Leg};

    for steps in [4, 10, 40] {
        let point =
            |cell: i32| (Vec3::X * cell.min(0) as f32 + Vec3::Z * cell.max(0) as f32) * bay::PITCH;
        let fleet = VehicleType::QUARRY_FLEET.map(|kind| {
            let (front, back, width) = traffic::bounds(kind);
            let mut guide = Guide::default();
            let mut poses = Vec::new();
            for cell in -7..7 {
                let leg = Leg {
                    start: point(cell),
                    end: point(cell + 1),
                    next: Some(point(cell + 2)),
                };
                for step in 0..steps {
                    let p = leg.start.lerp(leg.end, step as f32 / steps as f32);
                    let (at, axis) = guide.sample(p, Vec3::X, Some(leg), None, kind).unwrap();
                    poses.push(Rect::body(
                        Transform::from_translation(at).looking_to(axis, Vec3::Y),
                        front,
                        back,
                        width,
                    ));
                }
            }
            (kind, poses)
        });
        for (leader, ahead) in &fleet {
            let gap = (leader.following_gap_tiles() * steps as f32) as usize;
            for (follower, behind) in &fleet {
                for (a, b) in ahead.iter().skip(gap).zip(behind) {
                    let clearance = a.clearance(*b);
                    assert!(
                        clearance > 0.2,
                        "{follower:?} behind {leader:?} at {steps} steps per tile, {clearance:.3} m"
                    );
                }
            }
        }
    }
}

// Replay the Scooter Alley fleet crossing without rendering a full day. A
// legal gap between Northstar centres must also cover the curved rear swing.
#[test]
fn reversing_rider_clears_through_traffic_at_double_speed() {
    use VehicleType::{Motorcycle, Scooter};
    for fps in [12, 18, 24, 30, 60] {
        for leaving in [Scooter, Motorcycle] {
            for incoming in [Scooter, Motorcycle] {
                check_rider_crossing(fps, leaving, incoming);
            }
        }
    }
}

#[cfg(test)]
fn check_rider_crossing(fps: u32, departing: VehicleType, passing: VehicleType) {
    use crate::live::bends::{Guide, Leg};
    use bevy_northstar::prelude::{AgentPos, NextPos, Path};
    use kilowatt_tycoon::{
        components::{BelongsToSite, DriverState, MovementPhase, VehicleMovement},
        helpers::SiteProjection,
        resources::{GameClock, GameSpeed, SiteId},
        systems::northstar_move_vehicles,
    };
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f32(1. / fps as f32));
    let mut clock = GameClock::default();
    clock.set_speed(GameSpeed::Fast);
    app.insert_resource(time)
        .insert_resource(clock)
        .add_systems(Update, northstar_move_vehicles);
    let point = |p: UVec3| SiteGrid::grid_to_world(p.x as i32, p.y as i32);
    let turn = UVec3::new(5, 2, 0);
    let map = SiteProjection {
        center: point(turn),
    };
    let mut spawn = |outbound, route: &[UVec3], fraction| {
        let start = point(route[0]).lerp(point(route[1]), fraction);
        app.world_mut()
            .spawn((
                BelongsToSite::new(SiteId(1)),
                AgentPos(route[0]),
                NextPos(route[1]),
                Path::from_slice(&route[2..], 0),
                Transform::from_translation(start.extend(0.)),
                Driver {
                    vehicle_type: if outbound { departing } else { passing },
                    state: if outbound {
                        DriverState::Leaving
                    } else {
                        DriverState::Arriving
                    },
                    assigned_bay: outbound.then_some((5, 6)),
                    ..default()
                },
                VehicleMovement {
                    phase: if outbound {
                        MovementPhase::DepartingHappy
                    } else {
                        MovementPhase::Arriving
                    },
                    progress: 1.,
                    backing_out: outbound,
                    rolling_speed: 150.,
                    ..default()
                },
            ))
            .id()
    };
    let leaving = spawn(true, &[turn + UVec3::Y, turn, turn + UVec3::X], 0.75);
    let incoming = spawn(
        false,
        &[turn - UVec3::X * 2, turn - UVec3::X, turn, turn + UVec3::X],
        0.125,
    );
    let leg = Leg {
        start: Vec3::NEG_Z * bay::PITCH,
        end: Vec3::ZERO,
        next: Some(Vec3::X * bay::PITCH),
    };
    let mut guide = Guide::default();
    let body = |kind, at, nose: Vec3| {
        let (front, back, width) = traffic::bounds(kind);
        Rect::body(
            Transform::from_translation(at).looking_to(nose, Vec3::Y),
            front,
            back,
            width,
        )
    };
    for _ in 0..fps {
        app.update();
        let position = |id| {
            map.scene(
                app.world()
                    .get::<Transform>(id)
                    .unwrap()
                    .translation
                    .truncate(),
                0.,
            )
        };
        let raw = position(leaving);
        let (at, tangent) = guide
            .sample(raw, Vec3::NEG_Z, Some(leg), None, departing)
            .unwrap();
        let nose = if raw == leg.end { tangent } else { -tangent };
        let other = position(incoming);
        assert!(
            other.x > -1.875 * bay::PITCH,
            "through traffic must advance"
        );
        let gap = body(departing, at, nose).clearance(body(passing, other, Vec3::X));
        assert!(
            gap >= 0.,
            "{departing:?} vs {passing:?} at {fps} fps, gap {gap} m at {raw:?}"
        );
        if raw == leg.end {
            break;
        }
    }
    assert_eq!(app.world().get::<AgentPos>(leaving).unwrap().0, turn);
}
