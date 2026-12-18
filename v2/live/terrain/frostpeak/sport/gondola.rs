//! Open walk-on gondolas for the pedestrian street. A pair of counter-
//! running cabins always hangs from the same cable geometry as the sheaves.
use super::*;
use village::{LANE, hill};
pub(super) const COUNT: usize = 10;
const R: f32 = 1.65;
const START: f32 = 39.17;
const LENGTH: f32 = 52.;
const CIRCUIT: f32 = 2. * (LENGTH + PI * R);
const SPEED: f32 = 2.28;
const BOARD: f32 = 3.06;
const STOPS: [(f32, f32); 5] = [
    (0., 3.29),
    (10.5, 7.73),
    (25.8, 8.63),
    (41.6, 7.45),
    (LENGTH, 3.29),
];

fn support(i: usize) -> Vec3 {
    let (d, h) = STOPS[i];
    let z = -START - d;
    vec3(LANE, hill(z) + h, z)
}

fn point(d: f32) -> Vec3 {
    let i = STOPS[1..]
        .iter()
        .position(|&(s, _)| s >= d)
        .unwrap_or(STOPS.len() - 2);
    let t = (d - STOPS[i].0) / (STOPS[i + 1].0 - STOPS[i].0);
    support(i).lerp(support(i + 1), t) - Vec3::Y * (1.14 * t * (1. - t))
}

pub(super) fn pose(i: usize, t: f32) -> Transform {
    let distance = (i as f32 * CIRCUIT / COUNT as f32 + SPEED * t).rem_euclid(CIRCUIT);
    let (d, q) = cable::haul(distance, LENGTH, R);
    let roll = (d * 0.221 + i as f32).sin() * 0.021 * ramp(0., 5., d) * ramp(0., 5., LENGTH - d);
    Transform::from_translation(point(d) + q * Vec3::NEG_X * R)
        .with_rotation(q * Quat::from_rotation_z(roll))
}

pub(super) fn build(b: &mut Block) {
    for i in 0..STOPS.len() {
        let p = support(i);
        let base = p.with_y(hill(p.z));
        let end = i == 0 || i == STOPS.len() - 1;
        b.stone
            .post(p.x, p.z, base.y - 0.4, base.y + 0.6, 0.49, 0xbcb5a6);
        b.fixtures
            .post(p.x, p.z, base.y + 0.54, p.y - 0.32, 0.28, IRON);
        b.paint
            .post(p.x, p.z, base.y + 0.6, base.y + 1.61, 0.298, village::RED);
        b.paint
            .post(p.x, p.z, base.y + 1.33, base.y + 1.45, 0.302, LINEN);
        if end {
            b.stone.block(
                (base + Vec3::Y * 0.011).to_array(),
                [5.17, 0.225, 5.21],
                0xc9b6a2,
            );
            b.fixtures.post(p.x, p.z, p.y - 0.348, p.y + 0.063, R, IRON);
            b.paint
                .post(p.x, p.z, p.y + 0.071, p.y + 0.844, 2.376, 0x0e554f);
            b.lights
                .post(p.x, p.z, p.y + 0.152, p.y + 0.211, 2.39, 0xffd291);
            b.walls.post(p.x, p.z, p.y + 0.845, p.y + 1.12, 2.48, SNOW);
            let side = if i == 0 { 1. } else { -1. };
            let at = p + vec3(0., 0.472, 2.343 * side);
            b.paint
                .block(at.to_array(), [3.494, 0.776, 0.252], village::GREEN);
            decal(
                b,
                if i == 0 { "LE PANORAMA" } else { "LE VILLAGE" },
                at + Vec3::Z * 0.131 * side,
                vec2(3.18, 0.38),
                Quat::from_rotation_y(if i == 0 { 0. } else { PI }),
                LINEN,
            );
        } else {
            b.fixtures
                .block((p - Vec3::Y * 0.309).to_array(), [3.8, 0.27, 0.33], IRON);
            for s in [-1., 1.] {
                b.fixtures
                    .rod(p - Vec3::Y * 1.65, p + vec3(s * R, -0.38, 0.), 0.108, STEEL);
                for dz in [-0.253, 0., 0.253] {
                    let at = p + vec3(s * R, -0.126, dz);
                    b.fixtures
                        .rod(at - Vec3::X * 0.078, at + Vec3::X * 0.078, 0.129, IRON);
                }
            }
        }
        if i + 1 < STOPS.len() {
            for j in 0..10 {
                let at = |k: i32| point(STOPS[i].0.lerp(STOPS[i + 1].0, k as f32 * 0.1));
                for x in [-R, R] {
                    b.fixtures
                        .rod(at(j) + Vec3::X * x, at(j + 1) + Vec3::X * x, 0.028, IRON);
                }
            }
        }
    }
}

use village::{GOLD, IRON, LINEN};

pub(super) fn car(variant: usize) -> Batch {
    let mut b = Batch::default();
    let paint = [village::RED, village::GREEN, BLUE][variant];
    let at = |x, y, z| vec3(x, y - BOARD, z);
    b.block([0., 0., 0.], [0.244, 0.121, 0.54], IRON);
    b.rod(Vec3::ZERO, at(0., 2.34, 0.297), 0.064, IRON);
    b.block(at(0., -0.019, 0.).to_array(), [1.646, 0.175, 1.323], IRON);
    for s in [-1., 1.] {
        let joint = at(s * 0.76, 2.038, 0.54);
        b.rod(at(0., 2.34, 0.297), joint, 0.058, IRON);
        b.rod(joint, at(s * 0.76, 0., 0.54), 0.052, IRON);
        b.rod(
            at(s * 0.765, 1.082, -0.58),
            at(s * 0.765, 0., -0.58),
            0.041,
            STEEL,
        );
        b.rod(
            at(s * 0.765, 1.082, -0.58),
            at(s * 0.765, 1.082, 0.58),
            0.046,
            STEEL,
        );
        b.rod(
            at(0.765, 1.082, s * 0.58),
            at(-0.765, 1.082, s * 0.58),
            0.047,
            STEEL,
        );
        for (y, h, color) in [
            (0.39, 0.665, paint),
            (0.61, 0.087, LINEN),
            (0.094, 0.062, DARK),
        ] {
            let edge = if color == paint { 0. } else { 0.012 };
            b.block(
                at(s * (0.778 + edge), y, 0.).to_array(),
                [0.085, h, 1.24],
                color,
            );
            b.block(
                at(0., y, s * (0.591 + edge)).to_array(),
                [1.63, h, 0.083],
                color,
            );
        }
        // Three white peaks on the outdoor fleet livery.
        for k in -1..=1 {
            let x = k as f32 * 0.255;
            let top = if k == 0 { 0.521 } else { 0.422 };
            let q = Quat::from_rotation_y(if s > 0. { 0. } else { PI });
            b.add(
                Triangle3d::new(
                    vec3(-0.175, 0.192, 0.),
                    vec3(0.175, 0.192, 0.),
                    vec3(0., top, 0.),
                )
                .into(),
                at(x, 0., s * 0.652),
                Vec3::ONE,
                q,
                LINEN,
            );
        }
    }
    if variant != 2 {
        for i in 0..2 {
            guests::standing(
                &mut b,
                at((i as f32 - 0.5) * 0.657, 0.078, -0.062),
                variant * 2 + i,
            );
        }
        for i in [-1., 1.] {
            let center = at(0.62, 1.017, i * 0.061);
            b.block(center.to_array(), [0.101, 1.87, 0.047], GOLD);
            b.block(
                (center + vec3(0., 0.921, -0.042)).to_array(),
                [0.099, 0.105, 0.091],
                DARK,
            );
        }
    }
    b
}

#[cfg(test)]
#[test]
fn village_cabins_stay_on_the_cable_and_clear_the_street() {
    let mut last = pose(0, 0.).translation;
    for k in 1..=1600 {
        let p = pose(0, k as f32 / 1600. * CIRCUIT / SPEED).translation;
        assert!(p.distance(last) < 0.086, "jump near {p:?}");
        assert!(p.y - BOARD - hill(p.z) > 0.106, "ground contact near {p:?}");
        if (-84.0..-46.0).contains(&p.z) {
            assert!(p.y - BOARD - hill(p.z) > 2.43, "low over street at {p:?}");
        }
        last = p;
    }
    assert!(last.distance(pose(0, 0.).translation) < 0.001);
}
