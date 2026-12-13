//! Architectural and planting details specific to the street address.
//! Keep the playable grid and the road ends clear in every location.
use super::*;

// A narrow shopfront, two or three occupied levels and a rooftop stair.
pub(super) fn shophouse(b: &mut Block, x: f32, face: f32, w: f32, style: usize) {
    let facade = [0xe2bf82, 0x769e9e, 0x9dac96, 0xdba17c, 0xc9c2a9, 0x839ba4][style % 6];
    let louvre = [0x295554, 0x603c38, 0x344957, 0x264c51, 0x614334][style % 5];
    let trim = [0xb04a2f, 0x206b6e, 0xc38337, 0x32699c][style % 4];
    let levels = [2, 3, 2, 3, 1, 3, 2][style % 7];
    let top = 3.6 + levels as f32 * 3.1;
    let d = 11.3 + (style % 4) as f32 * 0.7;
    let z = face - d / 2.;
    let f = face + 0.025;
    b.stone.block([x, 1.5, z - 0.86], [w, 3., d - 1.72], facade);
    for s in [-1., 1.] {
        b.stone.block(
            [x + s * (w / 2. - 0.235), 1.53, face - 0.82],
            [0.47, 3.06, 1.76],
            IVORY,
        );
    }
    let seat = shopfront::glazing(b, x, face, w, style, trim);
    match style % 3 {
        1 => saigon::porch::scooter(b, seat, face + 1.609, style),
        2 => shopfront::cafe(b, seat, face + 1.91),
        _ => {}
    }
    b.walls
        .block([x, (top + 3.) / 2., z], [w, top - 3., d], facade);
    b.walls
        .block([x, 3.31, f + 0.11], [w - 0.07, 0.552, 0.312], trim);
    b.lights
        .block([x, 3.115, f + 0.279], [w - 0.66, 0.037, 0.04], IVORY);
    for side in [-1., 1.] {
        b.stone.block(
            [x + side * (w / 2. - 0.129), top / 2. + 1.5, f],
            [0.226, top - 3., 0.211],
            IVORY,
        );
    }
    for floor in 0..levels {
        let base = 3.61 + floor as f32 * 3.1;
        let y = base + 1.27;
        let glass = if (floor + style).is_multiple_of(3) {
            &mut b.windows
        } else {
            &mut b.fixtures
        };
        glass.block([x, y, f + 0.059], [w * 0.53, 2.4, 0.129], 0x344c5a);
        for i in [-1., 0., 1.] {
            b.fixtures.block(
                [x + i * w * 0.262, y, f + 0.143],
                [0.081, 2.48, 0.087],
                IVORY,
            );
        }
        b.fixtures
            .block([x, y + 0.72, f + 0.143], [w * 0.54, 0.082, 0.081], IVORY);
        b.walls
            .block([x, y + 1.31, f + 0.137], [w * 0.62, 0.146, 0.312], IVORY);
        for side in [-1., 1.] {
            let u = x + side * w * 0.343;
            b.walls
                .block([u, y, f + 0.058], [w * 0.119, 2.39, 0.156], louvre);
            for k in -3..=3 {
                b.walls.block(
                    [u, y + k as f32 * 0.286, f + 0.139],
                    [w * 0.103, 0.062, 0.043],
                    0x716752,
                );
            }
        }
        // Projecting galleries. Among the older iron railings are white
        // concrete parapets and deep screens on modernised upper floors.
        let reach = if style.is_multiple_of(2) { 1.14 } else { 0.912 };
        let edge = f + reach;
        b.stone.block(
            [x, base, f + reach / 2.],
            [w - 0.146, 0.153, reach + 0.102],
            0xdcc7a5,
        );
        for h in [0.23, 1.01] {
            b.fixtures
                .block([x, base + h, edge], [w - 0.26, 0.071, 0.091], louvre);
            for side in [-1., 1.] {
                b.fixtures.block(
                    [x + side * (w / 2. - 0.134), base + h, f + reach / 2.],
                    [0.062, 0.064, reach],
                    louvre,
                );
            }
        }
        if matches!(style % 5, 1 | 4) {
            b.walls
                .block([x, base + 0.37, edge], [w - 0.16, 0.754, 0.141], IVORY);
            b.walls.block(
                [x, base + 0.23, edge + 0.079],
                [w - 0.28, 0.097, 0.041],
                facade,
            );
            for t in [-0.488, 0., 0.488] {
                b.fixtures.block(
                    [x + t * (w - 0.26), base + 0.838, edge],
                    [0.055, 0.367, 0.06],
                    louvre,
                );
            }
        } else {
            for i in -5..=5 {
                b.fixtures.block(
                    [x + (w - 0.277) * i as f32 * 0.1, base + 0.55, edge],
                    [0.047, 0.969, 0.054],
                    louvre,
                );
            }
        }
        if matches!(style % 5, 2 | 4) {
            let focus = if floor.is_multiple_of(2) { 0.29 } else { -0.29 };
            for i in -4..=4 {
                b.walls.block(
                    [
                        x + w * (focus + i as f32 * 0.043),
                        base + 1.56,
                        edge - 0.109,
                    ],
                    [0.103, 3.08, 0.156],
                    if style % 5 == 2 { 0x95603a } else { IVORY },
                );
            }
        } else if floor == levels - 1 {
            // Outdoor condenser on the sheltered end of the top balcony.
            let at = vec3(x + w * 0.343, y + 0.819, f + 0.394);
            b.fixtures
                .block(at.to_array(), [0.99, 0.626, 0.391], 0xc4c5b9);
            let fan = at + vec3(-0.129, 0., 0.186);
            b.fixtures.rod(fan, fan + Vec3::Z * 0.032, 0.252, 0x424d4e);
            for t in -2..=2 {
                b.fixtures.block(
                    (fan + vec3(0., t as f32 * 0.076, 0.038)).to_array(),
                    [0.494, 0.021, 0.021],
                    0x999f97,
                );
            }
        }
        if floor == 1 && style.is_multiple_of(5) {
            saigon::porch::balcony(b, x, base, edge, w, style);
        }
        if (style + floor).is_multiple_of(2) {
            let u = x - w * 0.261;
            b.walls.block(
                [u, base + 0.321, edge - 0.312],
                [1.22, 0.485, 0.473],
                0xa45933,
            );
            for i in 0..27 {
                let at = vec3(u + (i % 9) as f32 * 0.126 - 0.507, base + 0.54, edge - 0.28);
                b.foliage.blade(
                    at,
                    i as f32 * 2.4,
                    (i % 5) as f32 * 0.3,
                    0.624,
                    0.131,
                    [0x3e5e34, 0x577f42, 0x87a139][i % 3],
                );
            }
        }
    }
    b.stone
        .block([x, top, z], [w + 0.046, 0.204, d + 0.329], 0x9e998d);
    b.stone.block(
        [x, top + 0.219, face + 0.36],
        [w + 0.053, 0.338, 1.595],
        0xeae0c5,
    );
    if style % 4 == 2 {
        saigon::porch::terrace(b, x, face - 1.762, top, w);
    }
    // Compact stair enclosure with a corrugated rain roof. The side of
    // the roof opposite the stair carries a small stainless water tank.
    let u = x - w * 0.158;
    let v = z - 1.44;
    b.walls
        .block([u, top + 0.835, v], [w * 0.56, 1.526, 4.095], facade);
    b.walls
        .block([u, top + 1.624, v], [w * 0.606, 0.17, 4.315], trim);
    for i in -4..=4 {
        b.fixtures.block(
            [u + i as f32 * w * 0.062, top + 1.716, v],
            [0.049, 0.042, 4.276],
            trim,
        );
    }
    let u = x + w * 0.261;
    for s in [-1., 1.] {
        b.fixtures.block(
            [u + s * 0.526, top + 0.303, z + 2.36],
            [0.113, 0.421, 1.14],
            STEEL,
        );
    }
    if style.is_multiple_of(2) {
        let v = z + 2.36;
        b.fixtures
            .post(u, v, top + 0.427, top + 1.927, 0.582, 0x94a9b2);
        b.fixtures
            .post(u, v, top + 1.923, top + 2.012, 0.324, 0x889bad);
        b.fixtures
            .post(u + 0.61, v, top + 0.086, top + 1.896, 0.052, 0x6c8082);
        for a in [0.51, 0.733, 1.105, 1.494, 1.792] {
            let tint = if a == 1.105 { 0x2c6090 } else { 0xc3ceca };
            b.fixtures
                .post(u, v, top + a - 0.05, top + a + 0.05, 0.607, tint);
        }
        return;
    }
    let tank = vec3(u, top + 0.863, z + 2.36);
    b.fixtures.rod(
        tank - Vec3::X * 0.811,
        tank + Vec3::X * 0.811,
        0.482,
        0x97aab3,
    );
    for a in [-0.623, 0., 0.623] {
        b.fixtures.rod(
            tank + Vec3::X * (a - 0.043),
            tank + Vec3::X * (a + 0.043),
            0.496,
            0xc7c2b4,
        );
    }
}

// A hot industrial district. Keep the sight lines across the depot doors
// low, using desert perennials and gravel in place of the deciduous canopy.
pub(in crate::live::terrain) fn desert_bed(b: &mut Block, p: Vec3, along: Vec3, rng: &mut StdRng) {
    for i in 0..48 {
        let c = p
            + along * rng.random_range(-1.58..1.58)
            + along.cross(Vec3::Y) * rng.random_range(-0.578..0.578);
        let r = rng.random_range(0.073..0.163);
        b.stone.block(
            (c + Vec3::Y * 0.026).to_array(),
            [r * 1.74, r * 0.57, r],
            if i % 3 == 0 { 0xc59a78 } else { 0x846557 },
        );
    }
    for i in -1..=1 {
        let center = p + along * i as f32 * 1.198;
        for k in 0..37 {
            let a = k as f32 * 2.4;
            let lift = 0.141 + k as f32 * 0.035;
            let len = rng.random_range(0.493..0.812);
            b.foliage.blade(
                center,
                a,
                lift,
                len,
                0.116,
                [0x406455, 0x79917a, 0x819983, 0x54736c][k % 4],
            );
        }
        if i == 0 {
            let stem = center + Vec3::Y * 1.29;
            b.fixtures.rod(center, stem, 0.032, 0x72714c);
            for k in 0..18 {
                let end = stem
                    + vec3(
                        (k as f32 * 2.4).cos() * 0.127,
                        k as f32 * 0.025,
                        (k as f32 * 2.4).sin() * 0.127,
                    );
                b.foliage
                    .blade(end, k as f32 * 2.4, 0.3, 0.141, 0.067, 0xf08f45);
            }
        }
    }
}
