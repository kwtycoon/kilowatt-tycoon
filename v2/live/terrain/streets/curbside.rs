//! Canal Street. Sidewalks repeat per block, with a row of shops along
//! the two outer edges. Each shop has its own camera cutaway.
mod bank;
mod ground;
pub(in super::super) use ground::Gardens;
mod shops;
use super::*;
pub(in super::super) use bank::canal_bank;
use kilowatt_tycoon::helpers::footpaths::curb;

pub(in super::super) fn curbside(
    b: &mut Block,
    separate: &mut Vec<Block>,
    grid: &SiteGrid,
    i: i32,
    j: i32,
    p: Vec3,
) {
    let (x, z) = (p.x, p.z);
    match grid.get_content(i, j) {
        OfficeBackdrop if j % 3 == 1 && (i == 4 || i == grid.width - 5) => {
            let side = if i == 4 { -1. } else { 1. };
            let style = (j / 3 - 1) as usize + if i == 4 { 0 } else { 4 };
            let row = shops::shop(
                style % shops::SHOPS.len(),
                side,
                j == 4,
                grid.get_content(i, j + 3) != OfficeBackdrop,
            );
            // The camera sometimes removes a whole building. Keep the ground
            // course visible across the exposed courtyard in that view.
            b.stone
                .block([x + side * 6., 0.03, z], [15.94, 0.13, 11.97], 0x958f87);
            turn_row(
                sight::separate(separate),
                row,
                p - Vec3::X * side * 1.92,
                side,
            );
        }
        Sidewalk | LightPole | StreetTree => {
            let side = curb::road_side(i);
            sidewalk(b, x, z, side);
            if grid.get_content(i, j) == StreetTree {
                planter(b, x, z, side, j);
            } else if j == 1 || j == grid.entry_pos.1 - 1 {
                for dz in [-curb::POST.y, curb::POST.y] {
                    let u = x + side * curb::POST.x;
                    b.fixtures.post(u, z + dz, 0.11, 0.93, 0.109, LAMP);
                    b.fixtures.post(u, z + dz, 0.75, 0.83, 0.118, 0xf2d69a);
                }
            }
        }
        Lot if i % 8 == 7 => {
            if j == grid.entry_pos.1 - 1 || j == 1 {
                for mark in -8..=8 {
                    b.paint.block(
                        [x + 2. + mark as f32 * 0.92, 0.01, z],
                        [0.43, 0.015, 2.6],
                        IVORY,
                    );
                }
                let direction = if j == 1 { -1. } else { 1. };
                b.paint.block(
                    [x + 2. + direction * 2., 0.01, z + direction * 1.78],
                    [3.84, 0.015, 0.26],
                    IVORY,
                );
            } else {
                b.paint.block([x + 2., 0.01, z], [0.12, 0.015, 2.2], IVORY);
                // Delineate the parking pockets without marking a second set of
                // bays on top of the simulation's active charging spaces.
                for offset in [-3.87, 3.87] {
                    for dz in [-1.5, -0.5, 0.5, 1.5] {
                        b.paint.block(
                            [x + 2. + offset, 0.01, z + dz],
                            [0.087, 0.013, 0.42],
                            ASPHALT_WHITE,
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

pub(in super::super) fn lantern(b: &mut Block, i: i32, p: Vec3) -> Vec3 {
    let side = curb::road_side(i);
    let x = p.x + side * curb::LAMP.x;
    let z = p.z + curb::LAMP.y;
    let brass = 0xdaa35d;
    for (y, top, r, color) in [
        (0.11, 0.27, 0.25, LAMP),
        (0.26, 1.03, 0.146, LAMP),
        (1., 1.12, 0.168, brass),
        (1.1, 4.14, 0.077, LAMP),
        (4.04, 4.17, 0.13, brass),
        (4.16, 4.26, 0.27, LAMP),
        (4.91, 5.01, 0.41, LAMP),
        (5.24, 5.47, 0.053, brass),
    ] {
        b.fixtures.post(x, z, y, top, r, color);
    }
    b.lights.block([x, 4.58, z], [0.45, 0.64, 0.45], 0xffce83);
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            b.fixtures.block(
                [x + s * 0.23, 4.58, z + t * 0.23],
                [0.051, 0.69, 0.051],
                LAMP,
            );
        }
    }
    b.fixtures.add(
        Cone::new(0.46, 0.31).mesh().resolution(8).build(),
        vec3(x, 5.16, z),
        Vec3::ONE,
        Quat::IDENTITY,
        LAMP,
    );
    // Hang below the awning valance, clear of its outer stripe.
    let sign = x - 1.04 * side;
    let h = 2.62;
    b.fixtures.block([sign, h, z], [2.08, 0.54, 0.083], IVORY);
    for face in [-1., 1.] {
        b.walls
            .block([sign, h, z + face * 0.07], [2.02, 0.5, 0.028], 0x16534e);
        decal(
            b,
            "CANAL ST",
            vec3(sign, h, z + face * 0.098),
            vec2(1.78, 0.32),
            Quat::from_rotation_y(if face < 0. { std::f32::consts::PI } else { 0. }),
            IVORY,
        );
    }
    vec3(x, 4.58, z)
}

fn sidewalk(b: &mut Block, x: f32, z: f32, side: f32) {
    // Blue-grey flags with a narrow band of brick setts and a granite curb.
    let paving_y = curb::TOP - 0.055 / 2.;
    b.stone.block([x, 0.036, z], [4., 0.079, 4.], 0x756c61);
    for k in 0..4 {
        let v = z + k as f32 - 1.5;
        for col in 0..3 {
            let color = [0xb8b6ac, 0xa3aba7, 0xada99e, 0xa4a2a1][(k + 3 * col) % 4];
            b.stone.block(
                [x + side * (col as f32 * 1.08 - 1.46), paving_y, v],
                [1.057, 0.055, 0.98],
                color,
            );
        }
        b.brick.block(
            [x + side * 1.52, paving_y, v],
            [0.55, 0.055, 0.994],
            0xd9c6a7,
        );
        b.stone
            .block([x + side * 1.901, 0.076, v], [0.2, 0.16, 0.99], 0xe3dbcf);
    }
}

fn planter(b: &mut Block, x: f32, z: f32, side: f32, j: i32) {
    let u = x + side * curb::PLANTER_X;
    b.stone.block([u, 0.24, z], [1.64, 0.29, 3.24], 0x67625a);
    b.mulch.block([u, 0.398, z], [1.51, 0.066, 3.05], 0xa88966);
    for s in [-1., 1.] {
        b.stone
            .block([u + s * 0.776, 0.413, z], [0.132, 0.13, 3.31], COPING);
        b.stone
            .block([u, 0.413, z + s * 1.59], [1.47, 0.13, 0.13], COPING);
    }
    let mut rng = StdRng::seed_from_u64(386 + j as u64);
    for dz in [-0.99, 0., 0.99] {
        shrubs(
            b,
            &mut rng,
            vec3(u + side * 0.12, 0.418, z + dz),
            0.54,
            0.59,
        );
    }
}

#[cfg(test)]
#[test]
fn canal_furniture_and_shops_clear_the_bays_and_lanes() {
    // Check each handedness and every storefront, including the independent
    // cutaways. The eight metres either side include the charging pockets.
    let mut grid = SiteGrid::new(16, 22);
    for i in [4, 11] {
        for j in 3..18 {
            grid.set_tile_content(i, j, OfficeBackdrop);
        }
    }
    for (i, walk, side) in [(4, 5, -1.), (11, 10, 1.)] {
        let mut fixed = Block::default();
        let mut features = Vec::new();
        for j in (4..18).step_by(3) {
            curbside(
                &mut fixed,
                &mut features,
                &grid,
                i,
                j,
                vec3(side * 14., 0., 0.),
            );
        }
        assert_eq!(features.len(), 5);
        lantern(&mut fixed, walk, vec3(side * 10., 0., 0.));
        planter(&mut fixed, side * 10., 8., -side, 6);
        features.push(fixed);
        for block in features {
            for batch in [
                block.walls,
                block.stone,
                block.windows,
                block.fixtures,
                block.glass,
                block.lights,
                block.brick,
                block.paint,
            ] {
                let Some(mesh) = batch.0 else { continue };
                for &[x, y, z] in mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap()
                {
                    assert!(vec3(x, y, z).is_finite());
                    assert!(side * x >= 8., "obstruction at ({x}, {y}, {z})");
                }
            }
        }
    }
}
