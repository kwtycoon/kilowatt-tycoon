//! Recessed window bays face the pedestrian lane. The pastry cases, ski
//! racks and café tables sit between real glass and a warm rear wall.
use super::*;

const OAK: u32 = 0x985332;
const WALNUT: u32 = 0x502b23;

pub(super) fn store(b: &mut Block, house: &House, x: f32, step: f32, w: f32, door: bool) {
    let color = house.roof;
    let sill = if door { 0.012 } else { 0.486 };
    let mullion = if door { 0.069 } else { 0.033 };
    let y = (2.68 + sill) * 0.5;
    let depth = 2.68 - sill;
    b.stone.block(
        [x, sill * 0.5 - 1.12, -0.656],
        [step, 2.24 + sill, 1.544],
        0xb99d83,
    );
    let gold = if door {
        0xee9243
    } else if x < 0. {
        0xf7ab52
    } else {
        0xffc278
    };
    b.windows
        .block([x, 1.395, -1.377], [step - 0.063, 2.69, 0.105], gold);
    b.timber
        .block([x, 0.761, -1.273], [step - 0.072, 1.38, 0.103], OAK);
    b.glass.block([x, y, 0.088], [w, depth, 0.018], 0xc5d8e1);
    for side in [-1., 1.] {
        b.timber.block(
            [x + side * (w + step) * 0.25, 1.526, -0.659],
            [(step - w) * 0.5, 2.942, 1.51],
            WALNUT,
        );
        b.walls.block(
            [x + side * (w * 0.5 + 0.047), y, 0.137],
            [0.139, depth + 0.149, 0.147],
            color,
        );
        b.walls.block(
            [x + side * (w * 0.5 + 0.13), 1.441, 0.124],
            [0.058, 2.732, 0.083],
            LINEN,
        );
    }
    for ht in [sill + 0.057, 2.144, 2.653] {
        b.walls
            .block([x, ht, 0.154], [w + 0.177, 0.107, 0.127], color);
        b.fixtures
            .block([x, ht + 0.042, 0.229], [w + 0.191, 0.026, 0.029], GOLD);
    }
    b.walls.block([x, y, 0.146], [mullion, depth, 0.139], IRON);
    b.fixtures.post(x, -0.716, 2.197, 2.698, 0.017, IRON);
    b.paint.post(x, -0.716, 2.135, 2.245, 0.188, color);
    b.lights.post(x, -0.716, 2.032, 2.151, 0.148, 0xffd68d);
    if door {
        for side in [-1., 1.] {
            b.fixtures
                .post(x + side * 0.149, 0.296, 0.897, 1.31, 0.022, GOLD);
            for h in [0.926, 1.281] {
                b.fixtures
                    .block([x + side * 0.149, h, 0.216], [0.044, 0.05, 0.169], GOLD);
            }
        }
        b.timber.block([x, 0.281, 0.189], [w, 0.436, 0.09], color);
        b.stone
            .block([x, 0.031, 0.371], [2.241, 0.151, 0.802], 0xbca391);
        b.fixtures
            .block([x, 0.118, 0.429], [1.334, 0.036, 0.595], IRON);
        return;
    }
    b.stone
        .block([x, sill - 0.028, 0.16], [w + 0.31, 0.14, 0.4], 0xd8b89a);
    b.walls
        .block([x, sill + 0.05, 0.312], [w + 0.286, 0.064, 0.116], SNOW);
    match house.shop {
        "LE FOURNIL" | "PÂTISSERIE" | "L'ÉRABLIÈRE" | "CRÊPERIE" => bakery(b, x, w),
        "LOCATION" | "LE PATIN" | "SKI" | "LA MAILLE" | "BOUTIQUE" => rental(b, x, w),
        _ => tables(b, x, w, color),
    }
}

fn bakery(b: &mut Block, x: f32, w: f32) {
    b.timber
        .block([x, 0.692, -0.574], [w - 0.09, 0.46, 0.886], OAK);
    for (t, depth) in [(0.934, -0.57), (1.347, -0.758)] {
        b.walls
            .block([x, t, depth], [w - 0.081, 0.061, 0.612], WALNUT);
        b.lights.block(
            [x, t - 0.015, depth + 0.311],
            [w - 0.113, 0.019, 0.024],
            0xffb356,
        );
        for s in [-1., 1.] {
            b.fixtures.post(
                x + s * (w * 0.5 - 0.119),
                depth + 0.15,
                t - 0.469,
                t,
                0.027,
                IRON,
            );
        }
        for i in 0..6 {
            let tx = x + (i as f32 - 2.5) * (w - 0.413) / 6.;
            let roll = t < 1.;
            b.paint.add(
                Sphere::new(1.).mesh().uv(8, 5),
                vec3(tx, t + 0.108, depth),
                vec3(0.117, 0.091, if roll { 0.148 } else { 0.304 }),
                Quat::from_euler(EulerRot::YXZ, 0.229, if roll { 0. } else { 0.354 }, 0.),
                [0xd37629, 0xe99838, 0xf5be5f][i % 3],
            );
        }
        b.walls.block(
            [x - 0.31, t + 0.082, depth + 0.319],
            [0.258, 0.144, 0.021],
            LINEN,
        );
    }
}

fn rental(b: &mut Block, x: f32, w: f32) {
    for y in [0.622, 1.202] {
        b.timber
            .block([x, y, -0.721], [w - 0.114, 0.151, 0.271], OAK);
    }
    for (j, col) in [RED, 0xe8980e, LAKE, GREEN].into_iter().enumerate() {
        for side in [-1., 1.] {
            let pos = vec3(
                x + (j as f32 - 1.5) * w * 0.19 + side * 0.068,
                1.363,
                -0.441,
            );
            let q = Quat::from_rotation_z(-0.076);
            for (ht, h, c) in [
                (0., 1.718, col),
                (0.568, 0.102, LINEN),
                (-0.131, 0.243, IRON),
            ] {
                b.paint.add(
                    Cuboid::default().into(),
                    pos + q * vec3(0., ht, if ht == 0. { 0. } else { 0.042 }),
                    vec3(0.118, h, 0.055),
                    q,
                    c,
                );
            }
        }
    }
}

fn tables(b: &mut Block, x: f32, w: f32, color: u32) {
    for side in [-1., 1.] {
        let tx = x + side * w * 0.269;
        b.timber
            .block([tx + 0.077, 1.064, -0.811], [0.474, 0.657, 0.12], WALNUT);
        b.paint
            .block([tx + 0.077, 1.089, -0.729], [0.378, 0.501, 0.083], color);
        b.fixtures.post(tx, -0.452, 0.451, 0.901, 0.061, IRON);
        b.timber.post(tx, -0.452, 0.887, 0.973, 0.36, OAK);
        b.walls.post(tx, -0.387, 0.975, 1.088, 0.062, LINEN);
        b.fixtures
            .post(tx + 0.132, -0.628, 0.976, 1.184, 0.047, IRON);
    }
    for y in [1.548, 1.899] {
        b.timber
            .block([x, y, -1.124], [w - 0.148, 0.056, 0.24], OAK);
        for i in -2..=2 {
            let tx = x + i as f32 * 0.188;
            b.paint.post(
                tx,
                -1.057,
                y + 0.031,
                y + 0.234,
                0.069,
                if i % 2 == 0 { IRON } else { color },
            );
        }
    }
}
