//! Per-finger skinning shared by the driving, service and street poses.
//! The wrist and two central guides come from the whole-body solve. Each
//! digit then follows its own knuckle arch and the radius of the actual prop.
use super::rig::{self, DIGITS, HANDS, N, placed};
mod props;
use crate::live::{charger, handling::HandlingPose};
use bevy::prelude::*;
pub(super) use props::Held;

pub(super) const PAD: f32 = 0.009;
pub(super) const PRESS: [f32; 2] = [0.192, 0.106];

const WRISTS: [usize; 2] = [15, 23];

#[derive(Clone, Copy)]
struct Thumb {
    // Offsets from the wrist in the translation-only bind pose.
    base: Vec3,
    bend: Vec3,
    pad: Vec3,
}

impl Thumb {
    fn from_bind(bind: &[Vec3; N], i: usize) -> Self {
        let p = HANDS + DIGITS * i;
        let wrist = bind[WRISTS[i]];
        Self {
            base: bind[p] - wrist,
            bend: bind[p + 1] - wrist,
            pad: bind[p + 2] - wrist,
        }
    }

    /// Curl the supporting thumb around the opposite edge to the index
    /// finger. Solve the contact angle from the two radii and available
    /// reach, so a small hand does not have to stretch over a DC barrel.
    fn brace(self, base: Vec3, radius: f32, scale: f32, side: f32) -> (Vec3, Vec3) {
        let r = radius + PAD * scale;
        let span = (self.bend.distance(self.base) + self.pad.distance(self.bend)) * scale * 0.90;
        let z = base.z.clamp(-0.043, -0.031);
        let a = base.xy().length().max(0.001);
        let cosine = (a * a + r * r + (z - base.z).powi(2) - span * span) / (2. * a * r);
        let angle = (side * base.x).atan2(-base.y) + cosine.clamp(-1., 1.).acos();
        let (sin, cos) = angle.sin_cos();
        let tip = vec3(side * r * sin, -r * cos, z);
        let pole = (base + tip).with_z(-0.008).normalize_or(Vec3::NEG_Y);
        (tip, pole)
    }

    fn pose(self, wrist: Transform, target: Option<(Vec3, Vec3, f32)>) -> [Transform; 2] {
        let base = wrist.transform_point(self.base);
        let rest = [
            rig::placed(base, wrist.rotation),
            rig::placed(wrist.transform_point(self.bend), wrist.rotation),
        ];
        let Some((touch, outside, blend)) = target else {
            return rest;
        };
        let proximal = self.bend - self.base;
        let distal = self.pad - self.bend;
        // A small roll at the saddle joint lets a broad palm press a
        // close button without folding the outer thumb back on itself.
        // Preserve the lengths of both phalanges and the pad's contact.
        let span = proximal.length() + distal.length();
        let chord = base - touch;
        let roll = (span * 0.729 - chord.length()).clamp(0., 0.0035);
        let base = base + chord.normalize_or_zero() * roll * blend;
        // The knuckle travels around the *outside* of the handle. Never
        // linearly interpolate it through the rubber as the palm closes.
        let mid = rig::hinge(base, touch, outside, proximal.length(), distal.length());
        let orient = |bone: Vec3, aim: Vec3| {
            if aim.length_squared() < 1e-10 {
                return wrist.rotation;
            }
            let offset = rig::align(wrist.rotation * bone, aim);
            Quat::IDENTITY.slerp(offset, blend) * wrist.rotation
        };
        let first = orient(proximal, mid - base);
        let second = orient(distal, touch - mid);
        [
            rig::placed(base, first),
            rig::placed(base + first * proximal, second),
        ]
    }
}

fn smooth(x: f32, a: f32, b: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Measure the very same thumb pad that is drawn. A technician cannot free
/// another driver's plug, or make progress while reaching towards the lever.
pub(super) fn gap(joints: &[Transform; N], root: Transform, frame: &HandlingPose) -> f32 {
    let i = usize::from(!frame.action.left);
    let pad = joints[HANDS + DIGITS * i + 2].translation;
    let key = frame
        .plug
        .transform_point(charger::release_pad(frame.action.model, frame.latch));
    root.transform_point(pad).distance(key)
}

fn thumb_target(
    thumb: Thumb,
    i: usize,
    wrist: Transform,
    root: Transform,
    frame: &HandlingPose,
) -> Option<(Vec3, Vec3, f32)> {
    let action = &frame.action;
    if action.grip.is_none() || action.reach < 0.55 {
        return None;
    }
    let model = action.model;
    let side = if i == 0 { -1. } else { 1. };
    let (center, outside, amount) = if action.left == (i == 0) {
        let pressure = frame.latch;
        let pad = charger::release_pad(model, pressure);
        let lift = vec3(side * 0.012, -0.012, 0.013) * (1. - pressure);
        (
            frame.plug.transform_point(pad + Vec3::Z * PAD + lift),
            vec3(side * 0.77, 0.24, 0.92),
            action.reach,
        )
    } else {
        let barrel = action.support.filter(|_| action.assist > 0.55)?;
        let joint = root.transform_point(wrist.transform_point(thumb.base));
        let relative = frame.plug.rotation.inverse() * (joint - barrel.translation);
        let (tip, pole) = thumb.brace(relative, charger::barrel_radius(model), root.scale.x, side);
        (
            barrel.translation + frame.plug.rotation * tip,
            pole,
            action.assist,
        )
    };
    let inverse = root.rotation.inverse();
    let goal = (inverse * (center - root.translation)) / root.scale;
    let pole = inverse * frame.plug.rotation * outside;
    Some((goal, pole, smooth(amount, 0.55, 0.985)))
}

/// A cylinder in body space. One hand curls around the narrow handle, the
/// other around the wider nose. They need different amounts of flexion.
#[derive(Clone, Copy)]
pub(super) struct Grip {
    origin: Vec3,
    axis: Vec3,
    radius: f32,
    close: f32,
}

// The wheel rim and the leather grips are both about 35 mm across.
// Keep the knuckle outside the rubber and a little past its crest.
const BAR: f32 = 0.01745;
pub(super) fn driving_point(center: Vec3, forward: Vec3, inward: Vec3) -> Vec3 {
    center - inward * (BAR + 0.0187) + forward * 0.021
}

impl Grip {
    // Recover the same control from the final wrist and knuckle. This also
    // follows the last few frames of steering as the driver dismounts.
    fn steering(wrist: Transform, knuckle: Vec3, hinge: Vec3, amount: f32) -> Self {
        let forward = (knuckle - wrist.translation).normalize_or(Vec3::Z);
        let inward = hinge.cross(forward).normalize_or(Vec3::NEG_Y);
        Self {
            origin: knuckle - driving_point(Vec3::ZERO, forward, inward),
            axis: hinge,
            radius: BAR,
            close: amount,
        }
    }

    fn hook(self, thumb: &mut Thumb, wrist: Transform, width: f32) -> (Vec3, Vec3, f32) {
        // The index passes over the bar. The thumb opposes it underneath,
        // its reach setting the arc around the grip for each hand size.
        let base = wrist.transform_point(thumb.base) - self.origin;
        let radial = base.reject_from_normalized(self.axis);
        let r = self.radius + PAD * width;
        let unit = radial.normalize_or(Vec3::NEG_Y);
        let upper = thumb.base.distance(thumb.bend);
        let lower = thumb.bend.distance(thumb.pad);
        let size = (upper + lower) / 0.0635;
        // The web under the thumb is wider than its tip. Rotate this
        // saddle joint out as the thumb closes around the bar.
        let roll = (0.0072 + (size - 1.) * 0.018 + (width - 1.) * 0.006) * self.close;
        let offset = wrist.rotation.inverse() * unit * roll;
        thumb.base += offset;
        thumb.bend += offset;
        thumb.pad += offset;
        let length = radial.length() + roll;
        // A broad glove puts more material between the proximal
        // phalanx and the bar. Solve the two arcs independently so
        // the thumb cannot turn inside out at a half-circle.
        let elbow = self.radius + 0.0249 * size + (width - 1.0).max(0.) * 0.020;
        let sweep = |a: f32, b: f32| {
            ((a * a + elbow * elbow - b * b) / (2. * a * elbow))
                .clamp(-1., 1.)
                .acos()
        };
        let first = sweep(length, upper);
        let second = sweep(r, lower);
        let out = Quat::from_axis_angle(self.axis, -first) * unit;
        let tip = Quat::from_axis_angle(self.axis, -second) * out * r;
        let pad = self.origin + base.project_onto_normalized(self.axis) + tip;
        (pad, out, self.close)
    }

    fn from_frame(frame: &HandlingPose, root: Transform, hand: usize) -> Option<Self> {
        let a = &frame.action;
        let (frame, r, amount) = if a.left == (hand == 0) {
            (a.grip?, charger::handle_radius(a.model), a.reach)
        } else {
            (a.support?, charger::barrel_radius(a.model), a.assist)
        };
        if amount <= 0.83 {
            return None;
        }
        let local = root.rotation.inverse();
        Some(Self {
            origin: (local * (frame.translation - root.translation)) / root.scale,
            axis: local * (frame.rotation * Vec3::Y),
            radius: r / root.scale.x,
            close: smooth(amount, 0.83, 1.),
        })
    }

    // Choose the forward tangent to the cylinder offset by the thickness of
    // the pad. Project onto the grip plane, preserving the knuckle's splay.
    fn flex(self, start: Vec3, direction: Vec3, hinge: Vec3, skin: f32) -> f32 {
        let axis = if self.axis.dot(hinge) < 0. {
            -self.axis
        } else {
            self.axis
        };
        let radial = (start - self.origin).reject_from_normalized(axis);
        let n = radial.normalize_or_zero();
        let cosine = ((self.radius + skin) / radial.length().max(0.0001)).min(1.);
        let tangent = axis.cross(n) * cosine - n * (1. - cosine * cosine).sqrt();
        let along = direction.reject_from_normalized(axis);
        axis.dot(along.cross(tangent)).atan2(along.dot(tangent))
    }
}

fn bend_axis(b: &[Vec3; N], i: usize) -> Vec3 {
    let inside = if i == 0 { Vec3::NEG_X } else { Vec3::X };
    (b[24 + 2 * i] - b[WRISTS[i]])
        .cross(inside)
        .normalize_or(Vec3::Z)
}

// The free hand touches the flap with the index fingertip. Solve the
// wrist from the actual three links rather than a per-costume offset.
pub(super) fn pointer(b: &[Vec3; N], left: bool) -> Vec3 {
    let i = usize::from(!left);
    let p = HANDS + i * DIGITS + 3;
    let axis = bend_axis(b, i);
    let [curl, tip] = PRESS;
    let at = |angle| Quat::from_axis_angle(axis, angle);
    b[p] - b[WRISTS[i]]
        + at(curl) * (b[p + 1] - b[p])
        + at(curl + tip) * (b[p + 2] - b[p + 1])
        + at(curl + tip * 1.56) * tip_offset(b, p)
}

fn tip_offset(b: &[Vec3; N], base: usize) -> Vec3 {
    // The index pad is 20 mm beyond its last hinge on the 24 mm
    // intermediate phalanx. Their ratio survives fitting each hand.
    (b[base + 2] - b[base + 1]) * (20. / 24.)
}

/// Complete the shared palette after the body, wrist and grip have been
/// blended for this frame. No previous-frame positions or integration.
pub(super) fn articulate(
    j: &mut [Transform; N],
    b: &[Vec3; N],
    root: Transform,
    close: Option<&HandlingPose>,
    item: Option<Held>,
) {
    for (i, w) in WRISTS.into_iter().enumerate() {
        let wrist = j[w];
        let k = 24 + 2 * i;
        let axis = bend_axis(b, i);
        let hinge = wrist.rotation * axis;
        let (item, bar) = match item {
            Some(Held::Device(device)) => (Some(device), None),
            Some(Held::Steering(t)) => (
                None,
                Some(Grip::steering(wrist, j[k].translation, hinge, t)),
            ),
            Some(Held::Handles(pair)) => {
                let mut grip = pair[i];
                if grip.axis.dot(hinge) < 0. {
                    grip.axis = -grip.axis;
                }
                (None, (grip.close > 0.).then_some(grip))
            }
            None => (None, None),
        };
        let panel = item.filter(|h| h.panel(i)).map_or(0., |h| h.amount);
        let held = item.filter(|h| h.in_hand(i));
        let first = HANDS + DIGITS * i;
        // Use the transverse knuckle span for pad thickness. The fit of
        // a glove can be wider even when finger length stays the same.
        let size = b[first + 3].distance(b[first + 12]) / 0.061;
        let mut thumb = Thumb::from_bind(b, i);
        let target = close
            .and_then(|f| thumb_target(thumb, i, wrist, root, f))
            .or_else(|| bar.map(|g| g.hook(&mut thumb, wrist, size)))
            .or_else(|| held.map(|h| h.oppose(i, wrist, thumb)));
        let [base, end] = thumb.pose(wrist, target);
        j[first] = base;
        j[first + 1] = end;
        j[first + 2] = placed(end.transform_point(thumb.pad - thumb.bend), end.rotation);

        let angle = |a: Quat, c: Quat| (a.inverse() * c).to_scaled_axis().dot(axis);
        let a = angle(wrist.rotation, j[k].rotation);
        let c = angle(j[k].rotation, j[k + 1].rotation);
        let relaxed = 1. - smooth(a, 0.25, 0.78);
        let grip = close.and_then(|f| Grip::from_frame(f, root, i)).or(bar);
        let point = close
            .filter(|f| f.action.left != (i == 0))
            .and_then(|f| f.action.hatch)
            .map_or(panel, |(_, t)| smooth(t, 0.4, 1.));
        for finger in 0..4 {
            let p = first + 3 + 3 * finger;
            let mut parent = wrist;
            let mut start = wrist.transform_point(b[p] - b[w]);
            let grip = grip.or_else(|| held.and_then(|h| h.grip(start)));
            // More relaxation on the pinky side. The index extends on
            // its own as the other fingers tuck under the palm.
            let rest = [-0.035, 0.028, 0.091, 0.158][finger] * relaxed;
            let curve = [a + rest, c + rest * 1.4, 0.56 * c + rest * 0.69];
            let press = if finger == 0 {
                [PRESS[0], PRESS[1], 0.56 * PRESS[1]]
            } else {
                [0.52 + rest, 0.87 + rest, 0.43 + rest]
            };
            for link in 0..3 {
                let joint = p + link;
                let delta = if link < 2 {
                    b[joint + 1] - b[joint]
                } else {
                    tip_offset(b, p)
                };
                let mut flex = curve[link].lerp(press[link], point);
                if let Some(g) = grip {
                    let thickness = (match link {
                        0 => [0.0098, 0.0100, 0.0094, 0.0081],
                        1 => [0.0082, 0.0084, 0.0079, 0.0068],
                        _ => [0.0076, 0.0077, 0.0075, 0.0072],
                    })[finger]
                        * size;
                    let tangent = g.flex(
                        start,
                        parent.rotation * delta,
                        parent.rotation * axis,
                        thickness,
                    );
                    // Constrain the correction at each hinge independently.
                    let limit = if held.is_some() || bar.is_some() {
                        0.91
                    } else {
                        0.52
                    };
                    let goal = tangent
                        .clamp(flex - limit, flex + limit)
                        .clamp(0., [1.68, 1.94, 1.27][link]);
                    flex = flex.lerp(goal, g.close);
                }
                let mut q = parent.rotation * Quat::from_axis_angle(axis, flex);
                if let Some(item) = held {
                    // The first knuckles arch away from the back. The
                    // last joint bends so the soft pad can take the load.
                    let arch = [0.0067, 0.0048, 0.0059, 0.0071][finger];
                    let pad = ([0.0098, 0.0084, 0.0076][link] * [1., 1.03, 0.984, 0.90][finger]
                        + arch * [1., 0.73, 0.0][link])
                        * size;
                    // The distal pad is centred 6–8 mm before the nail
                    // edge. Lay that patch, not the nail, on the case.
                    let touch = if link == 2 { delta * 0.64 } else { delta };
                    q = item.support(start, q, touch, axis, pad);
                }
                parent = placed(start, q);
                j[joint] = parent;
                start += q * delta;
            }
        }
    }
}

#[cfg(test)]
pub(super) fn check_press(
    look: u8,
    bind: &[Vec3; N],
    pose: &rig::Pose,
    root: Transform,
    frame: &HandlingPose,
) {
    let mut joints = pose.joints;
    articulate(&mut joints, bind, root, Some(frame), None);
    let i = usize::from(!frame.action.left);
    let k = HANDS + DIGITS * i;
    let a = joints[k].translation;
    let b = joints[k + 1].translation;
    let tip = joints[k + 2].translation;
    let bend = (b - a).angle_between(tip - b);
    let target = frame
        .plug
        .transform_point(charger::release_pad(frame.action.model, frame.latch));
    let gap = root.transform_point(tip).distance(target);
    assert!(bend < 1.65, "folded thumb on {look} hand {i}, {bend}");
    if frame.latch > 0.999 {
        assert!(
            (gap - 0.009).abs() < 0.00015,
            "missed rocker {look} {i}: {gap}"
        );
    } else if frame.latch < 0.001 {
        assert!(gap > 0.024 && gap < 0.033, "thumb did not let go: {gap}");
    }
    assert!(joints.iter().all(Transform::is_finite));
    let other = 1 - i;
    let support = Thumb::from_bind(bind, other);
    let k = HANDS + DIGITS * other;
    if let Some(barrel) = frame.action.support {
        let digit = joints[k + 1];
        let tip = root.transform_point(digit.transform_point(support.pad - support.bend));
        let p = frame.plug.rotation.inverse() * (tip - barrel.translation);
        let gap = p.xy().length() - charger::barrel_radius(frame.action.model);
        assert!(
            (gap - 0.009 * root.scale.x).abs() < 0.0001,
            "support thumb {look} gap {gap}"
        );
        assert!((-0.0431..=-0.0309).contains(&p.z));
    } else {
        let wrist = pose.joints[WRISTS[other]];
        assert!(
            wrist
                .transform_point(support.bend)
                .distance(joints[k + 1].translation)
                < 1e-5
        );
    }
}
