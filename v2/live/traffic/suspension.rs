//! A small sprung response on the passenger chassis. The path, pick
//! envelope, steering and tyre contact patches stay in the road frame.
use bevy::prelude::*;

#[derive(Default)]
pub(super) struct Ride {
    speed: Option<f32>,
    angle: Vec2,
    velocity: Vec2,
    pub(super) tilt: Quat,
}

impl Ride {
    pub(super) fn update(&mut self, before: &Transform, now: &Transform, dt: f32) {
        if dt <= 0. {
            return;
        }
        let axis = (*before.forward() + *now.forward()).normalize_or_zero();
        let speed = (now.translation - before.translation).dot(axis) / dt;
        let Some(previous) = self.speed.replace(speed) else {
            return;
        };
        let yaw = before.forward().cross(*now.forward()).y;
        let accel = vec2(speed - previous, -yaw * (speed + previous) * 0.5) / dt;
        // The outer springs compress on a bend. Under braking the nose
        // dips going forward and lifts in reverse. Limit travel to about
        // 2 cm at the bumper, including during a fast camera change.
        let target = (accel * vec2(0.0027, 0.0032)).clamp_length_max(0.013);
        // Exact solution of a critically damped spring for a constant
        // target over this step. Stable at 2x and on long render frames.
        let rate = 11.;
        let offset = self.angle - target;
        let decay = (-rate * dt).exp();
        let impulse = (self.velocity + offset * rate) * dt;
        self.angle = target + (offset + impulse) * decay;
        self.velocity = (self.velocity - impulse * rate) * decay;
        if target == Vec2::ZERO
            && self.angle.length_squared() < 1e-11
            && self.velocity.length_squared() < 1e-9
        {
            self.angle = Vec2::ZERO;
            self.velocity = Vec2::ZERO;
        }
        self.tilt = Quat::from_rotation_x(self.angle.x) * Quat::from_rotation_z(self.angle.y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn braking_load_reverses_and_freezes_on_pause_then_settles() {
        for direction in [-1., 1.] {
            let mut ride = Ride::default();
            let dt = 1. / 20.;
            let before = Transform::from_xyz(0., 0., direction * 0.3);
            let parked = Transform::IDENTITY;
            ride.update(&before, &parked, dt);
            ride.update(&parked, &parked, dt);
            assert!(ride.angle.x * direction < 0.);
            let lean = ride.tilt;
            ride.update(&parked, &parked, 0.);
            assert_eq!(lean, ride.tilt);
            for _ in 0..48 {
                ride.update(&parked, &parked, dt);
                assert!(ride.angle.length() < 0.014);
            }
            assert_eq!(ride.tilt, Quat::IDENTITY);
        }
    }

    #[test]
    fn load_goes_to_the_outer_wheels_but_the_hubs_stay_on_the_road() {
        let mut ride = Ride::default();
        let mut from = Transform::IDENTITY;
        for n in 1..12 {
            let rotation = Quat::from_rotation_y(n as f32 * 0.08);
            let to =
                Transform::from_translation(from.translation + rotation * (Vec3::NEG_Z * 0.25))
                    .with_rotation(rotation);
            ride.update(&from, &to, 0.05);
            from = to;
        }
        assert!(ride.angle.y < -0.004);
        for side in [-1., 1.] {
            let hub = vec3(side * 0.775, 0.325, -1.32);
            assert!((ride.tilt * (ride.tilt.inverse() * hub)).distance(hub) < 1e-5);
        }
    }
}
