//! Equipment staged for the announced expansion. Keep the approach road
//! clear and leave with the rest of the set when play resumes.
use super::*;

const RUST: u32 = 0x983d24;
const GALV: u32 = 0xb2b7b0;

pub(super) fn build(b: &mut Block) {
    for (x, z, color) in [
        (-20.1, 39.8, RUST),
        (-5.74, 39.8, TEAL),
        (36.19, 39.8, TEAL),
    ] {
        container(b, x, z, color);
    }
    // Six new gantry arms still bolted to the shipping skids.
    for i in 0..6 {
        let x = 12.7 + i as f32 * 2.24;
        for z in [33.7, 38.4] {
            b.fixtures.block([x, 0.12, z], [2., 0.24, 0.32], WOOD);
            b.fixtures.block([x, 0.71, z], [1.71, 0.095, 0.092], STEEL);
        }
        for side in SIDES {
            let rail = x + 0.74 * side;
            b.fixtures
                .block([rail, 0.445, 36.], [0.23, 0.41, 6.89], TEAL);
            b.fixtures
                .block([rail, 0.673, 36.], [0.35, 0.058, 6.89], TIN);
            for z in [32.58, 39.42] {
                b.fixtures
                    .block([rail, 0.48, z], [0.48, 0.526, 0.124], GOLD);
            }
        }
        for i in 0..5 {
            let dz = i as f32 * 1.279;
            plank(
                &mut b.fixtures,
                vec3(x - 0.69, 0.45, 32.8 + dz),
                vec3(x + 0.69, 0.45, 33.989 + dz),
                0.109,
                0.121,
                TEAL,
            );
        }
    }
    for (x, z, count) in [(-43.4, 38.7, 4), (-22.8, 34., 3), (4.32, 35.7, 2)] {
        for i in 0..count {
            reel(&mut b.fixtures, vec3(x + i as f32 * 2.26, 1.5, z), i == 0);
        }
    }
    for n in 0..23 {
        let x = -54. + 4.04 * n as f32;
        if !(-33. ..-25.).contains(&x) && !(0. ..10.).contains(&x) {
            // Sloped concrete barriers and their high-visibility ends.
            b.stone
                .block([x, 0.158, 30.62], [3.97, 0.32, 0.633], 0x928c7d);
            b.stone
                .block([x, 0.597, 30.62], [3.97, 0.589, 0.349], 0xc2b9a4);
            for side in SIDES {
                b.fixtures
                    .block([x + 1.63 * side, 0.857, 30.62], [0.513, 0.148, 0.364], GOLD);
            }
        }
    }
    for x in [-54.2, -46., -33.5, -26.7, 1.2, 10.4, 25.7] {
        b.paint
            .block([x, 0.008, 36.7], [0.129, 0.008, 9.547], IVORY);
    }
}

fn container(b: &mut Block, x: f32, z: f32, color: u32) {
    let f = &mut b.fixtures;
    b.walls.block([x, 1.314, z], [12.135, 2.567, 2.438], color);
    for s in SIDES {
        let end = x + s * 6.053;
        let edge = z + s * 1.186;
        for i in 0..34 {
            f.block(
                [x + 0.348 * i as f32 - 5.743, 1.31, edge],
                [0.167, 2.406, 0.129],
                color,
            );
        }
        for i in -1..=1 {
            f.block(
                [end, 1.344, z + i as f32 * 1.151],
                [0.157, 2.658, 0.16],
                STEEL,
            );
        }
        for y in [0.11, 2.567] {
            f.block([x, y, edge], [12.19, 0.155, 0.166], color);
        }
        for i in [-0.82, -0.19, 0.19, 0.82] {
            f.post(end + s * 0.107, z + i, 0.15, 2.565, 0.035, GALV);
        }
    }
    for i in 0..26 {
        f.block(
            [x + i as f32 * 0.453 - 5.66, 2.614, z],
            [0.172, 0.071, 2.301],
            color,
        );
    }
    f.block([x + 4.8, 1.87, z + 1.256], [1.494, 0.54, 0.026], IVORY);
}

fn reel(f: &mut Batch, p: Vec3, spare: bool) {
    let axle = |d: f32| p + Vec3::X * d;
    let jacket = if spare { 0xc25824 } else { INK };
    f.rod(axle(-0.82), axle(0.82), 1.057, jacket);
    for i in 0..10 {
        let x = -0.79 + i as f32 * 0.161;
        f.rod(axle(x), axle(x + 0.128), 1.103, jacket);
    }
    for s in SIDES {
        f.rod(axle(0.825 * s), axle(0.948 * s), 1.344, WOOD);
        f.rod(axle(0.949 * s), axle(1.01 * s), 0.474, GALV);
        f.rod(axle(1.011 * s), axle(1.021 * s), 0.238, INK);
        f.block([p.x, 0.171, p.z + s * 0.63], [2.06, 0.344, 0.306], WOOD);
    }
}
