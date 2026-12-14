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
            climber(b, vec3(u, base, edge), style + floor);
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

// A few stems climb the rail and spill back toward the slab. Anchor each
// spray of bougainvillea to the vine so the blooms stay connected in orbit.
fn climber(b: &mut Block, anchor: Vec3, style: usize) {
    let palette = match style % 3 {
        0 => [0x9f214f, 0xdd3e72, 0xed7e94],
        1 => [0xe65331, 0xfa7546, 0xffac7f],
        _ => [0xc53876, 0xe3598d, 0xea91ba],
    };
    for i in 0..5 {
        let a = style as f32 * 3.211 + i as f32 * 2.239;
        let u = anchor + Vec3::X * (i as f32 - 2.) * 0.205;
        let reach = 0.492 + 0.416 * a.cos().abs();
        let vine = [
            u + vec3(0., 0.534, -0.307),
            u + vec3(0.051 * a.sin(), 0.971, -0.199),
            u + vec3(-0.038, 1.127, 0.019),
            u + vec3(0.025, 0.936, 0.132),
            u + vec3(0.115 * a.cos(), 1.009 - reach, 0.144),
        ];
        b.foliage
            .ribbon(&vine.map(|p| (p, Vec3::X * 0.016)), 0x546b2e);
        for (j, segment) in vine.windows(2).enumerate() {
            let base = segment[0];
            for k in 0..3 {
                let p = base.lerp(segment[1], 0.17 + 0.329 * k as f32);
                b.foliage.blade(
                    p,
                    a + k as f32 * 2.371,
                    0.529 - 0.233 * j as f32,
                    0.221,
                    0.103,
                    [0x254c28, 0x3b752c, 0x5c9329][(i + k) % 3],
                );
                if (j == 1 || j == 2) && k == i % 3 {
                    for petal in 0..5 {
                        b.foliage.blade(
                            p,
                            a + petal as f32 * 2.4,
                            0.703,
                            0.129,
                            0.066,
                            palette[petal % 3],
                        );
                    }
                }
            }
        }
    }
}

// A fluted blue agave. Juvenile blades stand upright at the centre while
// the older, wider ones roll out from the rosette and curl up at the tip.
fn agave(b: &mut Block, p: Vec3, size: f32, rng: &mut StdRng) {
    let phase = rng.random_range(0.0..std::f32::consts::TAU);
    for i in 0..24 {
        let age = (i as f32 + 0.317) / 24.;
        let a = phase + i as f32 * 2.4;
        let (v, u) = a.sin_cos();
        let out = vec3(u, 0., v);
        let side = out.cross(Vec3::Y);
        let l = size * (0.105 + 0.845 * age);
        let h = size * (0.177 + 0.887 * (1. - age));
        let width = size * rng.random_range(0.133..0.187);
        let tints = match i {
            0..=5 => [0x9cb17c, 0x86a47c],
            6..=15 => [0x73998a, 0x608d81],
            _ => [0x547e74, 0x466c68],
        };
        let normal = (Vec3::Y * l - out * h).normalize();
        for (sign, tint) in [1., -1.].into_iter().zip(tints) {
            let leaf = |t: f32, w: f32| {
                let center = p
                    + out * (l * t * (0.453 + 0.547 * t))
                    + Vec3::Y * (h * t + size * age * t * (1. - t) * (1.113 - 1.233 * t));
                let arch = normal * (0.499 - 0.357 * t + v * sign * 0.098);
                let rise = (side * sign + arch) * (w * width * 0.5);
                (center + rise, rise * sign)
            };
            b.foliage.ribbon(
                &[
                    leaf(0., 0.171),
                    leaf(0.216, 0.719),
                    leaf(0.421, 0.966),
                    leaf(0.637, 0.854),
                    leaf(0.839, 0.479),
                    leaf(0.946, 0.129),
                    leaf(1., 0.016),
                ],
                tint,
            );
        }
    }
}

// Round the exposed shoulders of the larger stones. Warp the sphere
// before computing normals so every rock has a worn, asymmetric outline.
fn cobble(phase: f32) -> Mesh {
    let mut mesh = Sphere::new(1.).mesh().ico(1).unwrap();
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(points)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        unreachable!()
    };
    for p in points {
        let [x, y, z] = *p;
        let r = 0.94 + 0.077 * (phase + 3.87 * x + 2.16 * z).sin();
        *p = [
            r * x - 0.112 * z * z,
            r * (y + 0.161 * x + 0.205 * z) * (1. - 0.127 * y * y),
            r * z + 0.078 * (phase + 2.41 * x).sin(),
        ];
    }
    mesh.compute_smooth_normals();
    mesh
}

fn stones(b: &mut Block, p: Vec3, along: Vec3, across: Vec3, rng: &mut StdRng) {
    let rocks = [cobble(0.), cobble(2.4), cobble(4.8)];
    let sand = [0xffe0bd, 0xbc947b, 0xdfb688, 0xffefd1, 0x9b8275];
    for i in 0..26 {
        let point =
            p + along * rng.random_range(-1.512..1.512) + across * rng.random_range(-0.483..0.483);
        let size = rng.random_range(0.026..0.152);
        let a = i as f32 * 2.4;
        b.gravel.add(
            rocks[i % 3].clone(),
            point + Vec3::Y * (size * 0.087),
            vec3(size, size * (0.556 + 0.15 * a.sin()), size * 0.726),
            Quat::from_rotation_y(a),
            sand[i % 5],
        );
    }
}

// Pale coral bells hang in whorls. New buds point upward at the apex.
fn yucca(b: &mut Block, root: Vec3, end: Vec3, bow: Vec3) {
    let stem = |t: f32| root.lerp(end, t) + bow * (t * (1. - t) * 4.);
    b.walls.limb(
        &[
            (root, 0.014),
            (stem(0.311), 0.011),
            (stem(0.663), 0.009),
            (end, 0.004),
        ],
        5,
        0x99452c,
        0.,
    );
    for k in 0..19 {
        let t = k as f32 / 18.;
        let (v, u) = (k as f32 * 2.4).sin_cos();
        let dir = vec3(u, 0., v);
        let side = dir.cross(Vec3::Y);
        let base = stem(0.545 + 0.455 * t);
        let shoulder = base + dir * (0.056 - 0.043 * t) + Vec3::Y * 0.013;
        let axis = (dir * 0.644 + Vec3::Y * (1.879 * t - 0.966)).normalize();
        let tip = shoulder + axis * (0.063 - 0.026 * t);
        let tint = [0xbf3928, 0xd9442d, 0xf36537, 0xff954c][k / 5];
        for j in 0..3 {
            let radial = Quat::from_axis_angle(axis, j as f32 * std::f32::consts::TAU / 3.) * side;
            let half = radial.cross(axis) * (0.018 - t * 0.008);
            b.foliage.ribbon(
                &[
                    (base, half * 0.088),
                    (shoulder + radial * 0.007, half * 0.624),
                    (shoulder.lerp(tip, 0.722) + radial * 0.012, half),
                    (tip + radial * (0.023 - 0.019 * t), half * 0.273),
                ],
                tint,
            );
        }
    }
}

// Desert beds occur both in narrow street planters and on the open, sandy
// perimeter of the depot. Leave the middle clear for the fan palm's base.
pub(in crate::live::terrain) fn desert_bed(b: &mut Block, p: Vec3, along: Vec3, rng: &mut StdRng) {
    let across = along.cross(Vec3::Y);
    stones(b, p, along, across, rng);
    let flip = if rng.random_bool(0.5) { 1. } else { -1. };
    let axis = along * flip;
    agave(b, p - axis * 0.972 - across * 0.034, 0.647, rng);
    agave(b, p + axis * 1.21 + across * 0.159, 0.438, rng);
    let root = p + axis * 0.717 - across * 0.194;
    for k in 0..37 {
        let (s, c) = (k as f32 * 2.4).sin_cos();
        let dir = vec3(c, 0., s);
        let width = dir.cross(Vec3::Y) * 0.017;
        let (rise, reach) = (0.164 + k as f32 * 0.031).sin_cos();
        let tip = root + (dir * reach + Vec3::Y * rise) * rng.random_range(0.315..0.559);
        b.foliage.ribbon(
            &[
                (root, width * 0.754),
                (root.lerp(tip, 0.251) + Vec3::Y * reach * 0.134, width),
                (
                    root.lerp(tip, 0.603) + Vec3::Y * reach * 0.16,
                    width * 0.711,
                ),
                (tip, width * 0.061),
            ],
            [0x627539, 0x919353, 0x798754][k % 3],
        );
    }
    for i in -1..=1 {
        let end = root + axis * (0.194 * i as f32) + Vec3::Y * rng.random_range(0.92..1.429);
        yucca(b, root, end, across * (0.061 * i as f32));
    }
    for sign in [-1., 1.] {
        for i in -1..=1 {
            let center = p + axis * (i as f32 * 1.34 + sign * 0.082) + across * (sign * 0.456);
            for k in 0..14 {
                let (s, c) = (k as f32 * 2.4).sin_cos();
                let dir = vec3(c, 0., s);
                let (rise, reach) = rng.random_range(0.246_f32..1.493).sin_cos();
                let tip = center + (dir * reach + Vec3::Y * rise) * rng.random_range(0.148..0.328);
                let width = dir.cross(Vec3::Y) * 0.0076;
                b.foliage.ribbon(
                    &[
                        (center + dir * 0.02, width),
                        (
                            center.lerp(tip, 0.47) + Vec3::Y * reach * 0.123,
                            width * 0.847,
                        ),
                        (tip, width * 0.096),
                    ],
                    [0xb19252, 0x9b873e, 0xcaab64][k % 3],
                );
            }
        }
    }
}
