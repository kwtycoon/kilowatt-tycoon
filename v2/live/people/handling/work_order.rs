//! The 15-second Québec short. All cues are in seconds and cabinet-local
//! metres. Independent of player controls and incident outcomes.
use super::*;
use crate::live::{Orbit, ViewMode};

#[derive(Default, Resource)]
pub(in crate::live) struct Take {
    pub tick: u32,
    pub base: Transform,
}

pub(in crate::live) fn ramp(x: f32, a: f32, b: f32) -> f32 {
    let u = ((x - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

pub(in crate::live) fn install(app: &mut App) {
    app.init_resource::<Take>()
        .add_systems(
            PostUpdate,
            lens.after(crate::live::observe::track)
                .before(crate::live::sync_camera),
        )
        .add_systems(PostUpdate, cast.before(TransformSystems::Propagate));
}

const DROP: f32 = 9.36;
const STOP: Vec3 = vec3(1.18, 0., 0.55);
const DOC: Vec3 = vec3(2.42, 0., 1.98);

impl Take {
    pub fn time(&self) -> f32 {
        (self.tick as f32 - 45.) / 30.
    }
    pub fn doc(&self) -> (Transform, bool) {
        let t = self.time();
        let travel = (5.77 - t).clamp(0., 3.4);
        let offset = if travel < 0.4 {
            1.25 * travel * travel
        } else {
            travel - 0.20
        };
        let point = DOC + vec3(1.47, 0., 0.47) * offset;
        let angle = -1.88 - 0.56 * ramp(t, 5.15, 5.81) + 2.74 * ramp(t, 10.64, 11.99);
        (
            self.base.mul_transform(placed(
                point.with_y(-crate::live::bay::DECK),
                Quat::from_rotation_y(angle),
            )),
            travel > 0.01 && travel < 3.4,
        )
    }
}

fn jack(t: f32) -> (Transform, f32, f32) {
    let left = (1.95 - t).max(0.);
    let approach = if left < 0.36 {
        left * left / 0.72
    } else {
        left - 0.18
    };
    let panic = ramp(t, 9.05, 9.23) - ramp(t, 9.23, 9.47);
    let recoil = ramp(t, 9.06, 9.54);
    let fleeing = (t - 9.84).max(0.);
    let run = if fleeing < 0.44 {
        5.8 * fleeing * fleeing
    } else {
        5.104 * (fleeing - 0.22)
    };
    let yaw = -2.35 + 0.37 * ramp(t, 1.42, 2.1) + 2.82 * ramp(t, 8.07, 9.12)
        - 1.54 * ramp(t, 9.65, 10.24);
    let dir = vec3(-0.64, 0., 0.768);
    let mut p = STOP + vec3(1.19, 0., 1.19) * approach + dir * run + vec3(-0.04, 0., 0.18) * recoil;
    p.y =
        0.077 * panic - crate::live::bay::DECK * (1. - ramp(t, 1.22, 1.58) + ramp(t, 10.05, 10.34));
    (placed(p, Quat::from_rotation_y(yaw)), approach, run)
}

// A short, heavy pair of red-handled cable shears. The pivot is in
// front of the grips. In free flight the transform is about the mass centre.
fn build(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    phone: bool,
) -> Entity {
    let parent = commands
        .spawn((Transform::IDENTITY, Visibility::Hidden))
        .id();
    let block = meshes.add(Cuboid::new(1., 1., 1.));
    let round = meshes.add(Cylinder::new(0.5, 1.));
    let colors = [
        0x20222b_u32,
        0xef3922,
        0x8a949e,
        0xe0e2ea,
        0x11151d,
        0x4dc2cb,
        0x384052,
    ]
    .map(|n| {
        mats.add(StandardMaterial {
            base_color: Color::srgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8),
            metallic: if n == 0x8a949e || n == 0xe0e2ea {
                0.67
            } else {
                0.14
            },
            perceptual_roughness: 0.32,
            ..default()
        })
    });
    let mut part = |at: Vec3, size: Vec3, rotation: Quat, color: usize, cylindrical: bool| {
        commands.spawn((
            ChildOf(parent),
            Mesh3d(if cylindrical {
                round.clone()
            } else {
                block.clone()
            }),
            MeshMaterial3d(colors[color].clone()),
            placed(at, rotation).with_scale(size),
        ));
    };
    let id = Quat::IDENTITY;
    if phone {
        part(Vec3::ZERO, vec3(0.089, 0.176, 0.015), id, 6, false);
        part(vec3(0., 0., 0.008), vec3(0.085, 0.171, 0.004), id, 0, false);
        part(
            vec3(0., 0., -0.008),
            vec3(0.083, 0.169, 0.003),
            id,
            5,
            false,
        );
        part(
            vec3(0.019, 0.063, 0.012),
            vec3(0.041, 0.042, 0.006),
            id,
            6,
            false,
        );
        for (x, y) in [(0.012, 0.073), (0.029, 0.061), (0.012, 0.054)] {
            for (z, r, c) in [(0.016, 0.017, 2), (0.018, 0.014, 4)] {
                part(
                    vec3(x, y, z),
                    vec3(r, 0.003, r),
                    Quat::from_rotation_x(TAU / 4.),
                    c,
                    true,
                );
            }
        }
        part(
            vec3(-0.045, 0.028, 0.),
            vec3(0.003, 0.033, 0.006),
            id,
            2,
            false,
        );
    } else {
        for side in [-1., 1.] {
            let angle = Quat::from_rotation_y(-0.29 * side);
            let along = |d: f32| vec3(0., 0., 0.10) + angle * vec3(0., 0., -d);
            for (d, l, w, c) in [
                (0.140, 0.292, 0.03, 2),
                (0.216, 0.183, 0.043, 1),
                (0.293, 0.028, 0.047, 0),
                (0.128, 0.016, 0.049, 0),
            ] {
                part(
                    along(d),
                    vec3(w, l, w),
                    angle * Quat::from_rotation_x(TAU / 4.),
                    c,
                    true,
                );
            }
            // Curved opposing jaws and bevels.
            let line = [
                (0.010, 0.086),
                (0.045, 0.119),
                (0.058, 0.160),
                (0.048, 0.196),
                (0.029, 0.224),
            ];
            for w in line.windows(2) {
                let [a, b] = [w[0], w[1]].map(|(x, z)| vec3(side * x, 0., z));
                let axis = Quat::from_rotation_arc(Vec3::Z, (b - a).normalize());
                part(
                    (a + b) * 0.5,
                    vec3(0.034, 0.031, a.distance(b) + 0.012),
                    axis,
                    0,
                    false,
                );
                part(
                    (a + b) * 0.5 - axis * Vec3::X * side * 0.014,
                    vec3(0.012, 0.032, a.distance(b) + 0.006),
                    axis,
                    3,
                    false,
                );
            }
        }
        for (diameter, height, c) in [(0.090, 0.044, 0), (0.051, 0.050, 2), (0.024, 0.054, 3)] {
            part(
                vec3(0., 0., 0.098),
                vec3(diameter, height, diameter),
                id,
                c,
                true,
            );
        }
    }
    parent
}

pub(in crate::live) fn phone(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
) -> Entity {
    build(commands, meshes, mats, true)
}

fn held(t: f32) -> Transform {
    let draw = ramp(t, 2.74, 3.86);
    let startle = ramp(t, 9.04, 9.30);
    let p = vec3(-0.25, 0.99, -0.022).lerp(vec3(-0.033, 1.093, 0.414), draw)
        + vec3(-0.123, 0.106, 0.) * (4. * draw * (1. - draw))
        + vec3(-0.137, 0.126, -0.03) * startle;
    let q = Quat::from_euler(
        EulerRot::YXZ,
        0.32 * (1. - draw),
        1.35 - 1.48 * draw - 0.65 * startle,
        0.38 - 0.26 * draw,
    );
    placed(p, q)
}

fn cutter(t: f32) -> Transform {
    let time = t.min(DROP);
    let mut tool = jack(time).0.mul_transform(held(time));
    let dt = (t - DROP).max(0.);
    // Fall under gravity with a short, inelastic bounce on the slab.
    let floor = 0.028 - crate::live::bay::DECK;
    let h = tool.translation.y - floor;
    let hit = (2. * h / 9.81).sqrt();
    let bounce = (dt - hit).max(0.);
    let rise = (hit * 1.7 * bounce - 4.905 * bounce * bounce).max(0.);
    tool.translation += vec3(0.64, 0., 0.48) * (dt.min(hit) + 0.096 * ramp(bounce, 0., 0.18));
    tool.translation.y = floor + (h - 4.905 * dt * dt).max(0.) + rise;
    let flat = Quat::from_rotation_y(1.39 + 0.28 * ramp(bounce, 0., 0.19));
    tool.rotation = tool.rotation.slerp(flat, (dt / hit).clamp(0., 1.))
        * Quat::from_rotation_z(dt.min(hit) / hit * TAU);
    tool
}

struct Player {
    skin: Skin,
    shadow: [Entity; 2],
    prop: Entity,
}

fn cast(
    mut commands: Commands,
    take: Res<Take>,
    library: rig::Library,
    shade: Res<rig::Shade>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut player: Local<Option<Player>>,
) {
    if take.tick == 0 {
        return;
    }
    let role = Role::Robber(RobberVariant::Black);
    if player.is_none() {
        let Some(skin) = library.spawn(&mut commands, role) else {
            return;
        };
        *player = Some(Player {
            skin,
            shadow: std::array::from_fn(|_| shade.spawn(&mut commands)),
            prop: build(&mut commands, &mut meshes, &mut materials, false),
        });
    }
    let p = player.as_ref().unwrap();
    let t = take.time();
    let (base, approach, run) = jack(t);
    let root = take.base.mul_transform(base);
    let mut motion = Motion::new(root.translation, t);
    motion.rush = ramp(t, 9.77, 10.02);
    motion.walking = 1. - ramp(t, 1.63, 2.02) + motion.rush;
    motion.stride = TAU * (run - approach * 1.683) / rig::stride(role, motion.rush > 0.5);
    motion.working = 0.35 * ramp(t, 3.12, 4.) * (1. - ramp(t, 8., 8.83));
    let mut body = Body::new(&p.skin);
    body.j = motion.solve(role, body.b).joints;
    // Eyes lead the turn. Keep the head centred on the moving neck.
    let check = ramp(t, 1.13, 1.53) - ramp(t, 1.78, 2.21);
    let other = ramp(t, 1.81, 2.29) - ramp(t, 2.56, 2.93);
    let turn = ramp(t, 7.91, 8.53) - ramp(t, 8.53, 9.09);
    let yaw = -0.86 * check
        + 1.10 * other
        + 0.94 * turn
        + 0.63 * (ramp(t, 9.63, 9.93) - ramp(t, 9.93, 10.34));
    let pitch = 0.25 * (ramp(t, 2.7, 3.2) - ramp(t, 7.94, 8.65))
        - 0.25 * (ramp(t, 9., 9.2) - ramp(t, 9.2, 9.55));
    let neck = body.j[17].translation;
    let look = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
    for j in &mut body.j[17..20] {
        j.translation = neck + look * (j.translation - neck);
        j.rotation = look * j.rotation;
    }
    let tool = held(t);
    let grip = |side: f32| {
        tool.mul_transform(placed(
            vec3(side * 0.060, 0., -0.100),
            Quat::from_rotation_y(-0.29 * side),
        ))
    };
    let release = 1. - ramp(t, DROP - 0.03, DROP + 0.18);
    let right = ramp(t, 2.35, 2.84) * release;
    let left = ramp(t, 3.23, 3.85) * (1. - ramp(t, 8.86, 9.2));
    for (side, amount) in [(RIGHT, right), (LEFT, left)] {
        let hand = body.around(side, grip(side.s), false, 0.022);
        body.arm(side, hand, amount);
    }
    let handle =
        |s| grip(s).mul_transform(Transform::from_rotation(Quat::from_rotation_x(TAU / 4.)));
    let item =
        (right > 0.92).then(|| hands::Held::handles(handle(1.), handle(-1.), [0.022; 2], left));
    hands::articulate(&mut body.j, body.b, root, None, item);
    for (joint, local) in p.skin.joints.into_iter().zip(body.j) {
        let at = root.mul_transform(local);
        commands
            .entity(joint)
            .insert((at, GlobalTransform::from(at)));
    }
    let shade = rig::shade(role, &body.j, root, |_| root.translation.y, 0.005);
    for (e, at) in p.shadow.into_iter().zip(shade) {
        commands.entity(e).insert(at);
    }
    let visible = if t < 2.77 {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    commands
        .entity(p.prop)
        .insert((take.base.mul_transform(cutter(t)), visible));
}

fn lens(take: Res<Take>, mut orbit: Single<&mut Orbit>, mut mode: ResMut<ViewMode>) {
    if take.tick == 0 {
        return;
    }
    let t = take.time().max(0.);
    let actor = jack(t).0.translation;
    let local_doc =
        take.base.rotation.inverse() * (take.doc().0.translation - take.base.translation);
    let (focus, offset) = if t < 1.60 {
        (
            actor * 0.65 + vec3(0., 0.97, 0.),
            vec3(-2.77, 1.01, 5.21 - 0.87 * t),
        )
    } else if t < 2.9 {
        (
            actor + vec3(-0.026, 1.52, 0.),
            vec3(-0.38, 0.055, -1.13 + 0.11 * (t - 1.6)),
        )
    } else if t < 4. {
        (
            actor + vec3(-0.33, 1.06, -0.14),
            vec3(-0.23, 0.085, -1.23 - 0.24 * (t - 2.9)),
        )
    } else if t < 5.48 {
        (
            vec3(2.21, 0.955, 1.32),
            vec3(0.24, 0.64, 5.24 - 0.76 * (t - 4.)),
        )
    } else if t < 7.97 {
        let u = ramp(t, 5.5, 7.6);
        (
            local_doc + vec3(-0.06, 1.29 + 0.22 * u, -0.048),
            vec3(-1.43 + 0.56 * u, 0.09, -1.22 + 0.44 * u),
        )
    } else if t < 9.39 {
        let u = ramp(t, 8.73, 9.24);
        (
            actor + vec3(-0.073, 1.42 + 0.20 * u, -0.009),
            vec3(0.37, 0.13, 1.82 - 0.61 * u),
        )
    } else if t < 10.20 {
        let drop = cutter(t).translation;
        (
            vec3(drop.x, drop.y.max(0.21), drop.z),
            vec3(1.11, 0.06, 0.34),
        )
    } else if t < 11.9 {
        let u = t - 10.2;
        (
            actor + vec3(0.35, 0.95, 0.),
            vec3(-1.78 + 2.8 * u, 0.55 + 0.34 * u, 4.46 + 0.53 * u),
        )
    } else {
        let u = ramp(t, 11.94, 14.01);
        (
            local_doc + vec3(0.01, 1.30 + 0.214 * u, 0.08),
            vec3(0.53 - 0.17 * u, 0.164 - 0.05 * u, 1.87 - 0.78 * u),
        )
    };
    let ray = take.base.rotation * offset;
    orbit.focus = take.base.transform_point(focus);
    orbit.yaw = ray.x.atan2(ray.z);
    orbit.pitch = (ray.y / ray.length()).asin();
    orbit.distance = ray.length();
    mode.focus = Some(**orbit);
}
