//! QuickCharge's neighbours. Signs and interiors face the local +Z
//! pavement. The side strips turn as units, preserving their window depth.
use super::{lettering::sign, *};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
};

const BRASS: u32 = 0xcf9e54;
const INK: u32 = 0x162c35;
const PINE: u32 = 0x175445;
const CRIMSON: u32 = 0x8a2f29;
const CREAM: u32 = 0xf2e8ce;

// The two side streets have shallower, single-storey shops. Both strips
// face the station, with parking in front on one side and behind on the
// other. Author locally, then turn all the surfaces including the sign.
fn infill(row: &mut Block, x: f32, w: f32, style: usize, name: &str) {
    let trim = [0x19515b, 0x82311a, 0x394c38, 0x342f31, 0x305174, 0x9b4329][style];
    let wall = [0xe5cda7, 0xb78c75, 0xead9cd, 0xc88b69, 0xdeb597, 0xdabca8][style];
    let h = if style < 3 {
        4.33 + (style % 3) as f32 * 0.145
    } else {
        4.193 + (style % 3) as f32 * 0.071
    };
    let face = -0.21 * (style % 2) as f32;
    row.brick
        .block([x, 1.539, face - 5.604], [w, 3.078, 7.8], wall);
    row.brick
        .block([x, 1.5 + h * 0.5, face - 4.75], [w, h - 3., 9.50], wall);
    for s in [-1., 1.] {
        let end = x + s * (w * 0.5 - 0.217);
        row.stone
            .block([end, h * 0.5, face - 0.753], [0.449, h, 1.914], COPING);
        row.fixtures
            .post(end, face + 0.221, 0.152, h - 0.134, 0.071, trim);
        for k in 0..3 {
            let edge = x + w * 0.5 * s;
            let z = face - 2.59 - k as f32 * 2.727;
            row.walls
                .block([edge, 1.879, z], [0.136, 1.579, 1.776], CREAM);
            row.fixtures
                .block([edge + s * 0.063, 1.879, z], [0.078, 1.394, 1.612], INK);
            row.walls
                .block([edge + s * 0.12, 2.117, z], [0.064, 0.053, 1.67], CREAM);
            row.stone
                .block([edge, 1.062, z], [0.34, 0.129, 1.847], COPING);
        }
        row.walls
            .block([end, h + 0.076, face - 4.699], [0.315, 0.175, 9.51], trim);
    }
    row.walls.block(
        [x, h + 0.055, face - 4.67],
        [w + 0.103, 0.138, 9.715],
        0x49494a,
    );
    for z in [face + 0.132, face - 9.223] {
        row.fixtures
            .block([x, h + 0.163, z], [w + 0.137, 0.13, 0.303], trim);
    }
    for i in 1..(w / 1.13) as i32 {
        row.fixtures.block(
            [x - w * 0.5 + i as f32 * 1.13, h + 0.148, face - 4.52],
            [0.047, 0.056, 8.956],
            0x646565,
        );
    }
    shopfront::retail(row, x, face, w, style, trim);
    let (y, width) = if style < 3 {
        (3.909, 0.827)
    } else {
        (3.847, 0.677)
    };
    fascia(row, name, vec3(x, y, face + 0.319), w * width, trim);
    // Service entrance on the parking side.
    row.walls
        .block([x, 1.227, face - 9.544], [1.282, 2.31, 0.124], trim);
    row.fixtures
        .block([x, 1.971, face - 9.624], [0.851, 0.529, 0.071], INK);
    row.fixtures
        .block([x, 1.116, face - 9.626], [0.976, 0.061, 0.088], BRASS);
    row.fixtures
        .block([x, 2.733, face - 9.575], [0.841, 0.123, 0.179], STEEL);
    row.lights
        .block([x, 2.661, face - 9.614], [0.773, 0.062, 0.164], IVORY);
}

pub(super) fn cross_street(b: &mut Block, w: f32, d: f32, road: f32, side: f32) {
    let east = side > 0.;
    let center = (d + road + 8.) * 0.5;
    let face = if east { 39.21 } else { 25.89 };
    let x = |u: f32| side * (w + u);
    let mut row = Block::default();
    let shops = if east {
        [
            ("MILL RIVER OUTDOORS", 0),
            ("STONE OVEN BAGELS", 1),
            ("FINN FLORIST", 2),
        ]
    } else {
        [
            ("NORTH END DELI", 3),
            ("BLUE HERON TACKLE", 4),
            ("SALTBOX DINER", 5),
        ]
    };
    for (i, (name, style)) in shops.into_iter().enumerate() {
        infill(&mut row, (i as f32 - 1.) * 11.671, 11.291, style, name);
    }
    turn_row(b, row, vec3(x(face), 0., center), side);
    let (walk_start, walk_end) = if east { (35., 39.56) } else { (19.51, 26.13) };
    for i in 0..20 {
        let z = center - 19. + 2. * i as f32;
        b.stone.block(
            [x((walk_start + walk_end) * 0.5), 0.065, z],
            [walk_end - walk_start, 0.13, 1.983],
            0xa39c90,
        );
        b.stone.block(
            [x(walk_start + 0.077), 0.10, z],
            [0.143, 0.094, 1.979],
            COPING,
        );
        if !east {
            b.stone
                .block([x(36.71), 0.066, z], [2.44, 0.138, 1.984], CONCRETE);
        }
    }
    // The aisle runs through the whole block from the entrance road to
    // the main street. The central break is a marked pedestrian route.
    let edge = if east { 35. } else { 37.93 };
    let parked = edge - side * 2.696;
    let drive = edge - side * 8.39;
    let start = road + 4.;
    let end = d + 4.;
    b.paving
        .block([x(parked), 0.014, center], [5.392, 0.096, 39.956], 0xdadada);
    b.paving.block(
        [x(drive), 0.014, (start + end) * 0.5],
        [6.001, 0.096, end - start],
        0xe0deda,
    );
    for direction in [-1., 1.] {
        for k in 0..=6 {
            let z = center + direction * (1.85 + k as f32 * 2.873);
            b.paint
                .block([x(parked), 0.064, z], [5.18, 0.009, 0.087], ASPHALT_WHITE);
            if k < 6 {
                b.stone.block(
                    [x(edge - side * 0.74), 0.144, z + direction * 1.436],
                    [0.145, 0.162, 1.753],
                    COPING,
                );
            }
        }
    }
    outfitter::van(b, x(parked), center - (1.85 + 3.5 * 2.873), east);
    for k in 0..15 {
        b.paint.block(
            [x(edge - side * (0.396 + k as f32 * 0.737)), 0.065, center],
            [0.371, 0.012, 2.676],
            ASPHALT_WHITE,
        );
    }
    if east {
        b.stone
            .block([x(21.555), 0.067, center], [4.051, 0.121, 3.053], CONCRETE);
    }
}

fn fascia(b: &mut Block, text: &str, at: Vec3, width: f32, trim: u32) {
    let height = (width * 0.12).clamp(0.63, 1.04);
    b.walls.block(at.to_array(), [width, height, 0.138], trim);
    for s in [-1., 1.] {
        let bracket = at + vec3(s * width * 0.324, 0., -0.176);
        b.fixtures
            .block(bracket.to_array(), [0.089, height * 0.692, 0.334], STEEL);
        let edge = at + vec3(0., s * (height * 0.5 - 0.053), 0.08);
        b.fixtures
            .block(edge.to_array(), [width, 0.033, 0.051], BRASS);
        let lamp = at + vec3(s * width * 0.324, height * 0.5 + 0.083, 0.);
        b.fixtures.rod(lamp - Vec3::Y * 0.121, lamp, 0.026, INK);
        b.fixtures.rod(lamp, lamp + Vec3::Z * 0.51, 0.026, INK);
        b.fixtures.post(
            lamp.x,
            lamp.z + 0.51,
            lamp.y - 0.105,
            lamp.y + 0.045,
            0.135,
            INK,
        );
        b.lights.post(
            lamp.x,
            lamp.z + 0.51,
            lamp.y - 0.13,
            lamp.y - 0.104,
            0.101,
            IVORY,
        );
    }
    sign(
        b,
        text,
        at + Vec3::Z * 0.078,
        width - 0.53,
        height * 0.629,
        CREAM,
    );
}

// Keep detailed New England timber fronts in the mix. Fit the projecting
// name board over the canvas edge, below the second-floor window sills.
fn clapboard(b: &mut Block, x: f32, z: f32, w: f32, style: usize, name: &str) {
    northeast::shop(b, x, z, w, style);
    let lip = if style.is_multiple_of(3) { 1.46 } else { 1.02 } * 0.934;
    let trim = [PINE, 0x4e2f26, NAVY][style % 3];
    fascia(b, name, vec3(x, 3.21, z + lip + 0.118), w * 0.71, trim);
}

// Long brick blocks built in stages. Window heights align across a floor,
// with heavy cut-stone lintels, string courses, tooth corbels and coping.
fn mercantile(b: &mut Block, x: f32, z: f32, w: f32, style: usize, name: &str) {
    let (height, trim, tint) = match style % 3 {
        0 => (4.91, PINE, 0xd7b697),
        1 => (7.81, CRIMSON, 0xba806c),
        _ => (7.04, INK, 0xebe1ce),
    };
    let d = 11.87;
    let center = z - d * 0.5;
    b.brick
        .block([x, 1.511, center - 0.852], [w, 3.022, d - 1.704], tint);
    b.brick
        .block([x, (height + 3.) * 0.5, center], [w, height - 3., d], tint);
    for s in [-1., 1.] {
        let post = x + s * (w * 0.5 - 0.189);
        b.brick
            .block([post, height * 0.5, z - 0.763], [0.39, height, 1.927], tint);
        for y in [0.294, 2.885, height - 0.452] {
            b.stone
                .block([post, y, z + 0.13], [0.53, 0.23, 0.32], COPING);
        }
        b.fixtures
            .post(post - s * 0.188, z + 0.21, 0.2, height - 0.28, 0.046, trim);
    }
    roof(b, x, center, w, d, height, 0x686764);
    for (y, h, offset, m) in [
        (3.69, 0.146, 0.142, COPING),
        (height - 0.51, 0.148, 0.067, trim),
        (height - 0.18, 0.222, 0.18, COPING),
        (height, 0.103, 0.228, trim),
    ] {
        b.walls
            .block([x, y, z + offset], [w + 0.1, h, offset * 2. + 0.04], m);
    }
    let count = (w / 0.383).floor() as i32;
    for i in 0..count {
        b.stone.block(
            [
                x + w * ((i as f32 + 0.5) / count as f32 - 0.5),
                height - 0.348,
                z + 0.133,
            ],
            [0.162, 0.192, 0.221],
            STONE,
        );
    }
    shopfront::retail(b, x, z, w, style, trim);
    fascia(b, name, vec3(x, 4.08, z + 0.303), w - 1.32, trim);
    if height > 6. {
        let bays = (w / 2.56).floor() as i32;
        let h = height - 5.62;
        for i in 0..bays {
            let u = x + (w - 1.) * ((i as f32 + 0.5) / bays as f32 - 0.5);
            let y = 4.862 + h * 0.5;
            b.walls.block([u, y, z + 0.036], [1.583, h, 0.1], trim);
            let pane = if (i + style as i32) % 3 == 1 {
                &mut b.windows
            } else {
                &mut b.fixtures
            };
            pane.block([u, y, z + 0.104], [1.428, h - 0.136, 0.041], 0x30424b);
            for s in [-1., 1.] {
                b.walls.block(
                    [u + s * 0.258, y, z + 0.131],
                    [0.042, h - 0.066, 0.052],
                    CREAM,
                );
                b.stone.block(
                    [u, y + s * h * 0.5, z + 0.103],
                    [1.797, 0.156, 0.229],
                    STONE,
                );
            }
            b.walls
                .block([u, y + h * 0.143, z + 0.136], [1.506, 0.062, 0.064], CREAM);
            b.walls
                .block([u, y + h * 0.336, z + 0.162], [1.51, 0.054, 0.093], trim);
        }
    }
}

// The theatre has its own vestibule instead of product shelves, a ticket
// booth, a stepped tower and a lightbox projecting out over the sidewalk.
fn cinema(b: &mut Block, x: f32, z: f32, w: f32) {
    const RED: u32 = 0xac302a;
    b.brick.block([x, 3.88, z - 7.24], [w, 7.76, 12.], 0xc5a487);
    b.walls
        .block([x, 5.31, z - 0.604], [w, 4.9, 1.312], 0xe1c797);
    roof(b, x, z - 6.596, w, 13.312, 7.76, 0x615a57);
    for s in [-1., 1.] {
        let wing = x + s * (w * 0.5 - 1.042);
        b.stone
            .block([wing, 3.821, z - 0.533], [2.084, 7.642, 1.64], 0xebd5ba);
        b.fixtures
            .block([wing, 1.749, z + 0.322], [1.601, 2.251, 0.085], INK);
        b.windows
            .block([wing, 1.749, z + 0.382], [1.423, 2.103, 0.051], 0xbd804a);
        b.walls.block(
            [wing, 1.834, z + 0.428],
            [1.328, 1.901, 0.048],
            if s < 0. { INK } else { CRIMSON },
        );
        let poster = if s < 0. { "TIDE" } else { "RED SKY" };
        sign(b, poster, vec3(wing, 1.218, z + 0.461), 1.197, 0.259, CREAM);
        b.fixtures.rod(
            vec3(wing, 2.08, z + 0.459),
            vec3(wing, 2.08, z + 0.475),
            0.409,
            BRASS,
        );
        for i in -1..=1 {
            b.fixtures.block(
                [wing + i as f32 * 0.347, 5.785, z + 0.345],
                [0.143, 3.61, 0.141],
                BRASS,
            );
        }
        let door = x + s * (w * 0.25 - 0.235);
        b.windows.block(
            [door, 1.507, z - 1.215],
            [w * 0.294, 2.863, 0.113],
            0x75442a,
        );
        for k in -1..=1 {
            b.fixtures.block(
                [door + k as f32 * 1.263, 1.484, z - 1.117],
                [0.118, 2.776, 0.134],
                INK,
            );
        }
        for h in [0.31, 1.197, 2.531] {
            b.fixtures
                .block([door, h, z - 1.092], [2.637, 0.117, 0.121], BRASS);
        }
    }
    b.stone.block([x, 0.077, z - 0.52], [w, 0.18, 1.62], COPING);
    b.fixtures
        .block([x, 0.599, z - 0.084], [1.733, 1.067, 1.859], CRIMSON);
    b.windows
        .block([x, 1.883, z - 0.082], [1.623, 1.516, 1.693], 0x80583d);
    b.fixtures
        .block([x, 1.148, z - 0.062], [1.872, 0.118, 2.063], INK);
    sign(b, "TICKETS", vec3(x, 0.756, z + 0.86), 1.327, 0.241, CREAM);
    for s in [-1., 1.] {
        b.fixtures
            .post(x + s * 0.787, z + 0.766, 1.076, 2.82, 0.061, BRASS);
    }
    for (y, width, depth, m) in [
        (6.106, 0.682, 0.18, INK),
        (6.443, 0.555, 0.322, BRASS),
        (6.71, 0.438, 0.451, RED),
    ] {
        b.walls
            .block([x, y, z + depth], [w * width, 5.52, 0.267], m);
    }
    sign(b, "ROXY", vec3(x, 6.266, z + 0.6), w * 0.392, 1.25, CREAM);
    for i in 0..3 {
        b.lights.block(
            [x, 7.486 + i as f32 * 0.34, z + 0.6],
            [3.17 - i as f32 * 0.76, 0.067, 0.048],
            IVORY,
        );
    }
    let edge = z + 2.54;
    b.fixtures
        .block([x, 3.55, z + 1.276], [w - 0.45, 1.244, 2.57], RED);
    b.windows
        .block([x, 3.548, edge + 0.052], [w - 1.01, 0.907, 0.062], CREAM);
    sign(
        b,
        "RED SKY   7 PM",
        vec3(x, 3.55, edge + 0.096),
        w - 1.421,
        0.552,
        INK,
    );
    for y in [2.98, 4.128] {
        b.fixtures
            .block([x, y, z + 1.301], [w - 0.33, 0.165, 2.685], BRASS);
        for i in -16..=16 {
            b.lights.block(
                [x + i as f32 * (w - 0.827) / 32., y, edge + 0.127],
                [0.078, 0.077, 0.064],
                IVORY,
            );
        }
    }
}

pub(super) fn bicycle(b: &mut Block, x: f32, z: f32, color: u32) {
    let p = |x1: f32, h: f32| vec3(x + x1, h, z);
    let rear = p(-0.531, 0.481);
    let front = p(0.531, 0.481);
    for hub in [rear, front] {
        b.fixtures.add(
            Torus::new(0.289, 0.351)
                .mesh()
                .major_resolution(24)
                .minor_resolution(6)
                .build(),
            hub,
            Vec3::ONE,
            Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
            INK,
        );
        for k in 0..6 {
            let d = Quat::from_rotation_z(k as f32 * std::f32::consts::PI / 6.) * Vec3::X * 0.313;
            b.fixtures.rod(hub - d, hub + d, 0.007, 0xb0afa8);
        }
    }
    let crank = p(-0.066, 0.436);
    let seat = p(-0.192, 0.959);
    let head = p(0.374, 0.964);
    for (a, c) in [
        (rear, seat),
        (rear, crank),
        (seat, crank),
        (crank, head),
        (seat, head),
        (head, front),
    ] {
        b.fixtures.rod(a, c, 0.024, color);
    }
    b.fixtures.rod(
        crank - Vec3::Z * 0.046,
        crank + Vec3::Z * 0.046,
        0.092,
        STEEL,
    );
    b.fixtures.rod(seat, p(-0.222, 1.069), 0.022, STEEL);
    b.walls
        .block([x - 0.216, 1.064, z], [0.233, 0.073, 0.127], INK);
    b.fixtures.rod(head, p(0.393, 1.186), 0.024, INK);
    b.fixtures
        .block([x + 0.39, 1.189, z], [0.054, 0.051, 0.539], STEEL);
    b.fixtures
        .rod(crank, vec3(x - 0.26, 0.134, z - 0.126), 0.013, INK);
}

pub(super) fn farmstand(b: &mut Block, x: f32, z: f32) {
    let fruit = Sphere::new(0.111).mesh().ico(0).unwrap();
    for (i, tint) in [0xa73629, 0xd8982d, 0x87a24c, 0xcc5e24]
        .into_iter()
        .enumerate()
    {
        let u = x + (i as f32 - 1.5) * 1.073;
        for off in [-0.356, 0.356] {
            b.walls
                .block([u + off, 0.481, z], [0.099, 0.705, 0.584], 0x623b29);
        }
        b.walls.block([u, 0.836, z], [1.048, 0.158, 0.752], WOOD);
        b.walls
            .block([u, 0.895, z + 0.358], [1.023, 0.078, 0.062], 0xc18450);
        b.fixtures
            .block([u, 0.842, z + 0.399], [0.261, 0.107, 0.04], CREAM);
        for row in 0..3 {
            for j in 0..4 {
                let p = vec3(
                    u + (j as f32 - 1.5) * 0.232,
                    0.942 + row as f32 * 0.021,
                    z + 0.213 - row as f32 * 0.207,
                );
                b.walls.add(
                    fruit.clone(),
                    p,
                    vec3(1., 0.891, 1.),
                    Quat::from_rotation_y(j as f32 * 0.139),
                    tint,
                );
            }
        }
    }
}

pub(super) fn frontage(b: &mut Block, w: f32, rear: f32, opposite: bool) {
    debug_assert!(opposite, "the north bank gets a separate riverfront");
    // x runs left to right as seen from the forecourt. A clear width of
    // 72 metres between the through streets includes the two sidewalk ends.
    let k = (w + 4.) / 36.;
    clapboard(b, -30.4 * k, rear + 0.105, 10.24, 0, "ELM CYCLES");
    bicycle(b, -33.035 * k, rear + 1.549, 0xd26528);
    bicycle(b, -30.737 * k, rear + 1.549, 0x78b18e);
    mercantile(
        b,
        -18.87 * k,
        rear + 0.203,
        11.41 * k,
        1,
        "MILL STREET BOOKS",
    );
    cinema(b, -6.58 * k, rear + 0.051, 12.902 * k);
    mercantile(b, 7.51 * k, rear + 0.179, 14.927 * k, 0, "MAPLE RUN MARKET");
    farmstand(b, 8.43 * k, rear + 1.176);
    clapboard(b, 20.69 * k, rear + 0.347, 10.249, 4, "FINCH COFFEE");
    mercantile(b, 31.1 * k, rear + 0.166, 9.616 * k, 2, "PINE HARDWARE");
    // Continue the corner blocks on the far side of the cross streets.
    for (side, first, second) in [
        (-1., "RAIL YARD PRINT", "COMMON THREAD"),
        (1., "HAYES PHARMACY", "BAY LIGHT BAKERY"),
    ] {
        mercantile(
            b,
            side * (w + 26.5),
            rear - 3.872,
            13.76,
            if side < 0. { 3 } else { 4 },
            first,
        );
        // Occupied end walls read along the full length of the side
        // streets. Continue the cut stone and sash spacing around the turn.
        let mut end = Block::default();
        for i in -1..=1 {
            let u = i as f32 * 3.123;
            for y in [1.862, 5.952] {
                if y > 3. && side < 0. {
                    continue;
                }
                end.stone
                    .block([u, y, 0.037], [1.997, 2.165, 0.118], COPING);
                let glass = if y < 3. {
                    &mut end.windows
                } else {
                    &mut end.fixtures
                };
                glass.block([u, y, 0.117], [1.766, 1.924, 0.072], 0x35475a);
                end.walls.block([u, y, 0.175], [0.061, 2.03, 0.067], CREAM);
                end.walls
                    .block([u, y + 0.249, 0.178], [1.873, 0.072, 0.082], CREAM);
                end.stone
                    .block([u, y - 1.081, 0.146], [2.196, 0.173, 0.238], COPING);
            }
        }
        let text = if side > 0. {
            "PRESCRIPTIONS"
        } else {
            "PRESS & BINDERY"
        };
        fascia(
            &mut end,
            text,
            vec3(0., 3.883, 0.114),
            7.23,
            if side > 0. { CRIMSON } else { PINE },
        );
        turn_row(b, end, vec3(side * (w + 19.62), 0., rear - 10.662), side);
        mercantile(
            b,
            side * (w + 40.5),
            rear - 3.989,
            13.79,
            if side < 0. { 5 } else { 0 },
            second,
        );
    }
}

// Low fishing sheds with painted board-and-batten siding, standing seams,
// timber outriggers, gable vent and a glazed counter under the porch.
fn shed(b: &mut Block, x: f32, z: f32, cafe: bool) {
    let (paint, trim, name, w) = if cafe {
        (0xa24a32, CRIMSON, "TIDE MILL CHOWDER", 11.4)
    } else {
        (0x587884, INK, "GULL POINT MARINE", 9.74)
    };
    let eave = 3.641;
    let rise = w * 0.201;
    let ridge = eave + rise;
    let d = 8.21;
    b.walls.block(
        [x, eave * 0.5, z - d * 0.5 - 0.43],
        [w, eave, d - 0.86],
        paint,
    );
    b.stone.block(
        [x, 0.325, z - d * 0.5],
        [w + 0.067, 0.65, d + 0.09],
        0xa6a395,
    );
    let count = (w / 0.315) as i32;
    for i in 0..=count {
        let u = w * (i as f32 / count as f32 - 0.5);
        let h = ridge - 0.402 * u.abs();
        let width = w / (count as f32 + 1.);
        let dx = u * (1. - width / w);
        b.walls.block(
            [x + dx, h * 0.5, z - 0.216],
            [width + 0.007, h, 0.428],
            paint,
        );
        b.walls
            .block([x + dx, h * 0.5, z + 0.024], [0.052, h, 0.075], paint);
        if h > eave + 0.1 {
            b.walls.block(
                [x + dx, (h + eave) * 0.5, z - 4.15],
                [width + 0.005, h - eave + 0.064, 8.16],
                paint,
            );
        }
    }
    for s in [-1., 1.] {
        let pitch = Quat::from_rotation_z(-s * 0.402_f32.atan());
        let run = (w * 0.5 + 0.34) * 1.078;
        let mid = vec3(x, ridge, z - d * 0.5) + pitch * Vec3::X * (run * s * 0.5);
        b.fixtures.add(
            Cuboid::default().into(),
            mid,
            vec3(run, 0.135, d + 0.98),
            pitch,
            0x364450,
        );
        b.walls.add(
            Cuboid::default().into(),
            mid + Vec3::Z * (d * 0.5 + 0.489),
            vec3(run, 0.229, 0.106),
            pitch,
            CREAM,
        );
        for i in -6..=6 {
            b.fixtures.add(
                Cuboid::default().into(),
                mid + vec3(0., 0.084, i as f32 * 0.706),
                vec3(run, 0.037, 0.048),
                pitch,
                0x61707a,
            );
        }
        let u = x + s * (w * 0.5 - 0.073);
        b.walls
            .block([u, eave * 0.5, z + 0.068], [0.176, eave, 0.138], CREAM);
        for i in 0..3 {
            let v = z - 1.94 - i as f32 * 2.219;
            let side = u + 0.116 * s;
            b.walls.block([side, 1.96, v], [0.114, 1.442, 1.217], CREAM);
            b.fixtures
                .block([side + 0.06 * s, 1.96, v], [0.061, 1.276, 1.061], INK);
            b.walls
                .block([side + 0.101 * s, 1.96, v], [0.05, 0.055, 1.103], CREAM);
        }
        for offset in [0., 1.554] {
            b.walls.block(
                [x + s * (w * 0.44 - offset), 1.483, z + 1.386],
                [0.123, 2.96, 0.131],
                CREAM,
            );
        }
        let p = vec3(x + s * w * 0.44, 2.04, z + 1.381);
        b.fixtures
            .rod(p, p + vec3(-s * 0.787, 0.8, 0.), 0.051, CREAM);
    }
    // Three warm divided-light bays and a narrow door with a kick plate.
    for i in 0..4 {
        let u = x + (i as f32 - 1.5) * w * 0.223;
        let door = i == if cafe { 3 } else { 0 };
        let width = if door { 1.369 } else { w * 0.213 };
        let y = if door { 1.324 } else { 1.748 };
        let h = if door { 2.421 } else { 1.376 };
        b.walls.block([u, y, z + 0.087], [width, h, 0.129], CREAM);
        let pane = if door {
            &mut b.fixtures
        } else {
            &mut b.windows
        };
        pane.block([u, y, z + 0.19], [width - 0.182, h - 0.152, 0.089], trim);
        let count = if door { 1 } else { 3 };
        for j in 1..=count {
            let v = u + width * (j as f32 / (count + 1) as f32 - 0.5);
            b.walls.block([v, y, z + 0.243], [0.061, h, 0.073], CREAM);
        }
        b.walls
            .block([u, y + 0.124, z + 0.249], [width, 0.056, 0.061], CREAM);
        if door {
            b.fixtures
                .block([u, 0.291, z + 0.258], [width - 0.141, 0.25, 0.044], BRASS);
            b.fixtures
                .post(u + 0.344, z + 0.313, 0.876, 1.464, 0.028, BRASS);
        } else {
            b.walls
                .block([u, 1.036, z + 0.233], [width + 0.073, 0.114, 0.581], CREAM);
        }
    }
    let pitch = Quat::from_rotation_x(0.24);
    b.fixtures.add(
        Cuboid::default().into(),
        vec3(x, 3.164, z + 0.797),
        vec3(w + 0.26, 0.097, 1.789),
        pitch,
        trim,
    );
    b.walls
        .block([x, 2.909, z + 1.646], [w + 0.296, 0.215, 0.093], CREAM);
    for i in -2..=2 {
        let u = x + i as f32 * 1.61;
        b.fixtures.post(u, z + 1.066, 2.713, 3.15, 0.032, INK);
        b.lights.post(u, z + 1.066, 2.607, 2.817, 0.122, IVORY);
        b.fixtures.post(u, z + 1.066, 2.782, 2.848, 0.194, INK);
    }
    fascia(b, name, vec3(x, 3.819, z + 0.173), w * 0.829, trim);
    for i in -2..=2 {
        b.walls.block(
            [x, ridge - 0.688 + i as f32 * 0.115, z + 0.084],
            [0.951, 0.067, 0.111],
            CREAM,
        );
    }
    for (i, rgb) in [0xf2a239, INK, CRIMSON, PINE].into_iter().enumerate() {
        let u = x + w * 0.43 - i as f32 * 0.274;
        b.fixtures.post(u, z + 0.661, 1.762, 3.17, 0.014, WOOD);
        b.fixtures.post(u, z + 0.661, 1.449, 1.991, 0.102, CREAM);
        b.fixtures.post(u, z + 0.661, 1.689, 1.879, 0.108, rgb);
    }
}

fn jetty(b: &mut Block, x: f32, shore: f32) {
    let plank = [0x957552, 0x846342, 0x927251, 0x967f61];
    // The ramp starts on land and clears the river wall before dropping
    // to a timber float, 0.61 m above the waterline.
    b.walls
        .block([x, 0.176, shore - 0.12], [1.85, 0.12, 0.702], plank[0]);
    let start = vec3(x, 0.174, shore + 0.222);
    let end = vec3(x, -0.594, shore + 3.85);
    let pitch = Quat::from_rotation_arc(Vec3::Z, (end - start).normalize());
    b.walls.add(
        Cuboid::default().into(),
        (start + end) * 0.5,
        vec3(1.807, 0.109, start.distance(end)),
        pitch,
        plank[1],
    );
    for i in 0..17 {
        let p = start.lerp(end, (i as f32 + 0.5) / 17.);
        b.walls.add(
            Cuboid::default().into(),
            p + Vec3::Y * 0.052,
            vec3(1.807, 0.028, 0.203),
            pitch,
            plank[i % 4],
        );
    }
    for i in 0..8 {
        b.walls.block(
            [x, -0.604, shore + 3.912 + i as f32 * 0.158],
            [8.47, 0.129, 0.151],
            plank[(i + 1) % 4],
        );
    }
    for s in [-1., 1.] {
        b.walls.block(
            [x, -0.836, shore + 4.464 + s * 0.432],
            [8.421, 0.337, 0.306],
            0x543d29,
        );
        let rail = vec3(s * 0.825, 0.887, 0.);
        b.fixtures.rod(start + rail, end + rail, 0.031, 0x444844);
        for i in 0..=4 {
            let p = start.lerp(end, i as f32 * 0.25);
            b.fixtures
                .post(p.x + rail.x, p.z, p.y, p.y + rail.y, 0.047, 0x595c59);
        }
        for off in [-0.501, 0.507] {
            let u = x + s * 3.937;
            let v = shore + 4.45 + off;
            b.walls.post(u, v, -1.676, 0.392, 0.136, 0x543f2e);
            b.fixtures.post(u, v, 0.352, 0.467, 0.141, CREAM);
            b.fixtures.post(u, v, -0.316, -0.195, 0.146, 0x827765);
        }
    }
}

// Loft the hull from transom to stem. The flared topsides and sheer line
// are especially visible from overhead. Keep the open dory's seats and
// the lobster boat's cabin separate from this shared shell.
fn boat(b: &mut Block, x: f32, shore: f32, work: bool) {
    let length = if work { 7.19 } else { 5.22 };
    let beam = if work { 1.116 } else { 0.836 };
    let axis = if work { 1. } else { -1. };
    let trim = if work { NAVY } else { CRIMSON };
    let z = shore + 5.264 + beam;
    let station = |u: f32, y: f32, d: f32| vec3(x + axis * length * u, y, z + axis * beam * d);
    let sections = [
        (-0.5, 0.758, 0.05),
        (-0.385, 0.915, 0.02),
        (-0.16, 1., 0.),
        (0.089, 0.976, 0.003),
        (0.301, 0.737, 0.069),
        (0.441, 0.349, 0.205),
        (0.5, 0.012, 0.316),
    ];
    let section = |(u, r, h): (f32, f32, f32), side: f32, k: usize| {
        let top = if work { -0.468 } else { -0.614 };
        let (y, w) = [
            (-1.48, 0.612),
            (-1.056, 0.872),
            (top + h - 0.174, 0.971),
            (top + h, 1.),
        ][k];
        station(u, y, side * r * w)
    };
    let mut panel = |points: [Vec3; 4], tint: u32| {
        let [a, c, d, _] = points;
        let normal = (c - a).cross(d - a).normalize();
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            points.map(|p| p.to_array()).to_vec(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![normal.to_array(); 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0., 0.]; 4])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
        b.walls
            .add(mesh, Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, tint);
    };
    for span in sections.windows(2) {
        let (a, c) = (span[0], span[1]);
        for side in [-1., 1.] {
            let (p, q) = if side > 0. { (a, c) } else { (c, a) };
            for (k, tint) in [trim, CREAM, trim].into_iter().enumerate() {
                panel(
                    [
                        section(p, side, k),
                        section(q, side, k),
                        section(q, side, k + 1),
                        section(p, side, k + 1),
                    ],
                    tint,
                );
            }
            panel(
                [
                    section(q, side, 2),
                    section(p, side, 2),
                    section(p, side, 3),
                    section(q, side, 3),
                ],
                WOOD,
            );
        }
        panel(
            [
                section(a, 1., 2),
                section(c, 1., 2),
                section(c, -1., 2),
                section(a, -1., 2),
            ],
            if work { 0x978c79 } else { 0x915c3a },
        );
    }
    for (p, side) in [(sections[0], -1.), (sections[6], 1.)] {
        for (k, tint) in [trim, CREAM, trim].into_iter().enumerate() {
            panel(
                [
                    section(p, side, k),
                    section(p, -side, k),
                    section(p, -side, k + 1),
                    section(p, side, k + 1),
                ],
                tint,
            );
        }
    }
    for side in [-1., 1.] {
        for span in sections.windows(2) {
            b.fixtures.rod(
                section(span[0], side, 3),
                section(span[1], side, 3),
                0.033,
                CREAM,
            );
        }
        let shore_cleat = vec3(x + side * 3.934, -0.283, shore + 4.956);
        b.fixtures.rod(
            shore_cleat,
            station(side * axis * 0.363, -0.565, -axis * 0.316),
            0.022,
            0xafa28c,
        );
        for t in [-0.27, -0.143] {
            let p = station(t, 0., side * 1.007);
            b.fixtures.post(p.x, p.z, -1.034, -0.579, 0.094, CREAM);
            b.fixtures.post(p.x, p.z, -0.689, -0.454, 0.026, INK);
        }
    }
    if work {
        let u = x + 0.62;
        b.walls.block([u, -0.294, z], [2.15, 0.77, 1.578], CREAM);
        b.fixtures.block([u, 0.499, z], [1.982, 0.833, 1.461], INK);
        for sign in [-1., 1.] {
            for offset in [-0.935, 0.111, 0.933] {
                b.walls.block(
                    [u + offset, 0.503, z + sign * 0.719],
                    [0.096, 0.864, 0.088],
                    CREAM,
                );
            }
            b.fixtures
                .block([u + sign * 0.986, 0.499, z], [0.099, 0.882, 0.099], CREAM);
            b.fixtures.rod(
                [u - 1.14, -0.194, z + sign * 0.39].into(),
                [u - 1.14, -0.194, z + sign * 0.656].into(),
                0.284,
                0xe99236,
            );
        }
        b.walls.block([u, 0.969, z], [2.411, 0.163, 1.782], CREAM);
        b.fixtures.block([u, 1.063, z], [2.465, 0.081, 1.868], NAVY);
        b.fixtures.post(u, z, 1.025, 2.393, 0.052, CREAM);
        b.fixtures.post(u, z, 1.261, 1.426, 0.283, CREAM);
        b.fixtures
            .post(u - 0.79, z - 0.443, 0.994, 2.78, 0.022, STEEL);
        b.lights.post(u, z, 2.33, 2.466, 0.064, IVORY);
        for i in 0..2 {
            let u = x - 2.6 + i as f32 * 0.716;
            b.walls.block([u, -0.423, z], [0.622, 0.413, 1.141], WOOD);
            for dz in [-0.456, 0.456] {
                b.fixtures
                    .block([u, -0.408, z + dz], [0.646, 0.449, 0.073], INK);
            }
        }
    } else {
        for t in [-0.292, -0.047, 0.211] {
            b.walls.block(
                station(t, -0.581, 0.).to_array(),
                [0.27, 0.076, 1.461],
                WOOD,
            );
        }
        b.fixtures
            .block([x + 2.773, -0.79, z], [0.316, 0.716, 0.288], INK);
        b.fixtures
            .block([x + 2.773, -0.424, z], [0.448, 0.398, 0.417], STEEL);
        for s in [-1., 1.] {
            b.walls.rod(
                station(-0.394, -0.518, s * 0.33),
                station(0.273, -0.507, -s * 0.21),
                0.029,
                WOOD,
            );
        }
    }
}

fn terrace(b: &mut Block, x: f32, z: f32, shade: u32) {
    // Two benches straddle each trestle, leaving a clear route to the dock.
    for side in [-1., 1.] {
        let u = x + side * 0.534;
        b.walls
            .block([u, 0.424, z], [0.099, 0.127, 1.727], 0x674934);
        for s in [-1., 1.] {
            b.walls.rod(
                vec3(u, 0.109, z + s * 0.694),
                vec3(u, 0.879, z - s * 0.296),
                0.061,
                0x674934,
            );
        }
        for k in [-1., 1.] {
            b.walls.block(
                [x, 0.516, z + side * 0.742 + k * 0.078],
                [1.899, 0.089, 0.141],
                WOOD,
            );
        }
    }
    for i in -2..=2 {
        b.walls.block(
            [x, 0.896, z + i as f32 * 0.176],
            [1.922, 0.094, 0.169],
            WOOD,
        );
    }
    b.fixtures.post(x, z, 0.12, 2.976, 0.036, INK);
    b.walls.add(
        Cone::new(1.361, 0.452).mesh().resolution(10).build(),
        vec3(x, 2.653, z),
        Vec3::ONE,
        Quat::IDENTITY,
        shade,
    );
    b.walls.post(x, z, 2.296, 2.434, 1.363, shade);
    b.walls.post(x, z, 2.309, 2.343, 1.371, CREAM);
    for dx in [-0.55, 0.55] {
        b.fixtures.post(x + dx, z, 0.941, 1.061, 0.125, CREAM);
        b.fixtures.post(x + dx, z, 1.042, 1.076, 0.148, BRASS);
    }
}

pub(super) fn bank(b: &mut Block, w: f32, face: f32) {
    // Leave the central quarter and both bridge approaches open to trees.
    for side in [-1., 1.] {
        let x = side * w * 0.628;
        shed(b, x, face, side < 0.);
        jetty(b, x, face + 5.);
        boat(b, x, face + 5., side > 0.);
        harbor::wharf(b, x, face + 5., side > 0.);
        if side < 0. {
            terrace(b, x - 3.192, face + 3.079, CRIMSON);
            terrace(b, x + 2.737, face + 3.079, INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Check the actual rendered vertices. The two side streets must remain
    // open between the central row and the shops on the opposite corners.
    fn verify_block(b: Block, inside: impl Fn(Vec3) -> bool) {
        assert!(b.paint.0.is_some(), "missing store signs");
        for mesh in [
            b.walls, b.stone, b.brick, b.fixtures, b.paint, b.glass, b.lights, b.windows, b.paving,
        ]
        .into_iter()
        .filter_map(|batch| batch.0)
        {
            let points = mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let normals = mesh
                .attribute(Mesh::ATTRIBUTE_NORMAL)
                .unwrap()
                .as_float3()
                .unwrap();
            for (&p, &n) in points.iter().zip(normals) {
                let p = Vec3::from_array(p);
                assert!(Vec3::from_array(n).is_finite(), "invalid normal at {p:?}");
                assert!(
                    p.is_finite() && p.y < 10. && inside(p),
                    "outside parcel at {p:?}"
                );
            }
        }
    }

    #[test]
    fn quickcharge_reserves_the_through_streets_and_central_waterfront() {
        let w = 32.;
        let mut shops = Block::default();
        frontage(&mut shops, w, 0., true);
        verify_block(shops, |p| {
            (p.x.abs() - w - 8.35).abs() > 4.35
                && p.x.abs() < w + 48.
                && (-17.5..3.5).contains(&p.z)
        });
        let mut docks = Block::default();
        bank(&mut docks, w, -5.);
        verify_block(docks, |p| {
            (w * 0.24..w).contains(&p.x.abs()) && (-14.5..8.).contains(&p.z)
        });
        // The side streets don't use the cutaway system. The roof and
        // lamps must fit beneath a shallow camera looking into a bay.
        for side in [-1., 1.] {
            let mut strip = Block::default();
            cross_street(&mut strip, w, 26., -22., side);
            verify_block(strip, |p| {
                let setback = p.x * side - w;
                (19.5..50.).contains(&setback)
                    && (-18.0..=30.).contains(&p.z)
                    && p.y < 5.
                    && p.y < setback * 0.18
            });
        }
    }
}
