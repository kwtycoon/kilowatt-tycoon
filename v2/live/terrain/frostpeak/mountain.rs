//! Continuous surface from the hardstand to the outer ridgeline. The
//! groomed slope, skier trajectories and tower foundations share a datum.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};

pub(super) const BASE: f32 = 54.;
pub(super) const RUN: f32 = 151.;
pub(super) fn piste(t: f32) -> f32 {
    let base = 0.065 * t * t + 0.34 * t;
    base * RUN - 2.1 * (t * TAU).sin() + 1.48 * (t * TAU * 1.5).sin()
}

pub(super) fn center(t: f32) -> f32 {
    -2. - 16. * t + 8.2 * (t * TAU).sin() - 8.5 * (t * PI * 3.).sin()
}

fn random(x: i32, y: i32) -> f32 {
    let mut z = (x as u32).wrapping_mul(0x58ad3743) ^ (y as u32).wrapping_mul(0x117d3ab9);
    z = (z ^ (z >> 16)).wrapping_mul(0x7feb352d);
    z = (z ^ (z >> 15)).wrapping_mul(0x846ca68b);
    ((z ^ (z >> 16)) as f32) * (2. / u32::MAX as f32) - 1.
}

pub(super) fn noise(p: Vec2) -> f32 {
    let a = p.floor().as_ivec2();
    let d = p - p.floor();
    let f = d * d * (Vec2::splat(3.) - 2. * d);
    let row = |y| random(a.x, y).lerp(random(a.x + 1, y), f.x);
    row(a.y).lerp(row(a.y + 1), f.y)
}

fn sample(x: f32, z: f32) -> (f32, f32) {
    // Leave the entire resort base flat, including the circuit.
    let p = vec2(x, z);
    let t = ((-z - BASE) / RUN).max(0.);
    let far = ramp(0., 76., (x.abs() - 95.).max(z - 52.).max(-z - 82.));
    let approach = ramp(0., 27., -z - BASE);
    let smooth = piste(t.min(1.)) * (1. - ramp(1.1, 1.9, t));
    let run = (x - center(t)).abs();
    let groomed = (1. - ramp(12., 22., run)) * (1. - ramp(1.0, 1.22, t));
    let base = smooth * (1. - ramp(32., 110., x.abs()));
    if approach == 0. && far == 0. {
        return (-0.042, 0.);
    }
    let warp = vec2(noise(p * 0.021), noise(p * 0.031 + 14.)) * 10.;
    let q = p + warp;
    // Broad, weathered summits and a saddle behind the ski run.
    let peaks = [
        (-123., -212., 119., 0.79, 0.66),
        (101., -193., 107., 0.81, 0.64),
        (-226., -128., 116., 0.83, 0.67),
        (214., -72., 84., 0.77, 0.72),
        (-62., -290., 88., 0.62, 0.72),
        (30., -318., 110., 0.65, 0.63),
        (-193., 87., 71., 0.72, 0.61),
        (143., 181., 82., 0.64, 0.68),
        (-48., 181., 51., 0.56, 0.61),
    ];
    let mut h = 0_f32;
    for (cx, cz, top, sx, sz) in peaks {
        let delta = (q - vec2(cx, cz)) * vec2(sx, sz);
        let r = (delta.x.abs().powf(1.66) + delta.y.abs().powf(1.66)).powf(1. / 1.66);
        h = h.max(top + 4. - r.hypot(22.));
    }
    let f = q * vec2(0.048, 0.029);
    let spines = 0.72 - noise(f).abs();
    let texture = 6.5 * noise(q * 0.024)
        + 11. * spines
        + 4.5 * (0.45 - noise(f * 2.47).abs())
        + 1.7 * noise(f * 5.7)
        + 0.61 * noise(f * 12.);
    let flank = far * (h + 7. + 0.69 * texture + 4. * noise(p * 0.01)).max(0.);
    let shoulder = approach * (base + 1.56 + noise(q * 0.08) * 1.05 + noise(p * 0.24) * 0.15);
    // Snow rises over the avalanche galleries only beyond their dark
    // interiors. Keep the approach level at either terrain resolution.
    let cover = ramp(96., 108., x.abs())
        * (1. - ramp(115., 149., x.abs()))
        * (1. - ramp(7., 27., (z - 24.).abs()));
    let level = shoulder
        .max(flank)
        .max(cover * (9.6 + 1.2 * noise(p * 0.07)));
    // Taper the foot of the ski run into the track-free lodge apron.
    let y = level.lerp(smooth, groomed);
    (village::grade(p, y) - 0.042, groomed)
}
pub(super) fn ground(x: f32, z: f32) -> f32 {
    sample(x, z).0
}

pub(super) fn build(set: &mut Resort) {
    // Share vertices between cells. Fine at the snow line, coarse beyond
    // the tree line, with exactly the same front face on web and desktop.
    let step = if cfg!(target_arch = "wasm32") {
        2.6
    } else {
        1.9
    };
    let ticks = |left: f32, right: f32| {
        let mut v = Vec::new();
        let mut x = left;
        while x < right {
            v.push(x);
            x += if x.abs() > 245. { step * 2. } else { step };
        }
        v
    };
    let xs = ticks(-372., 372.);
    let zs = ticks(-443., 272.);
    let w = xs.len();
    let mut pts = Vec::with_capacity(w * zs.len());
    let mut colors = Vec::with_capacity(pts.capacity());
    let mut uv = Vec::with_capacity(pts.capacity());
    let mut indices = Vec::new();
    for (j, &z) in zs.iter().enumerate() {
        for (i, &x) in xs.iter().enumerate() {
            let (y, run) = sample(x, z);
            pts.push([x, y, z]);
            uv.push([x / 9., z / 9.]);
            if i > 0 && j > 0 {
                let end = pts.len() as u32 - 1;
                let a = end - w as u32 - 1;
                indices.extend([a, end - 1, end, a, end, a + 1]);
            }
            colors.push([run, 0., 0., 1.]);
        }
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pts.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(indices))
    .with_computed_smooth_normals();
    let ns = mesh
        .attribute(Mesh::ATTRIBUTE_NORMAL)
        .unwrap()
        .as_float3()
        .unwrap();
    let stone = linear(0x35445a);
    let blue = linear(0x899eb2);
    let fresh = linear(0xf7fbff);
    for (([x, y, z], n), shade) in pts.into_iter().zip(ns).zip(&mut colors) {
        let p = vec2(x, z);
        let rock = ramp(15., 46., y) * (1. - shade[0]);
        let grain = noise(p * 0.275) * 0.075 + noise(p * 0.044) * 0.077;
        let ice = ramp(0.65, 0.84, n[1] + grain + 0.044 * n[0]);
        let grey = stone.lerp(blue, (0.5 + grain * 2.).clamp(0., 1.));
        let powder = fresh * (0.92 + 0.055 * noise(p * 0.23) + 0.032 * noise(p * 0.057));
        *shade = powder.lerp(grey, rock * (1. - ice)).extend(1.).to_array();
    }
    let mut mesh = mesh.with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    if !cfg!(target_arch = "wasm32") {
        mesh.generate_tangents().expect("snowfield UVs");
    }
    set.parent.spawn((
        Mesh3d(set.meshes.add(mesh)),
        MeshMaterial3d(set.snow.clone()),
    ));
}
