//! Ground contacts for curved approaches and the lateral step away from a
//! connected lead. Reconstruct footprints from the path, so seeking backward
//! through a visit has the same placement as continuous playback.
use super::*;

pub(super) struct Footfall {
    frame: Transform,
    weight: f32,
    offset: f32,
    load: f32,
}

/// Resolve each foot against the route at *its* contact time. The first
/// supporting foot stays at the door while the other takes the first step.
pub(super) fn footfalls(
    metres: f32,
    stride: f32,
    at: impl Fn(f32) -> Option<(Transform, f32, f32)>,
) -> Option<[Footfall; 2]> {
    let step = |center: f32| {
        let age = (metres / stride - center + 0.5).rem_euclid(1.) - 0.5;
        let mid = metres - stride * age;
        let (frame, weight, distance) = at(if mid < 0.04 { 0. } else { mid })?;
        Some(Footfall {
            frame,
            weight,
            offset: metres - distance,
            load: 1. - ease(age.abs(), 0.228, 0.418),
        })
    };
    Some([step(0.51)?, step(0.012)?])
}

impl Body<'_> {
    pub(super) fn plant(
        &mut self,
        root: Transform,
        rest: [Transform; 2],
        steps: [Footfall; 2],
        walk: f32,
    ) {
        let shoes = std::array::from_fn(|index| {
            let sole = self.sole([LEFT, RIGHT][index]);
            let step = &steps[index];
            let yaw = root.rotation.inverse() * step.frame.rotation;
            // Remove the authored backwards motion at the planted frame.
            // Leave roll and vertical lift to the heel and toe joints.
            let offset = (sole.translation - rest[index].translation) / walk.max(0.05);
            let flat = rest[index].translation + (offset + Vec3::Z * step.offset) * step.weight;
            let target = local(root, step.frame.transform_point(flat));
            let correction = (target - sole.translation)
                .with_y(0.)
                .clamp_length_max(0.256);
            let release = if step.weight == 0. {
                1.
            } else {
                ease(walk, 0., 0.91)
            };
            // Release into a pivot if the turn at the door would pull the
            // ankle through the supporting leg. At full load, the heading
            // follows the planted shoe even when the shoulders turn away.
            let pivot = 1. - ease(yaw.angle_between(Quat::IDENTITY), 0.76, 1.42);
            blend(
                sole,
                placed(sole.translation + correction, yaw * sole.rotation),
                step.load * release * pivot,
            )
        });
        self.support(shoes, true, 0.);
    }

    /// The pelvis takes a smooth incline onto the island. The feet instead
    /// meet the physical step, even while one is still on the pavement.
    pub(super) fn curb(&mut self, root: Transform, look: u8, ground: impl Fn(Vec3) -> f32) {
        let patches = rig::treads(look, &self.j).map(|p| p.map(|q| root.transform_point(q)));
        let bottom = patches.map(|p| p.iter().map(|q| q.y).fold(f32::INFINITY, f32::min));
        let low = bottom[0].min(bottom[1]);
        let shoes = std::array::from_fn(|index| {
            let mut sole = self.sole([LEFT, RIGHT][index]);
            let rise = bottom[index] - low;
            let swing = ease(rise, 0.005, 0.038);
            let required = patches[index]
                .iter()
                .map(|&p| {
                    let floor = ground(p);
                    // In swing, lift ahead of a riser and clear it with the
                    // trailing heel. On contact use only the real outsole.
                    let mut step = floor;
                    if swing > 0. {
                        let travel = root.rotation * Vec3::Z;
                        for (d, w) in [(0.034, 0.76), (0.073, 0.42), (0.119, 0.17)] {
                            let near = ground(p + travel * d).max(ground(p - travel * d));
                            step = step.max(floor.lerp(near, w * swing));
                        }
                    }
                    step - (p.y - bottom[index])
                })
                .fold(f32::NEG_INFINITY, f32::max);
            // Blending with a stationary shoe can introduce a millimetre
            // of vertical drift even if both key poses touch the ground.
            sole.translation.y += (required - low) / root.scale.y;
            sole
        });
        self.support(shoes, true, 0.);
    }

    /// Return the pelvis to within leg reach before solving both knees.
    /// Keep the original heel-to-toe roll and femoral twist on an authored walk.
    pub(super) fn support(&mut self, shoes: [Transform; 2], walking: bool, spread: f32) {
        let mut lower: f32 = 0.;
        for (side, sole) in [LEFT, RIGHT].into_iter().zip(shoes) {
            let i = side.leg;
            let d = self.j[i].translation - sole.translation - Vec3::Y * self.b[i + 2].y;
            let length = self.b[i].distance(self.b[i + 1]) + self.b[i + 1].distance(self.b[i + 2]);
            let y = (length * length - d.xz().length_squared()).max(0.).sqrt();
            lower = lower.max(d.y - y);
        }
        if lower > 0. {
            self.lean(Vec3::NEG_Y * lower.min(0.142), Quat::IDENTITY);
        }
        for (side, sole) in [LEFT, RIGHT].into_iter().zip(shoes) {
            let i = side.leg;
            let [thigh, shin, ankle, toe] =
                [self.j[i], self.j[i + 1], self.j[i + 2], self.j[i + 3]];
            let pole = vec3(side.s * (0.115 + spread), 0., 1.);
            self.leg(side, sole, pole);
            if walking {
                for (bone, before) in [(i, thigh), (i + 1, shin)] {
                    let segment = self.b[bone + 1] - self.b[bone];
                    let now = self.j[bone + 1].translation - self.j[bone].translation;
                    self.j[bone].rotation = align(before.rotation * segment, now) * before.rotation;
                }
                let roll = sole.rotation * ankle.rotation.inverse();
                self.j[i + 3] = placed(
                    self.j[i + 2].translation + roll * (toe.translation - ankle.translation),
                    roll * toe.rotation,
                );
            }
        }
    }

    /// A stance foot belongs to the heading and point on the curve at the
    /// *middle* of that step, not the current heading of the pelvis.
    pub(super) fn turn(
        &mut self,
        root: Transform,
        neighbors: [Transform; 2],
        phase: f32,
        stride: f32,
        weight: f32,
    ) {
        let [back, front] = neighbors;
        let shoes = [LEFT, RIGHT].map(|side| {
            let sole = self.sole(side);
            // The right foot is flat across the clip seam, left at halfway.
            let center = if side.s > 0. { 0.51 } else { 0.012 };
            let age = (phase - center + 0.5).rem_euclid(1.) - 0.5;
            let load = (1. - ease(age.abs(), 0.228, 0.418)) * weight;
            let distance = (-age * stride * root.scale.x).clamp(-0.36, 0.36);
            let u = distance.abs() / 0.36;
            let frame = if distance < 0. { back } else { front };
            // Hermite interpolation uses the two path tangents. On straight
            // pavement this cancels the travel already in the authored clip.
            let tangent = Vec3::Z * (0.36 * distance.signum());
            let start = root.rotation * tangent;
            let end = frame.rotation * tangent;
            let p = root.translation.lerp(frame.translation, ease(u, 0., 1.))
                + (start * (1. - u) - end * u) * (u * (1. - u));
            let turn = root.rotation.inverse() * frame.rotation;
            let fraction = u.min(0.91 / turn.angle_between(Quat::IDENTITY).max(0.01));
            let yaw = Quat::IDENTITY.slerp(turn, fraction);
            let reference =
                local(root, p) + yaw * (sole.translation - Vec3::Z * (distance / root.scale.x));
            let shift = (reference - sole.translation).clamp_length_max(0.243);
            blend(
                sole,
                placed(sole.translation + shift, yaw * sole.rotation),
                load,
            )
        });
        self.support(shoes, true, 0.);
    }

    // Face the gunwale with the weight on the forward foot and the rear
    // foot turned out. Leave the full space between the knees for the
    // handle and strain relief, including as the launch drops into a trough.
    fn brace_shoe(&self, side: Side) -> Transform {
        let (width, rake, turn) = if side.s > 0. {
            (0.191, -0.025, 0.248)
        } else {
            (-0.262, -0.095, -0.378)
        };
        placed(vec3(width, 0., rake), Quat::from_rotation_y(turn))
    }

    /// The pier stays level even though the cable, hatch and hands follow
    /// the waves. Use the measured tread of each shoe, not its ankle pivot.
    pub(super) fn pier(
        &mut self,
        root: Transform,
        look: u8,
        action: Action,
        pier: Transform,
    ) -> f32 {
        let along = |t: Transform| local(pier, t.translation).z;
        let walk = action.walk;
        let mut brace = 0.;
        if action.shuffle.is_some() {
            brace = action.reach;
        } else if action.grip.is_some() && along(root) > -0.5 && walk < 1. {
            // At this end of the loading walk the path's seaward sample
            // is the stationary port frame, including on the return trip.
            let stop = action
                .neighbors
                .map_or(root, |[a, b]| if along(a) > along(b) { a } else { b });
            brace = 1. - ease(walk, 0.06, 0.92);
            let shoes = [LEFT, RIGHT].map(|side| {
                let weight = if side.s > 0. {
                    1. - ease(walk, 0., 0.67)
                } else {
                    brace
                };
                let foot = relative(root, stop.mul_transform(self.brace_shoe(side)));
                let mut sole = blend(self.sole(side), foot, weight);
                sole.translation.y += 0.14 * weight * (1. - weight);
                sole
            });
            self.support(shoes, false, 0.);
        }

        let patches = rig::treads(look, &self.j);
        let across = root.rotation.inverse() * (pier.rotation * Vec3::X);
        let mut correction = false;
        let shoes = std::array::from_fn(|index| {
            let mut sole = self.sole([LEFT, RIGHT][index]);
            let mut offset = 0.0_f32;
            for p in patches[index] {
                let q = local(pier, root.transform_point(p));
                // At the junction a foot may span the full-width quay
                // and the narrower finger. Plant before reaching water.
                let on_finger = ease(q.z, -2.19, -2.0);
                offset = offset.max((1.302 - q.x) * on_finger);
            }
            correction |= offset > 0.;
            sole.translation += across * offset / root.scale.x;
            sole
        });
        if correction {
            self.support(shoes, walk > 0., 0.);
        }
        brace
    }

    /// Move the outside foot first, transfer weight and bring the other
    /// shoe alongside. Only the active shoe leaves the ground.
    pub(super) fn shuffle(
        &mut self,
        root: Transform,
        from: Transform,
        to: Transform,
        t: f32,
        pier: bool,
    ) {
        let left_first = local(from, to.translation).x > 0.;
        let shoes = [LEFT, RIGHT].map(|side| {
            let s = if (side.s > 0.) == left_first {
                ease(t, 0., 0.495)
            } else {
                ease(t, 0.505, 1.)
            };
            let sole = self.sole(side);
            let a = from.mul_transform(if pier { self.brace_shoe(side) } else { sole });
            let b = to.mul_transform(sole);
            let step = 4. * s * (1. - s);
            let mut contact = blend(a, b, s);
            contact.translation.y += step * 0.087;
            contact.rotation *= Quat::from_rotation_x(step * (0.146 - 0.23 * s));
            relative(root, contact)
        });
        let transfer = (t * TAU).sin() * if left_first { 1. } else { -1. };
        self.lean(
            vec3(-0.026 * transfer, 0., 0.),
            Quat::from_rotation_z(0.058 * transfer),
        );
        self.support(shoes, false, 0.);
    }
}
