//! The pitch is performed from the shoulders, with loose wrists. Switch
//! to contact targets only when the gloves meet or pick up the handlebars.
use super::*;

/// Unit vectors in the chest frame. The palm points into the thigh at
/// rest. Turn it upward a little after the elbow leads the phrase.
#[derive(Clone, Copy)]
struct Pose {
    upper: Vec3,
    lower: Vec3,
    fingers: Vec3,
    palm: Vec3,
    curl: f32,
}

impl Pose {
    fn mix(self, next: Self, weight: f32) -> Self {
        let blend = |a: Vec3, b: Vec3| a.lerp(b, weight).normalize();
        Self {
            upper: blend(self.upper, next.upper),
            lower: blend(self.lower, next.lower),
            fingers: blend(self.fingers, next.fingers),
            palm: blend(self.palm, next.palm),
            curl: self.curl.lerp(next.curl, weight),
        }
    }
}

fn phrase(t: f32, s: f32) -> Pose {
    let sway = 0.018 * (t * 2.6 + s * 1.26).sin();
    let idle = Pose {
        upper: vec3(s * 0.236, -0.964, -0.044 + sway),
        lower: vec3(s * 0.094, -0.948, 0.305 + sway),
        fingers: vec3(s * 0.035, -0.984, 0.17 + sway),
        palm: vec3(-s, -0.046, -0.201),
        curl: 0.646 + sway * 1.07,
    };
    if t >= 8.5 {
        return idle;
    }
    let invite = Pose {
        upper: vec3(s * 0.337, -0.93, 0.127),
        lower: vec3(s * 0.177, 0.214, 0.967),
        fingers: vec3(s * 0.412, 0.18, 0.894),
        palm: vec3(-s * 0.398, 0.842, 0.15),
        curl: 0.186,
    };
    let gather = Pose {
        upper: vec3(s * 0.274, -0.953, -0.187),
        lower: vec3(s * -0.398, -0.232, 0.888),
        fingers: vec3(s * -0.577, -0.237, 0.784),
        palm: vec3(-s, 0.127, 0.021),
        curl: 0.51,
    };
    // A little asymmetry keeps the broad flourish from reading as
    // flapping. Settle once, then let the camera take the lead.
    let local = t - if s > 0. { 0.076 } else { 0. };
    let settle = ramp(local, 4.31, 4.918);
    let welcome = Pose {
        upper: vec3(s * 0.897, -0.217 - 0.129 * settle - 0.048 * s, 0.289),
        lower: vec3(s * 0.712, 0.669 - 0.113 * settle, 0.37 + 0.086 * s),
        fingers: vec3(s * 0.881, 0.483 - 0.097 * settle, 0.112),
        palm: vec3(-s * 0.083, 0.788, 0.829),
        curl: 0.051 + 0.124 * settle,
    };
    let one_hand = if s < 0. {
        ramp(t, 0.147, 0.948) - ramp(t, 1.165, 2.156)
    } else {
        0.
    };
    let anticipation = ramp(local, 3.193, 3.795) - ramp(local, 4.021, 4.685);
    let announce = ramp(local, 3.729, 4.337) - ramp(local, 5.489, 6.547);
    let mut pose = idle
        .mix(invite, one_hand)
        .mix(gather, anticipation)
        .mix(welcome, announce);
    // Pronation follows the lift. Delay the fingertips, with an earlier
    // return on the drop so the hand never folds against the forearm.
    if s < 0. {
        let turn = ramp(t, 0.349, 1.027) - ramp(t, 1.189, 1.885);
        if t < 3. {
            pose.palm = idle.palm.lerp(invite.palm, turn)
        }
    }
    pose
}

pub(super) struct Performance {
    pub upper: Quat,
    pub lower: Quat,
    pub wrist: Transform,
    pub curl: f32,
}

fn glove(axis: Vec3, facing: Vec3) -> Quat {
    let forward = axis.normalize();
    let across = forward.cross(facing).normalize();
    Quat::from_mat3(&Mat3::from_cols(across, forward.cross(across), forward))
}

pub(super) fn play(t: f32, s: f32, arm: release::Limb, shoulder: Vec3, chest: Quat) -> Performance {
    let gesture = phrase(t, s);
    let humerus = arm.elbow - arm.shoulder;
    let radius = arm.wrist - arm.elbow;
    let upper = Quat::from_rotation_arc(humerus.normalize(), chest * gesture.upper.normalize());
    let lower = Quat::from_rotation_arc(radius.normalize(), chest * gesture.lower.normalize());
    let wrist = shoulder + upper * humerus + lower * radius;
    let rotation = chest * glove(gesture.fingers, gesture.palm);
    let mut motion = Performance {
        upper,
        lower,
        wrist: Transform::from_translation(wrist).with_rotation(rotation),
        curl: gesture.curl,
    };
    // Only the short tour passage has the hand-warming business. Both
    // hands slide along the same contact plane instead of bobbing apart.
    let rub = ramp(t, 15.35, 15.997) - ramp(t, 17.61, 18.614);
    let hello = if s < 0. { wave(t) } else { 0. };
    if rub + hello > 0. {
        let (goal, turn, amount) = if rub > 0. {
            let along = vec3(0., 0.696, 0.718).normalize();
            let stroke = (t * 11.84).sin() * s * 0.033;
            let centre = vec3(0., 1.147, 0.278) + along * stroke;
            let twist = Quat::from_rotation_y((-1.868 + 1.248 * ramp(t, 18.036, 18.87)) * 0.35);
            (
                twist * (centre + Vec3::X * s * 0.033),
                twist * glove(along, Vec3::X * -s),
                rub,
            )
        } else {
            let swing = (t * 9.63 - 0.165).sin();
            (
                vec3(-0.539 - 0.04 * swing, 1.555, 0.242),
                glove(
                    vec3(-0.175 - 0.399 * swing, 1., 0.191),
                    vec3(0.196, -0.161, 1.),
                ),
                hello,
            )
        };
        let reach = wrist.lerp(goal, amount) - shoulder;
        let grip = shoulder + reach.clamp_length_max(humerus.length() + radius.length() - 0.003);
        let elbow = upper * humerus;
        let pole = elbow.lerp(vec3(s * 0.271, -0.22, -0.146), amount);
        let [a, b] = arm.solve_toward(shoulder, grip, pole);
        motion.upper = a.rotation;
        motion.lower = b.rotation;
        motion.wrist =
            Transform::from_translation(grip).with_rotation(rotation.slerp(turn, amount));
        motion.curl = gesture.curl.lerp(0.048, amount);
    }
    motion
}

#[cfg(test)]
mod tests {
    use super::*;

    // Measure the pose on Mallard's actual asymmetrical arm lengths.
    fn sample(t: f32, s: f32) -> (Vec3, Performance) {
        let (origin, elbow, wrist) = if s < 0. {
            (
                vec3(-0.242, 0.343, -0.004),
                body::elbow(Mallard),
                vec3(-0.095, -0.132, 0.294),
            )
        } else {
            (vec3(0.242, 0.342, -0.001), LEFT, vec3(0.096, -0.517, 0.073))
        };
        let arm = release::Limb {
            shoulder: Vec3::ZERO,
            elbow,
            wrist,
        };
        let pose = stand(t);
        let shoulder = pose
            .pelvis
            .transform_point(vec3(0., 1.012, -0.003) + pose.chest * origin);
        let motion = play(t, s, arm, shoulder, pose.pelvis.rotation * pose.chest);
        let hinge = shoulder + motion.upper * arm.elbow;
        let cuff = hinge + motion.lower * (arm.wrist - arm.elbow);
        assert!(
            cuff.distance(motion.wrist.translation) < 0.0001,
            "detached cuff {s} at {t}"
        );
        (hinge, motion)
    }

    #[test]
    fn gloves_follow_the_sleeves_without_snapping_between_poses() {
        // Sample at four times the frame rate between the camera cuts.
        for s in [-1., 1.] {
            for (first, last) in [(0, 255), (480, 570), (570, 750)] {
                let (mut elbow, mut last_pose) = sample(first as f32 / 30., s);
                for frame in first * 4 + 1..last * 4 {
                    let t = frame as f32 / 120.;
                    let (next, motion) = sample(t, s);
                    let distance = last_pose
                        .wrist
                        .translation
                        .distance(motion.wrist.translation);
                    let turn = last_pose
                        .wrist
                        .rotation
                        .angle_between(motion.wrist.rotation);
                    assert!(elbow.distance(next) < 0.025, "elbow {s} at {t}");
                    assert!(
                        distance < 0.035 && turn < 0.15,
                        "hand {s} at {t}: {distance}m, {turn}rad"
                    );
                    elbow = next;
                    last_pose = motion;
                }
            }
        }
    }

    #[test]
    fn one_conversation_hand_then_two_open_palms_then_contact() {
        let right = sample(1., -1.).1;
        let left = sample(1., 1.).1;
        assert!(right.wrist.translation.y > left.wrist.translation.y + 0.26);
        assert!((right.wrist.rotation * -Vec3::Y).y > 0.7);
        for s in [-1., 1.] {
            let open = sample(4.42, s).1;
            assert!(open.curl < 0.11 && open.wrist.translation.x * s > 0.64);
        }
        for frame in 480..528 {
            let t = frame as f32 / 30.;
            let a = sample(t, -1.).1.wrist;
            let b = sample(t, 1.).1.wrist;
            let normal = a.rotation * -Vec3::Y;
            let gap = (b.translation - a.translation).dot(normal);
            assert!((0.063..0.070).contains(&gap), "glove spacing {gap} at {t}");
            assert!(normal.dot(b.rotation * Vec3::Y) > 0.999);
        }
    }
}
