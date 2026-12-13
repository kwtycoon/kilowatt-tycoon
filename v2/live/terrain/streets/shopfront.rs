//! Real window reveals let the displays move behind the mullions on orbit.
//! All the shopfronts share one glass surface batch and one lighting batch.
use super::*;

pub(super) fn retail(b: &mut Block, x: f32, face: f32, w: f32, style: usize, trim: u32) {
    let seat = glazing(b, x, face, w, style, trim);
    if !style.is_multiple_of(3) {
        cafe(b, seat, face + 1.91);
    }
}

pub(super) fn awning_depth(style: usize) -> f32 {
    if style.is_multiple_of(3) { 1.46 } else { 1.02 }
}

pub(super) fn glazing(b: &mut Block, x: f32, face: f32, w: f32, style: usize, trim: u32) -> f32 {
    let bays = ((w - 1.) / 2.45).round() as i32;
    let step = (w - 1.02) / bays as f32;
    let door = if style.is_multiple_of(2) { 0 } else { bays - 1 };
    let timber = [0x71432c, 0x593727, 0x865538][style % 3];
    let shelf_depth = face - 0.94;
    // Floor, lintel, and the illuminated plaster wall behind the fixtures.
    b.stone
        .block([x, 0.082, face - 0.76], [w, 0.18, 1.82], 0xb9936d);
    b.windows
        .block([x, 1.61, face - 1.65], [w - 0.49, 2.8, 0.051], 0xdeac70);
    b.fixtures
        .block([x, 2.94, face + 0.029], [w - 0.55, 0.146, 0.242], STEEL);
    for i in 0..=bays {
        let u = x + (i as f32 - bays as f32 * 0.5) * step;
        b.fixtures
            .block([u, 1.5, face + 0.046], [0.078, 2.81, 0.115], STEEL);
        b.walls
            .block([u, 1.65, face - 1.28], [0.084, 2.82, 0.68], timber);
    }
    for i in 0..bays {
        let u = x + (i as f32 - (bays - 1) as f32 * 0.5) * step;
        b.glass
            .block([u, 1.56, face + 0.021], [step, 2.73, 0.013], 0xc7e7f6);
        b.fixtures
            .block([u, 2.42, face + 0.073], [step, 0.057, 0.077], LAMP);
        b.fixtures
            .block([u, 1.56, face + 0.067], [0.056, 2.71, 0.091], LAMP);
        if i == door {
            b.stone
                .block([u, 0.124, face + 0.53], [step + 0.07, 0.158, 1.2], STONE);
            b.fixtures
                .block([u, 0.285, face + 0.059], [step, 0.193, 0.114], STEEL);
            b.fixtures
                .block([u, 1.11, face + 0.081], [step, 0.077, 0.131], STEEL);
            for sign in [-1., 1.] {
                b.fixtures
                    .post(u + sign * 0.16, face + 0.16, 0.97, 1.48, 0.028, IVORY);
            }
            b.walls
                .block([u, 1.94, face - 1.49], [step * 0.81, 1.8, 0.08], 0x58301f);
            b.windows
                .block([u, 1.96, face - 1.428], [step * 0.56, 0.83, 0.05], 0xa25434);
            b.walls
                .block([u, 1.77, face + 0.087], [0.51, 0.21, 0.033], trim);
            b.windows
                .block([u, 1.77, face + 0.112], [0.38, 0.055, 0.018], IVORY);
            continue;
        }
        b.stone
            .block([u, 0.36, face - 0.043], [step, 0.48, 0.32], 0x988b76);
        b.stone
            .block([u, 0.614, face + 0.033], [step, 0.108, 0.41], COPING);
        b.walls
            .block([u, 0.581, shelf_depth], [step - 0.11, 0.88, 0.39], timber);
        b.lights
            .block([u, 2.47, face - 1.12], [step - 0.29, 0.037, 0.136], IVORY);

        if (style + i as usize).is_multiple_of(3) {
            // Café counter and pendant sconces.
            b.walls
                .block([u, 1.63, face - 1.573], [step - 0.093, 2.39, 0.071], timber);
            b.windows.block(
                [u, 1.81, face - 1.482],
                [step - 0.321, 0.91, 0.041],
                0x603527,
            );
            // Menu slate between two flanks of backlit oak. A few thin
            // rows of chalk stay legible as strokes at street distance.
            b.walls.block(
                [u, 1.81, face - 1.433],
                [step * 0.498, 0.792, 0.064],
                0x223632,
            );
            for (k, width) in [0.353, 0.29, 0.317, 0.242].into_iter().enumerate() {
                b.walls.block(
                    [u, 2.031 - k as f32 * 0.151, face - 1.391],
                    [step * width, if k == 0 { 0.063 } else { 0.039 }, 0.016],
                    0xe0c696,
                );
            }
            b.stone
                .block([u, 1.05, shelf_depth], [step - 0.029, 0.094, 0.65], STONE);
            for side in [-1., 1.] {
                let v = u + side * step * 0.236;
                b.fixtures.post(v, face - 0.58, 2.1, 3.1, 0.016, LAMP);
                b.fixtures.post(v, face - 0.58, 2.01, 2.159, 0.171, timber);
                b.lights.post(v, face - 0.58, 1.851, 2.02, 0.123, IVORY);
                b.fixtures
                    .post(v, face - 0.81, 1.09, 1.298, 0.075, 0xf6e0c3);
            }
        } else {
            // Narrow lit shelves, grouped products and metal edge tags.
            let goods = [0xcd8c3b, 0xf0d5a1, 0xa23a1d, 0x6a8270, 0xb7662a, 0x704437];
            for row in 0..3 {
                let y = 0.998 + row as f32 * 0.408;
                b.walls
                    .block([u, y, shelf_depth], [step - 0.063, 0.068, 0.435], timber);
                b.windows.block(
                    [u, y - 0.024, shelf_depth + 0.222],
                    [step - 0.183, 0.02, 0.015],
                    0xffdea1,
                );
                for k in 0..7 {
                    let product = (row * 5 + k * 3 + k / 2 + style + i as usize) % goods.len();
                    let h = [0.29, 0.18, 0.222, 0.302, 0.161, 0.186][product];
                    let v = u + (k as f32 - 3.) * (step - 0.25) / 7.;
                    b.fixtures.block(
                        [v, y + 0.034 + h * 0.5, shelf_depth - 0.05],
                        [step * 0.092, h, 0.16],
                        goods[product],
                    );
                    if k % 2 == 1 {
                        b.walls.block(
                            [v, y + 0.04 + h * 0.48, shelf_depth + 0.036],
                            [step * 0.077, h * 0.28, 0.021],
                            IVORY,
                        );
                    }
                }
            }
        }
    }

    // Canvas and a scallop-free valance on slim, angled iron supports.
    let depth = awning_depth(style);
    let awning = Quat::from_rotation_x(0.29);
    b.fixtures.add(
        Cuboid::default().into(),
        vec3(x, 3.39, face + depth * 0.46),
        vec3(w - 0.48, 0.081, depth),
        awning,
        trim,
    );
    let edge = face + depth * 0.934;
    let bottom = 3.39 - depth * 0.143;
    b.walls
        .block([x, bottom - 0.119, edge], [w - 0.471, 0.274, 0.073], trim);
    b.fixtures.block(
        [x, bottom - 0.224, edge + 0.041],
        [w - 0.535, 0.022, 0.017],
        0xddc795,
    );
    for i in 0..=bays {
        let u = x + (i as f32 - bays as f32 * 0.5) * step;
        b.fixtures.rod(
            vec3(u, 2.876, face + 0.047),
            vec3(u, bottom - 0.031, edge),
            0.024,
            LAMP,
        );
    }
    for i in 0..bays {
        let u = x + (i as f32 - (bays - 1) as f32 * 0.5) * step;
        b.lights
            .block([u, bottom - 0.04, edge - 0.13], [0.59, 0.039, 0.083], IVORY);
    }
    if door == 0 {
        x + w * 0.165
    } else {
        x - w * 0.165
    }
}

pub(super) fn cafe(b: &mut Block, x: f32, z: f32) {
    b.fixtures.post(x, z, 0.13, 0.194, 0.27, LAMP);
    b.fixtures.post(x, z, 0.19, 0.905, 0.047, LAMP);
    b.fixtures.post(x, z, 0.89, 0.966, 0.517, WOOD);
    b.fixtures.post(x - 0.154, z, 0.962, 1.112, 0.071, IVORY);
    for sign in [-1., 1.] {
        let u = x + sign * 0.825;
        b.walls.block([u, 0.604, z], [0.454, 0.071, 0.49], WOOD);
        for side in [-1., 1.] {
            b.fixtures.post(
                u + sign * 0.196,
                z + 0.187 * side,
                0.132,
                1.077,
                0.027,
                LAMP,
            );
            b.fixtures
                .post(u - sign * 0.18, z + 0.187 * side, 0.132, 0.62, 0.027, LAMP);
        }
        for y in [0.91, 1.034] {
            b.walls
                .block([u + sign * 0.189, y, z], [0.05, 0.086, 0.469], WOOD);
        }
    }
}
