//! A semitrailer shares the tractor's fifth wheel, not its steering angle.
//! Reconstruct the rear axle from successive pin positions. This keeps
//! the rig tracking the actual gameplay route even when time is paused.
use super::{
    Stall, bay,
    special::{BOGIE, HITCH},
};
use crate::live::bends::alignment_swing;
use bevy::prelude::*;
use std::f32::consts::PI;

const DRAWBAR: f32 = BOGIE - HITCH;
const MAX_ANGLE: f32 = 35_f32.to_radians();

#[derive(Default)]
pub(super) struct Coupling {
    pub angle: f32,
    pub travel: f32,
    approach: Option<Approach>,
}

struct Approach {
    length: f32,
    swing: f32,
}

impl Coupling {
    pub fn local(&self) -> Transform {
        let pivot = Vec3::Z * HITCH;
        let yaw = Quat::from_rotation_y(self.angle);
        Transform::from_translation(pivot - yaw * pivot).with_rotation(yaw)
    }

    /// Steer the fifth wheel a little past the centre line and back so
    /// the trailer finishes rolling straight, without scrubbing sideways.
    /// Only a clear, straight final aisle has room for this manoeuvre.
    pub fn line_up(
        &mut self,
        previous: &Transform,
        (body, nose): (Vec3, Vec3),
        stall: Option<Stall>,
    ) -> (Vec3, Vec3) {
        let Some(bay) = stall.filter(|s| s.arriving && nose.dot(s.out) < -0.99999) else {
            self.approach = None;
            return (body, nose);
        };
        let right = nose.cross(Vec3::Y);
        let stop = bay.stop(nose);
        let gap = stop - body;
        let remaining = gap.dot(nose);
        if gap.dot(right).abs() > 0.001 || !(0.0..=3. * bay::PITCH).contains(&remaining) {
            self.approach = None;
            return (body, nose);
        }
        if self.approach.is_none() && previous.forward().dot(nose) > 0.99999 {
            let length = (stop - previous.translation).dot(nose);
            if (2.5 * bay::PITCH..=3. * bay::PITCH).contains(&length) {
                let swing = alignment_swing(length, DRAWBAR, -self.angle);
                // Keep the front corners inside the four-metre lane.
                if swing.abs() <= 0.36 {
                    self.approach = Some(Approach { length, swing });
                }
            }
        }
        let Some(approach) = &self.approach else {
            return (body, nose);
        };
        let rate = PI / approach.length;
        let (sin, cos) = (rate * remaining).sin_cos();
        let side = right * approach.swing;
        let tangent = (nose - side * (2. * rate * sin * cos)).normalize();
        (body + side * sin * sin + HITCH * (tangent - nose), tangent)
    }

    pub fn advance(&mut self, previous: &Transform, cab: &Transform, dock: Option<f32>) {
        let pin = Vec3::Z * HITCH;
        let step = cab.transform_point(pin) - previous.transform_point(pin);
        let old = previous.rotation * self.local().rotation * Vec3::Z;
        // For a rolling axle the chord between successive contact points
        // is parallel to the bisector of the two trailer headings. The
        // midpoint of the pin movement and the previous axle define that
        // bisector. Reflecting in it also works when the cab is backing up.
        let bisector = (old * DRAWBAR - 0.5 * step).normalize_or(old);
        let trailing = 2. * old.dot(bisector) * bisector - old;
        let dir = cab.rotation.inverse() * trailing;
        // Keep the long guide for short approaches. On an aligned run the
        // cab needs its angle until the last metre for the return steer.
        let alignment = dock.map_or(1., |remaining| {
            let range = if self.approach.is_some() {
                1.
            } else {
                DRAWBAR * 2.
            };
            let t = (remaining / range).clamp(0., 1.);
            t * t * (3. - 2. * t)
        });
        let limit = MAX_ANGLE * alignment;
        self.angle = dir.x.atan2(dir.z).clamp(-limit, limit);
        let new = cab.rotation * self.local().rotation * Vec3::Z;
        self.travel += step.dot((old + new).normalize_or(old));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tractor(angle: f32, radius: f32) -> Transform {
        let r = Quat::from_rotation_y(angle);
        let hitch = r * Vec3::X * radius;
        Transform::from_translation(hitch - r * Vec3::Z * HITCH).with_rotation(r)
    }

    #[test]
    fn fifth_wheel_remains_connected_and_rear_tyres_track_the_corner() {
        let mut coupling = Coupling::default();
        let mut before = tractor(0., 11.);
        let mut tail = before;
        for frame in 1..=45 {
            let next = tractor((2. * frame as f32).to_radians(), 11.);
            coupling.advance(&before, &next, None);
            let after = next.mul_transform(coupling.local());
            let pin = Vec3::Z * HITCH;
            assert!(
                after
                    .transform_point(pin)
                    .distance(next.transform_point(pin))
                    < 0.0001
            );
            let axle = Vec3::Z * BOGIE;
            let travel = after.transform_point(axle) - tail.transform_point(axle);
            let lateral = (tail.rotation * Vec3::X + after.rotation * Vec3::X).normalize();
            assert!(travel.dot(lateral).abs() < 0.0001);
            before = next;
            tail = after;
        }
        assert!(coupling.angle < -0.2 && coupling.angle > -MAX_ANGLE);
        assert!(coupling.travel < -14.);
        coupling.advance(&before, &before, Some(0.));
        assert_eq!(coupling.local(), Transform::IDENTITY);
    }

    #[test]
    fn follows_in_reverse_and_stays_still_on_pause() {
        let mut coupling = Coupling::default();
        let t = Transform::from_xyz(0., 0., 1.);
        coupling.advance(&Transform::IDENTITY, &t, None);
        assert_eq!(coupling.travel, 1.);
        for i in 0..15 {
            coupling.advance(&t, &t, None);
            assert_eq!(coupling.travel, 1., "paused frame {i}");
            assert_eq!(coupling.local(), Transform::IDENTITY);
        }
        let turn = t.with_rotation(Quat::from_rotation_y(1.3));
        coupling.advance(&t, &turn, None);
        assert!(coupling.angle.abs() <= MAX_ANGLE);
    }
}
