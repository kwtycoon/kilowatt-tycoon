//! Props are solved in the worker's frame. The contact and the rendered
//! handle always move together, including in a paused or scrubbed take.
use super::*;

pub(super) const ROLL: Vec3 = vec3(0.284, 1.207, 0.385);
#[derive(Clone, Copy, Component)]
pub(in crate::live::dirtworks::film) enum Carry {
    Roll,
    Sheet(u8),
    Coffee,
}

pub(super) fn roll(t: f32) -> Transform {
    let dt = t - CONTACT;
    let step = (1. - 0.57 * ramp(dt, -0.101, 0.346)) * (dt * 9.941 + 5.264).cos();
    let shock = ramp(dt, 0.101, 0.382) - ramp(dt, 0.449, 1.043);
    let check = ramp(dt, 0.604, 1.008) - ramp(dt, 1.096, 1.689);
    let sag = ramp(dt, 1.394, 2.145);
    let breath = (t * 3.283).sin();
    Transform::from_translation(
        ROLL + vec3(
            0.022 * step - 0.031 * shock - 0.121 * check + 0.046 * sag,
            0.032 * step + 0.143 * shock + 0.086 * check - 0.174 * sag + 0.013 * breath,
            -0.037 * step - 0.069 * shock + 0.093 * check - 0.101 * sag,
        ),
    )
    .with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        0.065 * step - 0.235 * check + 0.218 * sag,
        0.101 * shock,
        0.073 * breath + 0.105 * shock - 0.219 * sag,
    ))
}

const STRIPS: u8 = 14;
fn edge(t: f32, i: u8) -> Vec3 {
    let u = i as f32 / STRIPS as f32;
    let drop = ramp(t - CONTACT, 0.152, 0.971);
    let spring = (t - CONTACT - 0.156).max(0.);
    let gust = (1.841 * spring + 0.3).sin() * 0.055
        + 0.133 * (-0.864 * spring).exp() * (9.683 * spring - 2.159 * u).sin();
    vec3(
        0.023 * u * u * (t * 3.17 - u * 2.34).cos(),
        -u * (0.233 + 0.234 * drop) + 0.018 * u * u * (8.49 * t - 2.827 * u).cos(),
        0.097 + gust * u * u + 0.023 * u * (t * 6.421 + 6.12 * u).cos(),
    )
}

impl Carry {
    fn pose(self, t: f32) -> Transform {
        match self {
            Self::Roll => roll(t),
            Self::Coffee => dispatcher::mug(t),
            Self::Sheet(i) => {
                let a = edge(t, i);
                let b = edge(t, i + 1);
                let d = b - a;
                roll(t)
                    * Transform::from_translation(a.midpoint(b))
                        .with_rotation(Quat::from_rotation_arc(Vec3::NEG_Y, d.normalize()))
                        .with_scale(vec3(0.149, d.length() + 0.001, 0.002))
            }
        }
    }
}

pub(in crate::live::dirtworks::film) fn move_hands(
    take: Res<Take>,
    mut parts: Query<(&Carry, &mut Transform)>,
) {
    for (&item, mut pose) in &mut parts {
        pose.set_if_neq(item.pose(take.time));
    }
}

pub(super) fn roll_of_paper(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut b = Block::default();
    let f = &mut b.walls;
    let q = Quat::from_rotation_z(FRAC_PI_2);
    f.add(
        Cylinder::new(0.098, 0.151).mesh().resolution(36).build(),
        Vec3::ZERO,
        Vec3::ONE,
        q,
        0xfffdf4,
    );
    for s in SIDES {
        for (r, color) in [
            (0.095, 0xded7ce),
            (0.082, 0xf1e8dc),
            (0.069, 0xe9e1d1),
            (0.039, 0xd9cfb7),
            (0.033, 0x9e794b),
        ] {
            f.add(
                Torus::new(r - 0.0013, r + 0.0013)
                    .mesh()
                    .major_resolution(28)
                    .minor_resolution(5)
                    .build(),
                vec3(0.076 * s, 0., 0.),
                Vec3::ONE,
                q,
                color,
            );
        }
        f.rod(Vec3::X * 0.075 * s, Vec3::X * 0.079 * s, 0.031, 0xae8452);
        f.rod(Vec3::X * 0.079 * s, Vec3::X * 0.081 * s, 0.026, 0x423128);
    }
    root.spawn((Carry::Roll, Transform::IDENTITY, Visibility::Inherited))
        .with_children(|p| bake(b, p, meshes, materials, server));
    let mesh = Mesh3d(meshes.add(Cuboid::default()));
    let paper = MeshMaterial3d(materials.add(StandardMaterial {
        base_color: Color::srgb_u8(255, 253, 240),
        perceptual_roughness: 0.9,
        ..default()
    }));
    for i in 0..STRIPS {
        root.spawn((mesh.clone(), paper.clone(), Carry::Sheet(i)));
    }
}

pub(super) fn cup(b: &mut Block, p: Vec3) {
    let f = &mut b.fixtures;
    let circle = |h, r| Cylinder::new(r, h).mesh().resolution(36).build();
    for (y, h, r, color) in [
        (-0.068, 0.008, 0.059, 0xa5610d),
        (0., 0.133, 0.067, GOLD),
        (0.046, 0.005, 0.068, 0xd1850a),
        (0.059, 0.007, 0.068, TEAL),
        (0.064, 0.003, 0.061, 0x482211),
    ] {
        f.add(
            circle(h, r),
            p + Vec3::Y * y,
            Vec3::ONE,
            Quat::IDENTITY,
            color,
        );
    }
    for (y, r, c) in [(0.067, 0.065, IVORY), (-0.063, 0.063, GOLD)] {
        f.add(
            Torus::new(r - 0.004, r + 0.004)
                .mesh()
                .major_resolution(38)
                .minor_resolution(8)
                .build(),
            p + Vec3::Y * y,
            Vec3::ONE,
            Quat::IDENTITY,
            c,
        );
    }
    let hook = |t: f32| p + vec3(-0.057 - 0.056 * t.cos(), 0.048 * t.sin(), 0.);
    for i in 0..16 {
        let u = PI / 16.;
        f.rod(
            hook(i as f32 * u - FRAC_PI_2),
            hook((i + 1) as f32 * u - FRAC_PI_2),
            0.01,
            GOLD,
        );
    }
    decal(
        b,
        "DW",
        p + vec3(0., -0.003, 0.068),
        vec2(0.078, 0.034),
        Quat::IDENTITY,
        INK,
    );
}
