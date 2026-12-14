//! A single mesh, material and palette per human. The imported rest transforms
//! are translations. Each animated joint is solved in body space, including
//! hands and boots whose contact points come from the vehicle geometry.
use super::*;
use bevy::{
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    gltf::{Gltf, GltfMesh, GltfNode, GltfSkin},
    mesh::skinning::SkinnedMesh,
};

const MODELS: [&str; 8] = [
    "man-in-t-shirt",
    "woman-in-sweater",
    "business-woman",
    "teacher",
    "construction-worker",
    "female-mechanic",
    "hiker",
    "hoodie-teen",
];

#[derive(Resource)]
struct Wardrobe([Handle<Gltf>; MODELS.len()]);

pub(super) fn preload(mut commands: Commands, server: Res<AssetServer>) {
    commands.insert_resource(Wardrobe(
        MODELS.map(|name| server.load(format!("kw://v2/art/people/{name}.glb"))),
    ));
}

impl Role {
    fn costume(self) -> (usize, usize) {
        match self {
            Self::Customer(i) | Self::Cabin(i) => [
                (0, 0),
                (1, 0),
                (2, 0),
                (3, 0),
                (1, 1),
                (0, 1),
                (2, 1),
                (3, 1),
            ][i as usize],
            Self::Rider(VehicleType::Motorcycle) => (0, 2),
            Self::Rider(_) => (0, 3),
            Self::Technician(TechnicianGender::Male) => (4, 0),
            Self::Technician(TechnicianGender::Female) => (5, 0),
            Self::Robber(RobberVariant::Black) => (6, 0),
            Self::Robber(RobberVariant::Pink) => (6, 1),
            Self::Hacker(HackerVariant::Green) => (7, 0),
            Self::Hacker(HackerVariant::Purple) => (7, 1),
        }
    }
}

/// Prefer an unoccupied face and then a different outfit, keeping the seed
/// for tie breaking. Called once per arrival, never reassigning a parked driver.
pub(super) fn customer(seed: u8, active: impl Iterator<Item = Role>, skipper: bool) -> u8 {
    let mut faces = [0usize; 4];
    let mut looks = [0usize; 8];
    for role in active {
        if let Role::Customer(i) | Role::Cabin(i) = role {
            faces[role.costume().0] += 1;
            looks[i as usize] += 1;
        }
    }
    (0..8)
        .map(|n| (seed + n) % 8)
        // Use the casual outfits with flat shoes on the floating docks.
        .filter(|&i| !skipper || Role::Customer(i).costume().0 < 2)
        .min_by_key(|&i| (faces[Role::Customer(i).costume().0], looks[i as usize]))
        .unwrap()
}

#[derive(SystemParam)]
pub(super) struct Library<'w> {
    wardrobe: Res<'w, Wardrobe>,
    files: Res<'w, Assets<Gltf>>,
    skins: Res<'w, Assets<GltfSkin>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
}

// The first 24 slots match the source rig. The final four control fingers.
const LIMBS: usize = 24;
pub(super) const N: usize = LIMBS + 4;
pub(super) struct Skin {
    pub bind: [Vec3; N],
    pub joints: [Entity; N],
    pub body: Entity,
}

impl Library<'_> {
    pub(super) fn spawn(&self, commands: &mut Commands, role: Role) -> Option<Skin> {
        let (model, dye) = role.costume();
        let file = self.files.get(&self.wardrobe.0[model])?;
        let skin = self.skins.get(&file.skins[0])?;
        debug_assert_eq!(skin.joints.len(), N);
        let mesh = &self.meshes.get(&file.meshes[0])?.primitives[0];
        let mut bind = [Vec3::ZERO; N];
        for (p, handle) in bind.iter_mut().zip(&skin.joints) {
            *p = self.nodes.get(handle)?.transform.translation;
        }
        let joints = std::array::from_fn(|_| commands.spawn_empty().id());
        let body = commands
            .spawn((
                Mesh3d(mesh.mesh.clone()),
                MeshMaterial3d(file.materials[dye].clone()),
                SkinnedMesh {
                    inverse_bindposes: skin.inverse_bind_matrices.clone(),
                    joints: joints.to_vec(),
                },
                NoFrustumCulling,
                Pickable::IGNORE,
            ))
            .id();
        Some(Skin { bind, joints, body })
    }
}

pub(super) struct Pose {
    pub joints: [Transform; N],
    pub prop: Transform,
    pub cable: Transform,
}

pub(super) fn placed(p: Vec3, q: Quat) -> Transform {
    Transform::from_translation(p).with_rotation(q)
}

// Unequal segment lengths matter with these scans. A planted foot stays on
// its sole even as weight shifts and the opposite knee lifts.
pub(super) fn hinge(a: Vec3, b: Vec3, pole: Vec3, upper: f32, lower: f32) -> Vec3 {
    let v = b - a;
    let axis = v.normalize_or_zero();
    let x = (upper * upper - lower * lower + v.length_squared()) / (2. * v.length().max(0.001));
    let height = (upper * upper - x * x).max(0.).sqrt();
    a + axis * x + (pole - axis * axis.dot(pole)).normalize_or_zero() * height
}

pub(super) fn align(from: Vec3, to: Vec3) -> Quat {
    Quat::from_rotation_arc(from.normalize(), to.normalize())
}

struct Seat {
    saddle: Vec3,
    grip: Vec3,
    fork_z: f32,
    sole: Vec3,
    lean: f32,
}
impl Seat {
    // Rotate both contacts around the GLB fork origin, like traffic::bikes.
    fn hand(&self, side: f32, steering: f32) -> (Vec3, Vec3, f32) {
        let turn = Quat::from_rotation_y(steering);
        let pivot = Vec3::Z * self.fork_z;
        let point = self.grip * vec3(side, 1., 1.) + vec3(0., 0.026, 0.021);
        (
            pivot + turn * (point - pivot),
            turn * vec3(0., -0.17, 1.),
            1.,
        )
    }
}
fn seat(role: Role) -> Option<Seat> {
    match role {
        Role::Rider(VehicleType::Motorcycle) => Some(Seat {
            saddle: vec3(0., 0.841, -0.25),
            fork_z: 0.4518331,
            grip: vec3(0.33, 1.07, 0.30),
            sole: vec3(0.21, 0.32, -0.08),
            lean: 0.39,
        }),
        Role::Rider(_) => Some(Seat {
            saddle: vec3(0., 0.815, -0.24),
            fork_z: 0.4786757,
            grip: vec3(0.303, 0.976, 0.21),
            sole: vec3(0.145, 0.343, 0.05),
            lean: 0.19,
        }),
        _ => None,
    }
}

// Orient the palm as well as the forearm. The second axis is the direction
// in which the fingers close, e.g. downward around a horizontal handlebar.
pub(super) fn palm_frame(forward: Vec3, inside: Vec3) -> Quat {
    let x = forward.normalize();
    let z = x.cross(inside).normalize();
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
}

pub(super) fn blend(a: Transform, b: Transform, t: f32) -> Transform {
    placed(
        a.translation.lerp(b.translation, t),
        a.rotation.slerp(b.rotation, t),
    )
}

// The authoring clips are in-place. Sample by distance travelled, using
// the same frame pair for every joint. A complete cycle is two footsteps.
const RECORD: usize = 7 * 4;
const BANK: usize = (24 + 15) * LIMBS * RECORD;
pub(super) fn gait(role: Role, phase: f32, running: bool) -> Option<[Transform; LIMBS]> {
    let data: &[u8; BANK] = match role {
        Role::Technician(TechnicianGender::Male) => {
            include_bytes!("../../art/people/construction-worker.gait")
        }
        Role::Technician(TechnicianGender::Female) => {
            include_bytes!("../../art/people/female-mechanic.gait")
        }
        Role::Hacker(_) => include_bytes!("../../art/people/hoodie-teen.gait"),
        Role::Robber(_) => include_bytes!("../../art/people/hiker.gait"),
        _ => return None,
    };
    let (first, frames) = if running { (24, 15) } else { (0, 24) };
    let sample = phase.rem_euclid(TAU) * (frames as f32 / TAU);
    let bytes = LIMBS * RECORD;
    Some(sample_clip(
        &data[first * bytes..(first + frames) * bytes],
        sample,
    ))
}

fn sample_clip(data: &[u8], sample: f32) -> [Transform; LIMBS] {
    let frames = data.len() / (LIMBS * RECORD);
    std::array::from_fn(|joint| {
        let frame = |t: usize| {
            let start = (t % frames * LIMBS + joint) * RECORD;
            let [x, y, z, qx, qy, qz, qw] = std::array::from_fn(|k| {
                let pos = start + 4 * k;
                f32::from_le_bytes(data[pos..pos + 4].try_into().unwrap())
            });
            placed(vec3(x, y, z), Quat::from_xyzw(qx, qy, qz, qw))
        };
        blend(
            frame(sample as usize),
            frame(sample as usize + 1),
            sample.fract(),
        )
    })
}

pub(super) fn fingers(joints: &mut [Transform; N], bind: &[Vec3; N], side: f32, grasp: f32) {
    curl(joints, bind, side, grasp, grasp);
}

fn curl(joints: &mut [Transform; N], bind: &[Vec3; N], side: f32, grasp: f32, tip: f32) {
    let (wrist, k) = if side > 0. { (15, 24) } else { (23, 26) };
    let base = bind[k] - bind[wrist];
    let axis = base.cross(Vec3::X * (-side)).normalize();
    let hand = joints[wrist];
    let first = placed(
        hand.transform_point(base),
        hand.rotation * Quat::from_axis_angle(axis, grasp),
    );
    joints[k] = first;
    joints[k + 1] = placed(
        first.transform_point(bind[k + 1] - bind[k]),
        first.rotation * Quat::from_axis_angle(axis, tip),
    );
}

/// Aim the relaxed middle phalanx along the back of a flat device. Each
/// scan has a different rest angle, including the gloved technician.
fn edge_flex(bind: &[Vec3; N], side: f32, rake: f32) -> f32 {
    let (wrist, k) = if side > 0. { (15, 24) } else { (23, 26) };
    let frame = palm_frame(bind[k] - bind[wrist], Vec3::X * (-side));
    let finger = frame.inverse() * (bind[k + 1] - bind[k]);
    (std::f32::consts::FRAC_PI_2 - rake.atan() - finger.y.atan2(finger.x) - 0.089).clamp(0.45, 1.49)
}

const WALK_FRAMES: usize = 25;
const WALK_END: usize = 4 + WALK_FRAMES * LIMBS * RECORD;
const PATCH: usize = 8;

fn customer_walk(look: u8) -> &'static [u8] {
    // Walking customers use the same skins and dye variants as parked
    // drivers, with a measured two-step distance specific to each shoe.
    const CLIPS: [&[u8; WALK_END + 2 * PATCH * RECORD]; 4] = [
        include_bytes!("../../art/people/man-in-t-shirt.gait"),
        include_bytes!("../../art/people/woman-in-sweater.gait"),
        include_bytes!("../../art/people/business-woman.gait"),
        include_bytes!("../../art/people/teacher.gait"),
    ];
    CLIPS[Role::Customer(look).costume().0]
}

pub(super) fn sidewalk_clip(look: u8) -> (f32, &'static [u8]) {
    let bank = customer_walk(look);
    (
        f32::from_le_bytes(bank[..4].try_into().unwrap()),
        &bank[4..WALK_END],
    )
}

/// The same ankle and toe weights as the skin shader, in body space.
pub(super) fn treads(look: u8, joints: &[Transform; N]) -> [[Vec3; PATCH]; 2] {
    let data = &customer_walk(look)[WALK_END..];
    std::array::from_fn(|side| {
        let ankle = joints[3 + 4 * side];
        let toe = joints[4 + 4 * side];
        std::array::from_fn(|i| {
            let start = (side * PATCH + i) * RECORD;
            let [a, b, c, x, y, z, t] = std::array::from_fn(|k| {
                let j = start + 4 * k;
                f32::from_le_bytes(data[j..j + 4].try_into().unwrap())
            });
            ankle.translation.lerp(toe.translation, t)
                + ankle.rotation * vec3(a, b, c)
                + toe.rotation * vec3(x, y, z)
        })
    })
}

/// A rising heel transfers contact and its shadow to the ball of the shoe.
pub(super) fn sole_centers(look: u8, joints: &[Transform; N]) -> [Vec3; 2] {
    treads(look, joints).map(|patch| {
        let y = patch.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let mut center = Vec3::ZERO;
        let mut weight = 0.;
        for p in patch {
            let w = (1. - (p.y - y) / 0.027).max(0.);
            center += p * w;
            weight += w;
        }
        (center / weight).with_y(y)
    })
}

/// Contact pad measured on the distal finger mesh at a light press. Each
/// offset is expressed in the respective left or right terminal joint frame.
pub(super) fn fingertip(look: u8, left: bool) -> Vec3 {
    let pads = [
        [[0., -45., 9.], [-1., -45., 8.]],
        [[7., -37., 18.], [-7., -35., 17.]],
        [[6., -42., 17.], [-6., -38., 12.]],
        [[8., -58., 23.], [-8., -56., 26.]],
    ];
    Vec3::from_array(pads[Role::Customer(look).costume().0][usize::from(!left)]) * 0.001
}

/// In body space, facing +Z. Advance by distance along the path in unscaled
/// metres. A stopped walker holds their planted foot and arm swing together.
pub(super) fn pedestrian(look: u8, skin: &Skin, metres: f32) -> [Transform; N] {
    let (stride, clip) = sidewalk_clip(look);
    let phase = metres.rem_euclid(stride) / stride;
    let mut joints = [Transform::IDENTITY; N];
    joints[..LIMBS].copy_from_slice(&sample_clip(clip, phase * WALK_FRAMES as f32));
    // The rolling toe and descending heel can trade support between
    // authored frames. Settle onto the lower of the two actual treads.
    let [left, right] = sole_centers(look, &joints);
    for j in &mut joints[..LIMBS] {
        j.translation.y -= left.y.min(right.y);
    }
    // The source hands have rigid, straight fingers. Let them uncurl a
    // little on the forward swing without disturbing the wrist tracks.
    let swing = (TAU * phase).sin();
    for side in [1., -1.] {
        let relaxed = 0.185 + 0.015 * f32::from(look % 4);
        fingers(
            &mut joints,
            &skin.bind,
            side,
            relaxed + 0.038 * side * swing,
        );
    }
    joints
}

impl Motion {
    pub(super) fn solve(&self, role: Role, bind: &[Vec3; N]) -> Pose {
        let w = self.working;
        let walk = self.walking;
        let reach = (self.time * 3.81).sin();
        let breathe = (self.time * 1.83).sin();
        let scan = (self.time * 0.69)
            .sin()
            .lerp((self.time * 1.44).sin(), self.impatience);
        let rider = seat(role);
        let cabin = self.cabin.as_ref();
        let customer = matches!(role, Role::Customer(_));
        let phone = matches!(role, Role::Customer(0 | 2 | 5 | 6));
        let lead = if matches!(role, Role::Customer(2 | 5)) {
            1.
        } else {
            -1.
        };
        let shift = if phone {
            let wave = ((self.time * 0.54 + lead).sin() * 1.68).tanh();
            lead * 0.036 + wave * 0.047
        } else if customer {
            0.033 * scan
        } else {
            0.
        };
        // Hold the cup low, bring the rim to the lips, tip it and set it
        // back down. The hand is solved from the cup throughout the arc.
        // Vary the interval so a row of drivers doesn't act in unison.
        let (lift, sip) = if let Role::Customer(i) = role
            && !phone
        {
            let t = ((self.time - self.since).max(0.) - 0.39 - 0.11 * i as f32)
                .rem_euclid(6.6 + 0.42 * i as f32);
            let ease = |t: f32| {
                let u = t.clamp(0., 1.);
                u * u * (3. - 2. * u)
            };
            (
                ease(t / 0.75) * ease((2.05 - t) / 0.76),
                ease((t - 0.65) / 0.32) * ease((1.39 - t) / 0.29),
            )
        } else {
            (0., 0.)
        };
        let hacker = matches!(role, Role::Hacker(_));
        let thief = matches!(role, Role::Robber(_));
        let technician = matches!(role, Role::Technician(_));
        let work = if hacker {
            0.08
        } else if thief {
            0.78
        } else {
            0.15
        };
        let crouch = w * work;
        let pelvis = if cabin.is_some() {
            Vec3::Y * (bind[0].y - bind[1].y + 0.071)
        } else if let Some(bike) = &rider {
            bike.saddle + Vec3::Y * (bind[0].y - bind[1].y + 0.061)
        } else {
            bind[0]
                + vec3(
                    shift,
                    -0.178 * crouch - 0.005 + 0.003 * breathe - shift.abs() * 0.124,
                    -0.082 * crouch,
                )
        };
        let lean = rider
            .as_ref()
            .map_or(w * (0.106 + 0.045 * reach) + 0.423 * crouch, |bike| {
                bike.lean
            });
        // Shift attention between the display and handheld device. Keep a
        // reader's wrists, shoulders and gaze directed at the same object.
        let glance = (((self.time * 0.89)
            .sin()
            .lerp((self.time * 1.49).sin(), self.impatience)
            - 0.49)
            * 2.)
            .clamp(0., 1.);
        let tablet_turn = if hacker { -0.315 * w } else { 0. };
        // A rigid torso would stretch the outside arm as the bike turns.
        // Rotate the shoulders with the fork and lean over the bars at lock.
        let chest = if let Some(cab) = cabin {
            let reach = (cab.grips[0].z - 0.46).clamp(0., 0.28);
            Quat::from_rotation_x(reach * 0.84) * Quat::from_rotation_y(self.steering * 0.22)
        } else if rider.is_some() {
            let turn = self.steering;
            Quat::from_rotation_z(turn * 0.18)
                * Quat::from_rotation_x(lean + turn * turn * 0.58)
                * Quat::from_rotation_y(turn * 0.93)
        } else if phone {
            Quat::from_rotation_y(lead * 0.167 + 0.116 * scan)
                * Quat::from_rotation_z(shift * 0.89)
                * Quat::from_rotation_x(0.098 + 0.012 * breathe - 0.091 * glance)
        } else {
            Quat::from_rotation_x(lean) * Quat::from_rotation_y(0.043 * scan + tablet_turn * 0.63)
        };

        let look = if rider.is_some() || cabin.is_some() {
            0.06
        } else if customer && !phone {
            0.034 + 0.079 * lift - 0.194 * sip
        } else if phone {
            0.549 + 0.054 * scan - 0.501 * glance
        } else if hacker {
            (0.33 - 0.213 * glance) * w
        } else {
            (lean + 0.085 * w).min(0.55)
        };
        let yaw =
            scan * if customer && !phone {
                0.42 - 0.378 * lift
            } else {
                0.077
            } + if hacker {
                tablet_turn * (1.15 - 0.72 * glance)
            } else if phone {
                lead * (0.157 - 0.825 * glance)
            } else if rider.is_some() || cabin.is_some() {
                self.steering * 0.56 + 0.135 * glance
            } else {
                0.
            };
        let head = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(look);
        let mut joints = bind.map(|p| placed(pelvis + chest * (p - bind[0]), chest));
        joints[0] = placed(pelvis, Quat::IDENTITY);
        let neck = joints[17].translation
            - if rider.is_some() {
                Vec3::Y * 0.024
            } else {
                Vec3::ZERO
            };
        for k in 17..20 {
            joints[k] = placed(neck + head * (bind[k] - bind[17]), head);
        }

        // Device frames use +Z for the back of the display. The glass points
        // up and back at the operator. The right hand supports its lower edge.
        let device = if technician {
            vec3(-0.17, neck.y - 0.317 + 0.012 * reach, 0.326)
        } else if hacker {
            vec3(-0.29, 0.85, 0.12).lerp(vec3(-0.126, neck.y - 0.235 + 0.013 * reach, 0.363), w)
        } else if phone {
            vec3(
                neck.x + lead * 0.059,
                neck.y - 0.244 + 0.026 * scan - 0.109 * glance,
                0.358 - 0.07 * glance,
            )
        } else {
            vec3(-0.18, neck.y - 0.407 + 0.031 * breathe, 0.315)
        };
        let mut prop = placed(
            device,
            Quat::from_rotation_y(if phone {
                0.142 * lead + 0.033 * scan
            } else {
                tablet_turn
            }) * Quat::from_rotation_x(if technician {
                0.518
            } else if hacker {
                (0.362 + 0.037 * breathe) * w
            } else if phone {
                0.514 + 0.126 * glance
            } else {
                0.
            }),
        );
        if lift > 0. {
            // Local offsets follow each mesh's face relative to the head
            // pivot. The teacher's jaw projects farther than the sweater
            // model's. Hold the 42 mm rolled rim against the near edge.
            let depth = if role.costume().0 == 3 { 0.201 } else { 0.112 };
            let mouth = neck + head * vec3(0., 0.035, depth);
            let tilt = Quat::from_rotation_x(-0.21 * lift - 0.43 * sip);
            let target = mouth - tilt * vec3(0., 0.087, -0.042);
            let away = 0.058 * (lift * std::f32::consts::PI).sin();
            prop = placed(device.lerp(target, lift) + Vec3::Z * away, tilt);
        }
        for (side, leg, arm, knuckle) in [(1., 1, 13, 24), (-1., 5, 21, 26)] {
            let reflect = vec3(side, 1., 1.);
            let hip = pelvis + bind[leg] - bind[0];
            let foot = bind[leg + 2];
            let side_index = usize::from(side < 0.);
            let ankle = if let Some(cab) = cabin {
                cab.foot[side_index] + Vec3::Y * foot.y
            } else if let Some(bike) = &rider {
                bike.sole * reflect + Vec3::Y * foot.y
            } else {
                foot + vec3(
                    -0.024 * side,
                    0.,
                    side * (0.132 * crouch + if customer { 0.066 } else { 0. }),
                )
            };
            let thigh = bind[leg + 1] - bind[leg];
            let shin = foot - bind[leg + 1];
            let knee = hinge(
                hip,
                ankle,
                vec3(side * if rider.is_some() { 0.285 } else { 0.055 }, 0., 1.),
                thigh.length(),
                shin.length(),
            );
            joints[leg] = placed(hip, align(thigh, knee - hip));
            joints[leg + 1] = placed(knee, align(shin, ankle - knee));
            let shoe = Quat::from_rotation_y(0.051 * side);
            joints[leg + 2] = placed(ankle, shoe);
            joints[leg + 3] = placed(ankle + shoe * (bind[leg + 3] - foot), shoe);

            let shoulder = joints[arm].translation;
            let upper = bind[arm + 1] - bind[arm];
            let lower = bind[arm + 2] - bind[arm + 1];
            let swing = if customer {
                0.032 * scan - 0.075 * lift
            } else {
                0.
            };
            let down = vec3(side * 0.144, -1., 0.081 + swing).normalize();
            let reach_length = upper.length() + lower.length();
            let relaxed = shoulder + down * reach_length * 0.972;
            let edge = prop.rotation * vec3(-side * 0.71, 0.189, 1.);
            let (palm, point, mix) = if let Some(cab) = cabin {
                let hub = (cab.grips[0] + cab.grips[1]) * 0.5;
                let turn = Quat::from_rotation_z(-0.72 * self.steering);
                let grip =
                    hub + turn * (cab.grips[side_index] - hub + vec3(0.024 * side, 0., 0.023));
                (grip, vec3(side * 0.12, 0., 1.), 1.)
            } else if let Some(bike) = &rider {
                bike.hand(side, self.steering)
            } else if hacker {
                let contact =
                    prop.transform_point(vec3(side * 0.146, -0.028 + 0.012 * side, 0.016));
                (contact, edge, w)
            } else if phone {
                // Stagger the hands on the narrow case. The left fingers
                // wrap its upper half, the right hand cups the lower edge.
                (
                    prop.transform_point(vec3(
                        side * 0.05,
                        0.005 + 0.036 * side + 0.003 * reach,
                        0.012,
                    )),
                    edge,
                    1.,
                )
            } else if customer && side < 0. {
                (
                    prop.transform_point(vec3(-0.059, -0.006, 0.019)),
                    prop.rotation * vec3(0.55, 0.17, 1.),
                    1.,
                )
            } else if customer {
                (Vec3::ZERO, Vec3::Z, 0.)
            } else if technician && side < 0. {
                (prop.transform_point(vec3(-0.068, -0.015, 0.038)), edge, w)
            } else if technician {
                // Reach the screen with fingertips, leaving the wrist free.
                (
                    self.touch + vec3(0.029, 0.01 * reach, -0.092 - 0.013 * reach),
                    vec3(-0.29, 0.07, 1.),
                    w,
                )
            } else if side > 0. {
                (
                    self.touch + vec3(0.021, 0.04 * reach, -0.054),
                    vec3(-0.18, -0.13, 1.),
                    w,
                )
            } else {
                (
                    self.brace + vec3(-0.025, 0.021 * reach, -0.074),
                    vec3(0.16, 0.08, 1.),
                    w,
                )
            };
            let direction = down.lerp(point.normalize(), mix).normalize();
            let rest = bind[knuckle] - bind[arm + 2];
            let inward = Vec3::X * (-side);
            let normal = if rider.is_some() {
                Vec3::NEG_Y
            } else if hacker || phone || technician && side < 0. {
                prop.rotation * (inward - Vec3::Z * 0.49)
            } else {
                inward
            };
            let rotation = palm_frame(direction, normal) * palm_frame(rest, inward).inverse();
            let wrist = relaxed.lerp(palm - rotation * rest, mix);
            let elbow = hinge(
                shoulder,
                wrist,
                vec3(0.47 * side, -0.76, -1.),
                upper.length(),
                lower.length(),
            );
            joints[arm] = placed(shoulder, align(upper, elbow - shoulder));
            joints[arm + 1] = placed(elbow, align(lower, wrist - elbow));
            joints[arm + 2] = placed(wrist, rotation);
        }
        if walk > 0.001
            && let Some(frames) = gait(role, self.stride, self.rush > 0.5)
        {
            for (joint, frame) in joints.iter_mut().zip(frames) {
                *joint = blend(*joint, frame, walk);
            }
        }
        // Two bends per hand. Keep the thumb on the opposite side of the
        // grasp. Idle fingers have a subtle curve even without a prop.
        for side in [1., -1.] {
            if phone || hacker || technician && side < 0. {
                let contact = if phone { 1. } else { w * (1. - walk) };
                let grip = edge_flex(bind, side, 0.71);
                curl(
                    &mut joints,
                    bind,
                    side,
                    0.18f32.lerp(grip, contact),
                    0.18f32.lerp(0.056, contact),
                );
                continue;
            }
            let grasp = if rider.is_some() || cabin.is_some() {
                1.16
            } else if customer && side < 0. {
                0.89
            } else if thief && side > 0. {
                0.21 + 0.78 * w
            } else {
                0.17 + 0.22 * self.rush * walk
            };
            fingers(&mut joints, bind, side, grasp);
        }
        let prop = if (hacker || technician) && w < 0.999 {
            let hand = joints[26];
            blend(
                placed(
                    hand.translation + vec3(0., -0.022, 0.),
                    Quat::from_rotation_y(TAU * 0.25),
                ),
                prop,
                w,
            )
        } else {
            prop
        };
        let cable = joints[11].mul_transform(Transform::from_xyz(0., -0.14, -0.459));
        Pose {
            joints,
            prop,
            cable,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_arrivals_cycle_through_faces_and_clothes() {
        let mut active = Vec::new();
        for _ in 0..8 {
            let variant = customer(0, active.iter().copied(), false);
            let role = Role::Customer(variant);
            if active.len() < 4 {
                assert!(!active.iter().any(|r| r.costume().0 == role.costume().0));
            }
            assert!(!active.contains(&role));
            active.push(role);
        }
    }

    #[test]
    fn locomotion_palettes_wrap_for_all_speeds_and_walking_roles() {
        for role in [
            Role::Technician(TechnicianGender::Male),
            Role::Technician(TechnicianGender::Female),
            Role::Robber(RobberVariant::Pink),
            Role::Hacker(HackerVariant::Green),
        ] {
            for running in [false, true] {
                let start = gait(role, 0., running).unwrap();
                assert_eq!(start, gait(role, TAU, running).unwrap());
                for k in 0..97 {
                    let sample = gait(role, k as f32 * TAU / 97., running).unwrap();
                    assert!(
                        sample
                            .iter()
                            .all(|j| j.is_finite() && j.rotation.is_normalized())
                    );
                    assert!((0.75..1.20).contains(&sample[0].translation.y));
                }
            }
        }
    }

    #[test]
    fn sidewalk_walk_keeps_each_support_foot_planted_across_the_loop() {
        let skin = Skin {
            bind: sample_bind(),
            joints: [Entity::PLACEHOLDER; N],
            body: Entity::PLACEHOLDER,
        };
        for look in 0..8 {
            let (stride, _) = sidewalk_clip(look);
            assert!((1.25..1.70).contains(&stride));
            let start = pedestrian(look, &skin, 0.);
            assert_eq!(start, pedestrian(look, &skin, stride));
            // Flat-sole intervals, excluding heel strike and toe-off.
            // Right stance spans the seam from frame 24 back to frame 0.
            for (foot, frame) in [(3, 8.), (7, 20.)] {
                let planted = |i: f32| {
                    let metres = (frame + i) * stride / WALK_FRAMES as f32;
                    let pose = pedestrian(look, &skin, metres);
                    assert!(pose.iter().all(Transform::is_finite));
                    pose[foot].translation + Vec3::Z * metres
                };
                let anchor = planted(0.);
                for i in 1..=28 {
                    assert!(anchor.distance(planted(i as f32 * 0.25)) < 0.009);
                }
            }
        }
    }

    #[test]
    fn hinge_respects_unequal_lengths_and_bend_plane() {
        let a = vec3(0.1, 0.91, 0.);
        let b = vec3(0.12, 0.24, 0.22);
        let k = hinge(a, b, Vec3::Z, 0.4, 0.35);
        assert!((a.distance(k) - 0.4).abs() < 1e-5);
        assert!((b.distance(k) - 0.35).abs() < 1e-5);
        assert!(k.z > 0.15);
    }
    fn sample_bind() -> [Vec3; N] {
        let mut bind = [Vec3::ZERO; N];
        bind[0] = vec3(0., 0.98, 0.);
        bind[17] = vec3(0., 1.505, -0.025);
        for (s, leg, arm) in [(1., 1, 13), (-1., 5, 21)] {
            bind[leg] = vec3(0.1 * s, 0.89, 0.);
            bind[leg + 1] = vec3(0.14 * s, 0.51, 0.07);
            bind[leg + 2] = vec3(0.16 * s, 0.15, 0.04);
            bind[arm] = vec3(0.2 * s, 1.38, -0.02);
            bind[arm + 1] = vec3(0.31 * s, 1.15, -0.03);
            bind[arm + 2] = vec3(0.48 * s, 0.95, 0.01);
            let k = if s > 0. { 24 } else { 26 };
            bind[k] = bind[arm + 2] + vec3(0.044 * s, -0.105, 0.015);
            bind[k + 1] = bind[k] + vec3(0.01 * s, -0.047, -0.02);
        }
        bind
    }

    #[test]
    fn drinking_keeps_the_lid_at_the_mouth_and_the_hand_on_the_sleeve() {
        let bind = sample_bind();
        for (variant, depth) in [(1, 0.112), (3, 0.201), (4, 0.112), (7, 0.201)] {
            let role = Role::Customer(variant);
            let mut motion = Motion::new(Vec3::ZERO, 0.);
            let start = 0.39 + 0.11 * f32::from(variant);
            motion.time = start;
            let mut old = motion.solve(role, &bind).prop.translation;
            for frame in 0..=130 {
                let elapsed = frame as f32 / 60.;
                motion.time = start + elapsed;
                let pose = motion.solve(role, &bind);
                let palm = pose.joints[26].translation;
                assert!(
                    palm.distance(pose.prop.transform_point(vec3(-0.059, -0.006, 0.019))) < 0.001
                );
                assert!(
                    old.distance(pose.prop.translation) < 0.024,
                    "customer {variant} frame {frame}"
                );
                if (0.76..1.27).contains(&elapsed) {
                    let lips = pose.joints[17].transform_point(vec3(0., 0.035, depth));
                    let rim = pose.prop.transform_point(vec3(0., 0.087, -0.042));
                    assert!(lips.distance(rim) < 0.001);
                }
                old = pose.prop.translation;
            }
        }
    }

    #[test]
    fn glancing_up_from_the_tablet_keeps_both_hands_on_its_edges() {
        let bind = sample_bind();
        let mut motion = Motion::new(Vec3::ZERO, 0.);
        motion.working = 1.;
        let mut down = Vec3::ZERO;
        for frame in 0..=16 {
            motion.time = frame as f32 * TAU / (64. * 0.89);
            let pose = motion.solve(Role::Hacker(HackerVariant::Green), &bind);
            let head = pose.joints[17];
            let gaze = head.rotation * Vec3::Z;
            if frame == 0 {
                let device = (pose.prop.translation - head.translation).normalize();
                assert!(gaze.dot(device) > 0.9);
                down = gaze;
            } else if frame == 16 {
                assert!(gaze.y > down.y + 0.15);
            }
            for (side, k) in [(1., 24), (-1., 26)] {
                let local = pose.prop.rotation.inverse()
                    * (pose.joints[k].translation - pose.prop.translation);
                // Check the 268 × 182 × 16 mm tablet with room for fingers.
                assert!((local.x * side - 0.134).abs() < 0.016);
                assert!(local.y.abs() < 0.091 && local.z.abs() < 0.022);
            }
        }
    }

    #[test]
    fn solve_uses_both_handlebars_and_boot_rest_heights() {
        let bind = sample_bind();
        for vehicle in [VehicleType::Motorcycle, VehicleType::Scooter] {
            let role = Role::Rider(vehicle);
            let bike = seat(role).unwrap();
            for angle in [-0.55, -0.27, 0., 0.27, 0.55] {
                let mut motion = Motion::new(Vec3::ZERO, 3.);
                motion.steering = angle;
                let pose = motion.solve(role, &bind);
                for (s, leg, arm) in [(1., 1, 13), (-1., 5, 21)] {
                    let k = if arm == 13 { 24 } else { 26 };
                    let pivot = Vec3::Z * bike.fork_z;
                    let center = pivot
                        + Quat::from_rotation_y(-angle) * (pose.joints[k].translation - pivot)
                        - vec3(0., 0.026, 0.021);
                    assert!(center.distance(bike.grip * vec3(s, 1., 1.)) < 1e-4);
                    assert!(pose.joints[k + 1].translation.y < bike.grip.y);
                    assert!((pose.joints[leg + 2].translation.y - 0.15 - bike.sole.y).abs() < 1e-4);
                }
                assert!(pose.joints.iter().all(Transform::is_finite));
            }
        }
    }
}
