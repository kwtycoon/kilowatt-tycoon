//! Kinematics in glTF metres, +Y up and +Z towards the front of the figure.
//! Each rigid bone frame maps a position from the artist's actual stance
//! into the desired one. The trouser and sleeve skins interpolate the frames.
use super::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct Leg {
    pub hip: Vec3,
    pub knee: Vec3,
    pub ankle: Vec3,
    pub sole: Vec3,
    pub yaw: f32,
    heel: f32,
    toe: f32,
}

// Neg-X is the operator's right. Project the exported tread vertices into
// the sole frame, then take the supporting distances at −0.127 and 0.253
// radians. The leather toe caps extend well beyond their contact patch.
pub(super) fn legs(kind: CharacterKind) -> [Leg; 2] {
    [-1., 1.].map(|s| {
        let right = s < 0.;
        match kind {
            Ant => Leg {
                hip: vec3(0.101 * s, 0.860, 0.),
                knee: vec3(0.167 * s, 0.478, if right { 0.096 } else { 0.001 }),
                ankle: vec3(0.188 * s, 0.121, if right { 0.045 } else { -0.083 }),
                sole: vec3(0.198 * s, 0., if right { 0.099 } else { -0.029 }),
                yaw: s * 0.174,
                heel: 0.12871,
                toe: 0.12886,
            },
            Mallard => Leg {
                hip: vec3(s * 0.097, 0.862, -s * 0.004),
                knee: vec3(s * 0.126, 0.479, 0.014 - s * 0.0345),
                ankle: vec3(s * 0.134, 0.103, -s * 0.046),
                sole: if right {
                    vec3(-0.1465, 0., 0.1103)
                } else {
                    vec3(0.1487, 0., 0.0178)
                },
                yaw: if right { -0.192 } else { 0.2269 },
                heel: 0.13869,
                toe: 0.11402,
            },
            Raccoon => Leg {
                hip: vec3(0.088 * s, 0.879, -s * 0.006),
                knee: vec3(0.114 * s, 0.505, if right { 0.082 } else { -0.025 }),
                ankle: vec3(
                    if right { -0.144 } else { 0.135 },
                    0.142,
                    if right { 0.051 } else { -0.056 },
                ),
                sole: if right {
                    vec3(-0.1504, 0., 0.1046)
                } else {
                    vec3(0.1476, 0., -0.0035)
                },
                yaw: if right { -0.118 } else { 0.235 },
                heel: 0.12532,
                toe: 0.11149,
            },
        }
    })
}

pub(super) fn elbow(kind: CharacterKind) -> Vec3 {
    // Relative to the shoulder node.
    match kind {
        Mallard => vec3(-0.077, -0.306, 0.046),
        Raccoon => vec3(-0.085, -0.289, 0.023),
        Ant => unreachable!("shared two-hand grip"),
    }
}

pub(super) fn pivot(p: Vec3, q: Quat) -> Transform {
    Transform::from_translation(p - q * p).with_rotation(q)
}

pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) struct Cycle {
    last: Vec3,
    phase: f32,
    seconds: f32,
    blend: [f32; 4],
    run: f32,
}

impl Cycle {
    pub fn new(at: Vec3) -> Self {
        Self {
            last: at,
            phase: 0.17,
            seconds: 0.,
            blend: [0.; 4],
            run: 0.,
        }
    }
    fn stride(kind: CharacterKind) -> f32 {
        match kind {
            Ant => 1.245,
            Mallard => 1.374,
            Raccoon => 1.306,
        }
    }
    // A rehearsal can jump to an arbitrary frame or pause in mid-step.
    // Derive the gait from distance, leaving the player's cycle intact.
    pub(super) fn rehearsal(
        kind: CharacterKind,
        seconds: f32,
        (metres, walking): (f32, f32),
    ) -> Body {
        let mut scripted = Self::new(Vec3::ZERO);
        scripted.seconds = seconds;
        scripted.phase = 0.17 + (metres / Self::stride(kind)).fract();
        scripted.blend[0] = walking;
        scripted.on(kind, |_| 0.)
    }

    pub fn update(&mut self, kind: CharacterKind, at: Vec3, action: Action, dt: f32) {
        let distance = (at - self.last).xz().length();
        self.last = at;
        if dt <= 0. {
            return;
        }
        self.seconds += dt;
        let moving = action.moving() && distance > 1e-5;
        let target = if moving && action == Action::Run {
            1.
        } else {
            0.
        };
        self.run += (target - self.run).clamp(-dt * 5., dt * 5.);
        if moving && distance < 4. {
            self.phase = (self.phase + distance / self.stride_length(kind)).fract();
        } else if self.blend[0] == 0. {
            self.phase = 0.17;
        }
        let targets = [
            moving,
            action == Action::Repair,
            action == Action::Observe,
            action == Action::Guard,
        ]
        .map(|on| if on { 1_f32 } else { 0. });
        let rate = if moving || self.blend[0] > 0. {
            0.218
        } else {
            0.392
        };
        // Keep the blend convex even if a walk is interrupted twice.
        let amount = self
            .blend
            .iter()
            .zip(targets)
            .map(|(v, end)| (v - end).abs())
            .fold(0.001_f32, f32::max);
        let step = (dt / (amount * rate)).min(1.);
        for (v, end) in self.blend.iter_mut().zip(targets) {
            *v = if step == 1. { end } else { v.lerp(end, step) };
        }
    }

    fn stride_length(&self, kind: CharacterKind) -> f32 {
        Self::stride(kind) * (1. + 0.46 * self.run)
    }

    #[cfg(test)]
    fn pose(&self, kind: CharacterKind) -> Body {
        self.on(kind, |_| 0.)
    }

    pub fn on(&self, kind: CharacterKind, height: impl Fn(Vec3) -> f32) -> Body {
        let [walk, repair, observe, guard] = self.blend;
        let run = self.run.min(walk);
        let t = self.seconds;
        let cycle = self.phase * TAU;
        let pulse = (cycle * 2.).cos();
        let weight = cycle.sin() * walk;
        let step = (cycle - 0.30).cos() * walk;
        // Let the eyes lead each look. Hold at each side before turning
        // back across the forecourt, and give work strokes a short dwell.
        let lookout = |t: f32| {
            let u = t.rem_euclid(7.2);
            ease((u - 0.38) / 0.81) - ease((u - 2.04) / 0.92) - ease((u - 3.47) / 0.95)
                + ease((u - 5.53) / 0.88)
        };
        let scan = lookout(t - 0.26) * guard;
        let tool = (t * 2.86 + 0.53 * (t * 2.14).sin()).sin() * repair;
        let check = (t * 2.17).sin() * observe;
        let legs = legs(kind);
        let feet = std::array::from_fn(|i| {
            let phase = (self.phase + 0.5 * i as f32).fract();
            shoe(
                legs[i],
                self.stride_length(kind),
                phase,
                walk,
                self.run,
                repair,
                guard,
            )
        });
        let mut body = Body {
            feet,
            scanner: repair > 0.30,
            ..default()
        };
        for (i, leg) in legs.into_iter().enumerate() {
            let boot = &mut body.feet[i];
            let mut bottom = f32::INFINITY;
            let mut offset = f32::NEG_INFINITY;
            let axis = Quat::from_rotation_y(leg.yaw);
            // Shift each ankle separately over curb edges and cabinet pads.
            // A raised toe must clear the step before the sole lands.
            for end in [-leg.heel, 0., leg.toe] {
                let half = if end == 0. { 0.057 } else { 0.031 };
                for side in [-half, half] {
                    let p = boot.transform_point(leg.sole + axis * vec3(side, 0., end));
                    bottom = bottom.min(p.y);
                    offset = offset.max(height(p) - p.y);
                }
            }
            boot.translation.y += offset + bottom;
            body.support[i] = height(boot.transform_point(leg.sole));
        }
        let (drop, lean, reach) = match kind {
            Ant => (0.092, 0.161, -0.092),
            Mallard => (0.108, 0.241, 0.154),
            Raccoon => (0.114, 0.285, 0.233),
        };
        let center = (legs[0].hip + legs[1].hip) * 0.5;
        let tilt = Quat::from_euler(
            EulerRot::YXZ,
            0.081 * step + 0.027 * guard,
            0.,
            0.039 * weight,
        );
        let mut pelvis = pivot(center, tilt);
        pelvis.translation += vec3(
            -0.028 * weight + 0.024 * scan - 0.029 * repair,
            -0.042 * walk - 0.028 * pulse * (walk - run) - drop * repair
                + 0.012 * tool
                + 0.045 * run * ((self.phase - 0.44) * TAU * 2.).cos()
                - 0.010 * observe
                - 0.008 * guard,
            -0.026 * repair + 0.015 * walk,
        );
        // The lowest reach limit wins during double support. This prevents
        // the advancing heel stretching the other leg off the ground.
        for (leg, boot) in legs.into_iter().zip(body.feet) {
            let delta = pelvis.transform_point(leg.hip) - boot.transform_point(leg.ankle);
            let span = leg.hip.distance(leg.knee) + leg.knee.distance(leg.ankle) - 0.0014 * walk;
            let max_height = (span * span - delta.xz().length_squared()).max(0.).sqrt();
            pelvis.translation.y -= (delta.y - max_height).max(0.);
        }
        body.pelvis = pelvis;
        let amount = walk + repair + observe + guard;
        for (i, leg) in legs.into_iter().enumerate() {
            body.bones[i] = solve(leg, pelvis, body.feet[i], amount);
        }
        let chest_yaw = -0.162 * step + 0.24 * scan + reach * repair + 0.042 * tool + 0.104 * check;
        let chest_lean =
            0.078 * walk + 0.127 * run + lean * repair + 0.035 * tool + 0.052 * observe;
        body.chest = Quat::from_euler(
            EulerRot::YXZ,
            chest_yaw,
            chest_lean,
            -0.054 * weight + 0.031 * repair,
        );
        let turn = 0.47 * lookout(t) * guard;
        body.head = Quat::from_euler(
            EulerRot::YXZ,
            0.092 * step + turn - reach * repair - 0.096 * check,
            -0.053 * walk - 0.105 * run
                + 0.131 * repair
                + 0.087 * tool
                + 0.048 * observe
                + (t * 5.3).sin() * 0.052 * observe,
            0.015 * weight - 0.042 * scan,
        );
        match kind {
            Ant => {
                // Turn both shoulders by the same angle so her gloved
                // hands stay on the connector through the lift.
                let q = Quat::from_rotation_x(
                    -0.082 * walk - 0.089 * run + 0.035 * step - 0.316 * repair - 0.053 * tool
                        + 0.244 * observe
                        - 0.026 * check
                        - 0.038 * guard,
                );
                body.arm = [q, q];
            }
            Mallard => {
                // Let the coffee rest at his hip while he watches. The
                // wrist keeps the cup upright as the shoulder swings down.
                body.arm[0] = Quat::from_euler(
                    EulerRot::YXZ,
                    0.091 * check + 0.224 * repair,
                    0.066 * step - 0.146 * repair + 0.59 * observe,
                    0.043 * repair - 0.028 * walk,
                );
                body.elbow = Quat::from_rotation_x(0.244 * repair + 0.116 * tool - 0.108 * check);
                // His heavy case trails the shoulder with a smaller arc.
                body.arm[1] = Quat::from_rotation_z(0.099 * walk + 0.183 * repair + 0.068 * guard)
                    * Quat::from_rotation_x(-(0.288 + 0.115 * run) * step + 0.067 * repair);
            }
            Raccoon => {
                body.arm[0] = Quat::from_euler(
                    EulerRot::YXZ,
                    0.250 * repair - 0.125 * check,
                    (0.158 + 0.162 * run) * step - 0.401 * repair + 0.188 * observe,
                    -0.058 * walk + 0.038 * repair,
                );
                body.elbow = Quat::from_rotation_x(
                    0.218 * repair + 0.138 * tool + 0.345 * observe + 0.042 * check - 0.066 * step,
                );
                body.meter = Quat::from_euler(
                    EulerRot::YXZ,
                    -0.339 * repair + 0.091 * tool + 0.175 * check,
                    -0.141 * repair - 0.054 * tool,
                    0.092 * check - 0.066 * tool,
                );
                // The pocket hand remains part of the moving coat.
                body.tail = Quat::from_rotation_y(0.237 * weight + 0.109 * scan)
                    * Quat::from_rotation_x(-0.18 * repair + 0.091 * step);
            }
        }
        body
    }
}

#[derive(Default)]
pub(super) struct Body {
    pub pelvis: Transform,
    pub bones: [[Transform; 2]; 2],
    pub feet: [Transform; 2],
    pub support: [f32; 2],
    pub chest: Quat,
    pub head: Quat,
    pub arm: [Quat; 2],
    pub elbow: Quat,
    pub meter: Quat,
    pub tail: Quat,
    pub scanner: bool,
}

impl Body {
    /// Re-bend both knees around the planted shoes while reaching a low
    /// inlet. The ankles stay in their normal curb or pier support frames.
    pub(super) fn crouch(&mut self, kind: CharacterKind, shift: Vec3) {
        self.pelvis.translation += shift;
        let legs = legs(kind);
        for (leg, boot) in legs.into_iter().zip(self.feet) {
            let delta = self.pelvis.transform_point(leg.hip) - boot.transform_point(leg.ankle);
            let span = leg.hip.distance(leg.knee) + leg.knee.distance(leg.ankle);
            let max_height = (span * span - delta.xz().length_squared()).max(0.).sqrt();
            self.pelvis.translation.y -= (delta.y - max_height).max(0.);
        }
        for (i, leg) in legs.into_iter().enumerate() {
            self.bones[i] = solve(leg, self.pelvis, self.feet[i], 1.);
        }
    }

    pub(super) fn acknowledge(
        &mut self,
        kind: CharacterKind,
        root: Transform,
        signal: crate::live::people::Signal,
        action: Action,
    ) {
        let toward = root.rotation.inverse() * (signal.target - root.translation);
        let yaw = toward.x.atan2(toward.z).clamp(-1.48, 1.48);
        let w = signal.amount;
        let working = action.moving() || matches!(action, Action::Repair | Action::Observe);
        let lean = if working { 0.12 } else { 0.37 };
        let beat = (signal.beat * 6.87 - 1.06).sin();
        let nod = if signal.urgent { 0.234 } else { 0.174 };
        self.chest = Quat::from_rotation_y(yaw * lean * w) * self.chest;
        self.head = self.head.slerp(
            Quat::from_rotation_y((yaw * (1. - lean)).clamp(-0.99, 0.99))
                * Quat::from_rotation_x(nod * beat + 0.03),
            w,
        );
        if working {
            return;
        }
        // Ant has a two-handed grip. Doc raises the meter, and Mallard
        // tips his cup without raising the case in his other hand.
        match kind {
            Ant => {
                for arm in &mut self.arm {
                    *arm = Quat::from_rotation_x(-0.135 * w) * *arm;
                }
            }
            Raccoon | Mallard => {
                let lift = if kind == Mallard { 0.41 } else { 0.31 };
                self.arm[0] = Quat::from_rotation_x(-lift * w) * self.arm[0];
                self.elbow = Quat::from_rotation_x(-0.16 * w) * self.elbow;
            }
        }
    }
}

fn shoe(
    leg: Leg,
    stride: f32,
    phase: f32,
    walk: f32,
    run: f32,
    repair: f32,
    guard: f32,
) -> Transform {
    // A shorter stance leaves a brief flight phase between push-off and
    // the opposite heel strike. Preserve the travel of each planted sole.
    let stance = 0.566 - 0.182 * run;
    let side = leg.sole.x.signum();
    let swing = ((phase - stance) / (1. - stance)).max(0.);
    let rise = (PI * swing).sin().powi(2);
    // During stance each metre the body travels removes exactly a metre
    // from the local sole position. The swing has zero-bump endpoints.
    let distance = (stance * 0.5 - phase + ease(swing)) * stride;
    let track = 0.073 + leg.sole.x.abs() * 0.28;
    let center = leg.sole.lerp(
        vec3(side * track, (0.079 + 0.132 * run) * rise, 0.048 + distance),
        walk,
    ) + vec3(
        side * (0.032 * guard + 0.035 * repair),
        0.,
        -side * 0.067 * repair,
    );
    let roll = phase * 0.566 / stance;
    let pitch = (-0.127 * (1. - ease(roll / 0.105)) + 0.253 * ease((roll - 0.41) / 0.19)
        - 0.38 * ease((swing - 0.19) / 0.69))
        * walk;
    let yaw = leg.yaw.lerp(side * 0.069, walk) + side * 0.064 * repair;
    let fore = Quat::from_rotation_y(yaw);
    let turn = fore * Quat::from_rotation_x(pitch);
    let pivot = Vec3::Z * if pitch > 0. { leg.toe } else { -leg.heel };
    let rotation = turn * Quat::from_rotation_y(-leg.yaw);
    Transform::from_translation(center + fore * pivot - turn * pivot - rotation * leg.sole)
        .with_rotation(rotation)
}

fn bone(start: Vec3, end: Vec3, a: Vec3, b: Vec3) -> Transform {
    let q = Quat::from_rotation_arc((end - start).normalize(), (b - a).normalize());
    Transform::from_translation(a - q * start).with_rotation(q)
}

fn solve(leg: Leg, pelvis: Transform, boot: Transform, weight: f32) -> [Transform; 2] {
    solve_towards(leg, pelvis, boot, weight, 0.133)
}

pub(super) fn solve_towards(
    leg: Leg,
    pelvis: Transform,
    boot: Transform,
    weight: f32,
    splay: f32,
) -> [Transform; 2] {
    let a = pelvis.transform_point(leg.hip);
    let b = boot.transform_point(leg.ankle);
    let upper = leg.hip.distance(leg.knee);
    let lower = leg.knee.distance(leg.ankle);
    let axis = (b - a).normalize();
    let d = a.distance(b);
    let x = (upper * upper - lower * lower + d * d) / (2. * d);
    let h = (upper * upper - x * x).max(0.).sqrt();
    let rest = (leg.ankle - leg.hip).normalize();
    let bend = leg.knee - leg.hip;
    let pole = (bend - rest * bend.dot(rest)).normalize_or(Vec3::Z);
    let desired = vec3(leg.hip.x.signum() * splay, 0., 1.).normalize();
    let pole = pole.lerp(desired, weight.clamp(0., 1.));
    let knee = a + axis * x + (pole - axis * pole.dot(axis)).normalize_or(Vec3::Z) * h;
    [
        bone(leg.hip, leg.knee, a, knee),
        bone(leg.knee, leg.ankle, knee, b),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_boot_has_its_own_support_at_a_curb() {
        for kind in [Raccoon, Ant, Mallard] {
            let motion = Cycle::new(Vec3::ZERO);
            for step in [-0.13, 0.095] {
                let height = |p: Vec3| if p.x > 0. { step } else { 0. };
                let pose = motion.on(kind, height);
                assert_eq!(pose.support, [0., step]);
                for (i, leg) in legs(kind).into_iter().enumerate() {
                    let contact = pose.feet[i].transform_point(leg.sole);
                    let ankle = pose.feet[i].transform_point(leg.ankle);
                    assert!((contact.y - height(contact)).abs() < 1e-5);
                    assert!(pose.bones[i][1].transform_point(leg.ankle).distance(ankle) < 0.001);
                }
            }
        }
    }

    #[test]
    fn rest_preserves_the_glb_and_repair_keeps_the_held_tools_clear() {
        for kind in [Raccoon, Ant, Mallard] {
            let mut motion = Cycle::new(Vec3::ZERO);
            let idle = motion.pose(kind);
            for frame in idle
                .feet
                .into_iter()
                .chain(idle.bones.into_iter().flatten())
            {
                assert!(frame.translation.length() < 0.0001);
                assert!(frame.rotation.xyz().length() < 0.0001);
            }
            let mut travel = Vec2::new(f32::INFINITY, f32::NEG_INFINITY);
            for n in 0..180 {
                motion.update(kind, Vec3::ZERO, Action::Repair, 1. / 60.);
                if n < 28 {
                    continue;
                }
                let pose = motion.pose(kind);
                assert!(pose.pelvis.translation.y < -0.071);
                let waist = match kind {
                    Ant => vec3(0., 0.941, 0.),
                    Raccoon => vec3(0., 0.96, 0.),
                    Mallard => vec3(0., 1.012, -0.003),
                };
                let p = match kind {
                    Ant => {
                        let l = vec3(0.235, 0.371, 0.);
                        let r = vec3(-0.235, 0.371, 0.);
                        let sample = vec3(0.115, -0.02, 0.479);
                        let a = l + pose.arm[1] * (sample - l);
                        let b = r + pose.arm[0] * (sample - r);
                        assert!(a.distance(b) < 1e-5);
                        a
                    }
                    Mallard | Raccoon => {
                        let (shoulder, hand, tip) = if kind == Mallard {
                            (
                                vec3(-0.242, 0.343, -0.004),
                                vec3(-0.095, -0.132, 0.294),
                                vec3(0.034, 0.137, 0.183),
                            )
                        } else {
                            assert_eq!(pose.arm[1], Quat::IDENTITY);
                            (
                                vec3(-0.202, 0.418, -0.002),
                                vec3(-0.026, -0.238, 0.227),
                                vec3(-0.029, 0.097, 0.132),
                            )
                        };
                        let arm = pose.chest * pose.arm[0];
                        let grip = pivot(elbow(kind), pose.elbow).transform_point(hand);
                        let wrist = if kind == Mallard {
                            Quat::from_rotation_arc(Vec3::Y, arm.inverse() * Vec3::Y)
                                * Quat::from_rotation_x(pose.elbow.x * 0.43 - 0.14)
                        } else {
                            pose.elbow * pose.meter
                        };
                        shoulder + pose.arm[0] * (grip + wrist * tip)
                    }
                };
                let front = pose.pelvis.transform_point(waist + pose.chest * p);
                assert!(
                    front.x.abs() < 0.245 && (0.371..0.614).contains(&front.z),
                    "{kind:?} at {front:?}"
                );
                travel.x = travel.x.min(front.y);
                travel.y = travel.y.max(front.y);
            }
            assert!(travel.y - travel.x > 0.023, "{kind:?} no working stroke");
        }
    }

    #[test]
    fn gait_holds_stationary_sole_and_preserves_reach_at_all_phases() {
        for kind in [Ant, Mallard, Raccoon] {
            for run in [0., 1.] {
                let mut motion = Cycle::new(Vec3::ZERO);
                motion.run = run;
                let mut airborne = 0;
                motion.blend[0] = 1.;
                let stride = motion.stride_length(kind);
                let mut planted: Option<Vec3> = None;
                for k in 0..300 {
                    motion.phase = k as f32 / 300.;
                    let pose = motion.pose(kind);
                    let mut lowest = f32::INFINITY;
                    for (i, leg) in legs(kind).into_iter().enumerate() {
                        let [thigh, calf] = pose.bones[i];
                        let boot = pose.feet[i];
                        let hip = pose.pelvis.transform_point(leg.hip);
                        let knee = thigh.transform_point(leg.knee);
                        let ankle = calf.transform_point(leg.ankle);
                        assert!(hip.distance(thigh.transform_point(leg.hip)) < 0.0001);
                        assert!(knee.distance(calf.transform_point(leg.knee)) < 0.001);
                        assert!(ankle.distance(boot.transform_point(leg.ankle)) < 0.001);
                        for z in [-leg.heel, leg.toe] {
                            let point = leg.sole + Quat::from_rotation_y(leg.yaw) * (Vec3::Z * z);
                            let height = boot.transform_point(point).y;
                            assert!(height >= -1e-5, "below ground {kind:?} at {k}");
                            lowest = lowest.min(height);
                        }
                        let planted_until = if run > 0. { 0.27 } else { 0.40 };
                        if i == 0 && (0.12..planted_until).contains(&motion.phase) {
                            let world =
                                boot.transform_point(leg.sole) + Vec3::Z * motion.phase * stride;
                            assert!(world.distance(*planted.get_or_insert(world)) < 0.0001);
                        }
                    }
                    airborne += usize::from(lowest >= 0.001);
                }
                if run > 0. {
                    assert!(
                        (35..75).contains(&airborne),
                        "{kind:?} airborne {airborne}/300 frames"
                    );
                } else {
                    assert_eq!(airborne, 0, "walk lost contact {kind:?}");
                }
                let p = motion.pose(kind);
                motion.update(kind, Vec3::ZERO, Action::Idle, 0.);
                assert_eq!(motion.pose(kind).feet, p.feet);
                motion.update(kind, Vec3::ZERO, Action::Idle, 0.5);
                assert_eq!(motion.blend, [0.; 4]);
                assert_eq!(motion.run, 0.);
            }
        }
    }
}
