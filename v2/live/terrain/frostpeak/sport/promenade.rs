//! Village visitors use the same walking rig and shoulder grip as the
//! people at the lodge. They have no vehicle, account or charger booking.
use super::*;
use crate::live::frostpeak::takeoff::{hold_skis, shoulder};

const GROUPS: [(usize, usize); 3] = [(0, 10), (10, 6), (16, 6)];
const COATS: [u8; 6] = [24, 27, 26, 25, 28, 29];

/// Two lanes with rounded returns. Spacing is along the path, so the
/// pair leaving a shop together stays together through the turn.
pub(super) fn stroll(i: usize, t: f32) -> (Transform, f32) {
    let g = if i < 10 {
        0
    } else if i < 16 {
        1
    } else {
        2
    };
    let (start, count) = GROUPS[g];
    let (origin, length, radius, turn, pace) = match g {
        0 => (vec3(village::LANE, 0., -39.17), 52., 2.876, 0., 1.096),
        1 => (vec3(-63.39, 0.003, -37.76), 20.11, 0.767, -FRAC_PI_2, 1.264),
        _ => (
            vec3(-4.846, -0.031, -39.63),
            15.86,
            0.976,
            -FRAC_PI_2,
            1.327,
        ),
    };
    let lap = 2. * (length + PI * radius);
    let slot = i - start;
    let first = (slot / 2) as f32 * lap * 2. / count as f32;
    let phase = first + [0., 2.073][slot % 2] + [1.36, 3.57, 2.84][g];
    let d = t * pace + phase;
    let (s, rot) = cable::haul(d.rem_euclid(lap), length, radius);
    let frame = Quat::from_rotation_y(turn);
    let mut p = origin + frame * (Vec3::NEG_Z * s + rot * Vec3::NEG_X * radius);
    if g == 0 {
        let street = ramp(41., 42., -p.z) * ramp(99., 97., -p.z);
        p.y = village::hill(p.z) + 0.01 + 0.022 * street;
    }
    let mut at =
        Transform::from_translation(p).with_rotation(frame * rot * Quat::from_rotation_y(PI));
    at.scale = Vec3::splat([0.962, 1.02, 0.91, 1.001, 0.973][i % 5]);
    (at, d / at.scale.x)
}

fn carrying(i: usize) -> bool {
    i == 16 || i == 19 || i == 20
}

pub(super) fn skis(i: usize, t: f32) -> Transform {
    let (pose, d) = stroll(i, t);
    shoulder(pose, d)
}

pub(super) fn stride(i: usize, t: f32, person: &mut Worker) -> Transform {
    let (at, d) = stroll(i, t);
    person.time = t;
    person.metres = Some(d);
    person.gaze = vec2((d * 0.46).sin() * 0.233, 0.032 * (d * 0.225).cos());
    if carrying(i) {
        // Hand targets are in unscaled skeleton space.
        person.hands[0] = Some(hold_skis(
            Transform::IDENTITY,
            shoulder(Transform::IDENTITY, d),
            0,
        ));
    }
    at
}

pub(super) fn build(
    parent: &mut ChildSpawnerCommands,
    stock: &mut sled::Library,
    meshes: &mut Assets<Mesh>,
    parts: &Inlets,
) {
    for (offset, count) in GROUPS {
        for i in offset..offset + count {
            // The two lead jackets are also used by trail racers. Browsers
            // reuse their meshes instead of fetching six full wardrobes.
            if cfg!(target_arch = "wasm32") && i % 2 == 1 {
                continue;
            }
            let look = if cfg!(target_arch = "wasm32") {
                [24, 26, 27][(i / 2) % 3]
            } else {
                COATS[(5 * i + offset) % COATS.len()]
            };
            let mut person = Worker::new(look, 0.);
            person.floor = Some(0.);
            let at = stride(i, 0., &mut person);
            parent.spawn((Activity::Stroll(i), at, person, Visibility::Inherited));
            if carrying(i) {
                parent
                    .spawn((Activity::Skis(i), skis(i, 0.), Visibility::Inherited))
                    .with_children(|p| stock.pair(meshes, parts, p, (i / 2) % 2));
            }
        }
    }
}

#[cfg(test)]
#[test]
fn pedestrians_clear_the_tracks_and_gondola_hangers() {
    for (start, n) in GROUPS {
        for i in start..start + n {
            let mut last = stroll(i, 0.).0.translation;
            for step in 1..=1200 {
                let p = stroll(i, step as f32 * 0.1).0.translation;
                assert!(p.distance(last) < 0.14, "walk jumped at {p:?}");
                assert!(
                    trail::clearance(p.x, p.z) > 3.52,
                    "on a sled trail at {p:?}"
                );
                if start == 0 {
                    let nearest = vec3(village::LANE, p.y, p.z.clamp(-91.17, -39.17));
                    assert!(nearest.distance(p) > 2.87);
                }
                last = p;
            }
        }
    }
}
