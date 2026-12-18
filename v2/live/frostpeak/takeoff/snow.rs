//! A cornice breaks into loose chunks, with the heavier part arriving
//! first. The settled bank and the powder share the same impact times.
use super::*;
use crate::live::{
    scenery::{Block, bake},
    terrain::{cornice, decal},
};
use rand::{Rng, SeedableRng, rngs::StdRng};

#[derive(Component)]
pub(super) enum Snow {
    Slab {
        x: f32,
        release: f32,
        spin: Vec3,
    },
    Ice {
        p: Vec3,
        v: Vec3,
        r: Vec3,
        birth: f32,
        spin: Vec3,
    },
    Bank {
        p: Vec3,
        r: Vec3,
        delay: f32,
    },
    Powder,
}

fn direction(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    let mut b = Block::default();
    let origin = vec3(0.32, 1.854, -25.53);
    let post = origin.with_y(1.34);
    b.walls
        .block(post.to_array(), [0.151, 2.81, 0.164], 0x744323);
    for h in [0.58, 1.15] {
        b.paint
            .block(post.with_y(h).to_array(), [0.163, 0.185, 0.17], 0xf05c26);
    }
    for (y, c, w, h) in [(0., 0x18273b, 2.42, 0.814), (0.369, 0xe0f1ff, 2.481, 0.095)] {
        b.walls
            .block((origin + Vec3::Y * y).to_array(), [w, h, 0.246], c);
    }
    b.paint.block(
        (origin + Vec3::Z * 0.125).to_array(),
        [2.331, 0.71, 0.019],
        0xfdf4d9,
    );
    b.paint.block(
        (origin + Vec3::Z * 0.145).to_array(),
        [2.275, 0.655, 0.025],
        0x07554f,
    );
    let name = if option("lang=fr-CA") { "SUD" } else { "SOUTH" };
    decal(
        &mut b,
        name,
        origin + vec3(-0.325, 0., 0.165),
        vec2(1.335, 0.378),
        Quat::IDENTITY,
        0xfffdee,
    );
    let tip = origin + vec3(0.963, 0., 0.174);
    b.paint.block(
        (tip - Vec3::X * 0.261).to_array(),
        [0.513, 0.083, 0.014],
        0xfffdee,
    );
    for s in [-1., 1.] {
        b.paint.add(
            Cuboid::default().into(),
            tip + vec3(-0.106, s * 0.088, 0.),
            vec3(0.315, 0.086, 0.017),
            Quat::from_rotation_z(-0.76 * s),
            0xfffdee,
        );
        b.fixtures.rod(
            origin + vec3(s * 1.08, 0., 0.14),
            origin + vec3(s * 1.08, 0., 0.179),
            0.017,
            0xa9a99e,
        );
    }
    bake(b, root, meshes, mats, server);
}

pub(super) fn build(
    root: &mut ChildSpawnerCommands,
    meshes: &mut Assets<Mesh>,
    mats: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) {
    direction(root, meshes, mats, server);
    let mut rng = StdRng::seed_from_u64(19612);
    let mut clod = Sphere::new(1.).mesh().uv(23, 14);
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) =
        clod.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in v {
            let [x, y, z] = *p;
            let n = 1.
                + 0.058 * (x * 9. + y * 5.).sin() * (z * 4. - x * 2.).cos()
                + 0.026 * (y * 18. - z * 16.).sin();
            *p = [x * n, y * n, z * n];
        }
    }
    let shape = Mesh3d(meshes.add(clod.with_computed_smooth_normals()));
    let mat = MeshMaterial3d(mats.add(crate::live::terrain::snowpack(server)));
    // Cracks propagate from the middle out. Adjacent pieces share
    // a profile while sitting on the roof, then have their own spin.
    for ends in SEAMS.windows(2) {
        let x = (ends[0] + ends[1]) * 0.5;
        let release = RELEASE
            + 0.038 * x.abs()
            + if x.abs() < 0.5 {
                0.
            } else {
                rng.random_range(-0.025..0.027)
            };
        let spin = vec3(
            rng.random_range(0.49..1.31),
            rng.random_range(-0.35..0.35),
            rng.random_range(-0.43..0.43),
        );
        root.spawn((
            Snow::Slab { x, release, spin },
            Mesh3d(meshes.add(cornice(x, ends[1] - ends[0]))),
            mat.clone(),
            Visibility::Hidden,
        ));
    }
    // The crust sheds pellets along the lip, then splits into faster,
    // tumbling fragments at two different heights on impact.
    let mut fractured = Sphere::new(1.).mesh().uv(10, 7);
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(v)) =
        fractured.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in v {
            let [x, y, z] = *p;
            let n = 0.93 + 0.147 * (x * 7. + y * 5.).sin() * (z * 5. - x * 1.8).cos();
            *p = [x, y, z].map(|c| c.signum() * c.abs().powf(0.63) * n);
        }
    }
    let fragment = Mesh3d(meshes.add(fractured.with_computed_smooth_normals()));
    for n in 0..206 {
        let angle = rng.random_range(0.0..TAU);
        let power = rng.random_range(1.875..7.342);
        let (p, v, birth, size) = if n < 72 {
            let x = rng.random_range(-3.78f32..3.78);
            let release = RELEASE + x.abs() * 0.038;
            (
                vec3(x, 4.204, 0.391),
                vec3(
                    x * 0.23,
                    rng.random_range(-1.2..0.6),
                    rng.random_range(0.37..1.442),
                ),
                release + rng.random_range(-0.143..0.154),
                rng.random_range(0.013..0.079),
            )
        } else {
            let crown = n < 127;
            let height = if crown { 1.792 } else { 0.457 };
            let launch = if crown { 2.94 } else { 5.63 };
            let x = if crown { 0.29 } else { 2.75 };
            let at = if crown { HIT } else { HIT + 0.155 };
            (
                vec3(x * angle.cos(), height, 0.26),
                vec3(
                    angle.cos() * power,
                    rng.random_range(0.36..launch),
                    angle.sin() * power * 0.756,
                ),
                at + rng.random_range(0.0..0.145),
                rng.random_range(0.019..0.099),
            )
        };
        let r = vec3(
            rng.random_range(0.76..1.377),
            rng.random_range(0.5..0.831),
            1.,
        ) * size;
        let spin = vec3(angle * 1.45, rng.random_range(-8.8..8.84), angle * 1.114);
        root.spawn((
            Snow::Ice {
                p,
                v,
                r,
                birth,
                spin,
            },
            fragment.clone(),
            mat.clone(),
            Visibility::Hidden,
        ));
    }
    for j in 0..81 {
        let x = rng.random_range(-3.9f32..3.9);
        let z = rng.random_range(-0.78f32..0.941);
        let center = j == 0;
        let h = if center {
            1.646
        } else {
            (1.334 - x.abs() * 0.223 - z.abs() * 0.448) * rng.random_range(0.89..1.14)
        };
        let p = if center {
            vec3(0., -0.127, -0.039)
        } else {
            vec3(x, -0.084, z)
        };
        let r = if center {
            vec3(1.47, h, 0.919)
        } else {
            vec3(0.991, h.max(0.176), 0.67)
        };
        let delay = p.x.abs() * 0.042 + rng.random_range(0.0..0.061);
        root.spawn((
            Snow::Bank { p, r, delay },
            shape.clone(),
            mat.clone(),
            Visibility::Hidden,
        ));
    }
    root.spawn((
        Snow::Powder,
        Dust::default(),
        Transform::IDENTITY,
        Visibility::Inherited,
    ));
}

const SEAMS: [f32; 14] = [
    -4.19, -3.44, -2.86, -2.21, -1.78, -1.063, -0.559, 0.559, 1.326, 1.765, 2.46, 3.12, 3.632, 4.19,
];
pub(super) const HIT: f32 = 25.;
const RELEASE: f32 = HIT - 0.61;
const G: f32 = 9.81;

fn slab(t: f32, x: f32, release: f32, spin: Vec3) -> Option<Transform> {
    let age = (t - release).max(0.);
    let slip = ramp(t, release - 0.634, release);
    let y = 4.467 - 0.116 * slip - 0.246 * age - 0.5 * G * age * age;
    // The centre meets the hat before the rest hits the paving. Collapse
    // the brittle plate under the powder, preserving its falling velocity.
    let contact = if x.abs() < 0.57 {
        2.414
    } else {
        0.83 + 0.38 * (1. - x.abs() * 0.237)
    };
    let crush = ramp(y, contact, contact - 0.78);
    if crush >= 1. {
        return None;
    }
    let at = vec3(
        x * (1. + 0.061 * age),
        y,
        -0.91 + 0.893 * slip + age * (0.634 + 0.353 * spin.x),
    );
    let rot = Quat::from_scaled_axis(spin * age);
    Some(
        Transform::from_translation(MARK + at)
            .with_rotation(rot)
            .with_scale(vec3(
                1. + 0.142 * crush,
                1. - 0.98 * crush,
                1. - 0.32 * crush,
            )),
    )
}

fn chip(t: f32, p: Vec3, v: Vec3, r: Vec3, birth: f32, spin: Vec3) -> Option<Transform> {
    let age = t - birth;
    if age < 0. || t >= HIT + 1.944 {
        return None;
    }
    let mut point = p + v * age - Vec3::Y * (0.5 * G * age * age);
    let hit = (v.y + (v.y * v.y + 2. * G * (p.y - r.y)).sqrt()) / G;
    let mut roll = age;
    if age >= hit {
        let dt = age - hit;
        let rebound = (G * hit - v.y) * 0.174;
        let skid = (1. - (-dt * 12.).exp()) * 0.053;
        roll = hit + skid;
        point = p + v * roll;
        point.y = r.y + (dt * (rebound - 0.5 * G * dt)).max(0.);
    }
    let melt = 1. - ramp(t, HIT + 1.15, HIT + 1.944);
    if point.z > 4.68 || point.x.abs() > 6.5 {
        return None;
    }
    Some(
        Transform::from_translation(MARK + point)
            .with_rotation(Quat::from_scaled_axis(spin * roll))
            .with_scale(r * melt.max(0.001)),
    )
}

pub(super) fn fall(
    take: Res<Take>,
    mut snow: Query<(&Snow, &mut Transform, &mut Visibility, Option<&mut Dust>)>,
) {
    let t = take.time;
    for (clump, mut at, mut show, dust) in &mut snow {
        let active = t < CUT && (t >= 23. || (t < 19. && matches!(clump, Snow::Slab { .. })));
        *show = if active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if let Some(mut dust) = dust {
            dust.clear();
            if t < 5.71 {
                let origin = presenter(t);
                let dir = origin.rotation * Quat::from_rotation_y(-0.144) * Vec3::Z;
                let mouth = origin.translation + Vec3::Y * 1.537 + dir * 0.443;
                for start in [0.207, 1.947, 3.041, 4.277] {
                    dust.breath(mouth, dir, t - start);
                }
            }
            if active {
                dust.whump(MARK, t - HIT);
            }
        }
        if !active {
            continue;
        }
        match *clump {
            Snow::Slab { x, release, spin } => {
                if let Some(pose) = slab(t, x, release, spin) {
                    *at = pose;
                } else {
                    *show = Visibility::Hidden;
                }
            }
            Snow::Ice {
                p,
                v,
                r,
                birth,
                spin,
            } => {
                if let Some(pose) = chip(t, p, v, r, birth, spin) {
                    *at = pose;
                } else {
                    *show = Visibility::Hidden;
                }
            }
            Snow::Bank { p, r, delay } => {
                let impact = ramp(t, HIT + 0.039 + delay, HIT + 0.239 + delay);
                let settle = ramp(t, HIT + 0.28 + delay, HIT + 0.54 + delay);
                at.translation = MARK + p;
                at.scale = r * vec3(
                    0.75 + 0.25 * impact,
                    impact * (1.132 - 0.132 * settle),
                    0.87 + 0.13 * settle,
                )
                .max(Vec3::splat(0.001));
                if impact <= 0. {
                    *show = Visibility::Hidden;
                }
            }
            Snow::Powder => {}
        }
    }
}
