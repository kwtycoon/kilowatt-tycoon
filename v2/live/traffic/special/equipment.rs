//! Permanent, vehicle-specific hardware. Added to the existing batches
//! before the cab is cut, so each handle and sign follows its own panel.
use super::{cab::*, *};

fn coupling(k: &mut Kit, p: Vec3, finish: Finish, radius: f32) {
    let axis = Vec3::NEG_X;
    k.lathe(
        GRAPHITE,
        p,
        axis,
        &[
            (-0.03, radius * 1.22),
            (0.034, radius * 1.21),
            (0.044, radius * 1.16),
            (0.048, radius),
        ],
        20,
        true,
    );
    k.lathe(
        STEEL,
        p,
        axis,
        &[
            (0.043, radius),
            (0.062, radius),
            (0.069, radius * 0.88),
            (0.098, radius * 0.88),
            (0.106, radius * 1.022),
            (0.114, radius),
        ],
        20,
        true,
    );
    k.tube(finish, p + axis * 0.079, p + axis * 0.093, radius * 0.926);
    k.lathe(
        (1, 0xb88852),
        p,
        axis,
        &[
            (0.114, radius * 0.97),
            (0.127, radius * 0.892),
            (0.132, radius * 0.74),
        ],
        12,
        true,
    );
    let cap = p + axis * 0.134;
    k.tube(INK, cap - axis * 0.004, cap + axis * 0.005, radius * 0.72);
    k.block(
        STEEL,
        cap + axis * 0.005,
        vec3(0.011, radius * 1.17, radius * 0.232),
    );
    for side in SIDES {
        k.block(
            SATIN,
            p + axis * 0.087 + Vec3::Z * side * radius,
            vec3(0.039, radius * 0.344, radius * 0.417),
        );
    }
}

fn gauge(k: &mut Kit, p: Vec3, angle: f32) {
    let out = Vec3::NEG_X;
    k.lathe(SEAL, p, out, &[(-0.017, 0.093), (0.019, 0.089)], 24, true);
    k.lathe(
        STEEL,
        p,
        out,
        &[
            (0.016, 0.086),
            (0.036, 0.085),
            (0.042, 0.079),
            (0.042, 0.069),
            (0.037, 0.066),
        ],
        24,
        false,
    );
    k.tube((0, 0xe5e1cf), p + out * 0.021, p + out * 0.036, 0.07);
    for i in -4..=4 {
        let (s, c) = (i as f32 * 0.555).sin_cos();
        let d = vec3(0., c, s);
        k.beam(
            if i > 2 { RED } else { INK },
            p + out * 0.037 + d * 0.052,
            p + out * 0.037 + d * 0.064,
            0.006,
            0.004,
        );
    }
    let (s, c) = angle.sin_cos();
    let d = vec3(0., c, s);
    k.beam(
        RED,
        p + out * 0.038 - d * 0.011,
        p + out * 0.038 + d * 0.056,
        0.009,
        0.005,
    );
    k.tube(SEAL, p + out * 0.036, p + out * 0.041, 0.009);
}

/// Left-side pump control cabinet in place of one roller shutter.
pub(super) fn pump(k: &mut Kit) {
    k.side(
        (1, 0x444c50),
        vec3(-1.119, 1.54, 1.745),
        vec3(0.024, 1.082, 1.279),
        0.027,
    );
    for y in [1.038, 1.465, 1.771, 2.043] {
        k.block(STEEL, vec3(-1.137, y, 1.745), vec3(0.018, 0.018, 1.233));
    }
    for (i, angle) in [-1.697, 0.256, -0.924].into_iter().enumerate() {
        gauge(k, vec3(-1.131, 1.907, 1.262 + 0.224 * i as f32), angle);
    }
    k.side(
        INK,
        vec3(-1.151, 1.912, 2.084),
        vec3(0.05, 0.209, 0.433),
        0.038,
    );
    k.graphic(
        vec3(-1.178, 1.928, 2.084),
        Vec3::NEG_X,
        vec2(0.298, 0.094),
        [1280, 672, 256, 96],
    );
    for i in 0..4 {
        let y = 1.849;
        let z = 1.959 + 0.083 * i as f32;
        k.tube(
            if i == 0 { AMBER } else { SATIN },
            vec3(-1.175, y, z),
            vec3(-1.188, y, z),
            0.016,
        );
    }
    for (i, band) in [RED, GOLD, (3, 0x34749b), (3, 0x468563)]
        .into_iter()
        .enumerate()
    {
        let z = 1.258 + 0.295 * i as f32;
        coupling(k, vec3(-1.137, 1.608, z), band, 0.071);
        k.block(band, vec3(-1.148, 1.728, z), vec3(0.014, 0.021, 0.141));
    }
    for z in [1.364, 1.721] {
        coupling(k, vec3(-1.137, 1.251, z), SATIN, 0.128);
    }
    let hand = vec3(-1.235, 1.25, 2.107);
    k.tube(STEEL, hand + Vec3::X * 0.124, hand - Vec3::X * 0.031, 0.043);
    k.hoop(RED, hand, Vec3::X, 0.158, 0.019);
    for j in 0..4 {
        let (s, c) = (PI * 0.5 * j as f32).sin_cos();
        k.tube(RED, hand, hand + vec3(0., s, c) * 0.153, 0.013);
    }
}

pub(super) fn fire(k: &mut Kit, rear: f32) {
    for s in SIDES {
        // Full-width, non-slip deck with ridged nosing and recessed lockers.
        k.side(
            SEAL,
            vec3(s * 1.051, 0.652, 1.836),
            vec3(0.134, 0.375, 1.716),
            0.052,
        );
        k.side(
            GRAPHITE,
            vec3(s * 1.104, 0.656, 1.838),
            vec3(0.052, 0.304, 1.621),
            0.036,
        );
        k.side(
            STEEL,
            vec3(s * 1.137, 0.442, 1.847),
            vec3(0.308, 0.059, 1.708),
            0.023,
        );
        k.side(
            SATIN,
            vec3(s * 1.095, 0.861, 1.837),
            vec3(0.132, 0.056, 1.707),
            0.024,
        );
        for j in 0..19 {
            k.block(
                (1, 0xb1b2af),
                vec3(s * 1.211, 0.473, 1.067 + j as f32 * 0.086),
                vec3(0.126, 0.007, 0.031),
            );
        }
        for z in [1.443, 2.237] {
            k.side(
                (1, 0x6d7780),
                vec3(s * 1.134, 0.651, z),
                vec3(0.024, 0.243, 0.752),
                0.025,
            );
            k.side(
                SEAL,
                vec3(s * 1.153, 0.665, z),
                vec3(0.022, 0.088, 0.167),
                0.019,
            );
            k.tube(
                STEEL,
                vec3(s * 1.167, 0.691, z - 0.065),
                vec3(s * 1.167, 0.691, z + 0.065),
                0.012,
            );
        }
        for z in [1.013, 2.486, 3.974, 5.45] {
            let p = vec3(s * 1.144, 1.44, z);
            k.line(
                STEEL,
                &[
                    p + vec3(-0.077 * s, -0.393, 0.),
                    p + vec3(0., -0.369, 0.),
                    p + vec3(0., 0.421, 0.),
                    p + vec3(-0.077 * s, 0.444, 0.),
                ],
                0.017,
            );
        }
        // The hose bed is capped with metal couplings and retained with
        // cross straps. Both ends of every line are visible from above.
        for j in 0..3 {
            let p = vec3(s * (0.589 + 0.142 * j as f32), 2.506, 0.);
            for (z, dir) in [(1.181, -1.), (5.354, 1.)] {
                let axis = Vec3::Z * dir;
                let root = p + Vec3::Z * z;
                k.lathe(
                    STEEL,
                    root,
                    axis,
                    &[
                        (-0.057, 0.068),
                        (-0.036, 0.072),
                        (0.021, 0.072),
                        (0.027, 0.063),
                        (0.031, 0.062),
                        (0.031, 0.052),
                        (0.013, 0.05),
                    ],
                    16,
                    false,
                );
                k.tube(SEAL, root + axis * 0.004, root + axis * 0.012, 0.062);
            }
        }
        for z in [1.09, 5.457] {
            k.block(
                GRAPHITE,
                vec3(s * 0.451, 2.623, z),
                vec3(0.11, 0.126, 0.042),
            );
        }
        for y in [0.839, 1.02, 2.108] {
            k.face(
                STEEL,
                vec3(s * 0.911, y, rear + 0.032),
                vec3(0.258, 0.052, 0.035),
                0.012,
            );
        }
    }
    k.face(
        LIVERY,
        vec3(0., 1.482, rear - 0.055),
        vec3(1.183, 1.647, 0.126),
        0.067,
    );
    k.face(
        INK,
        vec3(0., 2.144, rear + 0.008),
        vec3(0.996, 0.145, 0.046),
        0.037,
    );
    k.graphic(
        vec3(0., 2.145, rear + 0.033),
        Vec3::Z,
        vec2(0.502, 0.114),
        [1024, 544, 512, 128],
    );
    for x in [0.718, 1.033] {
        k.tube(
            STEEL,
            vec3(x, 0.727, rear + 0.056),
            vec3(x, 2.362, rear + 0.056),
            0.024,
        );
    }
    for j in 0..5 {
        let y = 0.83 + j as f32 * 0.307;
        k.tube(
            STEEL,
            vec3(0.724, y, rear + 0.057),
            vec3(1.031, y, rear + 0.057),
            0.022,
        );
    }
}

/// Day-cab fairing, service hatches and the removable battery cassette.
pub(super) fn tractor_unit(k: &mut Kit) {
    for s in SIDES {
        k.side(
            SEAL,
            vec3(1.061 * s, 2.262, 0.155),
            vec3(0.031, 0.376, 0.314),
            0.061,
        );
        k.side(
            (1, 0x192c39),
            vec3(1.077 * s, 2.264, 0.155),
            vec3(0.018, 0.322, 0.265),
            0.055,
        );
        k.line(
            SATIN,
            &[vec3(1.078 * s, 1.563, 0.04), vec3(1.078 * s, 1.563, 0.425)],
            0.009,
        );
        k.graphic(
            vec3(1.088 * s, 1.933, 0.169),
            Vec3::X * s,
            vec2(0.26, 0.131),
            [1024, 768, 512, 256],
        );
        for z in [0.036, 0.431] {
            for y in [1.502, 2.505] {
                let p = vec3(1.06 * s, y, z);
                k.tube(GRAPHITE, p, p + Vec3::X * s * 0.016, 0.014);
            }
        }
        for z in [0.46, 1.017] {
            k.side(
                INK,
                vec3(1.093 * s, 0.833, z),
                vec3(0.022, 0.049, 0.117),
                0.018,
            );
            k.side(
                STEEL,
                vec3(1.107 * s, 0.838, z),
                vec3(0.011, 0.02, 0.091),
                0.008,
            );
            k.side(
                GRAPHITE,
                vec3(1.098 * s, 0.502, z),
                vec3(0.018, 0.032, 0.089),
                0.008,
            );
        }
        k.side(
            SEAL,
            vec3(1.094 * s, 0.646, 0.739),
            vec3(0.016, 0.212, 0.611),
            0.034,
        );
        k.side(
            (3, 0xf9a32c),
            vec3(1.061 * s, 0.436, 0.734),
            vec3(0.02, 0.021, 0.549),
            0.009,
        );
        // A wind deflector hugs the sleeper casting at the rear of the cab.
        k.line(
            SATIN,
            &[
                vec3(1.039 * s, 1.138, 0.49),
                vec3(1.039 * s, 2.506, 0.484),
                vec3(0.94 * s, 2.766, 0.457),
                vec3(0.93 * s, 3.094, 0.431),
            ],
            0.012,
        );
        k.side(
            GRAPHITE,
            vec3(1.082 * s, 1.827, 0.369),
            vec3(0.013, 0.45, 0.012),
            0.005,
        );
        // Stamped rib below the cab latch. All door-mounted details are cut
        // together with the paint, leaving the stairwell clear.
        k.side(
            (3, 0xe6a027),
            vec3(1.097 * s, 1.012, -0.799),
            vec3(0.012, 0.018, 1.218),
            0.009,
        );
        k.side(
            (3, 0xf6f3e4),
            vec3(1.097 * s, 1.038, -0.799),
            vec3(0.012, 0.009, 1.218),
            0.004,
        );
    }
    k.panel(
        GRAPHITE,
        vec3(0., 3.255, 0.125),
        vec3(0.732, 0.024, 0.541),
        0.064,
    );
    k.panel(
        LIVERY,
        vec3(0., 3.27, 0.125),
        vec3(0.693, 0.024, 0.506),
        0.058,
    );
    for j in 0..4 {
        k.block(
            (1, 0x213546),
            vec3(0., 3.283, 0.069 + j as f32 * 0.051),
            vec3(0.492, 0.009, 0.026),
        );
    }
}

pub(super) fn cargo_box(k: &mut Kit, rear: f32) {
    // The cab end houses a compact refrigeration unit above the kingpin's
    // swept volume. Rounded corners clear the sleeper through a 35° turn.
    k.face(
        GRAPHITE,
        vec3(0., 2.706, 1.241),
        vec3(1.228, 0.951, 0.144),
        0.109,
    );
    k.face(
        IVORY,
        vec3(0., 2.741, 1.149),
        vec3(1.146, 0.902, 0.271),
        0.146,
    );
    k.face(INK, vec3(0., 2.762, 1.02), vec3(0.944, 0.434, 0.052), 0.041);
    for i in 0..7 {
        k.face(
            GRAPHITE,
            vec3(0., 2.602 + i as f32 * 0.053, 0.987),
            vec3(0.872, 0.023, 0.024),
            0.009,
        );
    }
    k.graphic(
        vec3(0., 2.407, 1.011),
        Vec3::NEG_Z,
        vec2(0.471, 0.139),
        [512, 640, 512, 128],
    );
    // Shallow seams and ribs rolled into the roof catch the low sun.
    for i in 0..12 {
        let z = 1.534 + i as f32 * 0.48;
        k.panel(
            (1, 0xc4c8c5),
            vec3(0., 3.444, z),
            vec3(2.045, 0.014, 0.038),
            0.006,
        );
    }
    for s in SIDES {
        for z in [TRAILER_FRONT + 0.087, rear - 0.087] {
            k.side(
                STEEL,
                vec3(1.096 * s, 2.212, z),
                vec3(0.041, 2.274, 0.061),
                0.017,
            );
            for i in 0..10 {
                let p = vec3(1.116 * s, 1.215 + i as f32 * 0.226, z);
                k.tube(GRAPHITE, p, p + Vec3::X * s * 0.007, 0.012);
            }
        }
        for i in 0..6 {
            let z = 1.923 + i as f32 * 0.907;
            k.side(
                GRAPHITE,
                vec3(1.102 * s, 1.217, z),
                vec3(0.021, 0.085, 0.149),
                0.014,
            );
            k.side(
                SATIN,
                vec3(1.117 * s, 1.219, z),
                vec3(0.022, 0.044, 0.098),
                0.012,
            );
        }
        k.graphic(
            vec3(s * 1.104, 1.817, 1.683),
            Vec3::X * s,
            vec2(0.463, 0.182),
            [1536, 768, 512, 256],
        );
        k.graphic(
            vec3(s * 1.104, 3.131, 6.444),
            Vec3::X * s,
            vec2(0.883, 0.182),
            [1536, 544, 512, 128],
        );
        for x in [0.224, 0.814] {
            // Four lock rods, cam keepers and handles recessed below them.
            for y in [1.198, 1.753, 2.636, 3.204] {
                k.face(
                    GRAPHITE,
                    vec3(x * s, y, rear + 0.059),
                    vec3(0.094, 0.075, 0.051),
                    0.013,
                );
            }
            let x0 = x * s;
            let x1 = x0 + if x < 0.5 { 0.283 * s } else { -0.247 * s };
            let y = if x < 0.5 { 1.546 } else { 1.403 };
            k.tube(
                STEEL,
                vec3(x0, y, rear + 0.063),
                vec3(x1, y, rear + 0.063),
                0.021,
            );
            k.face(
                GRAPHITE,
                vec3(x1, y, rear + 0.056),
                vec3(0.086, 0.096, 0.046),
                0.012,
            );
        }
        for y in [1.231, 1.879, 2.615, 3.166] {
            let p = vec3(0.959 * s, y, rear + 0.039);
            k.face(SATIN, p, vec3(0.207, 0.082, 0.023), 0.016);
            k.tube(
                GRAPHITE,
                p + vec3(0.092 * s, -0.045, 0.),
                p + vec3(0.092 * s, 0.045, 0.),
                0.029,
            );
        }
        k.graphic(
            vec3(s * 0.524, 2.975, rear + 0.045),
            Vec3::Z,
            vec2(0.457, 0.143),
            [0, 0, 1024, 240],
        );
        k.graphic(
            vec3(s * 0.524, 2.004, rear + 0.045),
            Vec3::Z,
            vec2(0.421, 0.126),
            [1536, 544, 512, 128],
        );
    }
}
