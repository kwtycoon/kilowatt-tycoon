//! One actor, one mug and one continuous route, from the keyboard to the
//! landing. Everything is in trailer space until the moment the set moves.
use super::*;
use crate::live::people::{Contact, Worker};

pub(super) const LOOK: u8 = 18;
const FRONT: Vec3 = vec3(-0.427, 0.855, 0.532);
const HELD: Vec3 = vec3(-0.284, 1.164, 0.332);

// (time, position, velocity) on the way round the desk, through the
// door and out of the dust. Tangents match either side of each mark.
const THRESHOLD: f32 = 22.336;
const AISLE: [(f32, Vec2, Vec2); 8] = [
    (20.669, vec2(0.954, 0.277), Vec2::ZERO),
    (21.057, vec2(0.523, 0.117), vec2(-2.331, -0.221)),
    (21.601, vec2(-1.112, 0.285), vec2(-2.684, 1.046)),
    (22.004, vec2(-2.157, 0.955), vec2(-1.463, 2.421)),
    (THRESHOLD, vec2(-2.372, 1.615), vec2(-0.002, 2.21)),
    (23.222, vec2(-2.316, 3.806), vec2(0.482, 2.352)),
    (24.411, vec2(-1.007, 5.399), vec2(1.241, 0.838)),
    (25.238, vec2(-0.158, 6.375), vec2(0.451, 1.365)),
];

fn route(t: f32) -> (Vec2, f32) {
    let mut metres = 0.;
    for pair in AISLE.windows(2) {
        let [(a, p, v), (b, q, w)] = [pair[0], pair[1]];
        let dt = b - a;
        let u = ((t - a) / dt).clamp(0., 1.);
        let curve =
            |k: f32| p.lerp(q, k * k * (3. - 2. * k)) + k * (1. - k) * dt * (v * (1. - k) - w * k);
        let mut prev = p;
        for i in 1..=6 {
            let next = curve(u * i as f32 / 6.);
            metres += prev.distance(next);
            prev = next;
        }
        if t <= b {
            return (prev, metres);
        }
    }
    let &(end, p, v) = AISLE.last().unwrap();
    (p + v * (t - end), metres + (t - end) * v.length())
}

fn pose(t: f32) -> (Transform, f32) {
    let (path, metres) = route(t);
    let yaw = -1.592 * ramp(t, 20.511, 21.022)
        + 1.558 * ramp(t, 21.519, 22.198)
        + 1.057 * ramp(t, 22.99, 23.978)
        - 0.641 * ramp(t, 24.289, 25.351);
    let drop = ramp(t, 22.355, 22.819);
    let y = office::CLERK.y * (1. - drop);
    let at = Transform::from_xyz(path.x, y, path.y).with_rotation(Quat::from_rotation_y(yaw));
    (at, metres)
}

pub(super) fn mug(t: f32) -> Transform {
    let carry = ramp(t, 20.233, 20.686);
    let walk = (t - 23.062) * 5.654;
    let sway = ramp(t, 20.649, 21.186);
    let p = FRONT.lerp(HELD, carry)
        + Vec3::Y * (PI * carry).sin() * 0.063
        + sway
            * vec3(
                0.018 * walk.cos(),
                0.016 * (walk * 2. + 0.1).sin(),
                0.035 * walk.sin(),
            );
    Transform::from_translation(p).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        0.172 * carry + 0.042 * sway * walk.sin(),
        0.021 * sway * (1.6 * walk).cos(),
        -0.024 * sway * walk.cos(),
    ))
}

pub(in crate::live::dirtworks::film) fn position(t: f32) -> Vec3 {
    office::origin(t).transform_point(pose(t).0.translation)
}

fn mix(a: Contact, b: Contact, u: f32) -> Contact {
    Contact {
        at: a.at.lerp(b.at, u),
        along: a.along.lerp(b.along, u),
        inside: a.inside.lerp(b.inside, u),
        grip: a.grip.lerp(b.grip, u),
    }
}

pub(super) fn sample(t: f32) -> (Transform, Worker) {
    let (at, metres) = pose(t);
    let stand = ramp(t, 20.114, 20.742);
    let look = ramp(t, 19.582, 20.079) - ramp(t, 20.308, 20.906);
    let take = ramp(t, 19.673, 20.211);
    let mut clerk = Worker::new(LOOK, t);
    clerk.seated = stand < 1.;
    clerk.rise = stand;
    clerk.floor = Some(if t < THRESHOLD { 0. } else { -at.translation.y });
    clerk.landing = 0.074 * (PI * ramp(t, 22.736, 22.985)).sin().max(0.);
    clerk.metres = Some(metres);
    let glance = ramp(t, 23.21, 23.995) - ramp(t, 24.364, 25.262);
    clerk.gaze = vec2(
        0.387 * (1. - stand) + 0.044 * (t * 3.8).sin() - 0.959 * look + 0.395 * glance,
        0.262 - 0.192 * stand + 0.287 * look + 0.187 * (PI * ramp(t, 22.313, 22.913)).sin(),
    );
    let key = |side: f32| Contact {
        at: vec3(
            side * 0.114 + 0.031 * (t * 4.06).cos(),
            0.85 + 0.016 * (t * 26.472 + side).sin(),
            0.418,
        ),
        along: vec3(0., -0.35, 1.),
        inside: Vec3::NEG_Y,
        grip: 0.289,
    };
    let cup = mug(t);
    let handle = Contact {
        at: cup.transform_point(Vec3::NEG_X * 0.106),
        along: cup.rotation * Vec3::Z,
        inside: cup.rotation * Vec3::X,
        grip: 0.428 + 0.671 * ramp(t, 20.063, 20.235),
    };
    let mut hand = mix(key(-1.), handle, take);
    hand.at.y += 0.111 * (PI * take).sin();
    let reach = ramp(t, 21.78, 22.003) - ramp(t, 22.081, 22.349);
    let swing = (metres * 4.376).cos();
    let loose = Contact {
        at: vec3(0.284, 0.939 + 0.018 * swing, 0.134 + 0.178 * swing),
        along: vec3(0., -0.779, 0.156),
        inside: Vec3::NEG_X,
        grip: 0.21,
    };
    // The palm meets the inside release, then lets the door carry on.
    let push = office::Part::Door
        .local(t.clamp(22.003, 22.137))
        .transform_point(office::BAR);
    let exit = Contact {
        at: at.rotation.inverse() * (push - at.translation),
        along: Vec3::Y,
        inside: Vec3::Z,
        grip: 0.098,
    };
    let other = mix(key(1.), mix(loose, exit, reach), ramp(t, 20.143, 20.716));
    clerk.hands = [Some(other), Some(hand)];
    (office::origin(t) * at, clerk)
}

#[cfg(test)]
#[test]
fn one_actor_crosses_the_doorway_with_the_same_cup() {
    let mut prev = position(19.);
    let mut handle = prev + FRONT;
    for i in 1901..2600 {
        let t = i as f32 / 100.;
        let (root, actor) = sample(t);
        let cup = root.transform_point(mug(t).translation);
        assert!(root.translation.distance(prev) < 0.034, "root at {t}");
        assert!(cup.distance(handle) < 0.058, "mug at {t}");
        if t >= 20.24 {
            let hand = actor.hands[1].unwrap();
            assert!((hand.at.distance(mug(t).translation) - 0.106).abs() < 0.002);
        }
        prev = root.translation;
        handle = cup;
    }
    let door = pose(THRESHOLD).0.translation;
    assert!((door.x + 2.367).abs() < 0.176 && (door.z - 1.59).abs() < 0.089);
}

#[cfg(test)]
#[test]
fn dispatcher_and_mug_clear_the_threshold_before_impact() {
    let solve = Worker::contact_test(LOOK);
    let mut gap = 0_f32;
    let mut press = 0_f32;
    for i in 1900..2510 {
        let t = i as f32 / 100.;
        let (_, worker) = sample(t);
        let (feet, errors) = solve(&worker);
        let local = pose(t).0;
        if t >= 20.24 {
            gap = gap.max(errors[1]);
        }
        if (22.01..=22.08).contains(&t) {
            press = press.max(errors[0]);
        }
        if t >= BANK - 0.098 {
            let cup = local.transform_point(mug(t).translation);
            assert!(cup.z > 1.942 && local.translation.z > 2.053, "clerk at {t}");
            assert!(
                feet.iter().all(|p| local.transform_point(*p).z > 1.766),
                "heel at {t}"
            );
            // Test the swept counter, including the piece jutting out
            // beyond the painted front, in the moving panel's own frame.
            let sill = office::Part::Window.local(t);
            for h in [0.14, 0.51, 0.97, 1.36, 1.66] {
                let sample = local.translation + Vec3::Y * h;
                let q = sill.rotation.inverse() * (sample - sill.translation);
                let window = q.clamp(vec3(-1.436, 0.665, 1.47), vec3(2.183, 3.292, 1.585));
                let rail = q.clamp(vec3(-0.896, 1.301, 1.578), vec3(2.225, 1.426, 1.822));
                assert!(
                    q.distance(window) > 0.23 && q.distance(rail) > 0.23,
                    "facade at {t}, {q:?}"
                );
            }
        }
        if (BANK..HIT).contains(&t) {
            assert!(local.translation.y <= 0.065, "drop at {t}");
            assert_eq!(office::Part::Chassis.local(t), Transform::IDENTITY);
        }
    }
    assert!(gap < 0.006, "grip {gap}");
    assert!(press < 0.012, "door {press}");
}
