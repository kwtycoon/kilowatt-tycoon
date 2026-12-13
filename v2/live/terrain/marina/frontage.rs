//! Low summer storefronts, a timber yacht club and the limestone civic
//! silhouette above Kingston's shore. Fronts face local +Z.
use super::*;

const COPPER: u32 = 0x507d74;

fn roof(b: &mut Block, level: f32, width: f32, depth: f32, rise: f32, tint: u32) {
    let half = width * 0.5 + 0.46;
    let apex = vec3(0., level + rise, -depth * 0.5);
    for s in [-1., 1.] {
        let edge = vec3(0., level, apex.z + s * (depth * 0.5 + 0.56));
        let angle = Quat::from_rotation_x(s * (rise / (depth * 0.5 + 0.56)).atan());
        b.fixtures.add(
            Cuboid::default().into(),
            apex.midpoint(edge),
            vec3(2. * half, 0.156, apex.distance(edge) + 0.047),
            angle,
            tint,
        );
        b.walls
            .block([0., level - 0.117, edge.z], [2. * half, 0.118, 0.146], MILK);
        for k in -10..=10 {
            let off = vec3(half * k as f32 / 10., 0.103, 0.);
            beam(&mut b.fixtures, apex + off, edge + off, 0.037, 0.042, tint);
        }
        let x = s * (half - 0.452);
        skin(
            &mut b.walls,
            &[
                [vec3(x, level, 0.), vec3(x, level, -depth)],
                [
                    vec3(x, apex.y, apex.z + 0.01),
                    vec3(x, apex.y, apex.z - 0.01),
                ],
            ],
            Vec3::X * s,
            0xacad98,
        );
    }
    b.fixtures.block(
        [0., apex.y + 0.093, apex.z],
        [2. * half, 0.163, 0.214],
        tint,
    );
}

fn window(b: &mut Block, x: f32, y: f32, w: f32, h: f32, warm: bool) {
    b.walls
        .block([x, y, 0.037], [w + 0.194, h + 0.213, 0.132], MILK);
    let glass = if warm {
        &mut b.windows
    } else {
        &mut b.fixtures
    };
    glass.block([x, y, 0.109], [w, h, 0.062], 0x264357);
    b.glass.block([x, y, 0.157], [w, h, 0.019], 0x8fa9b4);
    for dx in [-1., 0., 1.] {
        b.paint.block(
            [x + dx * w * 0.491, y, 0.188],
            [0.048, h + 0.079, 0.063],
            0xf3ecd5,
        );
    }
    b.paint
        .block([x, y + 0.156 * h, 0.182], [w, 0.054, 0.053], MILK);
    b.stone.block(
        [x, y - h * 0.5 - 0.092, 0.118],
        [w + 0.297, 0.121, 0.381],
        0xbdb19b,
    );
}

fn boathouse(b: &mut Block, pos: Vec3, text: &str, color: u32) {
    let mut house = Block::default();
    let h = &mut house;
    h.walls
        .block([0., 2.348, -5.25], [18.431, 4.571, 10.5], 0xd8ccb2);
    h.stone
        .block([0., 0.496, -5.24], [18.59, 0.866, 10.628], 0x958779);
    for k in -32..=32 {
        h.walls.block(
            [k as f32 * 0.283, 2.681, 0.021],
            [0.044, 3.55, 0.049],
            0xc5b89e,
        );
    }
    for i in -2..=2 {
        let x = i as f32 * 3.53;
        window(h, x, 2.087, 2.741, 1.776, i == -1 || i == 2);
        if i == 0 {
            h.paint
                .block([x, 1.302, 0.284], [1.972, 2.492, 0.169], color);
            for side in [-1., 1.] {
                h.fixtures
                    .block([side * 0.459, 1.835, 0.38], [0.771, 1.189, 0.058], IRON);
                h.fixtures
                    .block([side * 0.094, 1.033, 0.434], [0.04, 0.33, 0.044], ALLOY);
            }
        }
        let p = vec3(x, 3.44, 1.763);
        let panels = 6;
        for j in 0..panels {
            let off = Vec3::X * ((j as f32 - 2.5) * 0.588);
            let tint = if j % 3 == 0 { IVORY } else { color };
            let a = off + p;
            let c = a + vec3(0., -0.658, 1.83);
            beam(&mut h.walls, a, c, 0.588, 0.046, tint);
            h.walls
                .block([c.x, c.y - 0.091, c.z], [0.588, 0.191, 0.044], tint);
        }
    }
    for i in 0..6 {
        let x = (i as f32 - 2.5) * 3.531;
        h.walls
            .block([x, 1.772, 1.674], [0.133, 3.507, 0.153], 0xe8dfca);
        h.walls
            .block([x, 0.439, 1.674], [0.216, 0.694, 0.229], color);
        beam(
            &mut h.walls,
            vec3(x, 3.496, -0.01),
            vec3(x, 3.496, 1.743),
            0.126,
            0.124,
            0x857361,
        );
        beam(
            &mut h.walls,
            vec3(x, 2.39, 1.682),
            vec3(x, 2.914, 3.416),
            0.057,
            0.073,
            0x857361,
        );
    }
    h.paint
        .block([0., 4.045, 1.688], [18.138, 1.136, 0.183], color);
    for y in [3.556, 4.536] {
        h.paint.block([0., y, 1.787], [17.966, 0.033, 0.024], IVORY);
    }
    marina_sign(h, text, vec3(0., 4.061, 1.811), 17.168, 0.764, MILK);
    for side in [-1., 1.] {
        for dz in [-2.431, -7.597] {
            h.paint
                .block([side * 9.268, 2.452, dz], [0.152, 2.226, 3.816], MILK);
            h.fixtures
                .block([side * 9.392, 2.452, dz], [0.102, 1.986, 3.563], ENAMEL);
            for v in -3..=3 {
                h.paint.block(
                    [side * 9.457, 2.451, dz + v as f32 * 0.524],
                    [0.041, 2., 0.061],
                    MILK,
                );
            }
        }
    }
    roof(h, 4.698, 18.43, 10.5, 2.538, color);
    // Slatted, copper-capped roof vent.
    h.walls.block([0., 7.72, -5.25], [2.38, 1.77, 2.311], IVORY);
    for j in 0..5 {
        h.fixtures.block(
            [0., 7.602 + 0.152 * j as f32, -4.084],
            [1.944, 0.086, 0.095],
            STEEL,
        );
    }
    h.fixtures.add(
        Cone::new(2.192, 1.426).mesh().resolution(4).build(),
        vec3(0., 9.272, -5.25),
        Vec3::ONE,
        Quat::from_rotation_y(PI * 0.25),
        color,
    );
    h.fixtures.post(0., -5.25, 9.85, 10.971, 0.036, IRON);
    turn_row(b, house, pos, 2.);
}

fn rowhouse(b: &mut Block, x: f32, z: f32, i: usize) {
    let mut house = Block::default();
    let h = &mut house;
    let width = 13.895;
    let storeys = if i % 3 == 1 { 2 } else { 1 };
    let color = [0xbb6854, 0xd1c1a2, 0xd9cebc, 0xb18165, 0xd8ccb8][i % 5];
    let skin_color = [0x334f52, 0x486567, 0x783429, 0x395367, 0x31564b][i % 5];
    let height = 4.891 + storeys as f32 * 3.212;
    let wall = if i.is_multiple_of(3) {
        &mut h.brick
    } else {
        &mut h.stone
    };
    wall.block([0., height * 0.5, -6.713], [width, height, 13.426], color);
    for k in 0..3 {
        let off = (k as f32 - 1.) * 4.265;
        window(h, off, 1.723, 3.577, 2.273, (k + i).is_multiple_of(3));
    }
    let text = [
        "CYCLE",
        "LAKESIDE",
        "TOURS",
        "CAFE",
        "SAIL LOFT",
        "KINGSTON",
        "OUTFITTERS",
        "FERRY",
        "BOAT SHOP",
        "BAKERY",
        "MARKET",
    ];
    h.paint.block(
        [0., 3.812, 0.139],
        [width + 0.053, 1.294, 0.295],
        skin_color,
    );
    marina_sign(
        h,
        text[i % text.len()],
        vec3(0., 3.843, 0.299),
        12.808,
        0.882,
        MILK,
    );
    h.walls
        .block([0., 4.47, 0.095], [width + 0.119, 0.153, 0.746], 0xbbae93);
    for k in 0..storeys {
        for j in -2..=2 {
            let at = j as f32 * 2.557;
            window(
                h,
                at,
                5.914 + k as f32 * 3.211,
                1.267,
                1.921,
                j == 1 && k == 0,
            );
        }
    }
    h.stone
        .block([0., height, -6.71], [width + 0.379, 0.25, 13.91], 0xc7b79b);
    if i % 2 == 1 {
        roof(h, height + 0.19, width, 13.42, 2.57, IRON);
    } else {
        h.fixtures.block(
            [0., height + 0.213, -6.713],
            [width - 0.215, 0.23, 13.031],
            0x555a58,
        );
        h.walls.block(
            [0., height + 0.68, 0.083],
            [width + 0.013, 1.147, 0.406],
            color,
        );
        h.stone.block(
            [0., height + 1.282, 0.108],
            [width + 0.329, 0.149, 0.515],
            MILK,
        );
    }
    h.brick.block(
        [5.121, height + 1.746, -5.412],
        [0.836, 3.762, 1.022],
        0xc37c5a,
    );
    h.stone.block(
        [5.121, height + 3.594, -5.412],
        [1.017, 0.149, 1.209],
        0xbdac92,
    );
    turn_row(b, house, vec3(x, 0., z), 2.);
}

fn cupola(b: &mut Block, p: Vec3) {
    for (low, top, r1, r2, color) in [
        (7., 15.15, 5.688, 5.688, 0xbdae95),
        (15.14, 15.48, 6.112, 6.112, 0xdfceb0),
        (15.46, 17.802, 5.92, 5.18, COPPER),
        (17.79, 19.564, 5.183, 3.195, COPPER),
        (19.547, 20.31, 3.19, 1.396, COPPER),
        (20.292, 21.96, 1.079, 1.079, IVORY),
        (21.94, 23.517, 1.439, 0.18, COPPER),
    ] {
        b.fixtures.add(
            frustum(r1, r2, top - low, 24),
            p + Vec3::Y * (low + top) * 0.5,
            Vec3::ONE,
            Quat::IDENTITY,
            color,
        );
    }
    for i in 0..12 {
        let a = i as f32 * PI / 6.;
        let u = radial(a);
        let rot = Quat::from_rotation_y(FRAC_PI_2 - a);
        b.fixtures.add(
            Cuboid::default().into(),
            p + u * 5.602 + Vec3::Y * 13.365,
            vec3(1.374, 2.381, 0.338),
            rot,
            IRON,
        );
        b.paint.add(
            Cuboid::default().into(),
            p + u * 5.829 + Vec3::Y * 13.365,
            vec3(0.097, 2.401, 0.133),
            rot,
            MILK,
        );
    }
    b.fixtures.post(p.x, p.z, 23.49, 25.379, 0.056, 0x846b3d);
}

pub(super) fn shops(b: &mut Block) {
    boathouse(b, vec3(-63.91, 0., 1.676), "BREAKWATER MARINA", ENAMEL);
    boathouse(b, vec3(64.81, 0., 1.943), "LAKESIDE GRILL", COPPER);
    for i in 0..11 {
        rowhouse(
            b,
            (i as f32 - 5.) * 14.241,
            64.51 + 1.663 * (i % 2) as f32,
            i,
        );
    }
    cupola(b, vec3(0., 0., 72.96));
}
