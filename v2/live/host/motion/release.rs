//! Service sleeves, wrist and glove, all in operator-local metres. A new
//! contact is reported only when the thumb or the tester reaches its target.
use super::*;
use crate::live::{
    charger,
    handling::{HandlingPose, Rescue},
};

pub(super) struct Glove {
    root: Entity,
    palm: Entity,
    fingers: Entity,
    thumb: Entity,
    probe: Entity,
    sleeves: Option<[[Entity; 2]; 2]>,
}

const WRIST: Vec3 = vec3(0.042, -0.004, 0.097);
const KNUCKLE: Vec3 = vec3(0.033, 0., -0.005);
const SADDLE: Vec3 = vec3(0.036, 0.030, 0.043);
const PAD: Vec3 = vec3(0.001, 0.068, 0.045);
const CUSHION: f32 = 0.0052;
// Centre of the rubber face on the tester in tools/operators/service.py.
const SENSOR: Vec3 = vec3(0., 0.088, -0.076);

impl Glove {
    pub(super) fn new(
        commands: &mut Commands,
        models: &Models,
        actor: Entity,
        kind: CharacterKind,
    ) -> Self {
        let root = commands
            .spawn((
                Transform::IDENTITY,
                Visibility::Hidden,
                ChildOf(actor),
                Name::new("Service gear"),
            ))
            .id();
        let palm = models.service_part(commands, root, "Base");
        let fingers = models.service_part(commands, palm, "Fingers");
        let thumb = models.service_part(commands, palm, "Thumb");
        let probe = models.service_part(commands, palm, "Probe");
        let sleeves = (kind == Ant).then(|| {
            [["ArmR", "ForearmR"], ["ArmL", "ForearmL"]]
                .map(|names| names.map(|name| models.service_part(commands, root, name)))
        });
        Self {
            root,
            palm,
            fingers,
            thumb,
            probe,
            sleeves,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Limb {
    pub shoulder: Vec3,
    pub elbow: Vec3,
    pub wrist: Vec3,
}

impl Limb {
    fn rest(kind: CharacterKind) -> Self {
        let (shoulder, elbow, wrist) = match kind {
            Ant => (
                vec3(-0.235, 1.312, 0.),
                vec3(-0.289, 1.029, 0.043),
                vec3(-0.144425, 0.905235, 0.224211),
            ),
            Raccoon => (
                vec3(-0.202, 1.378, -0.002),
                vec3(-0.287, 1.089, 0.021),
                vec3(-0.228, 1.140, 0.225),
            ),
            Mallard => (
                vec3(-0.242, 1.355, -0.004),
                vec3(-0.319, 1.049, 0.042),
                vec3(-0.337, 1.223, 0.29),
            ),
        };
        Self {
            shoulder,
            elbow,
            wrist,
        }
    }

    // Ant's left glove shares the forearm mesh. Solve to the centre
    // of the cupped palm where the cable rests.
    const SUPPORT: Self = Self {
        shoulder: vec3(0.235, 1.312, 0.),
        elbow: vec3(0.289, 1.049, 0.057),
        wrist: vec3(0.144193, 0.881607, 0.368685),
    };

    fn span(self) -> f32 {
        self.shoulder.distance(self.elbow) + self.elbow.distance(self.wrist)
    }

    fn solve(self, shoulder: Vec3, wrist: Vec3) -> [Transform; 2] {
        self.solve_toward(
            shoulder,
            wrist,
            vec3(self.shoulder.x.signum() * 0.53, -0.88, -0.74),
        )
    }

    pub(super) fn solve_toward(self, shoulder: Vec3, wrist: Vec3, pole: Vec3) -> [Transform; 2] {
        let upper = self.elbow - self.shoulder;
        let lower = self.wrist - self.elbow;
        let ray = wrist - shoulder;
        let d = ray.length().max(0.001);
        let axis = ray / d;
        let a = (upper.length_squared() - lower.length_squared() + d * d) / (2. * d);
        let h = (upper.length_squared() - a * a).max(0.).sqrt();
        let elbow = shoulder + axis * a + (pole - axis * pole.dot(axis)).normalize_or_zero() * h;
        let bone = |from: Vec3, to: Vec3, origin: Vec3| {
            Transform::from_translation(origin)
                .with_rotation(Quat::from_rotation_arc(from.normalize(), to.normalize()))
        };
        [
            bone(upper, elbow - shoulder, shoulder),
            bone(lower, wrist - elbow, elbow),
        ]
    }
}

fn waist(kind: CharacterKind) -> Vec3 {
    match kind {
        Ant => vec3(0., 0.941, 0.),
        Raccoon => vec3(0., 0.960, 0.),
        Mallard => vec3(0., 1.012, -0.003),
    }
}

pub(super) struct Stroke {
    palm: Transform,
    fingers: Transform,
    thumb: Transform,
    support: Vec3,
    grip: Vec3,
    weight: f32,
    key: Vec3,
    touch: Vec3,
}

impl Stroke {
    pub(super) fn new(
        kind: CharacterKind,
        root: Transform,
        frame: &HandlingPose,
        r: Rescue,
    ) -> Self {
        Self::hold(kind, root, frame, r.reach(), r.pressure())
    }

    pub(super) fn hold(
        kind: CharacterKind,
        root: Transform,
        frame: &HandlingPose,
        reach: f32,
        press: f32,
    ) -> Self {
        let model = frame.action.model;
        let point =
            |p| root.rotation.inverse() * (frame.plug.transform_point(p) - root.translation);
        let angle = root.rotation.inverse() * frame.plug.rotation;
        let grip = point(charger::grip(model).translation);
        let key = point(charger::release_pad(model, frame.latch));
        let q = angle * Quat::from_rotation_x(-12_f32.to_radians());
        // The heel of the hand moves in a shallow arc clear of the boot.
        // Align the grip before curling the fingers around the front edge.
        let gather = body::ease((reach - 0.63) / 0.37);
        let wrist = Limb::rest(kind).wrist;
        let raised = 4. * reach * (1. - reach);
        let direction = Quat::from_rotation_y(std::f32::consts::PI);
        let rotation = direction.slerp(q, body::ease(reach / 0.83));
        let palm = Transform::from_translation(
            (wrist - direction * WRIST).lerp(grip, reach)
                + angle * vec3(0.143, 0.084, 0.012) * raised,
        )
        .with_rotation(rotation);
        let size = (charger::handle_radius(model) - 0.021) / 0.021;
        let fingers = Transform::from_translation(KNUCKLE)
            .with_rotation(Quat::from_rotation_y(-0.95 * (1. - gather)))
            .with_scale(vec3(1. + size, 1., 1. + size));
        // Rotate about the thumb saddle. Translate the soft root within
        // the web by the remaining few mm so the pad rides the moving lever.
        let goal = q.inverse() * (key - grip) + Vec3::Y * CUSHION;
        let aim = Quat::from_rotation_arc((PAD - SADDLE).normalize(), (goal - SADDLE).normalize());
        let open = Quat::from_rotation_z(-0.64) * Quat::from_rotation_y(0.21);
        let thumb = Transform::from_translation(SADDLE.lerp(goal - aim * (PAD - SADDLE), press))
            .with_rotation(open.slerp(aim, press));
        // Rest the lower glove under the strain relief so the cuff leaves
        // the trigger visible while the other hand squeezes the release.
        let support = point(charger::tail(model)) + q * vec3(-0.022, -0.016, 0.002);
        Self {
            palm,
            fingers,
            thumb,
            grip,
            key,
            touch: thumb.transform_point(PAD - SADDLE),
            support,
            weight: reach,
        }
    }

    pub(super) fn push_cart() -> Self {
        // Grip across the bar rather than along a charging lead.
        let grip = vec3(-0.123, 1.232, 0.745 - 0.248);
        let q = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2) * Quat::from_rotation_z(-1.15);
        Self {
            palm: Transform::from_translation(grip).with_rotation(q),
            fingers: Transform::from_translation(KNUCKLE),
            thumb: Transform::from_translation(SADDLE),
            support: grip.with_x(0.123),
            grip,
            key: grip,
            touch: Vec3::ZERO,
            weight: 1.,
        }
    }

    /// Open the fingers and lower the arm as the cart rolls into its bay.
    pub(super) fn let_go(kind: CharacterKind, t: f32) -> Self {
        let mut pose = Self::push_cart();
        let rest = Quat::from_rotation_y(std::f32::consts::PI);
        let release = body::ease(t / 0.76);
        pose.palm.translation = pose
            .grip
            .lerp(Limb::rest(kind).wrist - rest * WRIST, release);
        pose.palm.rotation = pose.palm.rotation.slerp(rest, release);
        pose.fingers.rotation = Quat::from_rotation_y(-0.95 * body::ease(t / 0.35));
        pose.weight = 1. - release;
        pose
    }

    pub(super) fn lift_case(root: Transform, lift: crate::live::cart::Transfer) -> Self {
        let grip = root.rotation.inverse() * (lift.hand - root.translation);
        let mut pose = Self::push_cart();
        pose.palm = Transform::from_translation(grip).with_rotation(Quat::from_rotation_z(-1.15));
        pose.grip = grip;
        pose.key = grip;
        pose.support = grip + vec3(0.16, -0.12, 0.);
        pose.weight = lift.grip;
        pose
    }

    /// Touch the display with the same glove that was on the cart.
    pub(super) fn tap(kind: CharacterKind, root: Transform, target: Vec3, amount: f32) -> Self {
        let limb = Limb::rest(kind);
        let key = root.rotation.inverse() * (target - root.translation);
        let rest = Quat::from_rotation_y(std::f32::consts::PI);
        let q = rest * Quat::from_rotation_x(-0.47);
        let grip = key - q * PAD;
        let start = limb.wrist - rest * WRIST;
        let palm = Transform::from_translation(start.lerp(grip, amount))
            .with_rotation(rest.slerp(q, amount));
        Self {
            palm,
            fingers: Transform::from_translation(KNUCKLE),
            thumb: Transform::from_translation(SADDLE),
            grip,
            key,
            touch: PAD,
            support: Limb::SUPPORT.wrist,
            weight: amount,
        }
    }

    pub(super) fn tester(
        kind: CharacterKind,
        root: Transform,
        reader: Transform,
        reach: f32,
    ) -> Self {
        let amount = body::ease(reach);
        let start = Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_rotation_x(-0.37);
        let angle = root.rotation.inverse() * reader.rotation;
        let key = root.rotation.inverse() * (reader.translation - root.translation);
        let grip = key - angle * SENSOR;
        // Lift the tester, square its shoe to the reader, then move the
        // last few centimetres straight onto the face of the cabinet.
        let rest = Limb::rest(kind).wrist - start * WRIST;
        let line = grip + angle * vec3(0., 0., 0.086);
        let lift = body::ease(reach / 0.72);
        let press = body::ease((reach - 0.72) / 0.28);
        let palm = Transform::from_translation(rest.lerp(line, lift).lerp(grip, press))
            .with_rotation(start.slerp(angle, lift));
        Self {
            palm,
            fingers: Transform::from_translation(KNUCKLE),
            thumb: Transform::from_translation(SADDLE),
            grip,
            key,
            touch: SENSOR,
            support: Limb::SUPPORT.wrist,
            weight: amount,
        }
    }

    fn gap(&self) -> f32 {
        self.palm.transform_point(self.touch).distance(self.key)
    }

    pub(super) fn bend(&self, kind: CharacterKind, pose: &mut body::Body, effort: f32) {
        let w = self.weight;
        let limb = Limb::rest(kind);
        let wrist = self.palm.transform_point(WRIST);
        let low = (limb.shoulder.y - self.grip.y - 0.245).max(0.);
        let lean = ((0.10 + low * 0.87).min(0.77) - 0.09 * effort) * w;
        pose.chest = Quat::from_rotation_x(lean) * Quat::from_rotation_y(0.17 * w);
        pose.head =
            Quat::from_rotation_y(-0.34 * w) * Quat::from_rotation_x((0.46 - 0.31 * lean) * w);
        let drop = (low * 0.65 + 0.041).min(0.5) * w;
        let mut shift = vec3(-0.012 * w, -drop, -0.11 * drop - 0.026 * effort);
        let pivot = waist(kind);
        for _ in 0..3 {
            let mut constrain = |arm: Limb, goal: Vec3| {
                let shoulder = pivot + pose.chest * (arm.shoulder - pivot) + shift;
                let v = goal - shoulder;
                shift += v - v.clamp_length_max(arm.span() - 0.013);
            };
            if kind == Ant {
                let arm = Limb::SUPPORT;
                constrain(arm, arm.wrist.lerp(self.support, w));
            }
            constrain(limb, wrist);
        }
        pose.crouch(kind, shift);
        if kind == Mallard {
            // Keep the case clear of the ground while bending the knees.
            let lift = ((drop - 0.29) / 0.18).clamp(0., 1.);
            pose.arm[1] = pose.chest.inverse() * Quat::from_rotation_z(0.19 * w + 0.90 * lift);
        }
    }
}

impl Rig {
    // A free hand between service actions. Solve to the same wrist
    // bearing as the plug grip, including during the shoulder brush.
    pub(super) fn present(
        &self,
        joints: &mut Joints,
        step: f32,
        brush: f32,
        sweep: f32,
        explain: f32,
    ) {
        let gear = &self.service;
        let Some([a, b]) = gear.sleeves else {
            return;
        };
        let chest = joints
            .get(self.base)
            .unwrap()
            .mul_transform(*joints.get(self.chest).unwrap());
        let pivot = waist(Ant);
        let shoulder = |limb: Limb| chest.transform_point(limb.shoulder - pivot);
        let right = Limb::rest(Ant);
        let left = Limb::SUPPORT;
        let low = vec3(-0.249, 0.841 + step.max(0.) * 0.078, 0.084 + step * 0.238)
            .lerp(vec3(-0.347, 1.124, 0.396), explain);
        let high = vec3(
            0.069 + 0.114 * sweep,
            1.349 + 0.064 * sweep,
            0.129 + 0.034 * sweep,
        );
        let wrist = low.lerp(high, brush) + Vec3::Z * 0.116 * (std::f32::consts::PI * brush).sin();
        let q = Quat::from_euler(
            EulerRot::YXZ,
            std::f32::consts::PI + 1.221 * brush,
            -0.731 * (1. - brush) + 1.048 * explain,
            0.492 * brush + 1.218 * explain,
        );
        let support = vec3(0.261, 0.828 + (-step).max(0.) * 0.048, 0.138 - step * 0.262);
        let limit = |limb: Limb, p: Vec3| {
            let s = shoulder(limb);
            s + (p - s).clamp_length_max(limb.span() * 0.996)
        };
        let wrist = limit(right, wrist);
        // Raise the elbow in front of the jacket before crossing the
        // body. Keeping the cable-grip pole here buries it in the ribs.
        let lead = body::ease((brush / 0.648).min(1.));
        let pole = vec3(-0.53, -0.88, -0.74).lerp(vec3(-0.382, -0.526, 1.147), lead);
        let arms = right.solve_toward(shoulder(right), wrist, pole);
        let other = left.solve(shoulder(left), limit(left, support));
        for (id, t) in a.into_iter().chain(b).zip(arms.into_iter().chain(other)) {
            *joints.get_mut(id).unwrap() = t;
        }
        *joints.get_mut(gear.palm).unwrap() =
            Transform::from_translation(wrist - q * WRIST).with_rotation(q);
        *joints.get_mut(gear.fingers).unwrap() = Transform::from_translation(KNUCKLE)
            .with_rotation(Quat::from_rotation_y(
                -0.556 - 0.599 * brush - 0.235 * explain,
            ));
        *joints.get_mut(gear.thumb).unwrap() = Transform::from_translation(SADDLE)
            .with_rotation(Quat::from_rotation_z(-0.46) * Quat::from_rotation_y(0.183));
    }

    /// Follow the existing arm swing and acknowledgement wave while
    /// wearing an empty service glove on the way to and from the car.
    pub(super) fn ready(&self, kind: CharacterKind, joints: &mut Joints) {
        let gear = &self.service;
        let chest = joints
            .get(self.base)
            .unwrap()
            .mul_transform(*joints.get(self.chest).unwrap());
        let upper = chest.mul_transform(*joints.get(self.arms[0]).unwrap());
        let wrist = if let Some(sleeves) = gear.sleeves {
            for (i, [arm, forearm]) in sleeves.into_iter().enumerate() {
                let limb = if i == 0 {
                    Limb::rest(kind)
                } else {
                    Limb::SUPPORT
                };
                let pose = chest.mul_transform(*joints.get(self.arms[i]).unwrap());
                *joints.get_mut(arm).unwrap() = pose;
                *joints.get_mut(forearm).unwrap() =
                    pose.with_translation(pose.transform_point(limb.elbow - limb.shoulder));
            }
            let limb = Limb::rest(kind);
            upper.with_translation(upper.transform_point(limb.wrist - limb.shoulder))
        } else {
            upper.mul_transform(*joints.get(self.wrists[0].unwrap().0).unwrap())
        };
        let rotation = wrist.rotation * Quat::from_rotation_y(std::f32::consts::PI);
        *joints.get_mut(gear.palm).unwrap() =
            Transform::from_translation(wrist.translation - rotation * WRIST)
                .with_rotation(rotation);
        *joints.get_mut(gear.fingers).unwrap() =
            Transform::from_translation(KNUCKLE).with_rotation(Quat::from_rotation_y(-0.95));
        *joints.get_mut(gear.thumb).unwrap() = Transform::from_translation(SADDLE)
            .with_rotation(Quat::from_rotation_z(-0.64) * Quat::from_rotation_y(0.21));
    }

    pub(super) fn equip(&self, visible: &mut Query<&mut Visibility>, on: bool, tester: bool) {
        let mut show = |id, active| {
            visible.get_mut(id).unwrap().set_if_neq(if active {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
        };
        show(self.service.root, on);
        show(self.service.probe, tester);
        if self.service.sleeves.is_some() {
            for arm in self.arms {
                show(arm, !on);
            }
        } else if let Some((id, _)) = self.wrists[0] {
            show(id, !on);
        }
    }

    pub(super) fn grip(&self, kind: CharacterKind, stroke: &Stroke, joints: &mut Joints) -> bool {
        let gear = &self.service;
        let pivot = waist(kind);
        let chest = joints
            .get(self.base)
            .unwrap()
            .mul_transform(*joints.get(self.chest).unwrap());
        let solve =
            |arm: Limb, goal: Vec3| arm.solve(chest.transform_point(arm.shoulder - pivot), goal);
        let limb = Limb::rest(kind);
        let wrist = stroke.palm.transform_point(WRIST);
        let right = solve(limb, wrist);
        if let Some([a, b]) = gear.sleeves {
            let left = Limb::SUPPORT;
            let other = solve(left, left.wrist.lerp(stroke.support, stroke.weight));
            for (id, t) in a.into_iter().chain(b).zip(right.into_iter().chain(other)) {
                *joints.get_mut(id).unwrap() = t;
            }
        } else {
            let [upper, forearm] = right;
            joints.get_mut(self.arms[0]).unwrap().rotation =
                chest.rotation.inverse() * upper.rotation;
            *joints.get_mut(self.forearm.unwrap()).unwrap() = body::pivot(
                body::elbow(kind),
                upper.rotation.inverse() * forearm.rotation,
            );
        }
        *joints.get_mut(gear.palm).unwrap() = stroke.palm;
        *joints.get_mut(gear.fingers).unwrap() = stroke.fingers;
        *joints.get_mut(gear.thumb).unwrap() = stroke.thumb;
        stroke.gap() <= CUSHION + 0.001
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::handling::{Helper, tests::every_installation};

    #[test]
    fn observers_keep_their_working_hand_below_the_holster() {
        for kind in [Ant, Raccoon, Mallard] {
            let mut cycle = body::Cycle::new(Vec3::ZERO);
            let arm = Limb::rest(kind);
            let mid = waist(kind);
            for frame in 0..240 {
                cycle.update(kind, Vec3::ZERO, Action::Observe, 1. / 60.);
                if frame < 30 {
                    continue;
                }
                let pose = cycle.on(kind, |_| 0.);
                let mut grip = arm.wrist - arm.shoulder;
                if kind != Ant {
                    grip = body::pivot(body::elbow(kind), pose.elbow).transform_point(grip);
                }
                let wrist = pose
                    .pelvis
                    .transform_point(mid + pose.chest * (arm.shoulder - mid + pose.arm[0] * grip));
                assert!(!pose.scanner);
                assert!(
                    wrist.y < 1.15 && wrist.z < 0.25,
                    "{kind:?} wrist at {wrist:?}"
                );
            }
        }
    }

    #[test]
    fn every_service_probe_seats_flush_without_pulling_the_cuff_off() {
        for model in 1..=5 {
            let size = charger::size(model);
            let offset = vec3(-0.28, 0., size.depth * 0.5 + 0.64);
            let facing = vec3(-size.width * 0.21, 0., size.depth * 0.5) - offset;
            let local = Transform::from_translation(offset)
                .with_rotation(Quat::from_rotation_y(facing.x.atan2(facing.z)));
            for yaw in [0., std::f32::consts::PI] {
                let base =
                    Transform::from_xyz(12., 0.04, -8.).with_rotation(Quat::from_rotation_y(yaw));
                let root = base.mul_transform(local);
                let reader = base.mul_transform(Transform::from_translation(
                    charger::instruments::reader(model),
                ));
                for kind in [Ant, Mallard, Raccoon] {
                    let limb = Limb::rest(kind);
                    let pivot = waist(kind);
                    for frame in 0..=30 {
                        let s = Stroke::tester(kind, root, reader, frame as f32 / 30.);
                        let mut pose = body::Body::default();
                        s.bend(kind, &mut pose, 0.);
                        let shoulder = pose
                            .pelvis
                            .transform_point(pivot + pose.chest * (limb.shoulder - pivot));
                        let wrist = s.palm.transform_point(WRIST);
                        let [_, arm] = limb.solve(shoulder, wrist);
                        let gap = arm.transform_point(limb.wrist - limb.elbow).distance(wrist);
                        assert!(
                            gap < 0.001,
                            "{kind:?} model {model} frame {frame} wrist gap {gap}"
                        );
                        let tool = root.mul_transform(s.palm);
                        let depth = (tool.transform_point(SENSOR) - reader.translation)
                            .dot(reader.rotation * Vec3::Z);
                        assert!(
                            depth >= -0.00001,
                            "tester penetrated reader by {} m",
                            -depth
                        );
                        if frame == 30 {
                            assert!(s.gap() < 0.00001);
                            assert!(tool.rotation.dot(reader.rotation).abs() > 0.99999);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn each_operator_can_reach_the_latch_without_detaching_a_hand_or_moving_a_boot() {
        every_installation(|vehicle, variant, plan| {
            for kind in [Raccoon, Ant, Mallard] {
                let limb = Limb::rest(kind);
                let root = plan.service_stance();
                let frame = plan.sample(plan.end, false);
                assert!(root.translation.distance(frame.root.translation) > 0.68);
                let mid = waist(kind);
                for n in 0..=36 {
                    let r = Rescue {
                        helper: Helper::Operator,
                        stance: root,
                        elapsed: n as f32 * 0.067,
                        released: None,
                    };
                    let mut frame = frame;
                    frame.latch = r.pressure();
                    let stroke = Stroke::new(kind, root, &frame, r);
                    let mut p = body::Body::default();
                    stroke.bend(kind, &mut p, r.effort());
                    let shoulder = p
                        .pelvis
                        .transform_point(mid + p.chest * (limb.shoulder - mid));
                    let wrist = stroke.palm.transform_point(WRIST);
                    let [arm, sleeve] = limb.solve(shoulder, wrist);
                    let gap = sleeve
                        .transform_point(limb.wrist - limb.elbow)
                        .distance(wrist);
                    assert!(
                        gap < 0.001,
                        "{kind:?} {vehicle:?} {variant:?} m{} t{n}, sleeve {gap}",
                        plan.model
                    );
                    assert!(
                        arm.transform_point(limb.elbow - limb.shoulder)
                            .distance(sleeve.translation)
                            < 0.001
                    );
                    if r.engaged() {
                        assert!((stroke.gap() - CUSHION).abs() < 1e-5);
                        assert!(stroke.palm.translation.distance(stroke.grip) < 1e-5);
                    }
                    for (i, leg) in body::legs(kind).into_iter().enumerate() {
                        assert!(
                            p.bones[i][1].transform_point(leg.ankle).distance(leg.ankle) < 0.001
                        );
                    }
                }
            }
        });
    }
}
