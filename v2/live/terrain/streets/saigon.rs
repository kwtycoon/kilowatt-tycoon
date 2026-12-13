//! Scooter Alley. Narrow shared-wall houses face the two pavements, with
//! shaded markets across the side streets. Only the skyline needs a tall
//! occlusion volume independent of those rows.
use super::*;
use lettering::sign;
pub(super) mod porch;

const SHOPS: [&str; 27] = [
    "CƠM TẤM",
    "GIẶT ỦI",
    "CÀ PHÊ MỘC",
    "BÁNH MÌ",
    "NHÀ THUỐC",
    "SỬA XE",
    "HỦ TIẾU",
    "TIỆM BÁNH",
    "TRÀ SỮA",
    "PHỞ CÔ TƯ",
    "CÀ PHÊ SÀI GÒN",
    "TẠP HÓA",
    "BÚN BÒ HUẾ",
    "CẮT TÓC",
    "NHÀ SÁCH",
    "NƯỚC MÍA",
    "ĐIỆN THOẠI",
    "MẮT KÍNH",
    "BÁNH XÈO",
    "CÀ PHÊ PHIN",
    "HOA TƯƠI",
    "BÁNH CUỐN",
    "VẢI THIỀU",
    "TIỆM MAY",
    "XÔI GÀ",
    "TRÀ ĐÀO",
    "ĐỒ GỖ",
];

pub(super) fn frontage(b: &mut Block, w: f32, rear: f32, opposite: bool) {
    let mut rng = StdRng::seed_from_u64(if opposite { 410 } else { 153 });
    let mut style = if opposite { 14 } else { 0 };
    let mut left = -w - 4.;
    while left < w + 4. {
        let remaining = w + 4. - left;
        let width = if remaining < 11.7 {
            remaining
        } else {
            rng.random_range(5.58..6.64)
        };
        let face = rear - rng.random_range(0.14..0.71);
        shop(b, left + width * 0.5, face, width - 0.099, style);
        left += width;
        style += 1;
    }
    utilities(b, w, rear + 2.69);
    // Leave the north-south carriageways open all the way through.
    for side in [-1., 1.] {
        for k in 0..4 {
            let x = side * (w + 23. + k as f32 * 7.);
            shop(b, x, rear - 3.9, 6.892, style);
            style += 1;
        }
    }
}

fn shop(b: &mut Block, x: f32, face: f32, width: f32, style: usize) {
    climate::shophouse(b, x, face, width, style);
    let name = SHOPS[style % SHOPS.len()];
    let (enamel, ink) = match name {
        "NHÀ THUỐC" => (0x127e70, 0xfafff2),
        "PHỞ CÔ TƯ" | "CƠM TẤM" => (0xb02516, 0xffde5a),
        "CÀ PHÊ SÀI GÒN" => (0x173e36, 0xffde97),
        _ => [
            (0xb42a24, 0xfff3cf),
            (0x156293, 0xfff7dc),
            (0x6d2f21, 0xffcf6a),
            (0xf1bc37, 0x9e231c),
            (0x16685d, 0xfff1bf),
            (0x193a65, 0xffcf4e),
            (0x923021, 0xffe77f),
        ][style % 7],
    };
    let z = face + if style.is_multiple_of(3) { 1.51 } else { 1.31 };
    let h = [1.15, 0.91, 1.02, 1.23][style % 4];
    let y = 3.23 + h * 0.5;
    // Projecting steel sign box, contrasting edge beading and a recessed lamp.
    b.fixtures
        .block([x, y, z - 0.22], [width - 0.2, h + 0.06, 0.52], enamel);
    for side in [-1., 1.] {
        b.paint.block(
            [x, y + side * (h / 2. - 0.038), z + 0.052],
            [width - 0.3, 0.027, 0.04],
            ink,
        );
    }
    b.lights
        .block([x, 3.18, z - 0.01], [width * 0.53, 0.035, 0.061], IVORY);
    sign(b, name, vec3(x, y, z + 0.071), width - 0.65, h - 0.245, ink);
    if matches!(
        name,
        "BÁNH MÌ" | "BÚN BÒ HUẾ" | "CÀ PHÊ SÀI GÒN" | "XÔI GÀ" | "TRÀ ĐÀO"
    ) {
        porch::lanterns(b, x, face + 0.823, width, style);
    }
    if name == "NHÀ THUỐC" {
        let u = x + width * 0.33;
        b.fixtures
            .block([u, 4.97, z - 0.32], [0.07, 1.7, 0.07], STEEL);
        for (w, h) in [(0.39, 1.13), (1.13, 0.39)] {
            b.paint.block([u, 5.22, z - 0.21], [w, h, 0.19], 0x14995b);
            b.windows
                .block([u, 5.22, z - 0.09], [w - 0.13, h - 0.13, 0.054], IVORY);
        }
    } else if style % 5 == 3 {
        let rail = face
            + if style.is_multiple_of(2) {
                1.165
            } else {
                0.937
            };
        flag(b, vec3(x - width * 0.39, 4.62, rail));
    }
    if style.is_multiple_of(3) {
        let side = if style.is_multiple_of(2) { 1. } else { -1. };
        cart(b, x + side * width * 0.189, face + 1.815, name, enamel);
    }
}

// A railing-mounted flag, with the star built in the same plane as its field.
fn flag(b: &mut Block, foot: Vec3) {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    let pole = foot + vec3(0., 0.45, 0.65);
    let at = pole + Vec3::Y * 0.506;
    b.fixtures.rod(foot, pole, 0.029, STEEL);
    b.fixtures.rod(pole, at + Vec3::Y * 0.54, 0.024, STEEL);
    let rot = Quat::from_rotation_y(-0.269);
    let mid = at + rot * Vec3::X * 0.764;
    b.paint.add(
        Cuboid::default().into(),
        mid,
        vec3(1.54, 1.02, 0.022),
        rot,
        0xd41716,
    );
    let mut points = vec![[0., 0., 0.]];
    let mut triangles = Vec::new();
    for i in 0..10 {
        let (s, c) = (i as f32 * std::f32::consts::PI / 5.).sin_cos();
        let r = if i % 2 == 0 { 0.309 } else { 0.118 };
        points.push([-s * r, c * r, 0.]);
        triangles.extend([0, i + 1, (i + 1) % 10 + 1]);
    }
    let star = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; 11])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; 11])
    .with_inserted_indices(Indices::U32(triangles));
    b.paint
        .add(star, mid + rot * Vec3::Z * 0.023, Vec3::ONE, rot, 0xffdf20);
}

fn cart(b: &mut Block, x: f32, z: f32, menu: &str, paint: u32) {
    let chrome = 0xbdc6c5;
    for side in [-1., 1.] {
        let u = x + side * 0.643;
        for front in [-1., 1.] {
            let v = z + front * 0.305;
            b.fixtures.rod(
                vec3(u, 0.28, v - 0.048),
                vec3(u, 0.28, v + 0.048),
                0.15,
                LAMP,
            );
            b.fixtures.post(u, v, 0.28, 1.996, 0.031, chrome);
        }
    }
    b.fixtures.block([x, 0.712, z], [1.39, 0.59, 0.722], chrome);
    b.paint
        .block([x, 0.729, z + 0.368], [1.33, 0.45, 0.023], paint);
    sign(b, menu, vec3(x, 0.73, z + 0.401), 1.19, 0.294, IVORY);
    b.fixtures.block([x, 1.02, z], [1.51, 0.09, 0.8], 0xe3ddd2);
    b.glass
        .block([x, 1.47, z + 0.313], [1.293, 0.81, 0.017], 0xe2faff);
    b.fixtures.block([x, 1.99, z], [1.63, 0.16, 0.86], paint);
    b.windows.block([x, 1.892, z], [1.22, 0.027, 0.29], IVORY);
    // Stockpot with lift handle, and two shelves of produce.
    for (y, h, r, color) in [
        (1.06, 0.352, 0.203, chrome),
        (1.411, 0.036, 0.229, 0xe2d9c0),
        (1.447, 0.042, 0.066, STEEL),
    ] {
        b.fixtures.post(x + 0.358, z, y, y + h, r, color);
    }
    for row in 0..2 {
        let y = 1.094 + row as f32 * 0.341;
        b.walls.block([x - 0.29, y, z], [0.672, 0.081, 0.53], WOOD);
        for k in 0..4 {
            let u = x - 0.514 + k as f32 * 0.15;
            b.walls.rod(
                vec3(u, y + 0.272, z - 0.151),
                vec3(u, y + 0.11, z + 0.22),
                0.064,
                [0xc2903c, 0x86a042][row],
            );
        }
    }
    // Low plastic sidewalk stool.
    b.paint
        .block([x - 1.09, 0.48, z], [0.386, 0.085, 0.374], 0xcd3123);
    for dx in [-0.148, 0.148] {
        for dz in [-0.143, 0.143] {
            b.paint.block(
                [x - 1.09 + dx, 0.29, z + dz],
                [0.051, 0.343, 0.052],
                0xbe2518,
            );
        }
    }
}

fn utilities(b: &mut Block, w: f32, z: f32) {
    let count = ((w + 2.) / 10.).round() as usize;
    let span = 2. * (w + 2.) / count as f32;
    for k in 0..=count {
        let x = -w - 2. + k as f32 * span;
        b.walls.block([x, 3.91, z], [0.22, 7.73, 0.226], CONCRETE);
        b.fixtures.block([x, 7.36, z], [0.13, 0.149, 1.51], STEEL);
        b.fixtures.block([x, 5.49, z], [0.29, 0.19, 0.64], STEEL);
        b.fixtures
            .block([x, 2.46, z + 0.185], [0.38, 0.61, 0.243], 0x747b79);
        if k % 3 == 1 {
            b.paint
                .block([x, 2.96, z + 0.33], [1.34, 0.42, 0.056], 0x144882);
            sign(
                b,
                if k < 3 { "HẺM 42" } else { "HẺM 86" },
                vec3(x, 2.96, z + 0.38),
                1.18,
                0.308,
                IVORY,
            );
        }
        // Two sagging bundles below three more widely spaced overhead lines.
        for (dz, y, sag, r) in [
            (-0.6, 7.64, 0.52, 0.015),
            (0., 7.64, 0.61, 0.015),
            (0.6, 7.64, 0.52, 0.015),
            (0.19, 5.68, 0.49, 0.043),
            (0.26, 5.68, 0.72, 0.023),
        ] {
            b.fixtures
                .post(x, z + dz, y - 0.257, y + 0.036, 0.068, 0x423a31);
            if k == count {
                continue;
            }
            let cable = |t: f32| vec3(x + t * span, y - 4. * t * (1. - t) * sag, z + dz);
            for i in 0..6 {
                b.fixtures.rod(
                    cable(i as f32 / 6.),
                    cable((i + 1) as f32 / 6.),
                    r,
                    0x202027,
                );
            }
        }
    }
}

pub(super) fn district(b: &mut Block, w: f32, d: f32, road: f32) {
    let mut rng = StdRng::seed_from_u64(197501);
    for side in [-1., 1.] {
        // Split at the real entrance, with a second lane halfway down the market.
        let split = (road - d - 8.) * 0.5;
        for (index, (from, to)) in [
            (-d - 8., split - 2.),
            (split + 2., road - 5.),
            (road + 5., d + 4.),
        ]
        .into_iter()
        .enumerate()
        {
            if to - from > 6. {
                market(b, side, w, from, to, index);
            }
        }
    }
    // In the second block, white sun shades and continuous dark glazing
    // echo the modern infill behind the older tube houses. Open street ends
    // and a low roof line leave the camera's grazing view unobstructed.
    for normal in [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X] {
        let end_on = normal.x == 0.;
        let (along, depth, cuts) = if end_on {
            (Vec3::X, d + 46., [-w - 8.35, w + 8.35])
        } else {
            (Vec3::Z, w + 56., [road, d + 8.35])
        };
        let size = |x, y, z| if end_on { [x, y, z] } else { [z, y, x] };
        let span = if end_on { w + 49. } else { d + 67. };
        for (mut start, end) in [
            (-span, cuts[0] - 5.33),
            (cuts[0] + 5.33, cuts[1] - 5.33),
            (cuts[1] + 5.33, span),
        ] {
            while start + 6. < end {
                let width = (end - start).min(rng.random_range(8.3..15.6));
                let u = start + width * 0.5;
                let depth = depth + rng.random_range(0.2..4.2);
                let face = along * u - normal * depth;
                let levels = rng.random_range(2..=if end_on { 3 } else { 4 });
                let h = 2.89 * levels as f32;
                let tint =
                    [0xdfd9c8, 0xa7b9ba, 0x92aba3, 0xceb391, 0xd2c5ac][rng.random_range(0..5)];
                b.walls.block(
                    (face - normal * 6.8 + Vec3::Y * h * 0.5).to_array(),
                    size(width, h, 13.6),
                    tint,
                );
                for floor in 0..levels {
                    let p = face + Vec3::Y * (1.55 + floor as f32 * 2.89);
                    b.fixtures
                        .block(p.to_array(), size(width - 1.3, 1.78, 0.08), 0x3d5964);
                    b.walls.block(
                        (p + Vec3::Y * 1.27).to_array(),
                        size(width, 0.23, 1.55),
                        IVORY,
                    );
                    if rng.random_bool(0.46) {
                        b.windows.block(
                            (p + normal * 0.058).to_array(),
                            size(width * 0.28, 1.7, 0.14),
                            0x485663,
                        );
                    }
                }
                for t in [-0.33, -0.16, 0., 0.16, 0.33] {
                    let at = face + along * t * width + Vec3::Y * h * 0.5;
                    b.walls.block(at.to_array(), size(0.14, h, 0.68), tint);
                }
                if u.abs() > 11. {
                    let side = along * -u.signum();
                    skyline_windows(
                        b,
                        &mut rng,
                        face - normal * 6.8 + side * width * 0.5,
                        side,
                        13.6,
                        (levels, 2.89),
                        true,
                    );
                }
                if rng.random_bool(0.67) {
                    distant_tree(
                        b,
                        &mut rng,
                        // The north and south streets have shallower
                        // setbacks. Keep the trunk on the building side of
                        // the 45 m clearance line used by a low orbit.
                        face + normal
                            * if end_on {
                                (depth - d - 45.4).min(4.6)
                            } else {
                                5.8
                            },
                        6.2,
                        SiteArchetype::ScooterHub,
                    );
                }
                start += width + rng.random_range(0.4..1.8);
            }
        }
    }
    apartments(b, w, d, road);
}

// The side roads look straight through the market and the second block.
// Keep the street cuts open all the way to the last grey apartment slabs.
// At this distance a few grouped strips of shaded windows read as a street.
fn apartments(b: &mut Block, w: f32, d: f32, road: f32) {
    let mut rng = StdRng::seed_from_u64(120406);
    for normal in [Vec3::X, Vec3::NEG_X, Vec3::NEG_Z] {
        let side = normal.x != 0.;
        let (along, span, cuts) = if side {
            (Vec3::Z, 166., [road, d + 8.35])
        } else {
            (Vec3::X, 155., [-w - 8.35, w + 8.35])
        };
        let size = |width, height, depth| {
            if side {
                [depth, height, width]
            } else {
                [width, height, depth]
            }
        };
        let rotation = Quat::from_rotation_y(normal.x.atan2(normal.z));
        for (mut left, end) in [
            (-span, cuts[0] - 5.63),
            (cuts[0] + 5.63, cuts[1] - 5.63),
            (cuts[1] + 5.63, span),
        ] {
            while left + 5.5 < end {
                let width = (end - left).min(rng.random_range(12.8..23.4));
                let dist: f32 = if side { 166.8 } else { 155.7 } + rng.random_range(0.1..9.4);
                let wall = along * (left + width * 0.5) - normal * dist;
                let floors = rng.random_range(3..=6);
                let h = floors as f32 * 3.018;
                let tone = [0xbcb9aa, 0x859a9d, 0x9dada8, 0xbda98b][rng.random_range(0..4)];
                b.walls.block(
                    (wall - normal * 6.45 + Vec3::Y * h * 0.5).to_array(),
                    size(width, h, 12.9),
                    tone,
                );
                b.fixtures.block(
                    (wall - normal * 5.9 + Vec3::Y * (h + 0.53)).to_array(),
                    size(width * 0.369, 1.133, 5.3),
                    0x627684,
                );
                let pane = Mesh::from(Rectangle::new(width * 0.384, 1.71));
                for floor in 0..floors {
                    let row = wall + normal * 0.092 + Vec3::Y * (floor as f32 + 0.5) * 3.018;
                    for s in [-1., 1.] {
                        let window = if rng.random_bool(0.078) {
                            &mut b.windows
                        } else {
                            &mut b.fixtures
                        };
                        window.add(
                            pane.clone(),
                            row + along * (s * width * 0.237),
                            Vec3::ONE,
                            rotation,
                            0x506373,
                        );
                    }
                }
                left += width + rng.random_range(0.45..1.39);
            }
        }
    }
}

// Market aisles across the side roads. Red metal roofs have a raised
// ventilating ridge above an open counter and striped canvas sun shades.
fn market(b: &mut Block, side: f32, w: f32, from: f32, to: f32, index: usize) {
    let length = to - from;
    let mid = (from + to) * 0.5;
    let x = |dx: f32| side * (w + dx);
    let roof = if (index == 1) == (side < 0.) {
        0x984f33
    } else {
        0x527e78
    };
    b.stone
        .block([x(34.), 0.056, mid], [28.88, 0.149, length], 0xaaa18d);
    for ridge in [27.5, 41.2] {
        b.walls
            .block([x(ridge), 1.87, mid], [6.3, 3.65, length - 0.72], 0xd5b581);
        b.fixtures.block(
            [x(ridge), 3.98, mid],
            [3.16, 0.836, length - 0.29],
            0x3d4c49,
        );
        b.fixtures
            .block([x(ridge), 4.42, mid], [4.45, 0.184, length - 0.12], roof);
        // Raised daylight monitor over the food stalls. Broad ribs break
        // the standing-seam roof into sheets on the long market halls.
        let panels = (length / 2.4).ceil() as i32;
        let seam = if roof == 0x984f33 { 0x773c28 } else { 0x355a56 };
        for dir in [-1., 1.] {
            let slope = Quat::from_rotation_z(-dir * 0.186);
            let center = vec3(x(ridge) + dir * 3.24, 3.49, mid);
            b.fixtures.add(
                Cuboid::default().into(),
                center,
                vec3(5.29, 0.149, length - 0.27),
                slope,
                roof,
            );
            for j in 0..=panels {
                let v = (length - 0.342) * (j as f32 / panels as f32 - 0.5);
                b.fixtures.add(
                    Cuboid::default().into(),
                    center + vec3(0., 0.082, v),
                    vec3(5.32, 0.064, 0.072),
                    slope,
                    seam,
                );
                b.walls.block(
                    [x(ridge) + dir * 1.597, 4.119, mid + v],
                    [0.067, 0.461, 0.12],
                    0xbda986,
                );
            }
            b.fixtures.block(
                [x(ridge) + dir * 5.844, 3.003, mid],
                [0.124, 0.204, length - 0.216],
                seam,
            );
        }
    }
    let count = (length / 4.).round() as usize;
    let step = (length - 0.62) / count as f32;
    for i in 0..count {
        let z = from + 0.31 + (i as f32 + 0.5) * step;
        let color = [0x175f61, 0xd89021, 0xaa3121, 0x3672a1][(i + index) % 4];
        b.walls
            .block([x(24.31), 1.59, z], [0.22, 2.86, step - 0.27], 0x55412f);
        b.fixtures.block(
            [x(22.21), 1.62, z - step * 0.486],
            [0.115, 3., 0.126],
            0x355f53,
        );
        b.windows
            .block([x(23.71), 2.58, z], [0.132, 0.079, step * 0.52], IVORY);
        for k in -3..=3 {
            let u = z + k as f32 * step / 7.;
            let tint = if k % 2 == 0 { color } else { 0xf3dcb5 };
            b.fixtures.add(
                Cuboid::default().into(),
                vec3(x(21.24), 2.873, u),
                vec3(1.68, 0.08, step / 7.),
                Quat::from_rotation_z(side * 0.347),
                tint,
            );
            b.walls
                .block([x(20.453), 2.491, u], [0.076, 0.209, step / 7.], tint);
        }
        b.walls
            .block([x(22.36), 0.571, z], [1.32, 0.92, step * 0.85], WOOD);
        for k in -1..=1 {
            let u = z + k as f32 * step * 0.272;
            b.paint
                .block([x(22.26), 1.11, u], [1.24, 0.23, step * 0.242], color);
            for j in 0..5 {
                let tint = [0xd67f13, 0x82a040, 0xc94719][(k + 1) as usize];
                b.walls.post(
                    x(22.26 + (j % 2) as f32 * 0.41 - 0.22),
                    u + (j - 2) as f32 * 0.135,
                    1.21,
                    1.39,
                    0.145,
                    tint,
                );
            }
        }
    }
    for k in 0..count / 3 {
        let v = from + step * (1.6 + k as f32 * 3.);
        let mut shop = Block::default();
        porch::scooter(&mut shop, 0., 0., k + index);
        turn_row(b, shop, vec3(x(20.803), 0., v), side);
    }
    let title = if side < 0. {
        ["RAU CỦ", "CHỢ HOA", "TRÁI CÂY"][index]
    } else {
        ["HẢI SẢN", "CHỢ TÂN PHÚ", "TRÁI CÂY"][index]
    };
    b.paint
        .block([x(27.5), 2.47, to - 0.33], [5.94, 1.25, 0.165], 0x8e211a);
    sign(
        b,
        title,
        vec3(x(27.5), 2.47, to - 0.22),
        5.51,
        0.938,
        0xffdf5e,
    );
}

// A few long, legible elements per tower. Gardens sit on alternate
// balconies. Screening around the mechanical floors conceals the cores.
fn terraces(b: &mut Block, base: Vec3, width: f32, floors: i32, fins: u32) {
    let roof = floors as f32 * 3.07;
    let p = |dx, y, dz| (base + vec3(dx, y, dz)).to_array();
    let cap = roof + 0.147;
    let side = if base.x < 0. { -1. } else { 1. };
    if floors % 3 == 0 {
        // Projecting loggias, concentrated on one side of the slab.
        let offset = width * 0.207 * side;
        for k in (2..floors).step_by(2) {
            let y = k as f32 * 3.07;
            b.walls
                .block(p(offset, y, 7.099), [width * 0.526, 0.357, 1.26], fins);
            b.walls.block(
                p(offset, y + 0.454, 7.617),
                [width * 0.527, 0.712, 0.228],
                fins,
            );
            b.walls.block(
                p(offset - side * 0.097 * width, y + 0.809, 7.206),
                [width * 0.311, 0.573, 0.608],
                0x47694b,
            );
        }
        b.fixtures.block(
            p(-offset, cap + 1.273, -1.),
            [width * 0.332, 2.578, 7.14],
            0x5e818c,
        );
        b.walls.block(
            p(-offset, cap + 2.632, -1.),
            [width * 0.391, 0.396, 7.99],
            fins,
        );
    } else if floors % 3 == 1 {
        // A slim blade running from the penthouse to the podium.
        let offset = side * width * 0.33;
        let top = cap + 4.614;
        b.walls
            .block(p(offset, top * 0.5, 5.), [1.408, top, 4.208], fins);
        b.walls.block(
            p(0., top - 0.92, 4.991),
            [width * 0.777, 0.447, 3.639],
            fins,
        );
        for k in -2..=2 {
            b.fixtures.block(
                p(k as f32 * width * 0.123, cap + 1.814, 6.66),
                [0.304, 3.663, 0.247],
                fins,
            );
        }
        b.fixtures.post(
            base.x + offset,
            base.z + 5.,
            top,
            top + 3.814,
            0.106,
            0x39515c,
        );
        b.windows.post(
            base.x + offset,
            base.z + 5.,
            top + 3.711,
            top + 3.961,
            0.171,
            0xe64723,
        );
    } else {
        // Hotel crown and suspended parapet.
        b.fixtures.block(
            p(0., cap + 1.1, 0.),
            [width * 0.882, 2.212, 11.693],
            0x375264,
        );
        b.walls
            .block(p(0., cap + 2.242, 0.), [width * 1.037, 0.407, 13.886], fins);
        for k in [-1., 1.] {
            b.walls.block(
                p(k * width * 0.413, roof * 0.5, 6.645),
                [0.654, roof, 1.061],
                fins,
            );
        }
    }
}

/// Northern horizon only, within |x| <= w + 41 and 63..114 m beyond the
/// lot. A stepped cluster of glazed shafts and a round tower with an
/// offset landing deck silhouette the skyline even at street level.
pub(super) fn skyline(b: &mut Block, w: f32, d: f32) {
    let mut rng = StdRng::seed_from_u64(1986);
    for (x, offset, width, floors) in [
        (-w - 29., 75., 20., 8),
        (-w - 21., 101., 13., 13),
        (-w + 7., 86., 13., 11),
        (-w + 15., 104., 14., 9),
        (-w + 22., 72., 14., 7),
        (-w + 37., 102., 15., 13),
        (-w + 39., 75., 15., 9),
        (-6., 90., 11., 8),
        (8., 105., 16., 12),
        (13., 74., 17., 6),
        (w - 32., 95., 12., 9),
        (w - 11., 103., 14., 14),
        (w - 6., 82., 17., 8),
        (w + 24., 75., 17., 10),
        (w + 30., 104., 16., 7),
    ] {
        let z = -d - offset;
        let h = floors as f32 * 3.07;
        let glass = [0x486070, 0x3e5763, 0x587684, 0x728c99][rng.random_range(0..4)];
        let fins = if floors % 2 == 0 { 0xa8b7b9 } else { 0xd0c8b5 };
        b.fixtures.block([x, h * 0.5, z], [width, h, 13.3], glass);
        for floor in 1..=floors {
            b.walls.block(
                [x, floor as f32 * 3.07, z],
                [width + 0.43, 0.297, 13.72],
                fins,
            );
        }
        for t in -3..=3 {
            b.walls.block(
                [x + t as f32 * (width - 0.26) / 6., h * 0.5, z + 6.71],
                [0.21, h, 0.34],
                fins,
            );
        }
        b.walls
            .block([x, h + 0.83, z], [width * 0.55, 1.63, 6.75], fins);
        terraces(b, vec3(x, 0., z), width, floors, fins);
        skyline_windows(
            b,
            &mut rng,
            vec3(x, 0., z + 6.66),
            Vec3::Z,
            width,
            (floors, 3.07),
            false,
        );
    }

    let center = vec3(-w + 28., 0., -d - 89.);
    for (row, heights) in [[32_f32, 43., 36.], [48., 62., 54.], [39., 51., 30.]]
        .into_iter()
        .enumerate()
    {
        for (col, height) in heights.into_iter().enumerate() {
            let p = center + vec3(col as f32 - 1., 0., row as f32 - 1.) * 4.39;
            b.fixtures.block(
                (p + Vec3::Y * (height * 0.5)).to_array(),
                [4.33, height, 4.33],
                0x416679,
            );
            for s in [-1., 1.] {
                b.walls.block(
                    (p + vec3(s * 1.96, height * 0.5, 0.)).to_array(),
                    [0.16, height, 4.48],
                    0xc4d0cd,
                );
            }
            b.windows.block(
                (p + Vec3::Y * (height - 0.36)).to_array(),
                [4.36, 0.414, 4.36],
                0xadbbc2,
            );
            for floor in 1..(height / 3.).floor() as i32 {
                b.fixtures.block(
                    (p + Vec3::Y * floor as f32 * 3.).to_array(),
                    [4.38, 0.156, 4.38],
                    0x81a2b4,
                );
            }
        }
    }
    b.fixtures
        .post(center.x, center.z, 61.8, 68., 0.18, 0xb1c9d8);
    b.lights
        .post(center.x, center.z, 67.7, 67.99, 0.216, 0xf96a35);

    let center = vec3(w - 26., 0., -d - 75.);
    let cylinder = Cylinder::new(1., 1.).mesh().resolution(26).build();
    for i in 0..16 {
        let height = i as f32 * 3.11;
        let radius = 5.7 + 0.18 * i as f32 - 0.57 * (i as f32 - 11.).max(0.);
        for (dy, h, r, color) in [
            (1.53, 3.12, radius, 0x4c7587),
            (3.01, 0.226, radius + 0.147, 0x99b5bf),
        ] {
            b.fixtures.add(
                cylinder.clone(),
                center + Vec3::Y * (height + dy),
                vec3(r, h, r * 0.77),
                Quat::IDENTITY,
                color,
            );
        }
    }
    let pad = center + vec3(7.4, 37.6, 1.9);
    b.fixtures.rod(pad - Vec3::Y * 0.55, pad, 4.85, 0xb3c8cc);
    b.fixtures.rod(
        pad - vec3(1.8, 6., 0.),
        pad + vec3(3., -0.43, 0.),
        0.465,
        0xb2bec4,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_surfaces(b: &Block, within: impl Fn(Vec3) -> bool) {
        for batch in [
            &b.walls,
            &b.stone,
            &b.paint,
            &b.fixtures,
            &b.lights,
            &b.windows,
            &b.glass,
        ] {
            let Some(mesh) = &batch.0 else { continue };
            for &v in mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap()
            {
                let p = Vec3::from_array(v);
                assert!(p.is_finite() && within(p), "outside reserved area at {p:?}");
            }
        }
    }

    #[test]
    fn alley_stays_inside_the_street_and_camera_clearances() {
        let (w, d, road) = (60., 42., 30.);
        for (rear, opposite) in [(-d - 8., false), (-d - 20.7, true)] {
            let mut row = Block::default();
            frontage(&mut row, w, rear, opposite);
            check_surfaces(&row, |p| {
                p.x.abs() <= w + 48.
                    && (p.x.abs() - w - 8.35).abs() > 4.2
                    && p.z <= rear + 3.5
                    && p.z >= rear - 17.5
                    && p.y <= 16.
            });
        }
        let mut block = Block::default();
        district(&mut block, w, d, road);
        check_surfaces(&block, |p| {
            let across = p.x.abs() - w;
            let beyond = p.z.abs() - d;
            (beyond >= 45. && (across - 8.35).abs() >= 4.8)
                || (across >= 19.5
                    && (p.z - road).abs() >= 4.9
                    && (p.z - d - 8.35).abs() >= 4.2
                    && (across >= 49. || p.y < 5.))
        });
        let mut towers = Block::default();
        skyline(&mut towers, w, d);
        check_surfaces(&towers, |p| {
            p.x.abs() <= w + 41. && (63.0..=114.).contains(&(-p.z - d)) && p.y <= 68.
        });
    }
}
