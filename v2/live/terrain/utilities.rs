//! Equipment is drawn once at the anchor, never at its occupied cells.
//! Service access, guard rails and doors all stay inside purchased footprints.
use super::*;
use kilowatt_tycoon::resources::TileContent;

fn apron(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.068, z], [7.753, 0.153, 7.757], STONE);
    for s in [-1., 1.] {
        b.paint
            .block([x + s * 3.49, 0.145, z], [0.102, 0.012, 6.96], 0xd09730);
        for t in [-1., 1.] {
            let u = x + s * 3.165;
            let v = z + t * 2.92;
            b.fixtures.post(u, v, 0.138, 0.274, 0.18, STEEL);
            b.fixtures.post(u, v, 0.26, 1.171, 0.089, 0xf0ad1b);
            b.paint.post(u, v, 0.91, 1.02, 0.091, STEEL);
        }
    }
}

fn transformer_blocks(kva: f32) -> i32 {
    if kva >= 2500. {
        4
    } else if kva >= 1000. {
        3
    } else if kva >= 500. {
        2
    } else {
        1
    }
}

pub(in super::super) fn transformer_size(kva: f32) -> (f32, f32) {
    let count = transformer_blocks(kva) as f32;
    (1.39 * count + 0.48, 1.91 + count * 0.26)
}

pub(super) fn transformer(b: &mut Block, x: f32, z: f32, kva: f32) {
    apron(b, x, z);
    let count = transformer_blocks(kva);
    let (width, top) = transformer_size(kva);
    b.fixtures
        .block([x, 0.241, z], [width + 0.18, 0.198, 3.45], STEEL);
    b.fixtures.block(
        [x, (top + 0.313) * 0.5, z],
        [width, top - 0.31, 3.08],
        0x4c6457,
    );
    b.fixtures
        .block([x, top, z], [width + 0.182, 0.142, 3.25], 0x748079);
    for col in 0..count {
        let u = x + (col as f32 - (count - 1) as f32 * 0.5) * 1.39;
        for s in [-1., 1.] {
            let v = z + s * 1.569;
            b.fixtures
                .block([u, top * 0.546, v], [1.34, top - 0.502, 0.092], 0x617c69);
            for k in 0..8 {
                b.fixtures.block(
                    [u, 0.59 + 0.075 * k as f32, v + s * 0.061],
                    [0.944, 0.036, 0.041],
                    STEEL,
                );
            }
            b.paint.block(
                [u, top - 0.62, v + s * 0.051],
                [0.39, 0.28, 0.019],
                0xffb82b,
            );
            b.fixtures.block(
                [u + 0.54, 1.376, v + s * 0.095],
                [0.038, 0.226, 0.088],
                STEEL,
            );
        }
        for t in [-1., 0., 1.] {
            let v = z + t * 0.915;
            b.fixtures.post(u, v, top, top + 0.68, 0.087, 0x4a4141);
            for i in 0..4 {
                let y = top + 0.176 + i as f32 * 0.117;
                b.fixtures.post(u, v, y, y + 0.071, 0.163, 0x3e3230);
            }
            b.fixtures
                .post(u, v, top + 0.642, top + 0.73, 0.093, 0xbe8654);
        }
    }
    for s in [-1., 1.] {
        for k in -8..=8 {
            b.fixtures.block(
                [
                    x + s * (width / 2. + 0.151),
                    top * 0.56,
                    z + 0.145 * k as f32,
                ],
                [0.345, top - 0.85, 0.071],
                0x394f44,
            );
        }
    }
}

// Standalone ground array (3x2), separate from purchased parking roofs.
pub(super) fn solar(b: &mut Block, x: f32, z: f32) {
    let (w, d, h) = (11.45_f32, 7.5, 2.55);
    b.fixtures.block([x, h, z], [w, 0.26, d], 0x90232a);
    b.fixtures.block([x, h + 0.142, z], [w, 0.032, d], 0x989e9f);
    b.lights
        .block([x, h - 0.06, z + d / 2.], [w, 0.055, 0.04], IVORY);
    for s in [-1., 1.] {
        let u = x + s * (w / 2. - 0.15);
        b.stone.block([u, 0.064, z], [0.719, 0.137, 1.07], STONE);
        b.fixtures.post(u, z, 0.131, h, 0.10, STEEL);
        b.fixtures.post(u, z, 0., 0.38, 0.146, 0x393939);
        b.paint.post(u, z, 0.34, 0.398, 0.149, 0xe7a637);
        b.fixtures
            .block([u, h - 0.199, z], [0.17, 0.154, d - 0.24], 0x858586);
        for dz in [-1., 1.] {
            b.fixtures.rod(
                vec3(u, h - 0.81, z),
                vec3(u, h - 0.215, z + dz * 1.14),
                0.061,
                STEEL,
            );
        }
    }
    // Power conversion enclosure, weather hood and an enclosed raceway.
    let u = x - w / 2. + 0.603;
    b.fixtures
        .block([u, 1.171, z], [0.703, 1.193, 0.904], 0xf0eee6);
    b.fixtures
        .block([u, 1.78, z], [0.754, 0.073, 1.061], 0x59696e);
    b.fixtures.post(u, z, 1.802, h - 0.17, 0.059, STEEL);
    for sign in [-1., 1.] {
        let v = z + 0.461 * sign;
        b.fixtures
            .block([u, 1.317, v], [0.477, 0.305, 0.026], STEEL);
        b.windows.block(
            [u, 1.332, v + sign * 0.016],
            [0.283, 0.094, 0.029],
            0xa9cdb4,
        );
        for i in 0..4 {
            b.fixtures.block(
                [u, 0.738 + i as f32 * 0.062, v],
                [0.447, 0.029, 0.036],
                0x77746f,
            );
        }
        b.fixtures
            .post(u + sign * 0.105, z, 0., 0.591, 0.047, 0x615850);
    }
    b.fixtures
        .block([x, h - 0.181, z], [w - 0.16, 0.129, 0.128], 0x878381);
    for k in -8..=8 {
        b.fixtures.block(
            [x, h + 0.184, z + d * (k as f32 / 18.)],
            [w - 0.046, 0.008, 0.012],
            0x788694,
        );
    }
    let n = (w / 0.87).floor();
    for k in 0..n as i32 {
        for side in [-1., 1.] {
            let u = x - w / 2. + (k as f32 + 0.5) * w / n;
            b.fixtures.block(
                [u, h + 0.184, z + side * d / 4.],
                [0.013, 0.008, d / 2. - 0.091],
                0x526776,
            );
            b.fixtures.block(
                [
                    x - w / 2. + (k as f32 + 0.5) * w / n,
                    h + 0.15,
                    z + side * d / 4.,
                ],
                [w / n - 0.04, 0.06, d / 2. - 0.05],
                0x172c42,
            );
        }
    }
}

pub(super) fn battery(b: &mut Block, x: f32, z: f32) {
    apron(b, x, z);
    b.fixtures
        .block([x, 1.526, z], [5.812, 2.725, 3.151], 0xdcdad3);
    for y in [0.242, 2.905] {
        b.fixtures.block([x, y, z], [5.923, 0.188, 3.27], 0x394649);
    }
    for s in [-1., 1.] {
        for k in -2..=2 {
            let u = x + k as f32 * 1.121;
            let v = z + s * 1.61;
            b.fixtures
                .block([u, 1.55, v], [1.089, 2.31, 0.111], 0xf0ede3);
            b.fixtures.block(
                [u + 0.391, 1.38, v + s * 0.079],
                [0.049, 0.29, 0.055],
                STEEL,
            );
            for j in 0..5 {
                b.fixtures.block(
                    [u, 2.15 + 0.074 * j as f32, v + s * 0.058],
                    [0.789, 0.032, 0.021],
                    0x63767a,
                );
            }
            b.paint
                .block([u, 0.59, v + s * 0.064], [1.088, 0.213, 0.023], 0x218e85);
        }
        for k in -6..=6 {
            b.fixtures.block(
                [x + 2.916 * s, 1.562, z + k as f32 * 0.212],
                [0.076, 2.253, 0.114],
                0xa1aaa7,
            );
        }
        let u = x + s * 1.33;
        b.fixtures
            .block([u, 3.024, z], [1.94, 0.137, 1.891], 0xa4adae);
        b.fixtures.post(u, z, 3.09, 3.145, 0.747, STEEL);
        for i in -5..=5 {
            b.fixtures.block(
                [u + i as f32 * 0.12, 3.154, z],
                [0.027, 0.04, 1.33],
                0x808c92,
            );
        }
    }
}

pub(super) fn security(b: &mut Block, x: f32, z: f32) {
    apron(b, x, z);
    b.stone.block([x, 0.457, z], [3.82, 0.632, 2.745], STONE);
    b.fixtures.block([x, 1.651, z], [3.665, 1.891, 2.694], NAVY);
    for s in [-1., 1.] {
        b.windows
            .block([x, 1.882, z + 1.352 * s], [3.39, 1.055, 0.035], 0x455366);
        b.fixtures
            .block([x, 1.882, z + 1.392 * s], [0.071, 1.086, 0.067], STEEL);
        b.windows
            .block([x + 1.839 * s, 1.88, z], [0.074, 1.065, 2.346], NAVY);
    }
    b.fixtures
        .block([x, 2.665, z], [4.27, 0.245, 3.268], 0x263956);
    b.lights
        .block([x, 2.554, z + 1.642], [3.951, 0.049, 0.039], IVORY);
    b.fixtures.post(x, z, 2.743, 4.71, 0.126, STEEL);
    b.fixtures
        .block([x, 4.607, z], [2.458, 0.146, 0.178], STEEL);
    for s in [-1., 1.] {
        let u = x + 1.051 * s;
        b.fixtures.post(u, z, 4.64, 4.961, 0.086, STEEL);
        b.fixtures
            .block([u, 5.012, z], [0.412, 0.313, 0.789], IVORY);
        b.fixtures
            .block([u, 5.012, z + s * 0.393], [0.352, 0.262, 0.039], 0x101c28);
        b.fixtures
            .block([u, 5.209, z + s * 0.064], [0.461, 0.071, 0.897], 0xdfdcd8);
    }
}

pub(super) fn booster(b: &mut Block, x: f32, z: f32) {
    b.stone.block([x, 0.049, z], [3.24, 0.136, 3.24], STONE);
    b.fixtures.block([x, 0.74, z], [1.48, 1.27, 1.16], 0x667279);
    b.fixtures.post(x, z, 1.344, 6.29, 0.083, STEEL);
    for k in 0..3 {
        let a = std::f32::consts::TAU * k as f32 / 3.;
        let arm = vec3(a.sin(), 0., a.cos());
        let p = vec3(x, 5.04, z) + arm * 0.594;
        b.fixtures.rod(
            vec3(x, 1.31, z),
            vec3(x, 0.123, z) + arm * 1.451,
            0.059,
            STEEL,
        );
        b.fixtures.rod(vec3(x, 5.04, z), p, 0.061, STEEL);
        b.fixtures.add(
            Cuboid::default().into(),
            p,
            vec3(0.344, 1.711, 0.164),
            Quat::from_rotation_y(a),
            0xe6e4db,
        );
    }
    b.lights.post(x, z, 6.26, 6.401, 0.106, IVORY);
}

pub(super) fn amenity(b: &mut Block, p: Vec3, t: TileContent) {
    let (sx, sz) = t.structure_size().unwrap().dimensions();
    let (a, c) = (sx as f32 * 4., sz as f32 * 4.);
    let (x, z) = (p.x + a / 2. - 2., p.z - c / 2. + 2.);
    let trim = match t {
        AmenityWifiRestrooms => NAVY,
        AmenityRestaurant => 0xa42219,
        AmenityLoungeSnacks => 0x186856,
        _ => 0x755032,
    };
    b.stone
        .block([x, 0.041, z], [a - 0.061, 0.106, c - 0.061], 0xa8957e);
    b.brick
        .block([x, 1.789, z], [a - 1.65, 3.54, c - 2.6], 0xf9e3cf);
    streets::roof(b, x, z, a - 1.31, c - 2.23, 4.02, 0x636464);
    b.fixtures
        .block([x, 3.73, z], [a - 1.28, 0.58, c - 2.21], trim);
    for sign in [-1., 1.] {
        let face = z + sign * (c / 2. - 1.29);
        let n = sx - 1;
        for i in -n..=n {
            let u = x + i as f32 * 1.925;
            let (height, y) = if i == 0 {
                (2.836, 1.51)
            } else if t == AmenityWifiRestrooms {
                (0.78, 2.327)
            } else {
                (2.164, 1.798)
            };
            b.fixtures
                .block([u, y, face], [1.834, height + 0.165, 0.169], STEEL);
            b.windows.block(
                [u, y, face + sign * 0.091],
                [1.658, height, 0.036],
                0x465565,
            );
            b.glass.block(
                [u, y, face + sign * 0.121],
                [1.661, height, 0.013],
                0xd5e0ed,
            );
            b.fixtures
                .block([u, y, face + sign * 0.144], [0.051, height, 0.1], STEEL);
            if i == 0 {
                b.fixtures.block(
                    [u, 1.077, face + sign * 0.197],
                    [1.636, 0.061, 0.094],
                    IVORY,
                );
            } else {
                b.stone.block(
                    [u, y - height * 0.5 - 0.061, face + sign * 0.122],
                    [1.842, 0.101, 0.271],
                    STONE,
                );
            }
        }
        b.fixtures.block(
            [x, 3.19, face + sign * 0.517],
            [a - 1.659, 0.306, 1.137],
            trim,
        );
        b.lights.block(
            [x, 3.045, face + sign * 1.086],
            [a - 1.79, 0.053, 0.031],
            IVORY,
        );
        for i in 1..sz * 2 - 1 {
            let v = z + ((i - sz) as f32 + 0.5) * 1.752;
            let u = x + sign * (a / 2. - 0.821);
            b.fixtures.block([u, 1.82, v], [0.152, 1.84, 1.48], STEEL);
            b.windows
                .block([u + 0.08 * sign, 1.82, v], [0.039, 1.643, 1.316], NAVY);
            b.fixtures
                .block([u + 0.112 * sign, 1.835, v], [0.075, 0.069, 1.36], STEEL);
        }
    }
    // The roof pictogram stays legible from above and from either approach.
    let sx = x - a * 0.206;
    let sy = 4.234;
    let ink = |b: &mut Block, ax: f32, az: f32, bx: f32, bz: f32| {
        b.paint.rod(
            vec3(sx + ax, sy, z + az),
            vec3(sx + bx, sy, z + bz),
            0.118,
            IVORY,
        );
    };
    b.fixtures
        .block([sx, 4.146, z], [3.912, 0.073, 3.961], trim);
    match t {
        AmenityWifiRestrooms => {
            for radius in [0.881, 1.56] {
                let point = |i: i32| {
                    let a = i as f32 * 0.26;
                    (a.sin() * radius, 0.81 - a.cos() * radius)
                };
                for i in -4..4 {
                    let (u, v) = point(i);
                    let (r, s) = point(i + 1);
                    ink(b, u, v, r, s);
                }
            }
            b.paint.post(sx, z + 0.81, 4.178, 4.349, 0.185, IVORY);
        }
        AmenityRestaurant => {
            for dx in [-1.21, -0.875, -0.54] {
                ink(b, dx, -1.17, dx, -0.15);
            }
            ink(b, -1.21, -0.15, -0.54, -0.15);
            ink(b, -0.875, -0.15, -0.875, 1.23);
            ink(b, 0.81, -1.17, 0.81, 1.23);
            ink(b, 0.81, -1.17, 0.506, 0.045);
        }
        AmenityLoungeSnacks => {
            for z0 in [-0.77, 0.94] {
                ink(b, -1.1, z0, 0.597, z0);
            }
            for v in [-1.1, 0.597] {
                ink(b, v, -0.77, v, 0.94);
            }
            ink(b, 0.62, -0.501, 1.223, -0.501);
            ink(b, 1.223, -0.501, 1.223, 0.39);
            ink(b, 0.62, 0.39, 1.223, 0.39);
            ink(b, -1.29, 1.273, 0.817, 1.273);
        }
        _ => {
            ink(b, -1.295, 0.477, 1.295, 0.477);
            for x0 in [-1.295, 1.295] {
                ink(b, x0, -0.693, x0, 0.964);
            }
            b.paint
                .block([sx + 0.37, sy, z - 0.022], [1.66, 0.184, 0.58], IVORY);
            b.paint
                .post(sx - 0.832, z - 0.133, sy - 0.067, sy + 0.086, 0.272, IVORY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transformer_ratings_have_distinct_silhouettes_inside_two_tiles() {
        let counts = [100., 500., 1000., 2500.].map(transformer_blocks);
        assert_eq!(counts, [1, 2, 3, 4]);
        for kva in [100., 500., 1000., 2500.] {
            let mut b = Block::default();
            transformer(&mut b, 0., 0., kva);
            let m = b.fixtures.0.unwrap();
            let verts = m
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            assert!(
                verts
                    .iter()
                    .all(|p| p[0].abs() < 4. && p[2].abs() < 4. && p[1] < 4.3)
            );
        }
    }

    #[test]
    fn equipment_and_doors_stay_inside_purchased_footprints() {
        for kind in [
            BatteryPad,
            SecurityPad,
            SolarPad,
            BoosterPad,
            DumpsterPad,
            AmenityWifiRestrooms,
            AmenityLoungeSnacks,
            AmenityRestaurant,
            AmenityDriverRestLounge,
        ] {
            let (w, d) = kind.structure_size().map_or((1, 1), |s| s.dimensions());
            let (x, z) = (w as f32 * 2., d as f32 * 2.);
            let mut b = Block::default();
            match kind {
                BatteryPad => battery(&mut b, 0., 0.),
                SecurityPad => security(&mut b, 0., 0.),
                SolarPad => solar(&mut b, 0., 0.),
                BoosterPad => booster(&mut b, 0., 0.),
                DumpsterPad => locations::bin(&mut b, 0., 0.),
                _ => amenity(&mut b, vec3(2. - x, 0., z - 2.), kind),
            }
            for batch in [
                b.stone, b.brick, b.walls, b.fixtures, b.paint, b.windows, b.glass, b.lights,
            ] {
                if let Some(m) = batch.0 {
                    let verts = m
                        .attribute(Mesh::ATTRIBUTE_POSITION)
                        .unwrap()
                        .as_float3()
                        .unwrap();
                    for p in verts {
                        assert!(
                            p[0].abs() < x && p[2].abs() < z,
                            "{kind:?} at {p:?} outside {x}x{z} half-extents"
                        );
                    }
                }
            }
        }
    }
}
