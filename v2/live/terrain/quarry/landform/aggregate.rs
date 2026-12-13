//! Continuously pressed windrow at the dozer cutting edge. The rolling
//! material and the static bed share a profile so chips always start in
//! the face and return to the pile before a new group comes over the lip.
use super::*;

pub(in crate::live) fn crest(u: f32, v: f32) -> Vec3 {
    let ripple = 0.066 * (v * 12.6 - u * 3.8).cos() + 0.043 * (u * 9.3 + v * 7.24).sin();
    let depth = (1. - v.abs().powf(2.74)).max(0.);
    let peak = 0.19 + 0.036 * (v * 6.348).sin();
    let lift = if u < peak {
        (1. - ((u - peak) / peak).powi(2)).max(0.).sqrt()
    } else {
        let d = ((u - peak) / (1. - peak)).clamp(0., 1.);
        (1. - d * d * (2.53 - 1.53 * d)).powf(0.82)
    };
    let ribs = (v * 29. + u * 2.612).sin() * (v * 17. - u * 3.281).cos();
    let h = lift * depth * (1.197 + ripple + 0.041 * ribs);
    vec3(
        0.207 - (2.537 + ripple + 0.185 * depth) * u,
        h - 0.032,
        v * (2.083 + u * 0.395),
    )
}

// A rounded, chipped clod with finite volume. Avoid a fan of needle-like
// pyramids against the leading edge when the lens is close to the ground.
fn clod(out: &mut Surface, center: Vec3, r: f32, tone: Vec3, rng: &mut StdRng) {
    let rot = Quat::from_euler(
        EulerRot::YXZ,
        rng.random_range(0.0..TAU),
        rng.random_range(-0.667..0.556),
        rng.random_range(-0.757..0.628),
    );
    let d = vec3(
        1.06,
        rng.random_range(0.489..0.926),
        rng.random_range(0.596..1.325),
    ) * r;
    let point = |p| center + rot * (d * p);
    let mut rings = [[Vec3::ZERO; 3]; 7];
    for (j, ring) in rings.iter_mut().enumerate() {
        let a = (j as f32 + rng.random_range(-0.165..0.198)) * TAU / 7.;
        let ray = vec3(a.cos(), 0., a.sin()) * rng.random_range(0.787..1.145);
        for (i, (height, rad)) in [(-0.713, 0.707), (0.127, 1.), (0.74, 0.652)]
            .into_iter()
            .enumerate()
        {
            let xy = ray * rad * rng.random_range(0.874..1.085);
            ring[i] = point(xy + Vec3::Y * (height + rng.random_range(-0.157..0.156)));
        }
    }
    let top = point(vec3(0.127, 0.941, -0.166));
    let bottom = point(vec3(-0.196, -0.923, 0.084));
    for j in 0..7 {
        let k = (j + 1) % 7;
        let v = tone * rng.random_range(0.841..1.13);
        for i in 0..2 {
            let lo = v * [0.46, 0.878][i];
            let hi = v * [0.878, 1.084][i];
            out.quad(
                [rings[j][i], rings[j][i + 1], rings[k][i + 1], rings[k][i]],
                [lo, hi, hi, lo],
            );
        }
        out.quad(
            [rings[j][2], top, rings[k][2], rings[j][2]],
            [v, tone * 1.25, v, v],
        );
        out.quad(
            [rings[j][0], rings[k][0], bottom, rings[j][0]],
            [v * 0.473; 4],
        );
    }
}

fn mineral(i: usize) -> Vec3 {
    linear(
        [
            0xeaa16e, 0xd98755, 0xf7955c, 0xe2915a, 0xc27852, 0xefac80, 0xbc745a, 0xfecc94,
        ][i % 8],
    )
}

pub(in crate::live) fn windrow(
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    server: &AssetServer,
) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
    let mut out = Surface::default();
    let mut rng = StdRng::seed_from_u64(7244);
    let tone = linear(0xe98c52);
    const ROWS: usize = if cfg!(target_arch = "wasm32") { 28 } else { 56 };
    const SPAN: usize = if cfg!(target_arch = "wasm32") { 46 } else { 94 };
    let mut previous = None;
    for i in 0..=ROWS {
        let u = i as f32 / ROWS as f32;
        let row: [(Vec3, Vec3); SPAN + 1] = std::array::from_fn(|j| {
            let v = j as f32 * 2. / SPAN as f32 - 1.;
            let mut p = crest(u, v);
            if i > 0 && i < ROWS && j > 0 && j < SPAN {
                p += vec3(
                    rng.random_range(-0.012..0.013),
                    rng.random_range(-0.016..0.017),
                    rng.random_range(-0.012..0.015),
                );
            }
            let strata = (v * 18.5 + u * 3.45).sin() * (v * 8.23 - u * 19.21).cos();
            let dry = tone.lerp(mineral(5), 0.234 + 0.193 * strata);
            (
                p,
                dry * rng.random_range(0.832..1.221) * (0.73 + p.y * 0.295),
            )
        });
        if let Some(last) = previous {
            let last: [(Vec3, Vec3); SPAN + 1] = last;
            for j in 0..SPAN {
                let strip = [last[j], row[j], row[j + 1], last[j + 1]];
                out.quad(strip.map(|p| p.0), strip.map(|p| p.1));
            }
        }
        previous = Some(row);
    }
    let count = if cfg!(target_arch = "wasm32") {
        220
    } else {
        804
    };
    for i in 0..count {
        let u = rng.random_range(0.112..1.091);
        let v = rng.random_range(-1.134..1.128);
        let p = crest(u, v);
        let edge = u >= 0.978 || v.abs() > 1.;
        let r = if i % 31 == 0 && !edge {
            rng.random_range(0.069..0.132)
        } else {
            0.012 + 0.058 * rng.random::<f32>().powi(2)
        };
        let tint = tone.lerp(mineral(i), 0.651) * rng.random_range(0.764..1.113);
        clod(
            &mut out,
            p.with_y((p.y - r * 0.176).max(r * 0.23)),
            r,
            tint,
            &mut rng,
        );
    }
    (
        Mesh3d(meshes.add(out.blended(1.069, 0.724))),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.931,
            reflectance: 0.191,
            ..masonry(server, "quarry")
        })),
    )
}

pub(in crate::live) fn spray(i: usize) -> Mesh {
    let mut rng = StdRng::seed_from_u64(697 + i as u64);
    let mut stone = Surface::default();
    for chip in 0..7 {
        let p = vec3(
            rng.random_range(-0.098..0.113),
            rng.random_range(-0.022..0.037),
            rng.random_range(-0.131..0.132),
        );
        let r = if chip == 0 {
            0.082
        } else {
            rng.random_range(0.018..0.049)
        };
        clod(&mut stone, p, r, mineral(i + chip), &mut rng);
    }
    stone.blended(0.527, 0.612)
}
