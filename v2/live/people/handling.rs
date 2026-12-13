//! Body-space choreography for a charging visit. Travel, connector motion
//! and doors are sampled from the same timeline, so the grip stays attached
//! through a pause, time step or reversal.
use super::super::charger;
use super::{
    rig::{self, N, Pose, Skin, align, blend, hinge, palm_frame, placed},
    *,
};

mod boarding;
pub(super) mod grinder;
mod stance;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::skin;
mod waiting;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::live) mod work_order;
pub(super) use boarding::board;
pub(crate) use boarding::door_open;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Signal {
    pub target: Vec3,
    pub amount: f32,
    pub wave: f32,
    pub beat: f32,
    pub urgent: bool,
    /// Keep the same arm raised throughout a turn.
    pub left: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Action {
    /// Unscaled distance travelled on foot and the current stride blend.
    pub metres: f32,
    pub walk: f32,
    /// Path frames 0.36 m behind and ahead, ordered by walking direction.
    pub neighbors: Option<[Transform; 2]>,
    /// A sideways step while still facing the car, from/to and fraction.
    pub shuffle: Option<(Transform, Transform, f32)>,
    /// Fixed berth datum, independent of the boat's instantaneous roll.
    pub pier: Option<Transform>,
    /// World-space hand frames on the actual connector.
    pub grip: Option<Transform>,
    pub support: Option<Transform>,
    /// World-space charging flap and touch weight for the free hand.
    pub hatch: Option<(Vec3, f32)>,
    pub model: usize,
    pub left: bool,
    pub reach: f32,
    pub assist: f32,
    /// Shift weight into a stiff socket (negative) or back on release.
    pub effort: f32,
    pub gaze: Option<Vec3>,
    pub signal: Option<Signal>,
    /// Blend to the customer's phone, folded arms or resting pose.
    pub wait: f32,
}

pub(super) fn leave_controls(t: f32) -> f32 {
    ease(t, 0., 0.067)
}

fn ease(t: f32, start: f32, stop: f32) -> f32 {
    let u = ((t - start) / (stop - start)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

fn local(root: Transform, p: Vec3) -> Vec3 {
    (root.rotation.inverse() * (p - root.translation)) / root.scale
}

fn relative(root: Transform, contact: Transform) -> Transform {
    placed(
        local(root, contact.translation),
        root.rotation.inverse() * contact.rotation,
    )
}

// The customer faces +Z. Anatomical left is +X, including on the mirrored
// side of the car. Indices are the first joints of the corresponding chains.
#[derive(Clone, Copy)]
struct Side {
    s: f32,
    leg: usize,
    arm: usize,
    knuckle: usize,
}

const LEFT: Side = Side {
    s: 1.,
    leg: 1,
    arm: 13,
    knuckle: 24,
};
const RIGHT: Side = Side {
    s: -1.,
    leg: 5,
    arm: 21,
    knuckle: 26,
};

struct Body<'a> {
    b: &'a [Vec3; N],
    j: [Transform; N],
}

#[derive(Clone, Copy)]
struct Hand {
    wrist: Transform,
    curl: f32,
    tip: f32,
}

impl Body<'_> {
    fn new(skin: &Skin) -> Body<'_> {
        Body {
            b: &skin.bind,
            j: skin.bind.map(Transform::from_translation),
        }
    }

    fn pose(self) -> Pose {
        Pose {
            joints: self.j,
            prop: Transform::IDENTITY,
        }
    }

    fn sole(&self, side: Side) -> Transform {
        let i = side.leg + 2;
        let foot = self.j[i];
        placed(foot.translation - Vec3::Y * self.b[i].y, foot.rotation)
    }

    /// Move a shoe by its sole. Toe articulation follows the ankle through
    /// the arc. On a planted foot the sole is fixed, even under hip rotation.
    fn leg(&mut self, side: Side, sole: Transform, pole: Vec3) {
        let i = side.leg;
        let hip = self.j[i].translation;
        let thigh = self.b[i + 1] - self.b[i];
        let shin = self.b[i + 2] - self.b[i + 1];
        let ankle = sole.translation + Vec3::Y * self.b[i + 2].y;
        let knee = hinge(hip, ankle, pole, thigh.length(), shin.length());
        self.j[i] = placed(hip, align(thigh, knee - hip));
        self.j[i + 1] = placed(knee, align(shin, ankle - knee));
        self.j[i + 2] = placed(ankle, sole.rotation);
        self.j[i + 3] = placed(
            ankle + sole.rotation * (self.b[i + 3] - self.b[i + 2]),
            sole.rotation,
        );
    }

    fn palm(&self, side: Side, direction: Vec3, inside: Vec3) -> Quat {
        let rest = self.b[side.knuckle] - self.b[side.arm + 2];
        palm_frame(direction, inside) * palm_frame(rest, -side.s * Vec3::X).inverse()
    }

    /// The wrist is solved back from the knuckles. Position the first
    /// phalanx tangent to the handle and close the tip around its far face.
    /// Both radii and each model's finger lengths enter the construction.
    fn around(&self, side: Side, slot: Transform, support: bool, radius: f32) -> Hand {
        let (along, inside) = if support {
            // Palm under the barrel. Thumb along the plug towards the nose.
            (slot.rotation * (side.s * Vec3::X), slot.rotation * Vec3::Z)
        } else {
            (slot.rotation * Vec3::Z, slot.rotation * (-side.s * Vec3::X))
        };
        // Roll the web of the thumb clear of the cylinder. This leaves
        // room for the moving tip to reach the back of the paddle.
        let roll = Quat::from_axis_angle(along, -side.s * 0.133);
        let orientation = roll * self.palm(side, along, inside);
        let k = side.knuckle;
        let base = self.b[k] - self.b[side.arm + 2];
        let finger = orientation * (self.b[k + 1] - self.b[k]);
        let pad = radius + 0.0105;
        // Include the thenar pad and the outside edge of the palm. The
        // shorter little finger starts almost 12 mm behind the guide.
        let palm = radius + 0.0187;
        let angle = 2. * (finger.length() * 0.5 / pad).atan();
        let inward = roll * inside;
        let curl = angle - finger.dot(inward).atan2(finger.dot(along));
        let curled = Quat::from_axis_angle(along.cross(inward).normalize(), curl) * finger;
        let tangent = curled.dot(inside).atan2(curled.dot(along));
        let advance = (pad - palm * tangent.cos()) / tangent.sin();
        let point = slot.translation - inside * palm + along * advance;
        Hand {
            wrist: placed(point - orientation * base, orientation),
            curl,
            tip: angle * 0.66,
        }
    }

    fn press(&self, side: Side, target: Vec3) -> Hand {
        // Aim the index pad at the moving flap, independently of the
        // angle of the connector held in the other hand.
        let aim = vec3(-0.16 * side.s, 0.82, 0.54).normalize();
        let orientation = self.palm(side, aim, Vec3::Z);
        let offset = orientation * hands::pointer(self.b, side.s > 0.);
        let [curl, tip] = hands::PRESS;
        Hand {
            wrist: placed(target - offset, orientation),
            curl,
            tip,
        }
    }

    /// Keep each hand attached to its wrist, through reach, grip and
    /// release. Distribute pronation up the forearm around its long axis.
    fn arm(&mut self, side: Side, hand: Hand, amount: f32) {
        if amount <= 0. {
            return;
        }
        let i = side.arm;
        let k = side.knuckle;
        let original = [self.j[i + 2], self.j[k], self.j[k + 1]];
        let shoulder = self.j[i].translation;
        let wrist = blend(original[0], hand.wrist, amount);
        let upper = self.b[i + 1] - self.b[i];
        let lower = self.b[i + 2] - self.b[i + 1];
        let pole = vec3(0.57 * side.s, -0.83, -0.79);
        let elbow = hinge(
            shoulder,
            wrist.translation,
            pole,
            upper.length(),
            lower.length(),
        );
        let forearm = wrist.translation - elbow;
        let roll = align(wrist.rotation * lower, forearm) * wrist.rotation;
        let twist = align(lower, forearm).slerp(roll, 0.50);
        let follow = ease(amount, 0., 0.4);
        self.j[i] = blend(
            self.j[i],
            placed(shoulder, align(upper, elbow - shoulder)),
            follow,
        );
        self.j[i + 1] = blend(self.j[i + 1], placed(elbow, twist), follow);
        self.j[i + 2] = wrist;
        let axis = (self.b[k] - self.b[i + 2])
            .cross(Vec3::X * (-side.s))
            .normalize();
        // Interpolate finger angles in their parent's frame. A straight
        // world-space blend detaches the fingers on large wrist rotations.
        let curl = |a: Transform, b: Transform, angle: f32| {
            let old = a.rotation.inverse() * b.rotation;
            old.slerp(Quat::from_axis_angle(axis, angle), amount)
        };
        let first = placed(
            wrist.transform_point(self.b[k] - self.b[i + 2]),
            wrist.rotation * curl(original[0], original[1], hand.curl),
        );
        self.j[k] = first;
        self.j[k + 1] = placed(
            first.transform_point(self.b[k + 1] - self.b[k]),
            first.rotation * curl(original[1], original[2], hand.tip),
        );
    }

    fn relax(&mut self, side: Side) {
        let origin = self.j[side.arm].translation;
        let upper = self.b[side.arm + 1] - self.b[side.arm];
        let lower = self.b[side.arm + 2] - self.b[side.arm + 1];
        let dir = vec3(0.125 * side.s, -1., 0.075).normalize();
        let hand = Hand {
            wrist: placed(
                origin + dir * (upper.length() + lower.length()) * 0.968,
                self.palm(side, dir, -side.s * Vec3::X),
            ),
            curl: 0.19,
            tip: 0.21,
        };
        self.arm(side, hand, 1.);
    }

    fn ready_hand(&mut self, side: Side, weight: f32, brace: f32) {
        // Let the free hand hover in front of the hip while transitioning
        // between the barrel and the lid. A relaxed arm fixed to the bent
        // torso would instead sweep behind the customer at low inlets.
        let shoulder = self.j[side.arm].translation;
        let sideward = side.s * Vec3::X;
        let mut hand = Hand {
            wrist: placed(
                shoulder + vec3(0.024 * side.s, -0.31, (0.296 - shoulder.z).min(0.143)),
                self.palm(side, vec3(-0.34 * side.s, -0.22, 1.), -sideward),
            ),
            curl: 0.27,
            tip: 0.18,
        };
        if brace > 0. {
            // A crouching rider has a spare hand on the light AC plug.
            // Rest that palm on the bent knee until it is needed for the
            // hatch. Derive the wrist from the knuckles as for the grip.
            let knee = self.j[side.leg + 1].translation;
            let flat = self.palm(side, vec3(-0.18 * side.s, -0.24, 1.), Vec3::NEG_Y);
            let palm = knee + vec3(-0.012 * side.s, 0.086, 0.019);
            let wrist = palm - flat * (self.b[side.knuckle] - self.b[side.arm + 2]);
            self.shoulder(side, wrist, brace * weight);
            let i = side.arm;
            let length = self.b[i].distance(self.b[i + 1]) + self.b[i + 1].distance(self.b[i + 2]);
            let reach = wrist.distance(self.j[i].translation) / length;
            let settle = brace * (1. - ease(reach, 1.005, 1.09));
            let shoulder = self.j[i].translation;
            let wrist = shoulder + (wrist - shoulder).clamp_length_max(length * 0.996);
            hand.wrist = blend(hand.wrist, placed(wrist, flat), settle);
            hand.curl -= settle * 0.12;
            hand.tip -= settle * 0.09;
        }
        self.arm(side, hand, weight);
    }

    fn shoulder(&mut self, side: Side, wrist: Vec3, amount: f32) {
        let i = side.arm;
        let length = self.b[i].distance(self.b[i + 1]) + self.b[i + 1].distance(self.b[i + 2]);
        let d = wrist - self.j[i].translation;
        let shrug = (d - d.clamp_length_max(length * 0.975)).clamp_length_max(0.067) * amount;
        let collar = self.j[i].translation - self.j[i - 1].translation;
        self.j[i].translation += shrug;
        self.j[i - 1].rotation = align(collar, collar + shrug) * self.j[i - 1].rotation;
    }

    fn stand(&mut self) {
        let drop = Vec3::Y * 0.008;
        for joint in &mut self.j {
            joint.translation -= drop;
        }
        for side in [LEFT, RIGHT] {
            let i = side.leg + 2;
            let sole = placed(
                self.b[i] * vec3(1., 0., 1.) + vec3(-0.024 * side.s, 0., 0.066 * side.s),
                Quat::from_rotation_y(0.051 * side.s),
            );
            self.leg(side, sole, vec3(side.s * 0.055, 0., 1.));
            self.relax(side);
        }
    }

    fn gaze(&mut self, target: Vec3, amount: f32) {
        let head = self.j[17].translation;
        let vector = target - head;
        // Keep the gaze in front when an attention target passes behind
        // the shoulders partway through the turn out of a vehicle.
        let yaw = vector.x.atan2(vector.z.max(0.06)).clamp(-1.02, 1.02);
        let pitch = (-vector.y).atan2(vector.xz().length()).clamp(-0.55, 1.03);
        self.turn_head(yaw, pitch, amount);
    }

    fn turn_head(&mut self, yaw: f32, pitch: f32, amount: f32) {
        let head = self.j[17].translation;
        let desired = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
        let gaze = self.j[17].rotation.slerp(desired, amount);
        self.j[16].rotation = self.j[16].rotation.slerp(gaze, 0.48 * amount);
        for k in 17..20 {
            self.j[k] = placed(head + gaze * (self.b[k] - self.b[17]), gaze);
        }
    }

    /// Address a real person in the aisle. Turn the ribcage and eyes before
    /// raising an open palm, keeping both feet where the walk put them.
    fn signal(&mut self, root: Transform, cue: Signal) {
        let direction = local(root, cue.target);
        // The hand stays the same, even when rounding the cabinet puts
        // the operator on the opposite side of the customer's stride.
        // Relax the pose in the blind spot instead of spinning the head.
        let facing = direction.xz().normalize_or_zero();
        let amount = cue.amount * ease(facing.y, -0.92, -0.30);
        let side = if cue.left { LEFT } else { RIGHT };
        let yaw = direction.x.atan2(direction.z).clamp(-1.8, 1.8);
        let sweep = (cue.beat * 11.).sin();
        let wave = amount * cue.wave;
        self.lean(
            Vec3::ZERO,
            Quat::from_rotation_y(yaw * 0.43 * amount)
                * Quat::from_rotation_z(-side.s * 0.045 * wave),
        );
        let nod = if cue.urgent {
            0.
        } else {
            0.19 * ease(cue.beat, 0.26, 0.55) * (1. - ease(cue.beat, 0.55, 0.91))
        };
        let to_face = direction - self.j[17].translation;
        let pitch = (-to_face.y).atan2(to_face.xz().length()).clamp(-0.36, 0.42);
        self.turn_head(yaw, pitch + nod, amount);
        if wave <= 0. {
            return;
        }
        let turn = Quat::from_rotation_y(yaw * 0.64);
        let shoulder = self.j[side.arm].translation;
        let height = if cue.urgent { 0.32 } else { 0.12 };
        let wrist = shoulder
            + turn
                * vec3(
                    side.s * (0.16 + 0.056 * sweep),
                    height + 0.023 * (cue.beat * 7.).sin(),
                    0.27,
                );
        let palm = self.palm(side, turn * vec3(0.33 * sweep, 1., 0.063), turn * Vec3::Z);
        self.arm(
            side,
            Hand {
                wrist: placed(wrist, palm),
                curl: 0.105,
                tip: 0.065,
            },
            wave,
        );
    }

    fn lean(&mut self, drop: Vec3, turn: Quat) {
        let hip = self.j[0].translation;
        for joint in &mut self.j[9..] {
            joint.translation = hip + drop + turn * (joint.translation - hip);
            joint.rotation = turn * joint.rotation;
        }
        for i in [0, 1, 5] {
            self.j[i].translation += drop;
        }
    }

    /// Bend at hips and knees rather than stretching arms down to a scooter
    /// inlet. Recheck both reaches against the lengths of this skin.
    fn reach(
        &mut self,
        hands: &[(Side, Hand, f32)],
        target: Vec3,
        power: f32,
        walk: f32,
        effort: f32,
        brace: f32,
    ) {
        let shoes = [LEFT, RIGHT].map(|side| self.sole(side));
        let difference = (self.j[13].translation.y - target.y - 0.26).max(0.);
        let bend = (0.065 + 0.99 * difference).min(0.79) * power * (1. - 0.48 * walk);
        let squat = (0.71 * difference).min(0.56) * power * (1. - 0.82 * walk);
        let bend = bend - 0.084 * effort;
        let turn = Quat::from_rotation_y((target.x * 0.61).clamp(-0.28, 0.28) * power)
            * Quat::from_rotation_x(bend);
        self.lean(
            vec3(
                0.,
                -squat - 0.013 * effort.abs(),
                -0.19 * squat - 0.026 * effort,
            ),
            turn,
        );
        // Allow protraction of the shoulders on extension. Translate the
        // body only as far as is needed by the more extended of the arms.
        let mut shift = Vec3::ZERO;
        for &(side, hand, amount) in hands {
            let i = side.arm;
            let length = self.b[i].distance(self.b[i + 1]) + self.b[i + 1].distance(self.b[i + 2]);
            let d = hand.wrist.translation - self.j[i].translation - shift;
            // Maintain elbow flexion between 25 and 140 degrees.
            let radius = d.length().clamp(0.34 * length, 0.975 * length);
            shift += (d - d.normalize_or(Vec3::Z) * radius) * amount;
        }
        shift = shift.clamp(vec3(-0.13, -0.16, -0.12), vec3(0.13, 0.048, 0.22));
        let spine = self.j[11].translation - self.j[0].translation;
        let flex = align(spine, spine + shift * 0.55);
        self.lean(shift - (flex * spine - spine), flex);
        // Make room for the wrist and cable between the knees on low
        // charging sockets without changing either planted footprint.
        let spread = (1. - ease(target.y, 0.49, 0.93)) * power * (1. - walk) * 0.87;
        self.support(shoes, walk > 0., spread.max(1.435 * brace));
        for &(side, hand, amount) in hands {
            self.shoulder(side, hand.wrist.translation, amount);
        }
    }
}

#[cfg(test)]
fn attend(skin: &Skin, look: u8, root: Transform, motion: &Motion, action: Action) -> Pose {
    visit(
        skin,
        look,
        root,
        motion,
        action,
        |_| None,
        |_| root.translation.y,
    )
}

pub(super) fn visit(
    skin: &Skin,
    look: u8,
    root: Transform,
    motion: &Motion,
    action: Action,
    at: impl Fn(f32) -> Option<(Transform, f32, f32)>,
    ground: impl Fn(Vec3) -> f32,
) -> Pose {
    let wait = action.wait.clamp(0., 1.);
    let mut body = Body::new(skin);
    body.stand();
    let walk = action.walk.clamp(0., 1.);
    if let Some((start, end, t)) = action.shuffle {
        body.shuffle(root, start, end, t, action.pier.is_some());
    } else if walk > 0. {
        let rest = [LEFT, RIGHT].map(|s| body.sole(s));
        let gait = rig::pedestrian(look, skin, action.metres);
        for (j, step) in body.j.iter_mut().zip(gait) {
            *j = blend(*j, step, walk);
        }
        let stride = rig::sidewalk_clip(look).0;
        if let Some(steps) = stance::footfalls(action.metres, stride, at) {
            body.plant(root, rest, steps, walk);
        } else if let Some(neighbors) = action.neighbors {
            body.turn(root, neighbors, action.metres / stride, stride, walk);
        }
        body.curb(root, look, ground);
    }
    let pier_brace = action
        .pier
        .map_or(0., |pier| body.pier(root, look, action, pier));
    let power = action.reach.clamp(0., 1.);
    if let Some(handle) = action.grip.filter(|_| power > 0.) {
        let frame = relative(root, handle);
        let (primary, other) = if action.left {
            (LEFT, RIGHT)
        } else {
            (RIGHT, LEFT)
        };
        // A smaller hand grips a little higher, placing its thumb next to
        // the paddle. Slide along the cylinder without changing its radius.
        let index = rig::HANDS + usize::from(!action.left) * rig::DIGITS + 3;
        let breadth = body.b[index].distance(body.b[index + 9]) * root.scale.x;
        let slide = ((0.059 - breadth) * 0.78).clamp(-0.007, 0.008) / root.scale.x;
        let slot = frame.with_translation(frame.translation + frame.rotation * Vec3::Y * slide);
        let grip = body.around(
            primary,
            slot,
            false,
            charger::handle_radius(action.model) / root.scale.x,
        );
        let mut hands = [(primary, grip, power), (other, grip, 0.)];
        if let Some(brace) = action.support {
            let brace = body.around(
                other,
                relative(root, brace),
                true,
                charger::barrel_radius(action.model) / root.scale.x,
            );
            hands[1] = (other, brace, action.assist.clamp(0., 1.));
        }
        let mut focus = frame.translation;
        if let Some((point, amount)) = action.hatch
            && amount > 0.
            && action.assist <= 0.
        {
            let touch = local(root, point);
            let w = amount.min(1.);
            hands[1] = (other, body.press(other, touch), w);
            focus = focus.lerp(touch, w * 0.4);
        }
        let brace = if action.model == 1 {
            1. - ease(frame.translation.y, 0.81, 0.99)
        } else {
            0.
        };
        // On a motorcycle the grip sits well above the resting palm. Bend
        // for both targets before solving the elbows, keeping the main
        // hand on the real grip as the other settles onto the thigh.
        let weight = (1. - walk) * (1. - hands[1].2);
        focus.y -= (focus.y - 0.535).max(0.) * brace * weight;
        body.reach(&hands, focus, power, walk, action.effort, pier_brace);
        if hands[1].2 < 1. {
            body.ready_hand(other, power * weight, brace);
        }
        for (side, mut goal, amount) in hands {
            // Arc the wrist away from the casing, opening fingers during
            // approach. Close them only over the last quarter of travel.
            let raised = 4. * amount * (1. - amount);
            goal.wrist.translation += vec3(side.s * 0.078, 0.08, -0.042) * raised;
            let close = ease(amount, 0.71, 1.);
            goal.curl *= close;
            goal.tip *= close;
            body.arm(side, goal, amount);
        }
    }
    if let Some(gaze) = action.gaze.or_else(|| action.grip.map(|h| h.translation)) {
        body.gaze(
            local(root, gaze),
            if action.grip.is_some() && action.shuffle.is_none() {
                ease(power, 0., 0.54)
            } else if action.gaze.is_some() {
                1.
            } else {
                power
            },
        );
    }
    if let Some(signal) = action.signal
        && power <= 0.
    {
        body.signal(root, signal);
    }
    if wait > 0. {
        body.wait(look, motion, wait)
    } else {
        body.pose()
    }
}
