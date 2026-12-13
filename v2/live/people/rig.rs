//! A single mesh, material and palette per human. The imported rest transforms
//! are translations. Each animated joint is solved in body space, including
//! hands and boots whose contact points come from the vehicle geometry.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    ecs::system::SystemParam,
    gltf::{Gltf, GltfLoaderSettings, GltfMesh, GltfNode, GltfSkin},
    mesh::skinning::SkinnedMesh,
};

use super::cast::FILES;
mod winter;

#[derive(Resource, Default)]
struct Wardrobe {
    files: [std::sync::OnceLock<Handle<Gltf>>; FILES.len()],
    winter: winter::Rack,
}

impl Wardrobe {
    fn outfit(&self, server: &AssetServer, index: usize) -> &Handle<Gltf> {
        self.files[index].get_or_init(|| {
            // The rehearsal makes a private speaking copy of Pat's mesh.
            // Other actors can release their vertex data after upload.
            let speaking = index == super::cast::Model::Foreman as usize
                && crate::live::dirtworks::film::enabled();
            server
                .load_builder()
                .with_settings(move |settings: &mut GltfLoaderSettings| {
                    settings.load_meshes = if speaking {
                        RenderAssetUsages::all()
                    } else {
                        RenderAssetUsages::RENDER_WORLD
                    };
                    settings.load_materials = RenderAssetUsages::RENDER_WORLD;
                })
                .load(format!("kw://v2/art/people/{}.glb", FILES[index]))
        })
    }
}

pub(super) fn preload(mut commands: Commands, server: Res<AssetServer>) {
    let wardrobe = Wardrobe::default();
    // Desktop also uses this library for the full cast and contact tests.
    // Web requests a body only for an actor actually present on the map.
    if !cfg!(target_arch = "wasm32") {
        for i in 0..FILES.len() {
            wardrobe.outfit(&server, i);
        }
    }
    commands.insert_resource(wardrobe);
}

#[derive(SystemParam)]
pub(super) struct Library<'w> {
    wardrobe: Res<'w, Wardrobe>,
    sites: Option<Res<'w, MultiSiteManager>>,
    server: Res<'w, AssetServer>,
    surfaces: Res<'w, crate::live::models::Surfaces>,
    files: Res<'w, Assets<Gltf>>,
    skins: Res<'w, Assets<GltfSkin>>,
    nodes: Res<'w, Assets<GltfNode>>,
    meshes: Res<'w, Assets<GltfMesh>>,
}

// 24 animated body joints, two grip guides per palm, then both hands.
// The final 30 joints are shared by every role, including passers-by.
const LIMBS: usize = 24;
pub(super) const HANDS: usize = LIMBS + 4;
pub(super) const DIGITS: usize = 15;
pub(super) const N: usize = HANDS + 2 * DIGITS;
pub(super) struct Skin {
    pub bind: [Vec3; N],
    pub joints: [Entity; N],
    pub body: Entity,
}

impl Library<'_> {
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn ready(&self) -> bool {
        self.wardrobe
            .files
            .iter()
            .all(|h| h.get().is_some_and(|file| self.files.get(file).is_some()))
    }

    pub(super) fn spawn(&self, commands: &mut Commands, role: Role) -> Option<Skin> {
        self.layered(commands, role, None)
    }

    pub(super) fn outdoor(
        &self,
        commands: &mut Commands,
        role: Role,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Option<Skin> {
        let snow = self
            .sites
            .as_ref()
            .and_then(|s| s.active_site())
            .is_some_and(|s| s.archetype == kilowatt_tycoon::resources::SiteArchetype::Frostpeak);
        self.layered(commands, role, snow.then_some((meshes, materials)))
    }

    fn layered(
        &self,
        commands: &mut Commands,
        role: Role,
        layers: Option<(&mut Assets<Mesh>, &mut Assets<StandardMaterial>)>,
    ) -> Option<Skin> {
        let (model, dye) = role.costume();
        let file = self
            .files
            .get(self.wardrobe.outfit(&self.server, model as usize))?;
        let skin = self.skins.get(&file.skins[0])?;
        debug_assert_eq!(skin.joints.len(), N);
        let mesh = &self.meshes.get(&file.meshes[0])?.primitives[0];
        let mut bind = [Vec3::ZERO; N];
        for (p, handle) in bind.iter_mut().zip(&skin.joints) {
            *p = self.nodes.get(handle)?.transform.translation;
        }
        let joints = std::array::from_fn(|_| commands.spawn_empty().id());
        let rig = || SkinnedMesh {
            inverse_bindposes: skin.inverse_bind_matrices.clone(),
            joints: joints.to_vec(),
        };
        let body = commands
            .spawn((
                Mesh3d(mesh.mesh.clone()),
                MeshMaterial3d(self.surfaces.get(&file.materials[dye]).clone()),
                rig(),
                NoFrustumCulling,
                Pickable::IGNORE,
            ))
            .id();
        // The coat shares the animated joints. Parenting it to the original
        // mesh keeps its visibility and lifetime in sync with the actor.
        if let Some((meshes, materials)) = layers
            && let Some(outfit) = self.wardrobe.winter.outfit(role, &bind, meshes, materials)
        {
            commands.spawn((
                ChildOf(body),
                outfit,
                rig(),
                NoFrustumCulling,
                Pickable::IGNORE,
            ));
        }
        Some(Skin { bind, joints, body })
    }
}

#[derive(Resource)]
pub(super) struct Shade(Handle<Mesh>, Handle<StandardMaterial>);

impl FromWorld for Shade {
    fn from_world(world: &mut World) -> Self {
        let image = world
            .resource::<AssetServer>()
            .load("kw://v2/art/contact.png");
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Plane3d::default().mesh().size(0.314, 0.481));
        let surface = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color_texture: Some(image),
                base_color: Color::WHITE.with_alpha(0.55),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
        Self(mesh, surface)
    }
}

impl Shade {
    pub(super) fn spawn(&self, commands: &mut Commands) -> Entity {
        commands
            .spawn((
                Mesh3d(self.0.clone()),
                MeshMaterial3d(self.1.clone()),
                bevy::light::NotShadowCaster,
                Pickable::IGNORE,
            ))
            .id()
    }
}

/// Separate, floor-aligned contact for each shoe. Transfer weight from
/// the heel to the ball of the foot and fade as the shoe leaves the ground.
pub(super) fn shade(
    role: Role,
    joints: &[Transform; N],
    root: Transform,
    floor: impl Fn(Vec3) -> f32,
    clearance: f32,
) -> [Transform; 2] {
    let feet = sole_centers(role, joints);
    std::array::from_fn(|i| {
        let center = root.transform_point(feet[i]);
        let floor = floor(center);
        let weight = 1. - ((center.y - floor - 0.009) / 0.101).clamp(0., 1.);
        let forward = root.rotation * joints[3 + 4 * i].rotation * Vec3::Z;
        placed(
            center.with_y(floor + clearance),
            Quat::from_rotation_y(forward.x.atan2(forward.z)),
        )
        .with_scale(Vec3::splat(weight.max(0.012)) * root.scale)
    })
}

pub(super) struct Pose {
    pub joints: [Transform; N],
    pub prop: Transform,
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
    sweep: Vec3,
    sole: Vec3,
    lean: f32,
}
impl Seat {
    // Rotate both contacts around the GLB fork origin, like traffic::bikes.
    fn hand(&self, side: f32, steering: f32) -> (Vec3, Vec3, Vec3) {
        let turn = Quat::from_rotation_y(steering);
        let pivot = Vec3::Z * self.fork_z;
        let center = pivot + turn * (self.grip * vec3(side, 1., 1.) - pivot);
        let axis = (turn * (self.sweep * vec3(side, 1., 1.))).normalize();
        let down = Vec3::NEG_Y.reject_from_normalized(axis).normalize();
        let line = down.cross(axis) * side;
        let tilt = Quat::from_axis_angle(axis, side * 0.17);
        (center, tilt * line, tilt * down)
    }
}
fn seat(role: Role) -> Option<Seat> {
    match role {
        Role::Rider(VehicleType::Snowmobile, _) => Some(Seat {
            saddle: vec3(0., 0.817, -0.25),
            fork_z: 0.397,
            grip: vec3(0.339, 1.095, 0.235),
            sweep: vec3(1., 0., -0.24),
            sole: vec3(0.245, 0.306, -0.047),
            lean: 0.29,
        }),
        Role::Rider(VehicleType::Motorcycle, _) => Some(Seat {
            saddle: vec3(0., 0.841, -0.25),
            fork_z: 0.4518331,
            // Cylinder fit to the Grip primitive in the raked fork frame.
            grip: vec3(0.33, 1.06896, 0.29472),
            sweep: vec3(1., -0.027, -0.3775),
            sole: vec3(0.21, 0.32, -0.08),
            lean: 0.39,
        }),
        Role::Rider(..) => Some(Seat {
            saddle: vec3(0., 0.815, -0.24),
            fork_z: 0.4786757,
            grip: vec3(0.303, 0.97538, 0.20357),
            sweep: vec3(1., -0.0075, -0.285),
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
const WALK_FRAMES: usize = 25;
const RUN_FRAMES: usize = 15;
const WALK_END: usize = 4 + WALK_FRAMES * LIMBS * RECORD;
const PATCH: usize = 8;
const MOUTH: usize = WALK_END + 2 * PATCH * RECORD;
const RUN: usize = MOUTH + 4 * 4;

fn f32_at(data: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn clip(role: Role, running: bool) -> (f32, &'static [u8]) {
    // Every rig has a measured walk, contact patches and lip offset.
    // Staff and troublemakers also have a running clip in the same file.
    let data = role.costume().0.gait();
    let (first, end) = if running {
        (RUN, RUN + 4 + RUN_FRAMES * LIMBS * RECORD)
    } else {
        (0, WALK_END)
    };
    (f32_at(data, first), &data[first + 4..end])
}

pub(super) fn stride(role: Role, running: bool) -> f32 {
    clip(role, running).0
}

pub(super) fn clearance(look: u8) -> f32 {
    f32_at(Role::Customer(look).costume().0.gait(), MOUTH + 12)
}

fn lips(role: Role) -> Vec3 {
    let data = role.costume().0.gait();
    Vec3::from_array(std::array::from_fn(|i| f32_at(data, MOUTH + i * 4)))
}

pub(super) fn gait(role: Role, phase: f32, running: bool) -> Option<[Transform; LIMBS]> {
    if !matches!(
        role,
        Role::Technician(_) | Role::Robber(_) | Role::Hacker(_)
    ) {
        return None;
    }
    let (_, data) = clip(role, running);
    let frames = if running { RUN_FRAMES } else { WALK_FRAMES };
    let sample = phase.rem_euclid(TAU) * (frames as f32 / TAU);
    Some(grounded_clip(role, data, sample, running))
}

fn grounded_clip(role: Role, data: &[u8], sample: f32, running: bool) -> [Transform; LIMBS] {
    let mut joints = sample_clip(data, sample);
    let height = outsole(role, &joints)
        .map(|shoe| shoe.into_iter().map(|p| p.y).fold(f32::INFINITY, f32::min));
    let mut floor = height[0].min(height[1]);
    if running {
        // Retain the two flight phases, including at the loop boundary.
        floor = floor.min(0.);
    } else {
        // A rolling toe on the unloaded leg can dip below the planted
        // tread between keys. Give it clearance without lifting the hip.
        for (foot, start) in [(0, 8.), (1, 20.)] {
            let phase = (sample - start + 6.).rem_euclid(WALK_FRAMES as f32) - 6.;
            let load = (1. - (-phase).max(phase - 7.)).clamp(0., 1.);
            floor = floor.lerp(height[foot], load * load * (3. - 2. * load));
        }
        for (foot, h) in height.into_iter().enumerate() {
            let lift = (floor - h).max(0.);
            if lift > 0. {
                let i = 3 + 4 * foot;
                let shin = joints[i].translation - joints[i - 1].translation;
                joints[i - 1].rotation =
                    align(shin, shin + Vec3::Y * lift) * joints[i - 1].rotation;
                joints[i].translation.y += lift;
                joints[i + 1].translation.y += lift;
            }
        }
    }
    for j in &mut joints {
        j.translation.y -= floor;
    }
    joints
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

pub(super) fn sidewalk_clip(look: u8) -> (f32, &'static [u8]) {
    clip(Role::Customer(look), false)
}

/// The same ankle and toe weights as the skin shader, in body space.
pub(super) fn treads(look: u8, joints: &[Transform; N]) -> [[Vec3; PATCH]; 2] {
    outsole(Role::Customer(look), joints)
}

fn outsole(role: Role, joints: &[Transform]) -> [[Vec3; PATCH]; 2] {
    let data = &role.costume().0.gait()[WALK_END..MOUTH];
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
pub(super) fn sole_centers(role: Role, joints: &[Transform; N]) -> [Vec3; 2] {
    outsole(role, joints).map(|patch| {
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

/// In body space, facing +Z. Advance by distance along the path in unscaled
/// metres. A stopped walker holds their planted foot and arm swing together.
pub(super) fn pedestrian(look: u8, skin: &Skin, metres: f32) -> [Transform; N] {
    let (stride, clip) = sidewalk_clip(look);
    let phase = metres.rem_euclid(stride) / stride;
    let mut joints = [Transform::IDENTITY; N];
    joints[..LIMBS].copy_from_slice(&grounded_clip(
        Role::Customer(look),
        clip,
        phase * WALK_FRAMES as f32,
        false,
    ));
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
        let phone = role.phone();
        let lead = if matches!(role, Role::Customer(2 | 11 | 14)) {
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
        // A short driver sits further forward on the saddle or seat rail.
        // Keep the same fixed grips, pedal positions and fork pivot.
        let arm_span = bind[13].distance(bind[14]) + bind[14].distance(bind[15]);
        let short = (0.51 - arm_span).clamp(0., 0.085);
        let pelvis = if let Some(seat) = cabin {
            let rail =
                ((seat.grips[0].z - arm_span) * 0.71 + 0.029 + short * 0.29).clamp(0., 0.145);
            Vec3::Y * (bind[0].y - bind[1].y + 0.071) + Vec3::Z * rail
        } else if let Some(bike) = &rider {
            bike.saddle
                + Vec3::Y * (bind[0].y - bind[1].y + 0.061 + self.unweight)
                + Vec3::Z * short * 0.46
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
                bike.lean + self.unweight * 1.43 + short * (0.92 + 1.3 * self.steering.abs())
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
            cabin::posture(cab, pelvis, bind, self.steering)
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
            // Hold the rolled lid against this face through the sip.
            let mouth = neck + head * lips(role);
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
                // Plant the heel on the actual floor. A shorter leg can
                // rest further back without moving the knee or the pedal.
                let mut sole = cab.foot[side_index] + Vec3::Y * foot.y;
                let leg_span = bind[leg].distance(bind[leg + 1]) + bind[leg + 1].distance(foot);
                let room = (0.944 * leg_span).powi(2) - (sole - hip).xy().length_squared();
                sole.z = sole.z.min(hip.z + room.max(0.).sqrt());
                sole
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
            let controls = if let Some(cab) = cabin {
                Some(cabin::hand(cab, side_index, self.steering))
            } else {
                rider.as_ref().map(|bike| bike.hand(side, self.steering))
            };
            let (palm, point, mix) = if let Some((center, along, inward)) = controls {
                (hands::driving_point(center, along, inward), along, 1.)
            } else if hacker {
                let contact =
                    prop.transform_point(vec3(side * 0.146, -0.028 + 0.012 * side, 0.020));
                (contact, edge, w)
            } else if role.one_handed() && side > 0. {
                (Vec3::ZERO, Vec3::Z, 0.)
            } else if phone {
                // Stagger the hands on the narrow case. The left fingers
                // wrap its upper half, the right hand cups the lower edge.
                // Leave a gap between little finger and opposite index.
                let width = bind[HANDS + 3].distance(bind[HANDS + 12]);
                let rise = if role.one_handed() {
                    -0.016
                } else {
                    (width * 0.625 + 0.008) * side
                };
                (
                    prop.transform_point(vec3(side * 0.05, rise + 0.002 * reach, 0.017)),
                    prop.rotation * vec3(-side * 0.62, 0.012, 1.),
                    1.,
                )
            } else if customer && side < 0. {
                (
                    prop.transform_point(vec3(-0.059, -0.006, 0.019)),
                    prop.rotation * vec3(0.249, 0.082, 1.),
                    1.,
                )
            } else if customer {
                (Vec3::ZERO, Vec3::Z, 0.)
            } else if technician && side < 0. {
                (prop.transform_point(vec3(-0.063, -0.015, 0.040)), edge, w)
            } else if technician {
                // The other hand holds the meter.
                (self.touch, vec3(-0.29, 0.07, 1.), w)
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
            let normal = if let Some((_, _, inside)) = controls {
                inside
            } else if customer && !phone && side < 0. {
                prop.rotation * inward
            } else if hacker
                || phone && (!role.one_handed() || side < 0.)
                || technician && side < 0.
            {
                prop.rotation * (inward - Vec3::Z * 0.49)
            } else {
                inward
            };
            let rotation = palm_frame(direction, normal) * palm_frame(rest, inward).inverse();
            let anchor = if technician && side > 0. {
                // Plant the index on the actual panel, then relax 18 mm
                // before the next tap. The other three fingers tuck in.
                let tap = (reach * 2.6 + 0.45).clamp(0., 1.);
                let panel = self.touch + vec3(0., 0.01 * reach, -0.018 * (1. - tap));
                panel - rotation * hands::pointer(bind, true)
            } else {
                palm - rotation * rest
            };
            let wrist = relaxed.lerp(anchor, mix);
            // Bring the outside shoulder forwards as the bar turns. The
            // motion comes from the collar rather than a longer forearm.
            let shoulder = if controls.is_some() {
                let d = wrist - shoulder;
                let extension =
                    (d - d.clamp_length_max(0.978 * reach_length)).clamp_length_max(0.059);
                let collar = shoulder - joints[arm - 1].translation;
                joints[arm - 1].rotation =
                    align(collar, collar + extension) * joints[arm - 1].rotation;
                shoulder + extension
            } else {
                shoulder
            };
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
        // Solve grip guides here. The individual fingers follow the final
        // blended wrist pose after service motion has been applied.
        for side in [1., -1.] {
            if phone && (!role.one_handed() || side < 0.) || hacker || technician && side < 0. {
                let contact = if phone { 1. } else { w * (1. - walk) };
                let grip = edge_flex(bind, side, if phone { 0.62 } else { 0.71 });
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
                0.86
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
        Pose { joints, prop }
    }
}

#[cfg(test)]
mod tests;
