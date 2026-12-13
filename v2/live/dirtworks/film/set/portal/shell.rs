//! Vacuum-formed skins. Sample across the pressing on a common grid to
//! keep the specular roll at the rim and the bowed door continuous.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};

fn skin(f: &mut Batch, nx: usize, ny: usize, rgb: u32, point: impl Fn(f32, f32) -> Vec3) {
    let mut points = Vec::new();
    let mut uv = Vec::new();
    let mut normals = Vec::new();
    let mut triangles = Vec::new();
    for j in 0..=ny {
        for i in 0..=nx {
            let (u, v) = (i as f32 / nx as f32, j as f32 / ny as f32);
            let p = point(u, v);
            let du = 0.64 / nx as f32;
            let dv = 0.64 / ny as f32;
            let a = point((u + du).min(1.), v) - point((u - du).max(0.), v);
            let b = point(u, (v + dv).min(1.)) - point(u, (v - dv).max(0.));
            let n = a.cross(b).normalize_or_zero();
            let k = points.len() as u32;
            if i < nx && j < ny {
                let hi = k + nx as u32 + 1;
                triangles.extend([k, k + 1, hi + 1, k, hi + 1, hi]);
            }
            points.push(p.to_array());
            normals.push(n.to_array());
            uv.push([u, 1. - v]);
        }
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(triangles));
    f.add(mesh, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, rgb);
}

pub(super) fn sides(b: &mut Block, lo: f32, hi: f32) {
    let mid = (lo + hi) * 0.5;
    let h = hi - lo;
    let f = &mut b.paint;
    f.block([0., mid, -0.533], [1.045, h, 0.049], EDGE);
    for s in SIDES {
        f.block([s * 0.503, mid, 0.], [0.03, h, 1.054], EDGE);
        f.block([s * 0.451, mid, 0.528], [0.158, h, 0.067], PURPLE);
        f.post(s * 0.493, 0.498, lo, hi, 0.067, PURPLE);
        f.post(s * 0.493, -0.497, lo, hi, 0.063, PURPLE);
        for z in [-0.532, 0.538] {
            b.fixtures.post(s * 0.529, z, lo, hi, 0.013, TIN);
        }
        // Diagonal corners around a stepped recess, a raised central
        // belt, and a gently crowned upper panel beneath the louvers.
        skin(f, 52, 56, PURPLE, |u, v| {
            let z = (u - 0.5) * 1.012;
            let y = lo + h * v;
            let chamfer = 0.107 * ramp(z.abs(), 0.244, 0.457);
            let outer = ramp(z.abs(), 0.423, 0.479);
            let end = (1. - ramp(y, 0.259 - chamfer, 0.299 - chamfer))
                + ramp(y, 1.779 + chamfer, 1.816 + chamfer);
            let bevel = (y - 1.009).abs();
            let waist = 1. - ramp(bevel, 0.215 - chamfer, 0.248 - chamfer);
            let hollow = 1. - ramp(z.abs().max(bevel * 1.72), 0.193, 0.222);
            let shoulder = 1. - ramp(bevel, 0.374 + chamfer, 0.423 + chamfer);
            let press = 0.536 + 0.015 * shoulder + 0.017 * waist - 0.021 * hollow;
            vec3(s * (press + 0.019 * outer.max(end)), y, -s * z)
        });
        // The front reveals echo the three pressed panels in the door.
        skin(f, 10, 58, PURPLE, |u, v| {
            let x = (u - 0.5) * 0.136;
            let y = lo + h * v;
            let rib = (TAU * (y - 0.163 + 0.342 * x * s) / 0.603).cos();
            let step = ramp(rib, 0.32, 0.69).max(ramp(x.abs(), 0.041, 0.061));
            vec3(0.45 * s + x, y, 0.562 + 0.013 * step)
        });
        for y in [0.151, 0.425, 0.872, 1.284, 1.721, 2.006] {
            if (lo..hi).contains(&y) {
                let pos = vec3(s * 0.531, y, 0.54);
                b.fixtures.rod(pos, pos + Vec3::Z * 0.017, 0.011, IVORY);
            }
        }
        if hi > 2. {
            let grille = &mut b.fixtures;
            grille.block([s * 0.557, 1.954, 0.], [0.029, 0.181, 0.846], EDGE);
            for n in 0..4 {
                let z = 0.198 * (n as f32 - 1.5);
                grille.block([s * 0.572, 1.957, z], [0.014, 0.132, 0.173], 0x5b5669);
                for i in -5..=5 {
                    grille.block(
                        [s * 0.583, 1.958 + 0.011 * i as f32, z],
                        [0.011, 0.004, 0.174],
                        0xc1c1bf,
                    );
                }
            }
            f.block([s * 0.567, 1.848, 0.], [0.032, 0.025, 0.849], RIB);
        }
    }
    if hi > 2. {
        // Fill the crescent between the top of the door and the canopy.
        for z in [0.524_f32, -0.499] {
            skin(f, 40, 4, PURPLE, |u, v| {
                let x = (u - 0.5) * 1.067 * z.signum();
                vec3(x, 2.021 + v * (crown(x) - 1.989), z)
            });
        }
    }
}

fn crown(x: f32) -> f32 {
    2.239 - 0.169 * (x / 0.559).powi(2)
}

pub(super) fn cap() -> Block {
    let mut b = Block::default();
    let f = &mut b.paint;
    // Twin drainage ribs and a folded rain lip over the door.
    skin(f, 56, 54, 0xf6f5eb, |u, v| {
        let x = (u - 0.5) * 1.142;
        let z = (0.5 - v) * 1.178;
        let bevel = ramp(x.abs(), 0.512, 0.571);
        let high = ramp(z.abs(), 0.546, 0.584);
        let ribs = 1. - ramp((z.abs() - 0.291).abs(), 0.018, 0.057);
        let y = crown(x) + 0.078 + 0.023 * ribs - 0.041 * bevel - 0.014 * high;
        vec3(x, y, z)
    });
    for s in SIDES {
        skin(f, 56, 4, 0xebece9, |u, v| {
            let x = (u - 0.5) * s * 1.142;
            vec3(x, crown(x) - 0.018 + v * 0.086, s * 0.589)
        });
        f.block([0.559 * s, 2.078, 0.], [0.042, 0.071, 1.164], 0xe7e6df);
        f.rod(
            vec3(0.569 * s, 2.052, -0.601),
            vec3(0.569 * s, 2.052, 0.601),
            0.013,
            0xf8f6f5,
        );
        for i in -2..=2 {
            let x = i as f32 * 0.244;
            b.fixtures.rod(
                vec3(x, crown(x) + 0.026, 0.589 * s),
                vec3(x, crown(x) + 0.026, 0.599 * s),
                0.009,
                TIN,
            );
        }
    }
    // The interior of the cap is visible when it spins free.
    skin(f, 34, 3, 0xd8d7d1, |u, v| {
        let x = (u - 0.5) * 1.119;
        vec3(x, crown(x) - 0.012, (v - 0.5) * 1.171)
    });
    f.post(0.391, -0.427, 2.121, 2.311, 0.059, STEEL);
    f.post(0.391, -0.427, 2.287, 2.314, 0.064, INK);
    b
}

pub(super) fn door(b: &mut Block) {
    let f = &mut b.paint;
    let arch = |x: f32| {
        let dx = (x.abs() - 0.172).max(0.);
        1.952 + (0.181_f32.powi(2) - dx.powi(2)).max(0.).sqrt() - 0.065 * x * x
    };
    let profile = |u: f32, v: f32| {
        let x = (u - 0.5) * 0.699;
        let y = 0.127 + v * (arch(x) - 0.127);
        vec3(x, y, 0.)
    };
    skin(f, 42, 94, PURPLE, |u, v| {
        let p = profile(u, v);
        let x = p.x;
        let y = p.y;
        let arc = 0.042 * (x / 0.347).powi(2);
        let side = ramp(x.abs(), 0.289, 0.319);
        let seams = [0.211, 0.502 + arc, 1.056 - arc, 1.234 - arc, 1.88 + arc];
        let mut rib = 0_f32;
        for seam in seams {
            rib = rib.max(1. - ramp((y - seam).abs(), 0.023, 0.057));
        }
        let lip = 0.022 * side.max(rib);
        p.with_z(0.589 + lip + 0.004 * (1. - x.abs() / 0.35))
    });
    skin(f, 42, 3, EDGE, |u, v| profile(1. - u, v).with_z(0.551));
    for s in SIDES {
        f.block([s * 0.348, 1.058, 0.575], [0.013, 1.858, 0.054], RIB);
        let rim = &mut b.fixtures;
        rim.post(s * 0.36, 0.595, 0.115, 1.957, 0.016, 0xd4d0cb);
        let point = |i: usize| {
            let a = i as f32 * FRAC_PI_2 / 12.;
            vec3(
                s * (0.168 + 0.192 * a.cos()),
                1.955 + 0.196 * a.sin(),
                0.595,
            )
        };
        for i in 0..12 {
            rim.rod(point(i), point(i + 1), 0.016, 0xdad7d3);
        }
    }
    b.fixtures.rod(
        vec3(-0.168, 2.151, 0.595),
        vec3(0.168, 2.151, 0.595),
        0.016,
        0xd9d7d4,
    );
    f.rod(
        vec3(-0.348, 0.134, 0.574),
        vec3(0.348, 0.134, 0.574),
        0.017,
        EDGE,
    );
}
