//! Shared straight-line movement used by visitors approaching an incident.
//! Keep the map sprite's animated bounce out of the next simulation step.
use bevy::prelude::*;

pub(super) const ARRIVAL_THRESHOLD: f32 = 8.0;
const WALK_SPEED: f32 = 80.;

pub(super) fn step(
    transform: &mut Transform,
    base_y: &mut f32,
    timer: &mut f32,
    target: Vec2,
    dt: f32,
    speed: f32,
) {
    let from = vec2(transform.translation.x, *base_y);
    let delta = target - from;
    let stride = WALK_SPEED * speed * dt;
    if delta.length() <= stride.max(ARRIVAL_THRESHOLD) {
        // Large frame times at accelerated speeds can cross the entire
        // arrival radius. Snap before overshooting and oscillating.
        transform.translation.x = target.x;
        transform.translation.y = target.y;
        *base_y = target.y;
        transform.rotation = Quat::IDENTITY;
        return;
    }
    let direction = delta.normalize();
    let ground = from + direction * stride;
    *timer += dt;
    *base_y = ground.y;
    let swing = bevy::math::ops::sin(*timer * 10.);
    transform.translation.x = ground.x;
    transform.translation.y = ground.y + swing.abs() * 2.5;
    transform.rotation = Quat::from_rotation_z(swing * 0.06);
    if direction.x.abs() > 0.1 {
        transform.scale.x = transform.scale.x.abs().copysign(direction.x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_bounce_does_not_move_the_route() {
        let mut t = Transform::from_xyz(2., 100., 15.);
        let (mut y, mut timer) = (100., 0.);
        for _ in 0..120 {
            step(&mut t, &mut y, &mut timer, vec2(600., 100.), 1. / 120., 3.);
        }
        assert_eq!(y, 100.);
        assert!((t.translation.x - 242.).abs() < 0.01);
        assert!(t.translation.y >= y && t.translation.y <= y + 2.5);
    }

    #[test]
    fn accelerated_visitors_stop_at_the_target_even_after_a_long_frame() {
        let mut t = Transform::from_xyz(121., 31., 15.);
        let (mut y, mut timer) = (31., 0.);
        let goal = vec2(105., 13.);
        step(&mut t, &mut y, &mut timer, goal, 0.11, 6.);
        assert_eq!(t.translation, goal.extend(15.));
        assert_eq!(y, goal.y);
        assert_eq!(t.rotation, Quat::IDENTITY);
    }
}
