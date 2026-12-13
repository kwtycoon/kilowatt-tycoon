//! On-foot idle actions. The phone moves with the hand from a trouser
//! pocket. The remaining customers shift their weight or fold their arms.
use super::*;

impl Body<'_> {
    pub(super) fn wait(mut self, look: u8, motion: &Motion, t: f32) -> Pose {
        if !motion.helmet && Role::Customer(look).phone() {
            return self.phone(look, motion, t);
        }
        // The arrival already offsets the actor's clock. Include a few
        // beats of stillness between glances and transfers of weight.
        let time = motion.time + f32::from(look) * 1.72;
        let breathe = (time * 1.63).sin();
        let cycle =
            (time * (1. + motion.impatience * 0.42)).rem_euclid(11.14 + 0.27 * f32::from(look));
        let hold = |a: f32, b: f32| ease(cycle, a, a + 0.68) * (1. - ease(cycle, b - 0.72, b));
        let glance = hold(1.19, 4.96);
        let gesture = hold(6.12, 9.33);
        let transfer = hold(3.78, 10.45);
        let shoes = [LEFT, RIGHT].map(|side| self.sole(side));
        let bias = if matches!(look, 0..=3 | 10 | 15 | 16) {
            1.
        } else {
            -1.
        };
        let load = bias * (1. - 1.89 * transfer);
        let pelvis = vec3(
            load * 0.078,
            -0.019 + 0.003 * breathe + 0.009 * load.abs(),
            -0.011 + 0.014 * load,
        ) * t;
        let study = if motion.helmet { 0. } else { gesture };
        let scan = bias * (0.32 + 0.12 * (time * 0.87).sin() - 1.21 * glance);
        let turn = Quat::from_rotation_y((0.309 * scan + 0.164 * load) * t)
            * Quat::from_rotation_z(load * 0.083 * t)
            * Quat::from_rotation_x((0.046 + 0.064 * study + 0.012 * breathe) * t);
        self.lean(pelvis, turn);
        // Let the hip above the loaded leg rise while the other knee
        // softens. The upper body counterbalances, both soles stay put.
        let roll = Quat::from_rotation_z(0.077 * load * t);
        self.j[0].rotation = roll * self.j[0].rotation;
        for i in [1, 5] {
            let p = self.j[0].translation;
            self.j[i].translation = p + roll * (self.j[i].translation - p);
        }
        self.support(shoes, false, 0.105 * t);
        let glance_at = vec3(
            1.71 * scan.sin(),
            1.24 + 0.28 * glance + 0.054 * breathe,
            1.71 * scan.cos(),
        );
        let wrist = self.j[11].translation + turn * vec3(-0.022 * bias, -0.095, 0.322);
        self.gaze(glance_at.lerp(wrist, study), t);

        let chest = self.j[11].translation;
        let hip = self.j[0].translation;
        for side in [LEFT, RIGHT] {
            let s = side.s;
            let (rest, dir, normal, curl) = if matches!(look, 1 | 7 | 9 | 12 | 16) {
                let top = s * bias;
                let height = -0.079 + top * 0.064 + 0.005 * breathe;
                (
                    chest + turn * vec3(-s * 0.046, height, 0.212),
                    vec3(-s, 0.18, -0.32),
                    vec3(0., -0.65 * top, -1.),
                    0.33,
                )
            } else if s == bias || motion.helmet {
                // Palm over the hip, thumb behind the waistband.
                (
                    hip + turn * vec3(s * 0.19, 0.048, -0.003),
                    vec3(-s * 0.12, -0.80, 0.67),
                    vec3(-s, 0.02, -0.4),
                    0.22,
                )
            } else {
                (
                    hip + turn * vec3(s * 0.178, -0.017, 0.153),
                    vec3(-s * 0.56, -1., 0.071),
                    vec3(-s, 0.04, -1.),
                    0.234,
                )
            };
            let mut hand = placed(rest, self.palm(side, turn * dir, turn * normal));
            // A rider briefly checks the chin strap. Others adjust the
            // opposite sleeve. Arc the moving wrist clear of the torso.
            let check = if motion.helmet && s != bias {
                let head = self.j[17];
                placed(
                    head.transform_point(vec3(s * 0.151, -0.122, 0.163)),
                    self.palm(
                        side,
                        head.rotation * vec3(-s * 0.19, 1., -0.24),
                        head.rotation * vec3(-s, 0., -0.41),
                    ),
                )
            } else if motion.helmet {
                hand
            } else if s == bias {
                placed(
                    wrist,
                    self.palm(side, turn * vec3(-s, 0.16, 0.12), turn * Vec3::NEG_Y),
                )
            } else {
                let tap = (time * 6.03).cos() * 0.009;
                placed(
                    wrist + turn * vec3(s * 0.117, 0.116 + tap, 0.018),
                    self.palm(side, turn * vec3(-s, -0.56, -0.07), turn * Vec3::NEG_Y),
                )
            };
            let arc = 4. * gesture * (1. - gesture);
            hand = blend(hand, check, gesture);
            if !motion.helmet || s != bias {
                hand.translation += turn * vec3(s * 0.055, 0., 0.146) * arc;
            }
            hand.translation += turn * Vec3::Z * (0.28 * (1. - t));
            self.arm(
                side,
                Hand {
                    wrist: hand,
                    curl,
                    tip: curl * 0.71,
                },
                ease(t, 0., 1.),
            );
        }
        self.pose()
    }

    fn phone(mut self, look: u8, motion: &Motion, t: f32) -> Pose {
        let ready = motion.solve(Role::Customer(look), self.b);
        if t >= 1. {
            return ready;
        }
        // Slide the phone up the right leg before rolling the screen
        // towards the reader. Stowing follows the identical reverse path.
        let hip = self.j[5].translation;
        let pocket = placed(
            hip + vec3(-0.016, -0.043, 0.026),
            Quat::from_rotation_y(1.14),
        );
        let above = placed(
            hip + vec3(-0.084, 0.123, 0.139),
            Quat::from_rotation_y(0.67),
        );
        let lift = ease(t, 0.276, 0.625);
        let read = ease(t, 0.477, 0.989);
        let prop = blend(blend(pocket, above, lift), ready.prop, read);
        self.gaze(prop.translation, ease(t, 0., 0.41));
        for side in [RIGHT, LEFT] {
            let right = side.s < 0.;
            let k = side.knuckle;
            if !right && Role::Customer(look).one_handed() {
                let t = ease(t, 0.24, 0.92);
                for joint in [side.arm, side.arm + 1, side.arm + 2, k, k + 1] {
                    self.j[joint] = blend(self.j[joint], ready.joints[joint], t);
                }
                continue;
            }
            let at_edge = relative(ready.prop, ready.joints[k]).translation;
            let wrist = ready.joints[side.arm + 2];
            let (point, rotation, weight) = if right {
                let dir = vec3(0.2, -1., -0.053);
                let low = self.palm(side, dir, Vec3::X);
                let offset = vec3(-0.016, 0.078, 0.019).lerp(at_edge, read);
                (
                    prop.transform_point(offset),
                    low.slerp(wrist.rotation, read),
                    ease(t, 0., 0.28),
                )
            } else {
                (
                    prop.transform_point(at_edge),
                    wrist.rotation,
                    ease(t, 0.46, 0.93),
                )
            };
            let hand = Hand {
                wrist: placed(
                    point - rotation * (self.b[k] - self.b[side.arm + 2]),
                    rotation,
                ),
                curl: 0.49f32.lerp(wrist.rotation.angle_between(ready.joints[k].rotation), read),
                tip: 0.49f32.lerp(0.056, read),
            };
            self.arm(side, hand, weight);
        }
        let mut pose = self.pose();
        let settle = ease(t, 0.837, 1.);
        for (j, b) in pose.joints.iter_mut().zip(ready.joints) {
            *j = blend(*j, b, settle);
        }
        pose.prop = blend(prop, ready.prop, settle);
        pose
    }
}
