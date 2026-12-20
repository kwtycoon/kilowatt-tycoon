//! Four rounded antenna panels frame a radio emblem visible from the lot camera.
use super::{
    brand::{GOLD, MINT, NAVY, TEAL, logo},
    *,
};
use std::f32::consts::FRAC_PI_2;

const ENAMEL: u32 = 0xfff5df;
const ALLOY: u32 = 0x879ca3;

pub(in super::super) fn booster(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.049, z], [3.32, 0.14, 3.32], STONE);
    for side in [-1., 1.] {
        let u = x + side * 1.33;
        b.paint.block([u, 0.123, z], [0.085, 0.012, 2.68], GOLD);
        for end in [-1., 1.] {
            let v = z + end * 1.31;
            b.fixtures.post(u, v, 0.119, 0.24, 0.17, NAVY);
            b.paint.post(u, v, 0.23, 0.87, 0.106, GOLD);
            b.fixtures.post(u, v, 0.62, 0.72, 0.11, NAVY);
            b.fixtures.post(u, v, 0.86, 0.9, 0.108, ALLOY);
        }
    }

    cabinet(b, x, z);
    b.fixtures.post(x, z, 1.55, 5.99, 0.26, NAVY);
    b.fixtures.post(x, z, 1.55, 1.81, 0.54, ALLOY);
    b.paint.post(x, z, 1.78, 1.93, 0.42, TEAL);
    b.fixtures.post(x, z, 3.54, 3.89, 0.4, NAVY);
    b.paint.post(x, z, 3.6, 3.76, 0.407, GOLD);
    for i in 0..4 {
        let q = Quat::from_rotation_y(i as f32 * FRAC_PI_2);
        let at = |h, r| vec3(x, h, z) + q * Vec3::Z * r;
        b.fixtures.rod(at(1.74, 0.42), at(2.56, 0.21), 0.076, ALLOY);
        b.paint.rod(at(2.58, 0.255), at(3.49, 0.255), 0.037, MINT);
        for h in [4.35, 5.56] {
            b.fixtures.rod(at(h, 0.19), at(h, 1.), 0.1, ALLOY);
        }
        // A dark rubber backing outlines the curved porcelain radome.
        for (r, radius, color) in [(0.92, 0.515, NAVY), (1.01, 0.475, ENAMEL)] {
            panel(
                &mut b.fixtures,
                at(4.97, r),
                vec3(2. * radius, 1.46, 0.21),
                q,
                color,
            );
            for h in [4.24, 5.7] {
                b.fixtures
                    .rod(at(h, r - 0.105), at(h, r + 0.105), radius, color);
            }
        }
        panel(
            &mut b.paint,
            at(5.42, 1.12),
            vec3(0.947, 0.86, 0.034),
            q,
            NAVY,
        );
        logo(b, at(5.42, 1.153), q, 0.66);
        panel(
            &mut b.paint,
            at(4.34, 1.12),
            vec3(0.948, 0.21, 0.027),
            q,
            TEAL,
        );
        panel(
            &mut b.lights,
            at(4.55, 1.12),
            vec3(0.74, 0.066, 0.024),
            q,
            MINT,
        );
    }
    crown(b, x, z);
}

fn cabinet(b: &mut Block, x: f32, z: f32) {
    b.fixtures.block([x, 0.22, z], [1.94, 0.21, 1.55], NAVY);
    b.fixtures.block([x, 0.9, z], [1.8, 1.16, 1.44], ENAMEL);
    b.paint.block([x, 1.46, z], [1.91, 0.12, 1.54], TEAL);
    b.fixtures.block([x, 1.56, z], [1.97, 0.12, 1.6], NAVY);
    for s in [-1., 1.] {
        let face = z + s * 0.738;
        b.fixtures.block([x, 1.08, face], [1.81, 0.62, 0.052], NAVY);
        label(
            &mut b.windows,
            "KWT",
            vec3(x, 1.08, face + s * 0.039),
            vec2(1.4, 0.42),
            facing(s),
        );
        for i in 0..3 {
            b.fixtures.block(
                [x, 0.45 + i as f32 * 0.104, face],
                [1.28, 0.045, 0.057],
                STEEL,
            );
        }
        let q = Quat::from_rotation_y(s * FRAC_PI_2);
        panel(
            &mut b.fixtures,
            vec3(x + 0.91 * s, 0.89, z),
            vec3(1.06, 0.94, 0.04),
            q,
            NAVY,
        );
        logo(b, vec3(x + 0.948 * s, 0.89, z), q, 0.76);
    }
}

fn crown(b: &mut Block, x: f32, z: f32) {
    b.fixtures.post(x, z, 5.93, 6.23, 0.68, NAVY);
    b.paint.post(x, z, 6.21, 6.34, 1.02, GOLD);
    b.fixtures.post(x, z, 6.33, 6.37, 0.91, NAVY);
    b.paint.post(x, z, 6.37, 6.41, 0.14, MINT);
    for s in [-1., 1.] {
        for r in [0.4, 0.71] {
            let point = |i: i32| {
                let (sin, cos) = (i as f32 * 0.39).sin_cos();
                vec3(x + s * r * cos, 6.39, z + r * sin)
            };
            for i in -2..2 {
                b.paint.rod(point(i), point(i + 1), 0.07, MINT);
            }
        }
    }
}
