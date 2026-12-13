//! Parked shop vans, kept in the street's own batches. The coachwork is
//! lofted from the lower rub rail through the beltline and curved roof.
//! These do not create drivers, lights, vehicle stats or selectable bays.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};
use std::f32::consts::{FRAC_PI_2, PI};

const VINYL: u32 = 0x18242b;
const TIRE: u32 = 0x18191c;
const TRIM: u32 = 0x9b9e99;
const CREAM: u32 = 0xe7dbc3;

// Each ring is (height, rear, front, half breadth, corner radius).
fn loft(batch: &mut Batch, p: Vec3, profile: &[(f32, f32, f32, f32, f32)], color: u32) {
    const N: u32 = 24;
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let sample = |i: usize, s: Vec2| {
        let (y, rear, front, w, r) = profile[i];
        let u = if s.x >= 0. { front - r } else { rear + r };
        vec3(u + r * s.x, y, s.y.signum() * (w - r) + s.y * r)
    };
    for i in 0..profile.len() {
        let start = i as u32 * N;
        for j in 0..N {
            let q = j / 6;
            // Keep the tangent points on the desired side of the datum.
            let t = q as f32 * FRAC_PI_2 + 0.0001 + (j % 6) as f32 * (FRAC_PI_2 - 0.0002) / 5.;
            let s = Vec2::from_angle(t);
            let slope = sample((i + 1).min(profile.len() - 1), s) - sample(i.saturating_sub(1), s);
            let normal = slope.cross(vec3(-s.y, 0., s.x)).normalize();
            vertices.push(sample(i, s).to_array());
            normals.push(normal.to_array());
            if i > 0 {
                let a = start + j;
                let c = start + (j + 1) % N;
                indices.extend([a - N, a, c, c, c - N, a - N]);
            }
        }
    }
    for side in [0, profile.len() - 1] {
        let start = vertices.len() as u32;
        let sign = if side == 0 { -1. } else { 1. };
        for i in 0..N {
            vertices.push(vertices[side * N as usize + i as usize]);
            normals.push([0., sign, 0.]);
        }
        for k in 1..N - 1 {
            let t = start + k;
            if side == 0 {
                indices.extend([start, t, t + 1]);
            } else {
                indices.extend([start, t + 1, t]);
            }
        }
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; vertices.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices));
    batch.add(mesh, p, Vec3::ONE, Quat::IDENTITY, color);
}

fn wheel(b: &mut Block, base: Vec3, s: f32) {
    let side = Vec3::Z * s;
    for (offset, w, r, color) in [
        (-0.066, 0.206, 0.328, TIRE),
        (0.041, 0.029, 0.289, TIRE),
        (0.062, 0.029, 0.211, TRIM),
        (0.077, 0.012, 0.183, VINYL),
        (0.087, 0.023, 0.074, TRIM),
    ] {
        b.fixtures.add(
            Cylinder::new(r, w).mesh().resolution(16).build(),
            base + side * offset,
            Vec3::ONE,
            Quat::from_rotation_x(FRAC_PI_2),
            color,
        );
    }
    for i in 0..7 {
        let rot = Quat::from_rotation_z(i as f32 * 2. * PI / 7.);
        b.fixtures.add(
            Cuboid::default().into(),
            base + side * 0.088 + rot * Vec3::Y * 0.12,
            vec3(0.037, 0.139, 0.013),
            rot,
            TRIM,
        );
    }
    b.fixtures.add(
        Torus::new(0.337, 0.412)
            .mesh()
            .major_resolution(16)
            .minor_resolution(6)
            .angle_range(0.0..=PI)
            .build(),
        base - Vec3::Z * s * 0.038,
        Vec3::ONE,
        Quat::from_rotation_x(-FRAC_PI_2),
        0x313234,
    );
}

pub(super) fn van(b: &mut Block, x: f32, z: f32, canoe: bool) {
    let p = vec3(x - 0.068, 0.062, z);
    let paint = if canoe { 0x3b807b } else { 0x934033 };
    let at = |x, y, z| p + vec3(x, y, z);
    loft(
        &mut b.fixtures,
        p,
        &[
            (0.18, -2.068, 2.019, 0.792, 0.233),
            (0.23, -2.183, 2.201, 0.862, 0.319),
            (0.314, -2.213, 2.243, 0.881, 0.325),
            (0.402, -2.197, 2.24, 0.876, 0.325),
        ],
        VINYL,
    );
    loft(
        &mut b.fixtures,
        p,
        &[
            (0.373, -2.175, 2.211, 0.864, 0.313),
            (0.442, -2.191, 2.239, 0.898, 0.324),
            (0.771, -2.186, 2.212, 0.919, 0.337),
            (0.921, -2.18, 2.124, 0.902, 0.313),
            (1.000, -2.162, 1.861, 0.869, 0.267),
            (1.061, -2.136, 1.656, 0.851, 0.238),
        ],
        paint,
    );
    loft(
        &mut b.fixtures,
        p,
        &[
            (1.034, -2.147, 1.769, 0.85, 0.289),
            (1.096, -2.122, 1.639, 0.848, 0.235),
            (1.524, -2.089, 1.164, 0.813, 0.241),
            (1.697, -2.044, 0.923, 0.789, 0.274),
            (1.731, -2.016, 0.857, 0.76, 0.26),
        ],
        0x223442,
    );
    loft(
        &mut b.fixtures,
        p,
        &[
            (1.697, -2.043, 0.943, 0.799, 0.26),
            (1.767, -2.021, 0.896, 0.804, 0.26),
            (1.811, -1.991, 0.827, 0.779, 0.25),
            (1.861, -1.776, 0.677, 0.619, 0.267),
        ],
        CREAM,
    );
    for s in [-1., 1.] {
        for dz in [-1., 1.] {
            wheel(b, at(s * 1.421, 0.328, dz * 0.954), dz);
        }
        for u in [-1.848, -0.346] {
            beam_between(
                &mut b.fixtures,
                at(u, 1.052, s * 0.842),
                at(u, 1.736, s * 0.783),
                0.096,
                CREAM,
            );
        }
        beam_between(
            &mut b.fixtures,
            at(1.412, 1.061, s * 0.849),
            at(0.641, 1.734, s * 0.767),
            0.073,
            CREAM,
        );
        b.fixtures.block(
            at(-0.225, 0.533, s * 0.91).to_array(),
            [1.552, 0.051, 0.057],
            VINYL,
        );
        b.fixtures.block(
            at(-0.273, 1.034, s * 0.868).to_array(),
            [3.606, 0.07, 0.036],
            CREAM,
        );
        for u in [-0.576, -0.187] {
            b.fixtures.block(
                at(u, 0.895, s * 0.911).to_array(),
                [0.186, 0.036, 0.038],
                VINYL,
            );
        }
        b.fixtures.block(
            at(-0.354, 0.71, s * 0.913).to_array(),
            [0.019, 0.565, 0.02],
            VINYL,
        );
        b.fixtures.block(
            at(1.105, 1.14, s * 0.941).to_array(),
            [0.097, 0.129, 0.217],
            VINYL,
        );
        b.fixtures.block(
            at(1.039, 1.197, s * 1.032).to_array(),
            [0.111, 0.129, 0.184],
            paint,
        );
        b.fixtures.block(
            at(-2.155, 0.787, s * 0.612).to_array(),
            [0.126, 0.389, 0.192],
            0xbd2e24,
        );
        b.fixtures.block(
            at(-2.187, 0.757, s * 0.612).to_array(),
            [0.077, 0.065, 0.178],
            0xe19746,
        );
        b.fixtures.block(
            at(2.195, 0.773, s * 0.557).to_array(),
            [0.087, 0.147, 0.325],
            0xb9d6df,
        );
        b.fixtures.block(
            at(2.211, 0.497, s * 0.53).to_array(),
            [0.06, 0.084, 0.193],
            0x16191b,
        );
        if !canoe {
            b.walls.block(
                at(-1.118, 1.384, s * 0.798).to_array(),
                [1.472, 0.694, 0.122],
                CREAM,
            );
        }
    }
    for s in [-1., 1.] {
        b.fixtures.block(
            at(2.231 * s, 0.402, 0.).to_array(),
            [0.042, 0.154, 0.458],
            VINYL,
        );
        b.walls.block(
            at(2.259 * s, 0.402, 0.).to_array(),
            [0.025, 0.113, 0.408],
            0xd6d3be,
        );
    }
    if canoe {
        for u in [-1.298, 0.351] {
            b.fixtures
                .block(at(u, 1.907, 0.).to_array(), [0.133, 0.09, 1.71], VINYL);
            for s in [-1., 1.] {
                b.fixtures.block(
                    at(u, 1.845, s * 0.647).to_array(),
                    [0.119, 0.157, 0.089],
                    VINYL,
                );
            }
        }
        loft(
            &mut b.fixtures,
            p,
            &[
                (1.95, -2.275, 2.021, 0.366, 0.36),
                (2.101, -2.194, 1.94, 0.354, 0.344),
                (2.211, -1.976, 1.651, 0.248, 0.235),
                (2.263, -1.792, 1.211, 0.081, 0.079),
            ],
            0xca6431,
        );
        for u in [-1.298, 0.351] {
            b.fixtures
                .block(at(u, 2.116, 0.).to_array(), [0.047, 0.325, 0.568], VINYL);
        }
    } else {
        lettering::sign(
            b,
            "SALTBOX",
            at(-1.11, 1.388, 0.866),
            1.238,
            0.292,
            0x7a352a,
        );
    }
}
