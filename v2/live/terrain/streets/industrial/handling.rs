//! Working details of the freight district. All dimensions are local
//! to the neighboring loading courts. These are not traffic entities.
use super::*;

pub(super) fn hoist(b: &mut Block, lift: f32, z: f32) {
    // The trolley sits across the bridge rails. Two takeup drums feed
    // the sheaves on the outer corners of the spreader.
    for s in [-1., 1.] {
        let x = lift + 3.641 * s;
        let hub = vec3(x, 12.509, z);
        b.fixtures
            .rod(hub - Vec3::Z * 1.52, hub + Vec3::Z * 1.52, 0.475, 0x754531);
        for i in -4..=4 {
            let p = hub + Vec3::Z * i as f32 * 0.271;
            b.fixtures
                .rod(p - Vec3::Z * 0.044, p + Vec3::Z * 0.044, 0.507, STEEL);
        }
        for t in [-1., 1.] {
            let sheave = vec3(lift + 5.591 * s, 6.417, z + t * 1.056);
            for (p, r, w, c) in [
                (hub + Vec3::Z * 1.52 * t, 0.611, 0.211, ZINC),
                (hub + Vec3::Z * 1.65 * t, 0.345, 0.17, INK),
                (sheave, 0.338, 0.261, GOLD),
                (sheave + Vec3::Z * 0.137 * t, 0.198, 0.066, STEEL),
            ] {
                b.fixtures
                    .rod(p - Vec3::Z * w * 0.5, p + Vec3::Z * w * 0.5, r, c);
            }
            beam(
                &mut b.fixtures,
                vec3(x, 11.506, z + 0.885 * t),
                sheave - Vec3::X * s * 0.196,
                0.042,
                INK,
            );
            b.windows.block(
                [lift + s * 5.962, 6.103, z + t * 1.244],
                [0.213, 0.176, 0.159],
                GOLD,
            );
        }
    }
    for i in -5..=5 {
        let t = i as f32;
        b.fixtures.add(
            Cuboid::default().into(),
            vec3(lift + t * 0.996, 6.058, z + 1.153),
            vec3(0.303, 0.274, 0.041),
            Quat::from_rotation_z(0.492),
            INK,
        );
    }
    // Distinct markings on the pair of containers at the service gate.
    for (u, v, h, title) in [
        (lift, z + 1.226, 4.558, "PACIFIC"),
        (lift - 8.19, z + 6.314, 1.43, "ARROYO"),
    ] {
        b.walls.block([u + 1.077, h, v], [6.087, 1.151, 0.083], INK);
        sign(
            b,
            title,
            vec3(u + 1.077, h, v + 0.052),
            5.361,
            0.714,
            0xeadcc1,
        );
        for t in [-1., 1.] {
            b.paint
                .block([u + 5.423, h + t * 0.22, v], [0.689, 0.135, 0.067], IVORY);
        }
    }
}

pub(super) fn endwall(b: &mut Block, x: f32, z: f32, h: f32, trim: u32, side: f32) {
    // A vent bank, rain leader, personnel entrance and projecting canopy
    // give the ends depth from the oblique camera and the access street.
    let p = |along, y, out| [x + side * out, y, z + along];
    b.walls
        .block(p(0., h - 1.232, 0.018), [0.099, 0.421, 11.719], trim);
    for v in [-3.679, 2.192] {
        b.fixtures
            .block(p(v, h - 2.761, 0.119), [0.234, 1.421, 2.467], INK);
        for j in -3..=3 {
            b.fixtures.block(
                p(v, h - 2.761 + j as f32 * 0.177, 0.25),
                [0.072, 0.089, 2.311],
                ZINC,
            );
        }
    }
    b.fixtures
        .post(x + 0.181 * side, z - 0.796, 0.156, h + 0.131, 0.102, ZINC);
    b.fixtures
        .block(p(2.241, 2.387, 0.091), [0.227, 2.391, 1.382], trim);
    b.fixtures.block(
        p(2.241, crate::live::mm(2718), 0.241),
        [0.091, 0.764, 0.811],
        GLAZING,
    );
    b.fixtures
        .block(p(2.241, 2.142, 0.261), [0.118, 0.091, 1.113], ZINC);
    b.fixtures
        .block(p(2.241, 3.853, 0.853), [1.756, 0.127, 2.201], trim);
    b.lights
        .block(p(2.241, 3.749, 0.476), [0.221, 0.068, 0.827], IVORY);
    b.stone
        .block(p(2.241, 0.66, 0.819), [1.647, 1.081, 1.742], 0xb0a492);
    for k in 0..6 {
        let height = 1.055 - k as f32 * 0.15;
        b.stone.block(
            p(1.205 - k as f32 * 0.298, (0.13 + height) * 0.5, 0.817),
            [1.59, height - 0.13, 0.296],
            0x9e9788,
        );
    }
    let a = vec3(x + 1.551 * side, 1.2, z + 1.368);
    let c = a - Vec3::Z * 1.789 - Vec3::Y * 0.91;
    let e = a + Vec3::Z * 1.633;
    for p in [a, c, e] {
        b.fixtures
            .post(p.x, p.z, p.y - 0.082, p.y + 1.02, 0.034, GOLD);
    }
    for h in [0.561, 1.013] {
        let v = Vec3::Y * h;
        beam(&mut b.fixtures, a + v, c + v, 0.063, GOLD);
        beam(&mut b.fixtures, a + v, e + v, 0.063, GOLD);
    }
}

pub(super) fn open(number: usize) -> bool {
    number % 5 == 2
}

// A skidded, banded carton load, reusable on the forks, in a rack or
// standing on its own. Its origin is on the ground, between the runners.
pub(super) fn pallet(b: &mut Block, p: Vec3, card: u32) {
    for i in -1..=1 {
        b.walls.block(
            (p + vec3(i as f32 * 0.467, 0.081, 0.)).to_array(),
            [0.119, 0.157, 1.172],
            WOOD,
        );
    }
    b.walls.block(
        (p + Vec3::Y * 0.169).to_array(),
        [1.174, 0.051, 1.185],
        0xbb864f,
    );
    for i in 0..2 {
        b.walls.block(
            (p + Vec3::Y * (0.388 + i as f32 * 0.398)).to_array(),
            [1.056, 0.389, 1.061],
            card,
        );
    }
    b.paint.block(
        (p + vec3(0.026, 0.781, 0.541)).to_array(),
        [0.312, 0.212, 0.023],
        IVORY,
    );
    for t in [-1., 1.] {
        b.fixtures.block(
            (p + vec3(t * 0.342, 0.571, 0.)).to_array(),
            [0.052, 0.868, 1.079],
            0x375043,
        );
    }
}

pub(super) fn receiving(b: &mut Block, x: f32, z: f32, number: usize) {
    // Deeper and dimmer than the outdoor apron, with a lit clerestory
    // in the aisle and a partly raised roller at the dock opening.
    for k in 0..3 {
        b.fixtures.block(
            [x, 4.901 - k as f32 * 0.158, z + 0.2],
            [3.701, 0.146, 0.173],
            0x72787a,
        );
    }
    b.fixtures
        .block([x, 4.451, z + 0.214], [3.702, 0.101, 0.176], INK);
    for u in [x - 1.787, x + 1.787] {
        b.walls
            .block([u, 3.041, z - 5.651], [0.113, 3.702, 11.329], 0x343335);
        for v in [z - 1.72, z - 3.712, z - 5.704] {
            b.fixtures.block([u, 3.041, v], [0.108, 3.69, 0.111], GOLD);
        }
    }
    let color = if (10..16).contains(&number) {
        0xd6c9ac
    } else {
        0xb7885b
    };
    b.fixtures
        .block([x, 3.081, z - 6.193], [3.62, 3.794, 0.133], 0x29292c);
    b.windows
        .block([x, 4.334, z - 6.086], [3.42, 0.547, 0.115], GLAZING);
    for i in 0..=1 {
        let p = vec3(x, 1.218 + 1.297 * i as f32, z - 4.259);
        b.fixtures.block(p.to_array(), [3.39, 0.097, 1.478], OXIDE);
        for s in -1..=1 {
            pallet(b, p + vec3(s as f32 * 1.178, 0.049, 0.), color);
            b.fixtures.block(
                (p + vec3(s as f32 * 1.178, 0.033, 0.804)).to_array(),
                [0.28, 0.079, 0.032],
                GOLD,
            );
        }
    }
    for offset in [-1.624, 1.624] {
        b.fixtures
            .block([x + offset, 2.627, z - 3.494], [0.143, 2.861, 0.158], INK);
    }
    b.lights
        .block([x, 4.469, z - 2.197], [2.92, 0.125, 0.237], IVORY);
    b.fixtures
        .block([x, 4.694, z - 2.197], [3.38, 0.36, 0.416], INK);
    pallet(b, vec3(x - 0.782, 1.206, z - 0.163), 0x9e744e);
    pallet(b, vec3(x + 0.698, 1.206, z - 1.582), color);
    for (y, color) in [(2.871, 0x9c3228), (2.506, 0x1f7252)] {
        b.fixtures
            .block([x + 2.313, y, z + 0.106], [0.373, 0.385, 0.234], INK);
        b.paint.rod(
            vec3(x + 2.313, y, z + 0.194),
            vec3(x + 2.313, y, z + 0.269),
            0.132,
            color,
        );
    }
}

pub(super) fn lift_truck(dst: &mut Block, position: Vec3, side: f32) {
    let mut b = Block::default();
    let coal = 0x272a2c;
    // Radiused counterweight and compact electric chassis.
    b.fixtures
        .block([0., 0.456, 0.], [1.026, 0.591, 1.821], coal);
    b.walls
        .block([0., 0.626, -0.383], [1.212, 0.657, 1.283], GOLD);
    b.fixtures.post(0., -0.893, 0.312, 1.001, 0.568, 0xd97e22);
    b.fixtures.post(0., -0.893, 0.773, 0.866, 0.578, INK);
    b.fixtures
        .block([0., 0.951, -0.227], [0.581, 0.183, 0.592], coal);
    b.fixtures
        .block([0., 1.223, -0.45], [0.572, 0.587, 0.146], coal);
    let column = vec3(0., 1.221, 0.221);
    b.fixtures.rod(vec3(0., 0.691, 0.56), column, 0.042, coal);
    b.fixtures.add(
        Torus::new(0.156, 0.194)
            .mesh()
            .major_resolution(16)
            .minor_resolution(5)
            .build(),
        column,
        Vec3::ONE,
        Quat::from_rotation_x(-0.45),
        coal,
    );
    for s in [-1., 1.] {
        for end in [-0.804, 0.703] {
            let r = if end > 0. { 0.343 } else { 0.299 };
            let p = vec3(s * 0.567, r, end);
            let axis = Vec3::X * s;
            for (a, h, r, c) in [
                (-0.105, 0.121, r, 0x16191a),
                (0.104, 0.147, r * 0.67, 0x8b908e),
                (0.14, 0.167, r * 0.446, STEEL),
                (0.161, 0.201, r * 0.202, 0x979489),
            ] {
                b.fixtures.rod(p + axis * a, p + axis * h, r, c);
            }
            beam(
                &mut b.fixtures,
                vec3(s * 0.524, 0.724, end),
                vec3(s * 0.514, 2.203, end * 0.831),
                0.082,
                coal,
            );
            b.fixtures.block(
                [s * 0.567, r * 2. + 0.037, end],
                [0.332, 0.086, 0.673],
                GOLD,
            );
        }
        // Duplex mast, carriage, hydraulic cylinders and fork tines.
        let u = 0.414 * s;
        b.fixtures
            .block([u, 1.381, 1.034], [0.138, 2.616, 0.12], coal);
        b.fixtures
            .block([u * 0.739, 1.517, 1.089], [0.097, 2.853, 0.105], STEEL);
        b.fixtures
            .post(u * 0.543, 0.951, 0.383, 1.917, 0.074, STEEL);
        b.fixtures.post(u * 0.543, 1.011, 1.838, 2.731, 0.039, ZINC);
        b.fixtures
            .block([s * 0.282, 0.793, 1.183], [0.136, 1.357, 0.086], coal);
        b.fixtures
            .block([s * 0.282, 0.166, 1.824], [0.136, 0.067, 1.243], coal);
        b.fixtures
            .block([s * 0.49, 2.204, 0.672], [0.196, 0.17, 0.125], coal);
        b.paint
            .block([s * 0.49, 2.204, 0.754], [0.147, 0.129, 0.043], IVORY);
    }
    for y in [0.381, 0.969, 1.421, 2.628, 2.861] {
        b.fixtures.block([0., y, 1.089], [0.918, 0.11, 0.14], INK);
    }
    b.fixtures
        .block([0., 2.206, -0.059], [1.242, 0.117, 1.608], coal);
    b.walls
        .block([0., 2.273, -0.059], [1.197, 0.073, 1.547], GOLD);
    b.fixtures.post(-0.417, -0.753, 2.313, 2.393, 0.105, coal);
    b.paint.post(-0.417, -0.753, 2.391, 2.548, 0.077, 0xf49926);
    pallet(&mut b, vec3(0., 0.073, 1.859), 0xc59d6f);
    turn_row(dst, b, position, side);
}
