//! Winter wardrobe is attached to the head and original shoulder bones,
//! never baked into the hero's portraits or his normal marina outfit.
use super::*;
pub(super) mod glove;
mod trapper;
use crate::live::{lot, scenery::Batch};
use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology};
use rand::{Rng, SeedableRng, rngs::StdRng};
use std::f32::consts::TAU;

const DARK: u32 = 0x452821;
const FUR: u32 = 0x875d42;
const SNOW: u32 = 0xf4fbff;
// The fur pile follows the same ellipsoids as the solid hat.
const CROWN: Vec3 = vec3(0., 318. / 1000., 0.);
const CROWN_RADII: Vec3 = vec3(0.237, 0.098, 0.247);
const BRIM: Vec3 = vec3(0., 0.35, 0.152);
const BRIM_RADII: Vec3 = vec3(0.207, 0.092, 0.109);

fn oval(b: &mut Batch, p: Vec3, r: Vec3, colour: u32) {
    b.add(
        Sphere::new(1.).mesh().uv(22, 13),
        p,
        r,
        Quat::IDENTITY,
        colour,
    );
}

fn hand(s: f32) -> Batch {
    let mut b = Batch::default();
    // Sculpt the original nappa gloves around the cylindrical grip.
    oval(
        &mut b,
        vec3(0., 0.023, -0.025),
        vec3(0.062, 0.033, 0.092),
        DARK,
    );
    oval(
        &mut b,
        vec3(0., -0.017, -0.047),
        vec3(0.057, 0.033, 0.065),
        0x291a19,
    );
    for i in 0..4 {
        let x = s * (0.0275 * i as f32 - 0.041);
        let d = i as f32 * 0.003;
        let a = vec3(x, 0.037, 0.003);
        let z = vec3(x, 0.007, 0.054 - d);
        let tip = vec3(x, -0.029, 0.038 - d);
        b.rod(a, z, 0.0165, DARK);
        b.rod(z, tip, 0.0155, 0x3c2219);
        oval(&mut b, z, Vec3::splat(0.0168), DARK);
        oval(&mut b, tip, Vec3::splat(0.0159), 0x281812);
        b.rod(
            a + vec3(0., 0.017, -0.008),
            z + vec3(0., 0.015, 0.007),
            0.0018,
            0x936042,
        );
    }
    oval(
        &mut b,
        vec3(-s * 0.048, -0.021, -0.023),
        vec3(0.028, 0.022, 0.054),
        0x4f3121,
    );
    b.rod(vec3(0., 0., -0.122), vec3(0., 0., -0.076), 0.059, 0x312124);
    b.rod(vec3(0., 0., -0.09), vec3(0., 0., -0.086), 0.06, 0x855941);
    b
}

fn hat() -> Batch {
    let mut b = Batch::default();
    oval(&mut b, CROWN, CROWN_RADII, FUR);
    oval(&mut b, BRIM, BRIM_RADII, 0xa57952);
    oval(
        &mut b,
        vec3(0., 0.551, -0.036),
        vec3(0.038, 0.021, 0.043),
        DARK,
    );
    trapper::badge(&mut b);
    b
}

// Tufts follow the curved brim. Keep them in a single, double-sided
// draw, with dark roots and pale guard hairs over a continuous coat.
fn pile(bands: &[(Vec3, Vec3, usize)], seed: u64) -> Mesh {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut points = vec![];
    let mut normals = vec![];
    let mut shades = vec![];
    for &(origin, axes, count) in bands {
        for _ in 0..count {
            let y = rng.random_range(-1f32..1.);
            let a = rng.random_range(0.0..TAU);
            let r = (1. - y * y).sqrt();
            let p = vec3(r * a.sin(), y, r * a.cos());
            let n = (p / axes).normalize();
            let tangent = (n.cross(Vec3::Y)).normalize_or(Vec3::X);
            // Lay the pile down the curved surface with a soft swirl at
            // the centre. Radial hairs alone disappear head-on.
            let nap = tangent.cross(n);
            let dir = (n * 0.63
                + nap * rng.random_range(-1.31..-0.62)
                + tangent * (p.x * 0.78 + rng.random_range(-0.51..0.51)))
            .normalize();
            let len = rng.random_range(0.009..0.026);
            let w = rng.random_range(0.0011..0.0041);
            let a = origin + p * axes - n * 0.0017;
            let color = lot::color(
                [0x916440, 0x603922, 0x996d47, 0xc99c73, 0x76543c][rng.random_range(0..5)],
            )
            .to_linear();
            for (point, v) in [
                (a - tangent * w, 0.59),
                (a + tangent * w, 0.74),
                (a + dir * len, 1.25),
            ] {
                points.push(point.to_array());
                normals.push(n.to_array());
                shades.push([color.red * v, color.green * v, color.blue * v, 1.]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, shades)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::live::host::motion) fn dress(
    commands: &mut Commands,
    host: Entity,
    head: Entity,
    chest: Entity,
    forearm: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    crest: Handle<Image>,
) -> Winter {
    let wool = materials.add(StandardMaterial {
        perceptual_roughness: 0.84,
        reflectance: 0.24,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let mut attach = |parent: Entity, m: Mesh, at: Vec3| {
        commands
            .spawn((
                Mesh3d(meshes.add(m)),
                MeshMaterial3d(wool.clone()),
                Transform::from_translation(at),
                ChildOf(parent),
            ))
            .id()
    };
    let root = attach(head, hat().0.unwrap(), vec3(-0.011, 0., 0.003));
    attach(
        root,
        pile(
            &[(CROWN, CROWN_RADII, 12600), (BRIM, BRIM_RADII, 11900)],
            27,
        ),
        Vec3::ZERO,
    );
    let mut snow = Batch::default();
    let mut rng = StdRng::seed_from_u64(1185);
    for s in [-1., 1.] {
        for _ in 0..57 {
            let x = rng.random_range(0.143..0.273);
            let z = rng.random_range(-0.065..0.071);
            let h = 0.453 - 0.36 * (x - 0.155) - 3.28 * z * z;
            let scale = rng.random_range(0.35..1.32);
            oval(
                &mut snow,
                vec3(s * x, h, z),
                vec3(0.028, 0.016, 0.027) * scale,
                SNOW,
            );
        }
    }
    let frost = attach(chest, snow.0.unwrap(), Vec3::ZERO);
    let mut dusting = Batch::default();
    oval(
        &mut dusting,
        vec3(-0.033, 0.54, -0.031),
        vec3(0.173, 0.053, 0.151),
        SNOW,
    );
    // The high point catches a cap of snow. A broken line of little
    // deposits lodges in the fur, without hiding the stitched badge.
    for _ in 0..118 {
        let a = rng.random_range(-1.98..1.98f32);
        let r = rng.random_range(0.105..0.216f32);
        let y = 0.601 - 0.57 * r + rng.random_range(-0.011..0.013);
        let w = rng.random_range(0.006..0.033);
        let p = vec3(a.sin() * r - 0.018, y, a.cos() * r * 0.97 - 0.009);
        dusting.add(
            Sphere::new(1.).mesh().uv(9, 6),
            p,
            vec3(w, w * 0.57, w * 0.91),
            Quat::IDENTITY,
            SNOW,
        );
    }
    for side in [-1., 1.] {
        for _ in 0..26 {
            let x = rng.random_range(0.094..0.185f32);
            let w = rng.random_range(0.006..0.018);
            let p = vec3(x * side, 0.438 - 0.19 * x, 0.247 - 1.16 * x * x);
            dusting.add(
                Sphere::new(1.).mesh().uv(8, 5),
                p,
                vec3(w, w * 0.72, w),
                Quat::IDENTITY,
                SNOW,
            );
        }
    }
    let cap_snow = attach(root, dusting.0.unwrap(), Vec3::ZERO);
    let hands = [-1., 1.].map(|s| attach(host, hand(s).0.unwrap(), Vec3::ZERO));
    let gloves = [-1., 1.].map(|s| glove::make(s, host, &mut attach));
    let flaps = [-1., 1.].map(|s| {
        let mut b = Batch::default();
        let at = vec3(0., -0.126, -0.021);
        let axes = vec3(0.057, 0.163, 0.106);
        oval(&mut b, at, axes, FUR);
        b.rod(vec3(0., -0.271, 0.), vec3(0., -0.347, 0.024), 0.014, DARK);
        b.rod(
            vec3(0., -0.327, 0.022),
            vec3(0., -0.34, 0.022),
            0.021,
            0xc68a2f,
        );
        let ear = attach(root, b.0.unwrap(), vec3(0.176 * s, 0.309, -0.038));
        attach(ear, pile(&[(at, axes, 6070)], 46), Vec3::ZERO);
        ear
    });
    trapper::sew(commands, root, flaps, meshes, materials, images, crest);
    Winter {
        forearm,
        hands,
        gloves,
        flaps,
        frost,
        cap_snow,
    }
}
