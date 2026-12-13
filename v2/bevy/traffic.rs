//! Kinematic forecourt traffic. Route the rear axle, then offset to the
//! chassis centre. A timed reservation keeps crossing paths clear of cars.
use super::{
    Capture, Game,
    plaza::{CarShadow, Site},
    vehicle,
};
use bevy::{math::ops, prelude::*};
use std::f32::consts::FRAC_PI_2;

#[derive(Resource, Default)]
pub(super) struct Parked(pub [Option<u32>; 8]);

#[derive(Component)]
struct Drive {
    steer: f32,
    roll: f32,
}

#[derive(Default)]
pub(super) struct Fleet {
    slots: [Option<(Entity, u32)>; 8],
    active: Vec<Trip>,
    last: Option<(u32, u32)>,
}

#[derive(Clone, Copy)]
struct Route {
    bay: Vec3,
    radius: f32,
    inbound: bool,
    axle: f32,
}

struct Trip {
    route: Route,
    entity: Entity,
    bay: usize,
    driver: u32,
    time: f32,
}

struct Pose {
    transform: Transform,
    wheels: Drive,
}

// Street lanes are x=-16.8 (southbound) and x=21.2 (southbound).
const ENTRY: f32 = -16.8 + STREET_R;
const EXIT: f32 = 21.2 - STREET_R;
const STREET_R: f32 = 4.3;
const STREET: f32 = 24.;
const SPEED: f32 = 4.5;
const ACCEL: f32 = 2.8;
const SHIFT: f32 = 0.56;
// The station clock already advances two game minutes per real second.
// Keep maneuver times legible while fitting arrivals between sessions.
const MOTION_RATE: f32 = 1.28;

// Quintic Bézier with three collinear control points at each end. Both
// steering and yaw rate go to zero where a turn meets the straight. The
// endpoint derivatives match the speed of the connecting lane exactly.
fn bend(distance: f32, radius: f32) -> (f32, f32, f32, f32) {
    let length = radius * FRAC_PI_2;
    if distance >= length {
        return (radius, radius + distance - length, FRAC_PI_2, 0.);
    }
    let t = distance / length;
    let axis = |u: f32| {
        let v = 1. - u;
        let a = FRAC_PI_2 / 5.;
        let b = 0.59;
        let val = 5. * a * u * v.powi(4)
            + 10. * b * u * u * v.powi(3)
            + 10. * u.powi(3) * v * v
            + 5. * u.powi(4) * v
            + u.powi(5);
        let first =
            5. * (a * v.powi(4) + 4. * (b - a) * u * v.powi(3) + 6. * (1. - b) * u * u * v * v);
        let second = 20.
            * ((b - 2. * a) * v.powi(3) + 3. * (1. - 2. * b + a) * u * v * v
                - 3. * (1. - b) * u * u * v);
        (val, first, second)
    };
    let (x, dx, ddx) = axis(t);
    let (z, dz, ddz) = axis(1. - t);
    let speed = vec2(dx, dz).length();
    let curvature = (-dx * ddz - dz * ddx) / (radius * speed.powi(3));
    (radius * x, radius * (1. - z), dz.atan2(dx), curvature)
}

impl Route {
    // Swing wide into the near row so the outside front corner clears its
    // protective bollard. Rear-row bollards sit on the inside of the turn.
    fn lane(self) -> f32 {
        if self.bay.z > 0. { -1.35 } else { 0. }
    }

    fn junction(self) -> f32 {
        self.bay.x - self.radius
    }

    fn turn(self) -> f32 {
        self.radius * FRAC_PI_2
            + ((self.bay.z - self.lane()).abs() - self.axle - self.radius).max(0.)
    }

    fn turn_time(self) -> f32 {
        1.5 * self.turn() / SPEED
    }

    fn street_start(self) -> f32 {
        let aisle = if self.inbound {
            self.junction() - ENTRY
        } else {
            EXIT - self.junction()
        };
        let ramp = if self.inbound {
            0.
        } else {
            0.5 * SPEED / ACCEL + SHIFT
        };
        self.turn_time() + ramp + (aisle + STREET_R * FRAC_PI_2) / SPEED
    }

    fn duration(self) -> f32 {
        self.street_start() + (ops::sqrt(SPEED * SPEED + 2. * ACCEL * STREET) - SPEED) / ACCEL
    }

    // Sample in travel order. Incoming cars slow to a stop against the wheel
    // blocks. Exits reverse the same curve, stop, then pull forward to the east.
    fn pose(self, t: f32) -> Pose {
        let time = t.clamp(0., self.duration());
        let rem = if self.inbound {
            self.duration() - time
        } else {
            time
        };
        let turn = self.turn();
        let maneuver = self.turn_time();
        let shift = if self.inbound { 0. } else { SHIFT };
        let side = self.bay.z.signum();
        let sign = if self.inbound { -1. } else { 1. };
        let r = self.radius;
        let j = self.junction();
        let mut curvature = 0.;
        let (x, z, heading, distance) = if rem <= maneuver {
            // Smooth acceleration near both ends of the low-speed maneuver.
            let u = rem / maneuver;
            let profile = if self.inbound {
                1.5 - 0.5 * u
            } else {
                3. - 2. * u
            };
            let dist = turn * (1. - u * u * profile);
            let (x, z, angle, k) = bend(dist, r);
            curvature = side * k;
            (j + x, side * z, side * angle, dist - turn)
        } else {
            // A departure starts from rest. An inbound car brakes from road
            // speed to the aisle speed before turning at the curb.
            let run = (rem - maneuver - shift).max(0.);
            let ramp = if self.inbound {
                0.
            } else {
                run.min(SPEED / ACCEL)
            };
            let highway = (rem - self.street_start()).max(0.);
            let driven = 0.5 * ACCEL * (ramp * ramp + highway * highway) + (run - ramp) * SPEED;
            let street = if self.inbound { ENTRY } else { EXIT };
            let corner = driven - (j - street).abs();
            let travel = -turn + sign * driven;
            if corner <= 0. {
                (j + sign * driven, 0., 0., travel)
            } else {
                let (x, z, angle, k) = bend(corner, STREET_R);
                curvature = sign * k;
                (street + sign * x, sign * z, angle, travel)
            }
        };
        let rot = Quat::from_rotation_y(-FRAC_PI_2 - heading);
        let center = vec3(x, self.bay.y, z + self.lane()) + rot * Vec3::NEG_Z * self.axle;
        Pose {
            transform: Transform::from_translation(center).with_rotation(rot),
            wheels: Drive {
                steer: -ops::atan(2. * self.axle * curvature),
                roll: -distance,
            },
        }
    }

    fn clear(self, trips: &[Trip]) -> bool {
        // Bound each car by two discs. Forecast only the overlapping time
        // interval; stationary bays lie outside the one-way aisle.
        for trip in trips {
            let end = self.duration().min(trip.route.duration() - trip.time);
            let mut t = 0.;
            while t <= end {
                let a = self.pose(t).transform;
                let b = trip.route.pose(t + trip.time).transform;
                if a.translation.distance_squared(b.translation) < 32. {
                    let centers = |p: Transform| {
                        let offset = p.rotation * Vec3::Z * 1.08;
                        [p.translation - offset, p.translation + offset]
                    };
                    if centers(a)
                        .iter()
                        .any(|a| centers(b).iter().any(|b| a.distance_squared(*b) < 9.))
                    {
                        return false;
                    }
                }
                t += 0.06;
            }
        }
        true
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Parked>()
        .init_resource::<vehicle::Library>()
        .add_systems(Update, (drive, roll).chain());
}

#[allow(clippy::too_many_arguments)]
pub(super) fn drive(
    mut commands: Commands,
    site: Res<Site>,
    game: Res<Game>,
    time: Res<Time>,
    capture: Option<Res<Capture>>,
    shadow: Res<CarShadow>,
    mut fleet: Local<Fleet>,
    mut parked: ResMut<Parked>,
    models: vehicle::Models,
) {
    if !models.ready() {
        return;
    }
    let clock = (game.view.day, game.view.minute);
    let reset = site.is_changed() || fleet.last.is_none_or(|last| last > clock);
    fleet.last = Some(clock);
    if reset {
        for trip in fleet.active.drain(..) {
            commands.entity(trip.entity).despawn();
        }
        for slot in &mut fleet.slots {
            if let Some((entity, _)) = slot.take() {
                commands.entity(entity).despawn();
            }
        }
    }
    let instant = reset || capture.as_ref().is_some_and(|c| !c.moving);
    let elapsed = if capture.is_some_and(|c| c.moving) {
        1. / 30.
    } else {
        time.delta_secs()
    };
    let dt = elapsed * game.speed as f32 * MOTION_RATE;
    let pose = |id| Transform::from_translation(site.car(id)).with_rotation(site.rotation(id));
    let Fleet { slots, active, .. } = &mut *fleet;
    active.retain_mut(|trip| {
        trip.time += dt;
        if trip.time >= trip.route.duration() {
            if trip.route.inbound {
                slots[trip.bay - 1] = Some((trip.entity, trip.driver));
                commands.entity(trip.entity).insert((
                    pose(trip.bay),
                    Drive {
                        steer: 0.,
                        roll: 0.,
                    },
                ));
            } else {
                commands.entity(trip.entity).despawn();
            }
            return false;
        }
        let p = trip.route.pose(trip.time);
        commands.entity(trip.entity).insert((p.transform, p.wheels));
        true
    });
    for bay in &game.view.bays {
        let id = bay.id;
        let slot = &mut slots[id - 1];
        let actual = slot.map(|(_, driver)| driver);
        let present = actual.filter(|driver| Some(*driver) == bay.vehicle);
        if parked.0[id - 1] != present {
            parked.0[id - 1] = present;
        }
        if actual == bay.vehicle
            || active
                .iter()
                .any(|trip| trip.route.inbound && trip.bay == id)
        {
            continue;
        }
        let spawn = |commands: &mut Commands, driver| {
            commands
                .spawn((pose(id), Visibility::default()))
                .with_children(|parent| {
                    parent.spawn((
                        Mesh3d(shadow.0.clone()),
                        MeshMaterial3d(shadow.1.clone()),
                        bevy::light::NotShadowCaster,
                        Transform::from_xyz(0., 0.018, 0.),
                    ));
                    models.spawn(parent, driver);
                })
                .id()
        };
        if instant {
            if let Some((entity, _)) = slot.take() {
                commands.entity(entity).despawn();
            }
            *slot = bay
                .vehicle
                .map(|driver| (spawn(&mut commands, driver), driver));
            parked.0[id - 1] = bay.vehicle;
            continue;
        }
        if dt == 0. {
            continue;
        }
        let Some(driver) = actual.or(bay.vehicle) else {
            continue;
        };
        let p = site.car(id);
        let axle = vehicle::half_wheelbase(driver);
        let route = Route {
            bay: p,
            radius: site.turn_radius.min(p.z.abs() - axle),
            inbound: actual.is_none(),
            axle,
        };
        if !route.clear(active) {
            continue;
        }
        let entity = slot
            .take()
            .map(|(car, _)| car)
            .unwrap_or_else(|| spawn(&mut commands, driver));
        let origin = route.pose(0.);
        commands
            .entity(entity)
            .insert((origin.transform, origin.wheels));
        active.push(Trip {
            route,
            entity,
            bay: id,
            driver,
            time: 0.,
        });
    }
}

fn roll(cars: Query<&Drive>, mut wheels: Query<(&ChildOf, &vehicle::Wheel, &mut Transform)>) {
    for (parent, wheel, mut transform) in &mut wheels {
        if let Ok(motion) = cars.get(parent.parent()) {
            let steering = if wheel.front { motion.steer } else { 0. };
            transform.rotation =
                Quat::from_rotation_y(steering) * Quat::from_rotation_x(motion.roll / wheel.radius);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(x: f32, z: f32, inbound: bool) -> Route {
        Route {
            bay: vec3(x, 0., z),
            inbound,
            axle: 1.38,
            radius: 4.4,
        }
    }

    #[test]
    fn trajectories_reach_each_bay_and_leave_in_reverse() {
        for z in [-6.2, 6.2] {
            for x in [-5.85, -1.95, 1.95, 5.85] {
                let arrival = route(x, z, true);
                let departure = route(x, z, false);
                let last = arrival.pose(arrival.duration());
                assert!(last.transform.translation.distance(arrival.bay) < 0.0001);
                let heading = last.transform.rotation * Vec3::NEG_Z;
                assert!(heading.distance(Vec3::Z * z.signum()) < 0.0001);
                assert_eq!(last.wheels.steer, 0.);
                let reverse = departure.pose(0.12);
                assert!(reverse.wheels.roll > 0.);
                assert!(reverse.transform.translation.z.abs() < z.abs());
                for route in [arrival, departure] {
                    let t = if route.inbound {
                        route.duration() - route.turn_time()
                    } else {
                        route.turn_time()
                    };
                    let p = route.pose(t);
                    assert!((p.transform.translation.z - route.lane()).abs() < 0.0001);
                    assert!((p.transform.rotation * Vec3::NEG_Z).distance(Vec3::X) < 0.0001);
                    let rear = |t: f32| {
                        route
                            .pose(t)
                            .transform
                            .transform_point(Vec3::Z * route.axle)
                    };
                    let before = rear(t) - rear(t - 0.01);
                    let after = rear(t + 0.01) - rear(t);
                    assert!(before.distance(after) < 0.002);
                }
            }
        }
    }

    #[test]
    fn outside_bumper_clears_near_bollard_and_cabinet() {
        // Drivers 4–7 cover all four GLBs. Use the fleet's maximum
        // extents, including the SUV's mirrors and the sedan's tail.
        for driver in 4..=7 {
            let mut car = route(1.95, 6.2, false);
            car.axle = vehicle::half_wheelbase(driver);
            for n in 0..=100 {
                let pose = car.pose(car.turn_time() * n as f32 / 100.).transform;
                let local = |p: Vec3| pose.rotation.inverse() * (p - pose.translation);
                for (z, margin) in [(6.53, 0.07), (7.35, 0.405)] {
                    let p = local(vec3(car.bay.x + 1.53, 0., z));
                    assert!(p.x.abs() > 1.08 + margin || p.z.abs() > 2.35 + margin);
                }
            }
        }
    }

    #[test]
    fn steering_is_continuous_across_lanes_and_parking() {
        for inbound in [false, true] {
            for z in [-6.2, 6.2] {
                let trip = route(-5.85, z, inbound);
                let mut prev = trip.pose(0.);
                for n in 1..=1500 {
                    let pose = trip.pose(trip.duration() * n as f32 / 1500.);
                    assert!((pose.wheels.steer - prev.wheels.steer).abs() < 0.055);
                    assert!(
                        pose.transform
                            .translation
                            .distance(prev.transform.translation)
                            < 0.2
                    );
                    prev = pose;
                }
            }
        }
    }

    #[test]
    fn overlapping_arrivals_wait_for_the_aisle() {
        let arriving = route(1.95, 6.2, true);
        let other = Trip {
            route: route(1.95, -6.2, true),
            bay: 7,
            driver: 7,
            time: 0.,
            entity: Entity::PLACEHOLDER,
        };
        assert!(!arriving.clear(&[other]));
        assert!(arriving.clear(&[]));
    }
}
