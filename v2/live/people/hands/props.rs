//! Oppose the thumb over the glass while the finger pads support the back.
//! All distances are measured in the handheld's local frame. The front of
//! a display faces -Z, towards the reader.
use super::{Grip, PAD, Thumb, smooth};
use crate::live::people::{Motion, Role};
use bevy::prelude::*;

#[derive(Clone, Copy)]
enum Item {
    Phone,
    Tablet,
    Meter,
    Cup,
}

#[derive(Clone, Copy)]
pub(in crate::live::people) enum Held {
    Steering(f32),
    // Left and right handholds in body space, with separate close times.
    Handles([Grip; 2]),
    Device(Device),
}

#[derive(Clone, Copy)]
pub(in crate::live::people) struct Device {
    item: Item,
    frame: Transform,
    time: f32,
    solo: bool,
    pub amount: f32,
}

impl Held {
    pub fn handles(left: Transform, right: Transform, radii: [f32; 2], assist: f32) -> Self {
        Self::Handles(std::array::from_fn(|i| {
            let at = [left, right][i];
            Grip {
                origin: at.translation,
                axis: at.rotation * Vec3::Y,
                radius: radii[i],
                close: if i == 0 { smooth(assist, 0.82, 1.) } else { 1. },
            }
        }))
    }

    pub fn new(role: Role, motion: &Motion, prop: Transform, waiting: Option<f32>) -> Option<Self> {
        let busy = smooth(motion.working * (1. - motion.walking), 0.67, 0.998);
        let (item, amount) = match role {
            Role::Cabin(_) | Role::Rider(..) if waiting.is_none() => {
                return Some(Self::Steering(1.));
            }
            Role::Customer(_) if role.phone() => {
                (Item::Phone, smooth(waiting.unwrap_or(1.), 0.71, 0.99))
            }
            Role::Customer(_) if waiting.is_none() => (Item::Cup, 1.),
            Role::Technician(_) => (Item::Meter, busy),
            Role::Hacker(_) => (Item::Tablet, busy),
            _ => return None,
        };
        (amount > 0.).then_some(Self::Device(Device {
            item,
            frame: prop,
            time: motion.time,
            solo: role.one_handed(),
            amount,
        }))
    }
}

impl Device {
    pub(super) fn panel(self, i: usize) -> bool {
        matches!(self.item, Item::Meter) && i == 0
    }

    pub(super) fn in_hand(self, i: usize) -> bool {
        i == 1 || !self.solo && matches!(self.item, Item::Phone | Item::Tablet)
    }

    pub(super) fn grip(self, base: Vec3) -> Option<Grip> {
        let height = (base - self.frame.translation).dot(self.frame.rotation * Vec3::Y);
        matches!(self.item, Item::Cup).then_some(Grip {
            origin: self.frame.translation,
            axis: self.frame.rotation * Vec3::Y,
            radius: 0.043 + 0.097 * height.clamp(-0.047, 0.029),
            close: self.amount,
        })
    }

    /// Solve a reachable chord across the front. Small hands work closer
    /// to the bezel. Alternate the resting thumb and the one that swipes.
    pub(super) fn oppose(self, i: usize, wrist: Transform, thumb: Thumb) -> (Vec3, Vec3, f32) {
        let side = if i == 0 { 1. } else { -1. };
        let at = self.frame;
        let base = at.rotation.inverse() * (wrist.transform_point(thumb.base) - at.translation);
        let span = thumb.base.distance(thumb.bend) + thumb.bend.distance(thumb.pad);
        let cycle = if self.solo {
            self.time.rem_euclid(2.47)
        } else {
            (self.time + 1.74 * i as f32).rem_euclid(3.48)
        };
        let swipe = smooth(cycle, 0.13, 0.61) * (1. - smooth(cycle, 0.73, 1.41));
        let lifted = smooth(cycle, 0.64, 0.79) * (1. - smooth(cycle, 1.11, 1.43));
        let (width, depth, up) = match self.item {
            Item::Phone => (0.0385, 0.0072, 0.025),
            Item::Tablet => (0.134, 0.0096, 0.033),
            Item::Meter => (0.049, 0.030, 0.006),
            Item::Cup => {
                // Oppose the fingers across the tapered sleeve. A smaller
                // thumb wraps less of the circumference at the same height.
                let y = 0.014;
                let r = 0.043 + 0.097 * y + PAD;
                let length = base.xz().length();
                let chord = 0.92 * span;
                let cos = (length * length + r * r + (y - base.y).powi(2) - chord * chord)
                    / (2. * r * length.max(0.001));
                let angle = (base.x.atan2(-base.z) + cos.clamp(-1., 1.).acos()).min(-0.055);
                let target = vec3(angle.sin() * r, y, -angle.cos() * r);
                return (
                    at.transform_point(target),
                    at.rotation * vec3(-0.42, 0.57, -1.),
                    self.amount,
                );
            }
        };
        let z = -depth - PAD - 0.0045 * lifted;
        let y = if matches!(self.item, Item::Meter) {
            base.y - 0.014 + up * swipe
        } else {
            (base.y - 0.031 + up * swipe).clamp(-0.061, 0.062)
        };
        let dx = ((span * 0.927).powi(2) - (z - base.z).powi(2) - (y - base.y).powi(2))
            .max(0.)
            .sqrt();
        let x = side * (base.x.abs() - dx).clamp(width - 0.035, width - 0.004);
        let pole = at.rotation * vec3(side * 0.36, 0.11, -1.);
        (at.transform_point(vec3(x, y, z)), pole, self.amount)
    }

    /// Pitch each successive phalanx onto a plane offset by its own
    /// thickness. Preserve the spread across the narrow phone case.
    pub(super) fn support(self, start: Vec3, q: Quat, delta: Vec3, axis: Vec3, skin: f32) -> Quat {
        let p = self.frame.rotation.inverse() * (start + q * delta - self.frame.translation);
        let back = match self.item {
            Item::Phone => {
                let camera = smooth((p.x + 0.0205).abs(), 0.023, 0.008)
                    * smooth((p.y - 0.0555).abs(), 0.026, 0.012);
                0.00625 + camera * 0.004
            }
            Item::Tablet => 0.0088,
            Item::Meter => {
                let lid = smooth(p.x.abs(), 0.044, 0.027) * smooth(p.y.abs(), 0.064, 0.047);
                let vent =
                    smooth(p.x.abs(), 0.030, 0.015) * smooth((p.y - 0.019).abs(), 0.039, 0.024);
                0.023 + 0.004 * lid + 0.0034 * vent
            }
            Item::Cup => return q,
        };
        let out = self.frame.rotation * Vec3::Z;
        let dir = q * delta;
        let height = p.z;
        let slope = out.dot((q * axis).cross(dir));
        if slope.abs() < 0.006 {
            return q;
        }
        let correction = ((back + skin - height) / slope).clamp(-0.62, 0.62);
        q * Quat::from_axis_angle(axis, correction * self.amount)
    }
}
