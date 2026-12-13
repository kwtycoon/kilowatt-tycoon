//! Check projected bodies and axles, including the separately pivoted
//! trailer. Grid-centre distances alone can miss a reversing rear bumper.
use crate::live::{
    Scene, bay,
    traffic::{self, Poses},
};
use bevy::prelude::*;
use kilowatt_tycoon::{
    components::{Driver, VehicleType},
    resources::{MultiSiteManager, SiteGrid},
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
    stop: Rect,
}

impl Island {
    fn new(center: Vec2, toward: f32) -> Self {
        let pad = center + Vec2::Y * toward * bay::PITCH;
        Self {
            center,
            posts: [-1., 1.].map(|s| pad + vec2(s * bay::POST.x, -toward * bay::POST.y)),
            stop: Rect {
                center: center + Vec2::Y * toward * bay::STOP,
                along: Vec2::Y,
                half: vec2(bay::HALF_SPAN, bay::RUBBER[3].0),
            },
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
    let obstacles = site
        .grid
        .get_parking_bays()
        .into_iter()
        .map(|(x, y)| {
            let center = scene
                .map(site.world_offset() + SiteGrid::grid_to_world(x, y))
                .xz();
            let (_, dy) = site.grid.get_content(x, y).charger_offset().unwrap();
            Island::new(center, -dy as f32)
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
                        "Body overlap at frame {} between {} and {driver}, {gap:.3} m",
                        *frame,
                        d.id
                    );
                }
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
        let tandem = poses.trailers.get(&id).copied().unwrap_or(pose);
        let axles = [fit.front, fit.rear]
            .into_iter()
            .map(|hub| (pose, hub, hub.y * 0.70))
            .chain(traffic::tandem(kind).map(|(hub, width)| (tandem, hub, width)));
        for (index, (anchor, hub, width)) in axles.enumerate() {
            let reach = bay::rolling_clearance(hub.y);
            let midpoint = anchor.translation.xz() + anchor.back().xz() * hub.z;
            for obstacle in &obstacles {
                if midpoint.distance_squared(obstacle.stop.center) > 16. {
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
                        half: vec2(0.5 * width, reach - obstacle.stop.half.y),
                    };
                    let gap = wheel.clearance(obstacle.stop);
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
