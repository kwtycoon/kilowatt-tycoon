//! Small items stay attached to the body they rest on until the impact.
use super::*;

pub(super) fn desk() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    let p = |x, y, z| CLERK + vec3(x, y, z);
    f.block(p(0., 0.73, 0.611).to_array(), [2.243, 0.087, 0.788], WOOD);
    f.block(
        p(0., 0.777, 0.611).to_array(),
        [2.243, 0.009, 0.788],
        0xc19461,
    );
    f.block(p(0., 0.728, 1.013).to_array(), [2.247, 0.083, 0.032], TEAL);
    for x in [-0.941, 0.941] {
        f.block(p(x, 0.361, 0.611).to_array(), [0.122, 0.733, 0.701], TEAL);
    }
    // A well-worn blotter, pen cup and the dispatcher's keyboard.
    f.block(
        p(0.048, 0.784, 0.541).to_array(),
        [0.813, 0.009, 0.45],
        0x304247,
    );
    f.block(p(0., 0.798, 0.445).to_array(), [0.531, 0.017, 0.181], INK);
    for row in 0..5 {
        for key in 0..15 {
            if row == 0 && (4..=10).contains(&key) && key != 7 {
                continue;
            }
            let width = if row == 0 && key == 7 { 0.227 } else { 0.029 };
            let pos = p((key as f32 - 7.) * 0.033, 0.813, 0.383 + 0.032 * row as f32);
            let color = if row == 4 && key == 0 {
                GOLD
            } else if (key + row) % 7 == 2 {
                0x51616d
            } else {
                0x303941
            };
            f.block(pos.to_array(), [width + 0.002, 0.014, 0.029], color);
            f.block(
                (pos + Vec3::Y * 0.008).to_array(),
                [width - 0.002, 0.004, 0.026],
                0x475158,
            );
            if width < 0.2 {
                f.block(
                    (pos + vec3(0.004, 0.011, 0.004)).to_array(),
                    [0.007, 0.001, 0.004],
                    TIN,
                );
            }
        }
    }
    let mouse = p(0.343, 0.807, 0.437);
    f.add(
        Sphere::new(1.).mesh().uv(18, 10),
        mouse,
        vec3(0.044, 0.023, 0.064),
        Quat::IDENTITY,
        0x182126,
    );
    f.rod(
        mouse + Vec3::Y * 0.022,
        mouse + vec3(0., 0.024, 0.029),
        0.005,
        TIN,
    );
    let pen = p(-0.612, 0.783, 0.781);
    f.post(pen.x, pen.z, pen.y, pen.y + 0.093, 0.047, TEAL);
    f.post(pen.x, pen.z, pen.y + 0.089, pen.y + 0.095, 0.05, 0x98b1ac);
    f.post(pen.x, pen.z, pen.y + 0.093, pen.y + 0.096, 0.043, INK);
    for (i, color) in [0x243540, 0xe97725, 0x4d89bd, GOLD, 0xa6371e]
        .into_iter()
        .enumerate()
    {
        let a = i as f32 * 2.354;
        let d = vec3(a.cos(), 0., a.sin());
        let point = pen + d * 0.061 + Vec3::Y * (0.149 + 0.024 * a.cos());
        f.rod(pen + d * 0.019 + Vec3::Y * 0.071, point, 0.007, color);
        f.rod(point, point + Vec3::Y * 0.016, 0.004, IVORY);
    }
    // Back of the display faces the camera. Vents, the clamp, service
    // tag, taped-up reminder and cables are visible through the hatch.
    f.block(
        p(0.574, 1.119, 0.776).to_array(),
        [0.672, 0.402, 0.077],
        0x20292f,
    );
    f.block(
        p(0.574, 1.106, 0.815).to_array(),
        [0.477, 0.239, 0.019],
        0x323b42,
    );
    f.block(
        p(0.574, 0.944, 0.841).to_array(),
        [0.104, 0.341, 0.059],
        STEEL,
    );
    f.block(
        p(0.574, 0.941, 0.869).to_array(),
        [0.041, 0.236, 0.006],
        0x14181e,
    );
    f.block(
        p(0.574, 0.801, 0.796).to_array(),
        [0.381, 0.042, 0.247],
        0x242c32,
    );
    f.block(
        p(0.574, 0.784, 0.796).to_array(),
        [0.369, 0.006, 0.259],
        INK,
    );
    for i in 0..24 {
        f.block(
            p(0.366 + i as f32 * 0.018, 1.199, 0.826).to_array(),
            [0.007, 0.032, 0.004],
            0x13181b,
        );
    }
    for side in SIDES {
        let x = 0.574 + side * 0.281;
        for y in [0.966, 1.274] {
            f.rod(p(x, y, 0.812), p(x, y, 0.818), 0.006, TIN);
        }
    }
    f.block(
        p(0.409, 1.044, 0.826).to_array(),
        [0.087, 0.036, 0.004],
        TIN,
    );
    for i in 0..13 {
        f.block(
            p(0.375 + i as f32 * 0.005, 1.043, 0.829).to_array(),
            [0.001 + (i % 3) as f32 * 0.0009, 0.022, 0.001],
            INK,
        );
    }
    let note = Quat::from_euler(EulerRot::XYZ, -0.198, 0., -0.12);
    let tag = p(0.835, 1.195, 0.829);
    f.add(
        Cuboid::default().into(),
        tag,
        vec3(0.106, 0.11, 0.003),
        note,
        0xffd13c,
    );
    for i in 0..3 {
        f.add(
            Cuboid::default().into(),
            tag + note * vec3(-0.009, 0.024 - 0.02 * i as f32, 0.003),
            vec3(0.042 + 0.012 * i as f32, 0.007, 0.002),
            note,
            INK,
        );
    }
    for cable in [
        [
            p(0.232, 0.803, 0.513),
            p(0.221, 0.798, 0.673),
            p(0.449, 0.785, 0.711),
            p(0.474, 0.954, 0.808),
        ],
        [
            p(0.346, 0.8, 0.477),
            p(0.446, 0.796, 0.57),
            p(0.671, 0.794, 0.616),
            p(0.642, 0.982, 0.782),
        ],
        [
            p(0.703, 0.981, 0.797),
            p(0.803, 0.74, 0.946),
            p(0.981, 0.867, 0.956),
            p(1.17, 0.641, 0.791),
        ],
    ] {
        let mut prev = cable[0];
        for i in 1..=16 {
            let u = i as f32 / 16.;
            let v = 1. - u;
            let pos = cable[0] * v * v * v
                + cable[1] * 3. * v * v * u
                + cable[2] * 3. * v * u * u
                + cable[3] * u * u * u;
            f.rod(prev, pos, 0.006, INK);
            prev = pos;
        }
    }
    b.windows.block(
        p(0.574, 1.12, 0.724).to_array(),
        [0.627, 0.368, 0.036],
        0xbbe8fe,
    );
    b.lights.block(
        p(0.885, 0.948, 0.818).to_array(),
        [0.019, 0.007, 0.005],
        0x88eeb2,
    );
    for i in 0..5 {
        let pos = p(-0.881, 0.799 + i as f32 * 0.038, 0.585);
        let q = Quat::from_rotation_y(i as f32 * 0.101 - 0.226);
        let cover = [TEAL, 0xab4930, 0xd08b2e, TEAL, 0xdab065][i];
        f.add(
            Cuboid::default().into(),
            pos,
            vec3(0.298, 0.033, 0.342),
            q,
            IVORY,
        );
        f.add(
            Cuboid::default().into(),
            pos + q * vec3(0., 0.017, 0.),
            vec3(0.311, 0.004, 0.351),
            q,
            cover,
        );
        f.add(
            Cuboid::default().into(),
            pos + q * vec3(0., 0., 0.174),
            vec3(0.307, 0.039, 0.009),
            q,
            cover,
        );
        f.add(
            Cuboid::default().into(),
            pos + q * vec3(0.025, 0., 0.181),
            vec3(0.137, 0.019, 0.004),
            q,
            WHITE,
        );
    }
    decal(
        &mut b,
        "DW",
        p(0.579, 1.148, 0.829),
        vec2(0.102, 0.047),
        Quat::IDENTITY,
        TIN,
    );
    b
}
