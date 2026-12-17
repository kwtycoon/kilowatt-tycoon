use super::*;

pub(super) const AIR: Vec3 = vec3(-3.507, 2.087, 0.737);

pub(super) fn stairs() -> Block {
    let mut b = Block::default();
    let x = -2.316;
    let f = &mut b.walls;
    for i in 0..4 {
        let z = 1.846 + 0.284 * i as f32;
        let y = 0.626 - 0.165 * i as f32;
        f.block([x, y, z], [1.414, 0.079, 0.289], 0xb97e49);
        f.block([x, y - 0.077, z + 0.098], [1.391, 0.144, 0.039], WOOD);
        for s in SIDES {
            b.fixtures
                .post(x + s * 0.532, z, y + 0.038, y + 0.044, 0.019, STEEL);
        }
    }
    for s in SIDES {
        let top = vec3(x + s * 0.628, 0.503, 1.684);
        let foot = vec3(top.x, 0.056, 2.716);
        plank(f, top, foot, 0.103, 0.175, WOOD);
        for p in [top, foot] {
            f.block(
                [p.x, (p.y + 1.) * 0.5, p.z],
                [0.086, p.y + 1., 0.088],
                0xa87243,
            );
        }
        for y in [0.587, 1.] {
            plank(
                f,
                top + Vec3::Y * y,
                foot + Vec3::Y * y,
                0.079,
                0.072,
                0xc98a4e,
            );
        }
    }
    b
}

pub(super) fn cooler() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    f.block(AIR.to_array(), [0.512, 0.64, 0.813], WHITE);
    f.block(
        (AIR - Vec3::X * 0.261).to_array(),
        [0.025, 0.523, 0.641],
        INK,
    );
    for i in -4..=4 {
        f.block(
            (AIR + vec3(-0.284, 0.054 * i as f32, 0.)).to_array(),
            [0.033, 0.022, 0.681],
            TIN,
        );
        f.block(
            (AIR + vec3(-0.08, 0.054 * i as f32, 0.412)).to_array(),
            [0.291, 0.028, 0.021],
            STEEL,
        );
    }
    f.block(
        (AIR + vec3(0.149, 0.147, 0.413)).to_array(),
        [0.108, 0.143, 0.012],
        0xb54021,
    );
    b
}
