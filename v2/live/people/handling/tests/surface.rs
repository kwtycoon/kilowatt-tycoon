//! Check the exported vertices, not just IK targets. Closing the hand can
//! otherwise drive the shorter outside finger into the cylinder even while
//! the thumb and the middle of the grip are both in the correct place.
use super::*;
use crate::live::handling::tests::plan_for;

struct Vertex {
    p: Vec3,
    joints: [usize; 4],
    weights: [f32; 4],
    digit: usize,
}

impl Vertex {
    fn skinned(&self, b: &[Vec3; N], j: &[Transform; N]) -> Vec3 {
        self.joints
            .iter()
            .zip(self.weights)
            .map(|(&joint, w)| j[joint].transform_point(self.p - b[joint]) * w)
            .sum()
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

// The character compiler writes tight, little-endian attributes in one
// GLB buffer. Finger and thumb samples are grouped by dominant joint.
fn vertices(file: &str) -> Vec<Vertex> {
    samples_for(file, false)
}
fn thumbs(role: Role) -> Vec<Vertex> {
    samples_for(cast::FILES[role.costume().0 as usize], true)
}
fn samples_for(file: &str, thumbs: bool) -> Vec<Vertex> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("v2/art/people/{file}.glb"));
    let bytes = std::fs::read(path).unwrap();
    let end = 20 + u32_at(&bytes, 12) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&bytes[20..end]).unwrap();
    let bin = &bytes[end + 8..];
    let attributes = &doc["meshes"][0]["primitives"][0]["attributes"];
    let field = |name: &str, kind: u64| {
        let index = attributes[name].as_u64().unwrap() as usize;
        let a = &doc["accessors"][index];
        let view = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        assert_eq!(a["componentType"], kind);
        assert!(view["byteStride"].is_null() && a["byteOffset"].is_null());
        let start = view["byteOffset"].as_u64().unwrap() as usize;
        &bin[start..start + view["byteLength"].as_u64().unwrap() as usize]
    };
    let p = field("POSITION", 5126);
    let joints = field("JOINTS_0", 5123);
    let weights = field("WEIGHTS_0", 5126);
    assert_eq!(doc["skins"][0]["joints"].as_array().unwrap().len(), N);
    let mut result = Vec::new();
    let (rows, tail) = joints.as_chunks::<8>();
    assert!(tail.is_empty());
    assert_eq!(rows.len() * 12, p.len());
    assert_eq!(rows.len() * 16, weights.len());
    for (i, row) in rows.iter().enumerate() {
        let joints =
            std::array::from_fn(|k| u16::from_le_bytes([row[2 * k], row[2 * k + 1]]) as usize);
        let weights = std::array::from_fn(|k| f32::from_bits(u32_at(weights, 16 * i + 4 * k)));
        assert!(joints.iter().all(|&j| j < N));
        assert!((weights.iter().sum::<f32>() - 1.).abs() < 0.001);
        let Some(j) = joints.iter().zip(weights).find_map(|(&j, w)| {
            (j >= rig::HANDS && ((j - rig::HANDS) % rig::DIGITS < 3) == thumbs && w >= 0.48)
                .then_some(j)
        }) else {
            continue;
        };
        let p = Vec3::from_array(std::array::from_fn(|k| {
            f32::from_bits(u32_at(p, 12 * i + 4 * k))
        }));
        let digit = if thumbs {
            (j - rig::HANDS) / rig::DIGITS
        } else {
            (j - rig::HANDS) / rig::DIGITS * 4 + ((j - rig::HANDS) % rig::DIGITS - 3) / 3
        };
        result.push(Vertex {
            p,
            joints,
            weights,
            digit,
        });
    }
    result
}

#[test]
fn skinned_finger_pads_touch_the_handle_and_barrel_on_both_sides() {
    let motion = Motion::new(Vec3::ZERO, 0.);
    for (index, file) in cast::FILES.iter().enumerate() {
        let skin = skin_asset(file);
        let samples = vertices(file);
        for model in [1, 3, 4] {
            let plan = plan_for(VehicleType::Compact, Some(0), model, 1.17, false);
            for left in [true, false] {
                let mut f = plan.sample(plan.align + 0.22, false);
                f.action.left = left;
                f.latch = 1.;
                let mut pose = attend(&skin, 0, f.root, &motion, f.action);
                hands::articulate(&mut pose.joints, &skin.bind, f.root, Some(&f), None);
                let mut gap = [f32::INFINITY; 8];
                for v in &samples {
                    let (axis, r) = if (v.digit < 4) == left {
                        (f.action.grip.unwrap(), charger::handle_radius(model))
                    } else if let Some(barrel) = f.action.support {
                        (barrel, charger::barrel_radius(model))
                    } else {
                        continue;
                    };
                    let p = f.root.transform_point(v.skinned(&skin.bind, &pose.joints));
                    gap[v.digit] = gap[v.digit].min(local(axis, p).xz().length() - r);
                }
                for (n, d) in gap.into_iter().enumerate() {
                    if (n < 4) != left && f.action.support.is_none() {
                        continue;
                    }
                    assert!(
                        d.abs() < 0.0012,
                        "{index} {file}, model {model}, left {left}, digit {n}, gap {d}"
                    );
                }
            }
        }
    }
}

fn device_gap(role: Role, p: Vec3) -> f32 {
    // Use the back of the case, including the raised camera and the meter's
    // battery door. The paper cup is wider near the lid than at its base.
    let block = |x: f32, y: f32, w: f32, h: f32, z: f32| {
        (p.z - z).max((p.x - x).abs() - w).max((p.y - y).abs() - h)
    };
    match role {
        Role::Technician(_) => block(0., 0., 0.0495, 0.097, 0.023)
            .min(block(0., 0., 0.0345, 0.0585, 0.027))
            .min(block(0., 0.019, 0.023, 0.031, 0.0304)),
        Role::Hacker(_) => block(0., 0., 0.134, 0.091, 0.00875),
        _ if role.phone() => block(0., 0., 0.0385, 0.0775, 0.00625)
            .min(block(-0.0205, 0.0555, 0.0135, 0.016, 0.0095)),
        _ => (p.xz().length() - (0.04268 + p.y * 0.097)).max(p.y.abs() - 0.072),
    }
}

#[test]
fn fingers_support_the_case_while_the_thumb_scrolls_and_the_index_taps() {
    let users = (0..cast::DRIVERS)
        .chain([cast::FIRE])
        .map(Role::Customer)
        .chain([
            Role::Technician(TechnicianGender::Female),
            Role::Technician(TechnicianGender::Male),
            Role::Hacker(HackerVariant::Green),
            Role::Hacker(HackerVariant::Purple),
        ]);
    for role in users {
        let name = cast::FILES[role.costume().0 as usize];
        let skin = skin_asset(name);
        let b = &skin.bind;
        let mut motion = Motion::new(Vec3::ZERO, 0.);
        motion.working = 1.;
        let samples = vertices(name);
        let mut travel = Vec2::new(f32::INFINITY, f32::NEG_INFINITY);
        for time in [0., 0.36, 0.59, 1., 1.8, 2.34, 2.73] {
            motion.time = time;
            let mut pose = motion.solve(role, b);
            let held = hands::Held::new(role, &motion, pose.prop, None);
            hands::articulate(&mut pose.joints, b, Transform::IDENTITY, None, held);
            let j = &pose.joints;
            let mut gap = [f32::INFINITY; 8];
            for v in &samples {
                let p = local(pose.prop, v.skinned(b, j));
                gap[v.digit] = gap[v.digit].min(device_gap(role, p));
            }
            let both = role.phone() && !role.one_handed() || matches!(role, Role::Hacker(_));
            for (digit, distance) in gap.into_iter().enumerate() {
                if digit >= 4 || both {
                    assert!(
                        (-0.0025..0.003).contains(&distance),
                        "{role:?} time {time} finger {digit} gap {distance}"
                    );
                }
            }
            for i in usize::from(!both)..2 {
                let k = rig::HANDS + rig::DIGITS * i;
                let thumb = local(pose.prop, j[k + 2].translation);
                if role.phone() || matches!(role, Role::Hacker(_)) {
                    let (width, glass) = if role.phone() {
                        (0.0385, 0.0072)
                    } else {
                        (0.134, 0.0096)
                    };
                    assert!(
                        thumb.x.abs() < width && thumb.y.abs() < 0.068,
                        "{role:?} off screen {thumb}"
                    );
                    let lift = -thumb.z - glass - hands::PAD;
                    assert!(
                        (-0.0004..0.0052).contains(&lift),
                        "{role:?} thumb lift {lift}"
                    );
                    if i == 1 {
                        travel.x = travel.x.min(thumb.y);
                        travel.y = travel.y.max(thumb.y);
                    }
                } else if matches!(role, Role::Technician(_)) {
                    let reach = (motion.time * 3.81).sin();
                    let tap = (reach * 2.6 + 0.45).clamp(0., 1.);
                    let panel = motion.touch + vec3(0., 0.01 * reach, -0.018 * (1. - tap));
                    let index = rig::HANDS + 5;
                    let tip = j[index].transform_point((b[index] - b[index - 1]) * (20. / 24.));
                    assert!(
                        panel.distance(tip) < 0.0002,
                        "{role:?} missed display by {}",
                        panel.distance(tip)
                    );
                    assert!(
                        thumb.z < -0.033 && thumb.x.abs() < 0.05,
                        "{role:?} meter {thumb}"
                    );
                } else {
                    assert!(
                        (thumb.xz().length() - (0.043 + 0.097 * thumb.y + hands::PAD)).abs()
                            < 0.001
                    );
                }
            }
        }
        if role.phone() || matches!(role, Role::Hacker(_)) {
            assert!(travel.y - travel.x > 0.014, "{role:?} thumb never swipes");
        }
    }
}

// Both halves of every limb must keep their length even on a full turn.
// A two-bone solve can still return a plausible straight arm beyond reach.
fn natural_reach(role: Role, pose: &Pose, bind: &[Vec3; N]) {
    for start in [13, 21, 1, 5] {
        for j in start..start + 2 {
            let length = bind[j].distance(bind[j + 1]);
            let actual = pose.joints[j]
                .translation
                .distance(pose.joints[j + 1].translation);
            assert!(
                (actual - length).abs() < 0.0005,
                "{role:?} joint {j} length {actual} expected {length}"
            );
        }
    }
    assert!(
        pose.joints.iter().all(|j| j.rotation.is_normalized()),
        "{role:?} invalid pose"
    );
}

fn thumb_surface(
    samples: &[Vertex],
    role: Role,
    bind: &[Vec3; N],
    j: &[Transform; N],
    i: usize,
    surface: impl Fn(Vec3) -> f32,
) {
    let off = samples
        .iter()
        .filter(|v| v.digit == i)
        .map(|v| surface(v.skinned(bind, j)))
        .fold(f32::INFINITY, f32::min);
    assert!(
        off.abs() < 0.00075,
        "{role:?} thumb {i} surface off by {off}"
    );
    let base = rig::HANDS + i * rig::DIGITS;
    let a = j[base + 1].translation - j[base].translation;
    let b = j[base + 2].translation - j[base + 1].translation;
    let bend = a.angle_between(b);
    assert!(
        (1.2..1.65).contains(&bend),
        "{role:?} thumb {i} bend {bend}"
    );
}

fn width(b: &[Vec3; N], hand: usize) -> f32 {
    let j = rig::HANDS + hand * rig::DIGITS;
    b[j + 3].distance(b[j + 12]) / 0.061
}

const TURNS: [f32; 5] = [-0.55, -0.26, 0., 0.26, 0.55];

/// Reference axes measured from the grip shells, in fork-local metres.
#[test]
fn both_gloves_follow_the_swept_bars_through_the_turn() {
    for look in cast::BIKE..cast::BIKE + cast::KITS {
        let skin = skin(look);
        let thumbs = thumbs(Role::Customer(look));
        let samples = vertices(cast::FILES[Role::Customer(look).costume().0 as usize]);
        for (kind, z, at, line) in [
            (
                VehicleType::Scooter,
                0.4786757,
                vec3(0.303, 0.97538, 0.20357),
                vec3(1., -0.0075, -0.285),
            ),
            (
                VehicleType::Motorcycle,
                0.4518331,
                vec3(0.33, 1.06896, 0.29472),
                vec3(1., -0.027, -0.3775),
            ),
        ] {
            let role = Role::Rider(kind, look);
            for steering in TURNS {
                let mut m = Motion::new(Vec3::ZERO, 0.);
                m.steering = steering;
                let mut pose = m.solve(role, &skin.bind);
                let held = hands::Held::new(role, &m, pose.prop, None);
                hands::articulate(
                    &mut pose.joints,
                    &skin.bind,
                    Transform::IDENTITY,
                    None,
                    held,
                );
                natural_reach(role, &pose, &skin.bind);
                let mut gap = [f32::INFINITY; 8];
                let distance = |p: Vec3, i: usize| {
                    let pivot = Vec3::Z * z;
                    let v = pivot + Quat::from_rotation_y(-steering) * (p - pivot);
                    let point = v.with_x(if i == 0 { v.x } else { -v.x }) - at;
                    let along = line.normalize();
                    point.reject_from_normalized(along).length() - 0.01745
                };
                for v in &samples {
                    let p = v.skinned(&skin.bind, &pose.joints);
                    gap[v.digit] = gap[v.digit].min(distance(p, v.digit / 4));
                }
                for i in 0..2 {
                    let thumb = pose.joints[rig::HANDS + i * rig::DIGITS + 2].translation;
                    let d = distance(thumb, i);
                    thumb_surface(&thumbs, role, &skin.bind, &pose.joints, i, |p| {
                        distance(p, i)
                    });
                    assert!(
                        (d - hands::PAD * width(&skin.bind, i)).abs() < 0.0002,
                        "{role:?} thumb {i}, {d}"
                    );
                }
                for (n, d) in gap.into_iter().enumerate() {
                    assert!(
                        d.abs() < 0.0012,
                        "{role:?} finger {n} gap {d} with steering {steering}"
                    );
                }
            }
        }
    }
}

#[test]
fn seated_drivers_reach_the_rim_with_both_hands_and_rest_heels_on_the_floor() {
    use VehicleType::*;
    for look in BODIES {
        let s = skin(look);
        let role = Role::Cabin(look);
        let thumbs = thumbs(role);
        for kind in [
            Compact, Sedan, Crossover, Suv, Pickup, Semi, Tractor, Firetruck, Bus, Speedboat,
            CamperVan,
        ] {
            // Drive both variants where the body, not just its paint, varies.
            for index in 0..=u32::from(matches!(kind, Sedan | Crossover | Suv)) {
                let car = Entity::from_raw_u32(index).unwrap();
                let (_, controls) = cabin::driver(kind, car, Transform::IDENTITY, look).unwrap();
                for angle in TURNS {
                    let mut m = Motion::new(Vec3::ZERO, 0.);
                    m.steering = angle;
                    m.cabin = Some(controls);
                    let mut pose = m.solve(role, &s.bind);
                    let h = hands::Held::new(role, &m, pose.prop, None);
                    hands::articulate(&mut pose.joints, &s.bind, Transform::IDENTITY, None, h);
                    natural_reach(role, &pose, &s.bind);
                    let soles = rig::sole_centers(role, &pose.joints);
                    for (i, sole) in soles.into_iter().enumerate() {
                        let (center, forward, inward) = cabin::hand(&controls, i, angle);
                        let palm = pose.joints[24 + 2 * i].translation;
                        let off = palm.distance(hands::driving_point(center, forward, inward));
                        assert!(
                            off < 0.0001,
                            "{role:?} {kind:?} turn {angle} palm {i} off by {off}"
                        );
                        let tip = pose.joints[rig::HANDS + i * rig::DIGITS + 2].translation;
                        let axis = forward.cross(inward);
                        let gap = (tip - center).reject_from_normalized(axis).length()
                            - (0.01745 + hands::PAD * width(&s.bind, i));
                        assert!(
                            gap.abs() < 0.0003,
                            "{role:?} {kind:?} turn {angle} thumb {i} off by {gap}"
                        );
                        let surface =
                            |p: Vec3| (p - center).reject_from_normalized(axis).length() - 0.01745;
                        thumb_surface(&thumbs, role, &s.bind, &pose.joints, i, surface);
                        let lift = sole.y - controls.foot[i].y;
                        assert!(
                            lift.abs() < 0.003,
                            "{role:?} {kind:?} heel {i} off by {lift}"
                        );
                    }
                }
            }
        }
    }
}

pub(in crate::live::people::handling) fn tool(
    role: Role,
    skin: &Skin,
    pose: &Pose,
    handles: [(Transform, f32); 2],
) {
    let fingers = vertices(cast::FILES[role.costume().0 as usize]);
    let opposing = thumbs(role);
    for (i, (at, r)) in handles.into_iter().enumerate() {
        let distance = |v: &Vertex| {
            let p = v.skinned(&skin.bind, &pose.joints);
            (p - at.translation)
                .reject_from_normalized(at.rotation * Vec3::Y)
                .length()
                - r
        };
        let mut gaps = [f32::INFINITY; 4];
        for v in fingers.iter().filter(|v| v.digit / 4 == i) {
            let j = v.digit % 4;
            gaps[j] = gaps[j].min(distance(v));
        }
        let thumb = opposing
            .iter()
            .filter(|v| v.digit == i)
            .map(distance)
            .fold(f32::INFINITY, f32::min);
        assert!(
            thumb.abs() < 0.0006 && gaps.iter().all(|d| d.abs() < 0.0006),
            "{role:?} hand {i}, thumb {thumb:.5}, fingers {gaps:.5?}"
        );
    }
}
