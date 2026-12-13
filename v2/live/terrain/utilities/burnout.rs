//! Cold, unpowered transformer. The pad, fragments and cabinet form one
//! removable assembly with the same footprint and bay pitch as the new unit.
use super::*;
use crate::live::response::noise;

const CHAR: u32 = 0x201e20;
const ASH: u32 = 0x665e57;
const SCALE: u32 = 0x413a38;
const COPPER: u32 = 0x9d5031;

fn scorched_pad(b: &mut Block, x: f32, z: f32, width: f32) {
    // Tint the stone itself. Distance from the casing gives a black core
    // and a ragged brown fringe without a transparent decal over the slab.
    let mut top = Plane3d::default()
        .mesh()
        .size(7.753, 7.757)
        .subdivisions(79)
        .build();
    let colors = top
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap()
        .iter()
        .map(|&[u, _, v]| {
            let p = vec2(u, v);
            let edge = (p.abs() - vec2(width * 0.44, 1.37))
                .max(Vec2::ZERO)
                .length();
            let soot = noise(p * 1.6) * 0.75 + noise(p * 5.) * 0.42 + noise(p * 18.) * 0.39;
            let t = ((edge - soot + 0.18) / 1.36).clamp(0., 1.);
            let shade = vec3(0.018, 0.014, 0.014)
                .lerp(vec3(0.17, 0.092, 0.055), (2. * t).min(1.))
                .lerp(vec3(0.552, 0.474, 0.371), (2. * t - 1.).max(0.));
            shade.extend(1.).to_array()
        })
        .collect::<Vec<_>>();
    top.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    top.transform_by(Transform::from_xyz(x, 0.1445, z));
    b.stone.0 = Some(top);
    b.stone.block([x, 0.064, z], [7.753, 0.151, 7.757], STONE);
    markings(b, x, z);
    let mut rng = StdRng::seed_from_u64(734);
    for _ in 0..92 {
        let u = rng.random_range(-0.53..0.53) * width;
        let v = rng.random_range(1.73..3.32) * if rng.random_bool(0.5) { -1. } else { 1. };
        let r = rng.random_range(0.027..0.16);
        panel(
            &mut b.fixtures,
            vec3(x + u, 0.145 + r * 0.15, z + v),
            vec3(r, 0.32 * r, 1.53 * r),
            Quat::from_rotation_y(u * 51.),
            [CHAR, SCALE, ASH, 0x171617][rng.random_range(0..4)],
        );
    }
}

pub(in crate::live::terrain) fn wreck(b: &mut Block, x: f32, z: f32, kva: f32) {
    let count = transformer_blocks(kva);
    let Vec3 {
        x: width, y: top, ..
    } = transformer_size_m(kva);
    scorched_pad(b, x, z, width);
    let f = &mut b.fixtures;
    let half = width * 0.5;
    f.block([x, 0.241, z], [width + 0.2, 0.198, 3.45], CHAR);
    b.walls
        .block([x, top * 0.5, z], [width, top - 0.49, 2.66], 0x141316);

    for s in [-1., 1.] {
        let end = x + s * (half + 0.12);
        // Buckled radiator fins and a broken, canted upper manifold.
        f.block([end, 0.51, z], [0.31, 0.13, 2.72], SCALE);
        panel(
            f,
            vec3(end, top - 0.45, z),
            vec3(0.32, 0.15, 2.76),
            Quat::from_rotation_x(-0.11 * s),
            ASH,
        );
        for k in -8..=8 {
            let v = k as f32 * 0.15;
            let tilt = 0.15 * (v * 7.).sin();
            let h = top - 0.95 + v * s * 0.11;
            panel(
                f,
                vec3(end, 0.51 + h * 0.5, z + v),
                vec3(0.36, h, 0.06),
                Quat::from_rotation_z(tilt) * Quat::from_rotation_y(tilt * 2.),
                if k % 3 == 0 { SCALE } else { 0x29272a },
            );
        }
        for side in [-1., 1.] {
            f.block(
                [x + s * (half - 0.1), top * 0.5, z + side * 1.49],
                [0.18, top - 0.56, 0.32],
                SCALE,
            );
        }
    }

    for i in 0..count {
        let u = x + (i as f32 - (count - 1) as f32 * 0.5) * 1.39;
        let skew = if i % 2 == 0 { 1. } else { -1. };
        // Torn roof sheets expose a dark channel and broken porcelain bushings.
        for s in [-1., 1.] {
            let angle = 0.19 + 0.13 * skew * s;
            let y = top - 0.19 + angle * 0.66;
            let v = z + 0.96 * s;
            panel(
                f,
                vec3(u, y, v),
                vec3(1.35, 0.095, 1.51),
                Quat::from_rotation_x(angle * s) * Quat::from_rotation_z(-0.07 * skew),
                if skew == s { SCALE } else { 0x302d2d },
            );
            let pivot = vec3(u, y, v);
            let axis = vec3(skew * 0.61, 0.72, -0.42 * s).normalize();
            let rings = if skew == s { 2 } else { 4 };
            f.post(u, v, y, y + 0.13, 0.25, CHAR);
            let tip = pivot + axis * (0.2 + rings as f32 * 0.115);
            f.rod(pivot, tip, 0.091, SCALE);
            for j in 0..rings {
                let p = pivot + axis * (0.15 + j as f32 * 0.115);
                f.rod(p, p + axis * 0.057, 0.17, 0x60463c);
            }
            f.rod(tip, tip + axis * 0.09, 0.064, COPPER);
            let face = z + 1.55 * s;
            panel(
                f,
                vec3(u, top - 0.385, face),
                vec3(1.38, 0.27, 0.18),
                Quat::from_rotation_z(0.086 * skew),
                SCALE,
            );

            // The upper door has blown open. Windings and cut leads show
            // through the gap above the remaining louvres on either side.
            let coil = top - 0.99;
            f.post(u, face, coil - 0.36, coil + 0.42, 0.296, CHAR);
            for j in -3..=3 {
                let y = coil + j as f32 * 0.088;
                f.post(
                    u,
                    face,
                    y,
                    y + 0.055,
                    0.339,
                    if j == 2 { SCALE } else { COPPER },
                );
            }
            let hinge = vec3(u, 0.36, face + s * 0.07);
            let rot = Quat::from_rotation_x(s * (0.52 + skew * 0.29 - 0.078 * i as f32))
                * Quat::from_rotation_z(skew * 0.09);
            let h = top - 1.41;
            panel(
                f,
                hinge + rot * Vec3::Y * h * 0.5,
                vec3(1.31, h, 0.093),
                rot,
                0x373739,
            );
            for k in 0..5 {
                panel(
                    f,
                    hinge + rot * vec3(0., 0.19 + 0.081 * k as f32, 0.062 * s),
                    vec3(0.98, 0.034, 0.058),
                    rot,
                    if k < 2 { ASH } else { CHAR },
                );
            }
            for sign in [-1., 1.] {
                let start = vec3(u + sign * 0.43, top - 0.42, face);
                let damage = noise(vec2(i as f32 * 7. + sign, s * 9.));
                let drop = (top - 0.74) * (1. - 0.68 * damage);
                let mut prev = start;
                for k in 1..=9 {
                    let t = k as f32 / 9.;
                    let p = start
                        + vec3(
                            sign * 0.19 * (t * (2. + 6. * damage)).sin(),
                            -t * t * drop,
                            s * (0.26 * (t * 3.).sin() + (1.23 - 0.65 * damage) * t),
                        );
                    f.rod(
                        prev,
                        p,
                        if k == 9 { 0.025 } else { 0.046 },
                        if k == 9 { 0xb96f47 } else { 0x121115 },
                    );
                    prev = p;
                }
            }
        }
    }
}
