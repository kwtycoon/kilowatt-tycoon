//! Shop-floor props. The socket starts at the nut. The probe starts at
//! the cell indicator. These origins are also the actors' contact targets.
use super::*;

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(super) fn impact() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    for (a, z, r, tint) in [
        (0., 0.082, 0.043, STEEL),
        (0.056, 0.066, 0.046, TIN),
        (0.082, 0.145, 0.024, TIN),
        (0.143, 0.217, 0.055, IRON),
        (0.164, 0.182, 0.061, YELLOW),
        (0.213, 0.241, 0.062, TIN),
        (0.241, 0.369, 0.073, RED),
        (0.366, 0.413, 0.068, RUBBER),
        (0.413, 0.42, 0.054, TIN),
    ] {
        f.rod(vec3(0., 0., a), vec3(0., 0., z), r, tint);
    }
    for i in 0..5 {
        f.rod(
            vec3(0., 0., 0.336 + i as f32 * 0.006),
            vec3(0., 0., 0.339 + i as f32 * 0.006),
            0.074,
            RUBBER,
        );
    }
    f.rod(
        vec3(0., -0.05, 0.318),
        vec3(0., -0.207, 0.361),
        0.026,
        RUBBER,
    );
    f.block([0., -0.203, 0.351], [0.091, 0.028, 0.125], RED);
    f.block([0., -0.235, 0.35], [0.091, 0.037, 0.13], STEEL);
    f.block([0., -0.09, 0.299], [0.027, 0.044, 0.012], TIN);
    f.rod(
        vec3(0., 0.005, 0.194),
        vec3(0.072, 0.005, 0.194),
        0.021,
        IRON,
    );
    f.rod(
        vec3(0.061, 0.004, 0.194),
        vec3(0.177, 0.004, 0.194),
        0.024,
        RUBBER,
    );
    f.rod(vec3(0., 0.038, 0.321), vec3(0., 0.091, 0.321), 0.009, TIN);
    b.lights
        .block([-0.023, -0.039, 0.202], [0.013, 0.012, 0.007], IVORY);
    b
}

pub(super) fn tester() -> Block {
    let mut b = Block::default();
    for (a, c, r, tint) in [
        (0., 0.052, 0.005, TIN),
        (0.042, 0.191, 0.016, RED),
        (0.068, 0.078, 0.026, RUBBER),
        (0.164, 0.209, 0.018, RUBBER),
    ] {
        b.fixtures.post(0., 0., a, c, r, tint);
    }
    b
}

pub(super) fn cord() -> Block {
    let mut b = Block::default();
    b.fixtures.post(0., 0., 0., 1., 0.005, STEEL);
    b.fixtures.post(0., 0., 0.015, 0.032, 0.016, AMBER);
    b
}

pub(super) fn defenders(fitter: bool) -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    let y = if fitter { 0.103 } else { 0.094 };
    for s in SIDES {
        let ear = vec3(s * 0.091, y, 0.037);
        f.rod(
            ear - Vec3::X * s * 0.016,
            ear + Vec3::X * s * 0.015,
            0.053,
            RUBBER,
        );
        f.rod(
            ear + Vec3::X * s * 0.012,
            ear + Vec3::X * s * 0.035,
            0.047,
            if fitter { 0x147882 } else { YELLOW },
        );
        f.rod(
            ear + Vec3::X * s * 0.035,
            ear + Vec3::X * s * 0.039,
            0.026,
            RUBBER,
        );
        for z in [-0.024, 0.024] {
            let lug = ear + vec3(0.033 * s, 0.018, z);
            f.rod(lug, lug + vec3(-0.015 * s, 0.091, -0.004), 0.006, IRON);
        }
    }
    if fitter {
        let p = |a: f32| vec3(a.cos() * 0.115, y + 0.089 + 0.083 * a.sin(), 0.031);
        for j in 0..14 {
            f.rod(
                p(PI * j as f32 / 14.),
                p(PI * (j + 1) as f32 / 14.),
                0.009,
                RUBBER,
            );
        }
    }
    b
}

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(super) fn bench(b: &mut Block) {
    let at = |x, y, z| (BENCH + vec3(x, y, z)).to_array();
    let f = &mut b.fixtures;
    f.block(at(0., 0.926, 0.), [0.956, 0.062, 2.04], TIN);
    for s in SIDES {
        for j in SIDES {
            f.block(at(s * 0.402, 0.471, j * 0.938), [0.063, 0.947, 0.063], TEAL);
        }
    }
    f.block(at(0., 0.21, 0.), [0.921, 0.041, 1.921], TEAL);
    f.block(at(0., 0.958, 0.), [0.923, 0.011, 2.02], 0x384e4c);
    for i in 0..3 {
        f.block(
            at(0.033, 0.351, -0.644 + i as f32 * 0.613),
            [0.765, 0.261, 0.544],
            if i == 1 { 0x357395 } else { 0x245670 },
        );
    }
    // Slide-out power cassette, inlet grille, six service points and the
    // insulated caps waiting in a tray next to it.
    f.block(at(0., 1.042, 0.), [0.591, 0.151, 0.773], 0xa29f8f);
    for i in 0..22 {
        f.block(
            at(-0.299, 1.04, 0.296 - i as f32 * 0.0275),
            [0.016, 0.094, 0.015],
            INK,
        );
    }
    for i in 0..6 {
        let z = (i as f32 - 2.5) * 0.076;
        f.block(at(0.06, 1.14, z), [0.414, 0.042, 0.059], 0x233b46);
        let p = BENCH + vec3(-0.215, 0., z);
        f.post(
            p.x,
            p.z,
            DECK + 1.108,
            DECK + 1.165,
            0.022,
            if i % 2 == 0 { AMBER } else { RED },
        );
        f.block(at(-0.147, 1.161, z), [0.034, 0.01, 0.051], 0x163228);
        for j in 0..7 {
            f.block(
                at(-0.086 + 0.05 * j as f32, 1.169, z),
                [0.022, 0.025, 0.053],
                TIN,
            );
        }
    }
    f.block(at(-0.055, 0.996, 0.724), [0.63, 0.073, 0.363], AMBER);
    f.block(at(-0.055, 1.031, 0.724), [0.573, 0.028, 0.318], RUBBER);
    for i in 0..7 {
        let p = BENCH + vec3(i as f32 * 0.073 - 0.285, 0., 0.695);
        f.post(
            p.x,
            p.z,
            p.y + 1.044,
            p.y + 1.091,
            0.027,
            if i % 2 == 0 { AMBER } else { RED },
        );
    }
    // Oscilloscope with bezel, function buttons and two asynchronous traces.
    f.block(at(0.14, 1.519, -0.689), [0.078, 0.427, 0.574], INK);
    f.block(at(0.141, 1.183, -0.69), [0.065, 0.443, 0.085], IRON);
    f.block(at(0.097, 1.53, -0.709), [0.013, 0.348, 0.464], 0x152638);
    for i in 0..6 {
        f.block(
            at(0.089, 1.39 + i as f32 * 0.053, -0.448),
            [0.019, 0.024, 0.031],
            if i % 3 == 0 { AMBER } else { TIN },
        );
    }
    for s in SIDES {
        let wave = |i: f32| {
            BENCH
                + vec3(
                    0.086,
                    1.533 + 0.069 * s + 0.034 * (i * 0.436 + 1.42 * s).sin(),
                    -0.906 + 0.013 * i,
                )
        };
        for i in 0..30 {
            b.windows.rod(
                wave(i as f32),
                wave((i + 1) as f32),
                0.004,
                if s < 0. { 0x88ffe4 } else { 0xfcda73 },
            );
        }
    }
}

pub(super) fn trolley(b: &mut Block, at: Vec3) {
    let p = |x, y, z| (at + vec3(x, y, z)).to_array();
    let f = &mut b.fixtures;
    f.block(p(0., 0.549, 0.), [0.916, 0.768, 0.561], RED);
    f.block(p(0., 0.949, 0.), [0.956, 0.045, 0.592], RUBBER);
    for x in [-0.353, 0.353] {
        for z in [-0.212, 0.212] {
            f.rod(
                at + vec3(x - 0.031, 0.086, z),
                at + vec3(x + 0.031, 0.086, z),
                0.086,
                RUBBER,
            );
        }
    }
    f.block(p(0., 1.021, 0.158), [0.854, 0.093, 0.129], INK);
    for i in 0..6 {
        let z = if i == 3 { 0.154 } else { 0. };
        let y = 0.859 - i as f32 * 0.115;
        f.block(p(0., y, z + 0.211), [0.843, 0.106, 0.15], 0xb72c22);
        f.block(p(0., y + 0.034, z + 0.294), [0.812, 0.022, 0.02], TIN);
        let pt = at + vec3(-0.343 + i as f32 * 0.103, 0., 0.161);
        f.post(
            pt.x,
            pt.z,
            pt.y + 1.068,
            pt.y + 1.129,
            0.023 + i as f32 * 0.003,
            TIN,
        );
        f.post(
            pt.x,
            pt.z,
            pt.y + 1.128,
            pt.y + 1.132,
            0.016 + i as f32 * 0.002,
            RUBBER,
        );
    }
    for s in SIDES {
        f.block(
            p(0.277 * s, 1.061, -0.081),
            [0.064, 0.171, 0.065],
            if s < 0. { AMBER } else { TEAL },
        );
        f.block(p(0.277 * s, 1.168, -0.081), [0.038, 0.046, 0.049], RUBBER);
    }
}
