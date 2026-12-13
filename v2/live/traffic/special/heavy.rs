//! Coachbuilt bodies. Common running gear, distinct cabs and superstructures.
use super::{cab::*, *};

pub(super) fn truck(k: &mut Kit, kind: VehicleType) {
    let rear = if kind == Semi {
        TRACTOR_END
    } else {
        bounds(kind).1 - 0.086
    };
    let screen = wipers::Screen::new(kind);
    let (color, cab) = match kind {
        Bus => (LIVERY, rear),
        Semi => (LIVERY, 0.593),
        Firetruck => (LIVERY, 0.934),
        _ => unreachable!(),
    };
    let floor = super::super::driver_seat(kind).unwrap().foot[0].y;
    k.panel(
        INK,
        vec3(0., (0.347 + floor) * 0.5, (rear - 1.707) * 0.5),
        vec3(1.637, floor - 0.347, rear + 1.707),
        0.169,
    );
    for s in SIDES {
        k.beam(
            GRAPHITE,
            vec3(0.721 * s, 0.39, -1.698),
            vec3(0.721 * s, 0.39, rear - 0.08),
            0.161,
            0.159,
        );
    }
    let brow = screen.lower.x - 0.18;
    k.cab_shell(
        color,
        &[
            (0.434, 1.778, -1.761, cab - 0.063, 0.172),
            (0.557, 1.827, -1.838, cab - 0.014, 0.168),
            (0.854, 1.834, -1.854, cab - 0.011, 0.169),
            (0.912, 2.112, -1.867, cab - 0.007, 0.165),
            (0.977, 2.139, -1.864, cab, 0.169),
            (brow - 0.116, 2.147, -1.863, cab, 0.199),
            (brow - 0.021, 2.121, -1.859, cab - 0.009, 0.211),
            (brow, 2.093, -1.831, cab - 0.026, 0.227),
        ],
    );
    let wind = screen.upper.x;
    let ztop = screen.upper.y;
    let h = wind + 0.212;
    k.cab_shell(
        GLASS,
        &[
            (brow - 0.015, 2.106, -1.854, cab - 0.018, 0.216),
            (screen.lower.x, 2.101, screen.lower.y, cab - 0.022, 0.227),
            (wind, 2.001, ztop, cab - 0.027, 0.168),
        ],
    );
    let roof = if kind == Bus { IVORY } else { color };
    k.body(
        SEAL,
        &[
            (wind - 0.032, 2.071, ztop - 0.031, cab - 0.022, 0.169),
            (wind + 0.028, 2.08, ztop - 0.063, cab - 0.008, 0.176),
        ],
    );
    k.body(
        roof,
        &[
            (wind, 2.094, ztop - 0.072, cab, 0.172),
            (wind + 0.081, 2.112, ztop - 0.081, cab, 0.181),
            (h - 0.052, 2.048, ztop - 0.003, cab - 0.064, 0.199),
            (h, 1.878, ztop + 0.086, cab - 0.134, 0.241),
        ],
    );
    k.panel(
        VINYL,
        vec3(0., brow + 0.015, -1.558),
        vec3(1.918, 0.154, 0.499),
        0.139,
    );
    k.driver(kind, 0.52);
    k.face(
        INK,
        vec3(-0.47, brow + 0.091, -1.396),
        vec3(0.502, 0.202, 0.123),
        0.063,
    );
    k.face(
        GRAPHITE,
        vec3(0.083, brow + 0.134, -1.336),
        vec3(0.261, 0.176, 0.061),
        0.021,
    );
    k.face(
        GLASS,
        vec3(0.083, brow + 0.134, -1.298),
        vec3(0.234, 0.15, 0.014),
        0.017,
    );
    k.graphic(
        vec3(-0.47, brow + 0.093, -1.332),
        Vec3::Z,
        vec2(0.437, 0.138),
        [1024, 384, 512, 160],
    );
    k.graphic(
        vec3(0.083, brow + 0.134, -1.289),
        Vec3::Z,
        vec2(0.221, 0.139),
        [1536, 384, 512, 160],
    );
    // A row of slotted dash vents and an inset rail below the windshield.
    for x in [-0.659, -0.21, 0.234, 0.676] {
        k.panel(
            SEAL,
            vec3(x, brow + 0.093, -1.672),
            vec3(0.263, 0.011, 0.047),
            0.015,
        );
        for z in [-1.681, -1.664] {
            k.block(GRAPHITE, vec3(x, brow + 0.1, z), vec3(0.23, 0.006, 0.005));
        }
    }
    // Top sun strip follows the windshield rake. Keep the lower corners
    // clear for the operator's sight line.
    if kind != Bus {
        k.face(
            (0, 0x131d24),
            vec3(0., wind - 0.044, ztop - 0.013),
            vec3(1.806, 0.143, 0.04),
            0.048,
        );
        k.panel(
            color,
            vec3(0., wind + 0.019, ztop - 0.037),
            vec3(1.917, 0.062, 0.169),
            0.072,
        );
        for x in [-0.608, -0.306, 0., 0.306, 0.608] {
            k.face(
                AMBER,
                vec3(x, wind + 0.021, ztop - 0.119),
                vec3(0.119, 0.036, 0.021),
                0.016,
            );
        }
    }
    for s in SIDES {
        if kind != Bus && s > 0. {
            k.seat(vec3(0.491 * s, brow - 0.254, -0.658), 0.52);
            k.panel(
                GRAPHITE,
                vec3(0.491, 0.911, -0.658),
                vec3(0.361, 0.372, 0.359),
                0.034,
            );
        }
        screen.boss(k, s);
        k.beam(
            SEAL,
            vec3(0.978 * s, brow, -1.733),
            vec3(0.916 * s, wind, ztop + 0.073),
            0.096,
            0.141,
        );
        k.beam(
            color,
            vec3(0.975 * s, brow, -1.783),
            vec3(0.934 * s, wind + 0.014, ztop + 0.018),
            0.084,
            0.079,
        );
        k.line(
            SEAL,
            &[
                vec3(1.049 * s, brow, -1.589),
                vec3(1.004 * s, wind - 0.078, ztop + 0.19),
                vec3(1.007 * s, wind - 0.074, cab - 0.209),
            ],
            0.023,
        );
        // Separate front quarter and wheel house permit the steer tyres to turn.
        let a = &axles(kind)[0];
        k.wing(color, s * 1.079, a.radius, a.z, 0.971);
        let edge = a.z - a.radius - 0.027;
        k.side(
            color,
            vec3(s * 0.949, 0.718, (-1.735 + edge) * 0.5),
            vec3(0.221, 0.521, edge + 1.735),
            0.059,
        );
        if kind != Bus {
            k.side(
                color,
                vec3(s * 0.992, 0.704, (-0.484 + cab - 0.041) * 0.5),
                vec3(0.124, 0.517, cab + 0.443),
                0.041,
            );
        }
        // Dual mirror mounts, cast shell, reflective upper and wide-angle glass.
        let mirror = vec3(1.237 * s, wind - 0.562, -1.833);
        for height in [-0.223, 0.211] {
            let anchor = mirror + Vec3::Y * height;
            k.line(
                INK,
                &[
                    anchor,
                    anchor + vec3(-0.066 * s, 0.036, 0.062),
                    anchor + vec3(-0.307 * s, 0.036, 0.212),
                ],
                0.024,
            );
        }
        k.panel(INK, mirror, vec3(0.212, 0.533, 0.147), 0.066);
        for (offset, tall) in [(0.073, 0.299), (-0.163, 0.129)] {
            k.face(
                SATIN,
                mirror + vec3(0., offset, 0.068),
                vec3(0.179, tall, 0.033),
                0.033,
            );
        }
        k.face(
            signal(s),
            mirror - Vec3::Z * 0.075,
            vec3(0.144, 0.027, 0.019),
            0.012,
        );
        k.lamp(vec3(0.789 * s, 0.764, -1.824), s);
        // Set the auxiliary optics just proud of the curved bumper skin.
        k.face(
            SEAL,
            vec3(0.801 * s, 0.442, -1.915),
            vec3(0.287, 0.116, 0.053),
            0.047,
        );
        k.face(
            SATIN,
            vec3(0.806 * s, 0.441, -1.944),
            vec3(0.202, 0.061, 0.014),
            0.027,
        );
        k.face(
            HEAD,
            vec3(0.806 * s, 0.443, -1.954),
            vec3(0.171, 0.032, 0.012),
            0.015,
        );
        k.face(
            INK,
            vec3(0.406 * s, 0.439, -1.922),
            vec3(0.334, 0.109, 0.024),
            0.039,
        );
        for y in [0.422, 0.459] {
            k.face(
                GRAPHITE,
                vec3(0.406 * s, y, -1.936),
                vec3(0.294, 0.014, 0.012),
                0.005,
            );
        }
        k.tube(
            STEEL,
            vec3(0.613 * s, 0.443, -1.917),
            vec3(0.613 * s, 0.443, -1.932),
            0.016,
        );
        k.tube(
            STEEL,
            vec3(0.861 * s, wind + 0.052, ztop + 0.069),
            vec3(0.861 * s, wind + 0.052, ztop - 0.089),
            0.034,
        );
        k.tube(
            AMBER,
            vec3(0.861 * s, wind + 0.052, ztop - 0.086),
            vec3(0.861 * s, wind + 0.052, ztop - 0.102),
            0.026,
        );
        if kind != Bus {
            k.line(
                SATIN,
                &[
                    vec3(1.081 * s, brow + 0.005, -1.529),
                    vec3(1.079 * s, brow + 0.015, -0.469),
                    vec3(1.077 * s, brow + 0.084, -0.257),
                ],
                0.014,
            );
            k.line(
                SEAL,
                &[
                    vec3(1.084 * s, 1.25, -0.136),
                    vec3(1.074 * s, brow + 0.142, -0.139),
                    vec3(1.028 * s, wind - 0.063, -0.124),
                ],
                0.026,
            );
            k.beam(
                color,
                vec3(1.031 * s, brow, cab - 0.214),
                vec3(0.989 * s, wind, cab - 0.194),
                0.114,
                0.171,
            );
            k.side(
                SEAL,
                vec3(1.068 * s, 1.19, -0.858),
                vec3(0.041, 0.492, 1.408),
                0.056,
            );
            k.side(
                color,
                vec3(1.079 * s, 1.194, -0.858),
                vec3(0.032, 0.466, 1.384),
                0.048,
            );
            k.handle(vec3(1.092 * s, 1.318, -0.291), s);
            k.side(
                GRAPHITE,
                vec3(1.012 * s, 0.657, -0.073),
                vec3(0.117, 0.562, 0.584),
                0.046,
            );
            // Cantilever the first tread out beyond the second so the
            // driver's boot clears the recessed top step on descent.
            for (y, edge) in [(0.461, 1.252), (0.7, 1.111)] {
                let depth = edge - 1.04;
                let x = s * (1.04 + depth * 0.5);
                k.side(
                    SEAL,
                    vec3(1.061 * s, y + 0.093, -0.073),
                    vec3(0.03, 0.171, 0.508),
                    0.038,
                );
                k.side(STEEL, vec3(x, y, -0.073), vec3(depth, 0.043, 0.537), 0.018);
                for n in 0..7 {
                    k.block(
                        GRAPHITE,
                        vec3(x, y + 0.019, -0.273 + 0.063 * n as f32),
                        vec3(depth - 0.022, 0.008, 0.033),
                    );
                }
            }
        }
    }
    k.arches(kind);
    let guard = if kind == Firetruck { STEEL } else { GRAPHITE };
    k.panel(
        guard,
        vec3(0., 0.449, -1.781),
        vec3(2.118, 0.249, 0.281),
        0.139,
    );
    k.panel(
        INK,
        vec3(0., 0.335, -1.81),
        vec3(2.012, 0.066, 0.243),
        0.111,
    );
    k.plate(vec3(0., 0.456, -1.927), kind);
    // Recessed radar panel above the grille and a swept two-piece bumper.
    // Ribbing and the thin metal edge meet the rubber return at each end.
    k.face(
        SEAL,
        vec3(0., 0.333, -1.931),
        vec3(1.714, 0.047, 0.027),
        0.017,
    );
    k.face(
        SATIN,
        vec3(0., 0.351, -1.941),
        vec3(1.662, 0.012, 0.014),
        0.006,
    );
    for s in SIDES {
        k.face(
            guard,
            vec3(0.997 * s, 0.456, -1.863),
            vec3(0.107, 0.244, 0.116),
            0.042,
        );
        k.face(
            SEAL,
            vec3(0.999 * s, 0.459, -1.923),
            vec3(0.065, 0.122, 0.013),
            0.018,
        );
        for y in [0.429, 0.488] {
            let p = vec3(0.999 * s, y, -1.926);
            k.tube(SATIN, p, p - Vec3::Z * 0.009, 0.016);
        }
        k.face(
            INK,
            vec3(0.605 * s, 0.554, -1.914),
            vec3(0.752, 0.031, 0.034),
            0.015,
        );
        k.face(
            STEEL,
            vec3(0.629 * s, 0.562, -1.933),
            vec3(0.687, 0.014, 0.013),
            0.005,
        );
        k.side(
            INK,
            vec3(1.068 * s, 0.586, -1.602),
            vec3(0.041, 0.096, 0.171),
            0.031,
        );
        k.side(
            AMBER,
            vec3(1.091 * s, 0.591, -1.602),
            vec3(0.012, 0.045, 0.115),
            0.014,
        );
    }
    if kind != Semi {
        tail(k, rear, kind);
    }
    if kind == Bus {
        bus(k, rear);
    } else {
        k.face(
            guard,
            vec3(0., 0.934, -1.854),
            vec3(1.184, 0.698, 0.107),
            0.114,
        );
        k.face(
            SEAL,
            vec3(0., 0.938, -1.896),
            vec3(1.118, 0.631, 0.053),
            0.096,
        );
        // Recess vertical grille supports behind the horizontal vanes.
        for i in -6..=6 {
            k.block(
                (1, 0x34383b),
                vec3(0.076 * i as f32, 0.939, -1.926),
                vec3(0.008, 0.539, 0.009),
            );
        }
        for j in 0..8 {
            k.face(
                guard,
                vec3(0., 0.692 + j as f32 * 0.073, -1.924),
                vec3(1.073, 0.027, 0.024),
                0.013,
            );
        }
        k.face(
            color,
            vec3(0., 1.042, -1.938),
            vec3(0.227, 0.091, 0.019),
            0.027,
        );
        k.face(
            STEEL,
            vec3(0., 1.041, -1.951),
            vec3(0.128, 0.031, 0.013),
            0.014,
        );
        if kind == Semi { semi(k) } else { fire(k, rear) }
    }
}

fn tail(k: &mut Kit, rear: f32, kind: VehicleType) {
    k.panel(
        GRAPHITE,
        vec3(0., 0.421, rear - 0.068),
        vec3(2.163, 0.142, 0.189),
        0.071,
    );
    k.plate(vec3(0., 0.458, rear + 0.031), kind);
    k.face(
        SEAL,
        vec3(0., 0.371, rear + 0.017),
        vec3(2.047, 0.058, 0.039),
        0.015,
    );
    for s in SIDES {
        // Stepped crash beam, end caps and two mounting pads tie the lamps
        // to the frame. The skirt is set aft of the rear mud flaps.
        k.face(
            STEEL,
            vec3(s * 0.628, 0.445, rear + 0.023),
            vec3(0.867, 0.102, 0.029),
            0.021,
        );
        for i in 0..4 {
            k.face(
                if i % 2 == 0 { RED } else { IVORY },
                vec3(s * (0.304 + 0.206 * i as f32), 0.448, rear + 0.039),
                vec3(0.203, 0.04, 0.009),
                0.004,
            );
        }
        for x in [0.23, 0.602, 1.024] {
            let p = vec3(s * x, 0.452, rear + 0.039);
            k.tube(INK, p, p + Vec3::Z * 0.009, 0.012);
        }
        k.face(
            SEAL,
            vec3(0.56 * s, 0.602, rear - 0.003),
            vec3(0.139, 0.159, 0.129),
            0.032,
        );
        k.face(
            SATIN,
            vec3(0.56 * s, 0.602, rear + 0.06),
            vec3(0.121, 0.129, 0.015),
            0.021,
        );
        for y in [0.574, 0.622] {
            k.face(
                REVERSE,
                vec3(0.56 * s, y, rear + 0.071),
                vec3(0.095, 0.04, 0.016),
                0.013,
            );
        }
        k.face(
            INK,
            vec3(0.839 * s, 0.591, rear + 0.004),
            vec3(0.391, 0.181, 0.111),
            0.029,
        );
        for (i, f) in [(0, BRAKE), (1, BRAKE), (2, signal(s))] {
            let p = vec3((0.711 + i as f32 * 0.119) * s, 0.6, rear + 0.053);
            k.lathe(
                SATIN,
                p,
                Vec3::Z,
                &[
                    (0., 0.055),
                    (0.009, 0.057),
                    (0.012, 0.054),
                    (0.012, 0.048),
                    (0.006, 0.046),
                ],
                20,
                false,
            );
            k.lathe(
                f,
                p,
                Vec3::Z,
                &[(0., 0.047), (0.013, 0.047), (0.017, 0.041), (0.019, 0.026)],
                20,
                true,
            );
            k.tube(
                (3, 0x941e17),
                p + Vec3::Z * 0.018,
                p + Vec3::Z * 0.02,
                0.013,
            );
        }
    }
}

fn bus(k: &mut Kit, rear: f32) {
    // Low-floor city bus. Glazing is separated by mullions, seats are
    // staggered around the centre exit, both doors are on the kerb side.
    k.panel(
        VINYL,
        vec3(0., 1.208, 3.454),
        vec3(1.991, 0.114, 3.953),
        0.081,
    );
    k.face(
        INK,
        vec3(0., 2.391, -1.746),
        vec3(1.531, 0.248, 0.099),
        0.041,
    );
    k.face(
        INK,
        vec3(0., 0.791, -1.847),
        vec3(1.024, 0.198, 0.066),
        0.079,
    );
    for i in 0..3 {
        k.face(
            STEEL,
            vec3(0., 0.749 + i as f32 * 0.063, -1.899),
            vec3(0.956, 0.019, 0.023),
            0.009,
        );
    }
    // Lower intake, centre emblem and paired corner marker pods.
    k.face(
        SEAL,
        vec3(0., 0.839, -1.871),
        vec3(1.076, 0.265, 0.042),
        0.091,
    );
    k.face(
        GRAPHITE,
        vec3(0., 1.074, -1.866),
        vec3(0.5, 0.116, 0.019),
        0.053,
    );
    k.face(
        IVORY,
        vec3(0., 1.074, -1.877),
        vec3(0.483, 0.104, 0.012),
        0.043,
    );
    k.graphic(
        vec3(0., 1.074, -1.887),
        Vec3::NEG_Z,
        vec2(0.39, 0.082),
        [512, 640, 512, 128],
    );
    for s in SIDES {
        k.face(
            INK,
            vec3(0.849 * s, 2.47, -1.773),
            vec3(0.128, 0.082, 0.044),
            0.033,
        );
        k.face(
            AMBER,
            vec3(0.849 * s, 2.47, -1.797),
            vec3(0.097, 0.042, 0.019),
            0.018,
        );
    }
    k.graphic(
        vec3(0., 2.391, -1.798),
        Vec3::NEG_Z,
        vec2(1.337, 0.219),
        [512, 256, 512, 128],
    );
    k.face(
        INK,
        vec3(0., 2.281, rear - 0.037),
        vec3(1.248, 0.281, 0.126),
        0.038,
    );
    k.graphic(
        vec3(0., 2.281, rear + 0.031),
        Vec3::Z,
        vec2(1.19, 0.211),
        [512, 256, 512, 128],
    );
    k.face(
        SEAL,
        vec3(0., 0.823, rear - 0.008),
        vec3(1.922, 0.197, 0.077),
        0.04,
    );
    k.face(
        LIVERY,
        vec3(0., 0.824, rear + 0.033),
        vec3(1.891, 0.177, 0.016),
        0.034,
    );
    k.graphic(
        vec3(0., 0.823, rear + 0.045),
        Vec3::Z,
        vec2(0.683, 0.141),
        [1024, 544, 512, 128],
    );
    k.face(
        INK,
        vec3(0., 1.747, rear - 0.044),
        vec3(1.814, 0.861, 0.094),
        0.066,
    );
    for j in 0..9 {
        k.face(
            GRAPHITE,
            vec3(0., 1.428 + 0.079 * j as f32, rear + 0.011),
            vec3(1.692, 0.031, 0.027),
            0.011,
        );
    }
    k.graphic(
        vec3(0., 1.13, rear + 0.009),
        Vec3::Z,
        vec2(0.549, 0.168),
        [512, 391, 512, 120],
    );
    for s in SIDES {
        let a = &axles(Bus)[1];
        k.wing(LIVERY, s * 1.081, a.radius, a.z, 0.976);
        k.side(
            LIVERY,
            vec3(s * 1.053, 0.997, 1.896),
            vec3(0.088, 0.221, 6.991),
            0.049,
        );
        // The lower side skins stop at the two wheel housings.
        for (front, back) in [(-0.362, 3.731), (4.586, 5.522)] {
            k.side(
                LIVERY,
                vec3(s * 1.018, 0.668, (front + back) * 0.5),
                vec3(0.153, 0.626, back - front),
                0.039,
            );
        }
        k.side(
            (3, 0xf0a529),
            vec3(s * 1.101, 1.037, 1.896),
            vec3(0.022, 0.035, 6.951),
            0.012,
        );
        if s < 0. {
            k.graphic(
                vec3(s * 1.118, 0.778, 1.663),
                Vec3::X * s,
                vec2(1.628, 0.341),
                [512, 391, 512, 120],
            );
        }
        k.graphic(
            vec3(s * 1.047, 2.451, 4.263),
            Vec3::X * s,
            vec2(0.523, 0.139),
            [512, 640, 512, 128],
        );
        k.side(
            IVORY,
            vec3(s * 1.091, 1.137, 1.896),
            vec3(0.027, 0.126, 6.972),
            0.021,
        );
        k.side(
            SEAL,
            vec3(s * 1.071, 1.234, 1.896),
            vec3(0.054, 0.061, 6.991),
            0.019,
        );
        k.side(
            IVORY,
            vec3(s * 1.018, 2.448, 1.911),
            vec3(0.046, 0.191, 6.897),
            0.026,
        );
        k.side(
            INK,
            vec3(s * 1.046, 1.981, 2.569),
            vec3(0.028, 0.033, 5.559),
            0.014,
        );
        for i in 0..7 {
            let z = if i == 0 {
                -0.21
            } else {
                -0.523 + 0.963 * i as f32
            };
            k.beam(
                SEAL,
                vec3(1.052 * s, 1.21, z),
                vec3(1.009 * s, 2.456, z),
                0.059,
                0.066,
            );
            if s < 0. || i > 3 {
                let seat = vec3(0.589 * s, 1.309, z + 0.192);
                k.seat(seat, 0.494);
                k.tube(
                    GRAPHITE,
                    seat - Vec3::Y * 0.551,
                    seat - Vec3::Y * 0.038,
                    0.059,
                );
                k.line(
                    GOLD,
                    &[
                        seat + vec3(-0.161, 0.542, 0.268),
                        seat + vec3(-0.161, 0.648, 0.287),
                        seat + vec3(0.161, 0.648, 0.287),
                        seat + vec3(0.161, 0.542, 0.268),
                    ],
                    0.013,
                );
            }
            if i % 2 == 0 && (i > 0 || s < 0.) {
                k.tube(
                    GOLD,
                    vec3(0.312 * s, 1.216, z),
                    vec3(0.312 * s, 2.552, z),
                    0.018,
                );
            }
        }
        k.tube(
            GOLD,
            vec3(0.312 * s, 2.381, -0.531),
            vec3(0.312 * s, 2.381, 5.226),
            0.019,
        );
        for i in 0..6 {
            let p = vec3(s * 0.312, 2.381, 0.294 + i as f32 * 0.832);
            k.line(
                SEAL,
                &[
                    p,
                    p + vec3(0., -0.137, 0.),
                    p + vec3(0., -0.211, -0.064),
                    p + vec3(0., -0.211, 0.064),
                    p + vec3(0., -0.137, 0.),
                ],
                0.011,
            );
            k.tube(
                GOLD,
                p + vec3(0., -0.211, -0.059),
                p + vec3(0., -0.211, 0.059),
                0.017,
            );
        }
        for z in [0.293, 1.252, 2.216, 3.17, 4.738] {
            if z < 3.41 {
                k.side(
                    SEAL,
                    vec3(1.093 * s, 0.708, z),
                    vec3(0.023, 0.627, 0.941),
                    0.027,
                );
                k.side(
                    LIVERY,
                    vec3(1.102 * s, 0.708, z),
                    vec3(0.019, 0.601, 0.917),
                    0.018,
                );
                k.side(
                    SATIN,
                    vec3(1.113 * s, 0.462, z),
                    vec3(0.017, 0.031, 0.089),
                    0.012,
                );
            }
            k.side(
                AMBER,
                vec3(1.126 * s, 0.493, z + 0.283),
                vec3(0.018, 0.039, 0.108),
                0.018,
            );
        }
        for i in 0..9 {
            k.side(
                INK,
                vec3(1.104 * s, 0.491 + 0.057 * i as f32, 5.023),
                vec3(0.027, 0.028, 0.596),
                0.013,
            );
        }
    }
    {
        let z = 2.849;
        k.side(INK, vec3(1.109, 1.401, z), vec3(0.044, 2.148, 0.924), 0.055);
        for side in SIDES {
            let p = vec3(1.131, 1.518, z + side * 0.216);
            k.side(SATIN, p, vec3(0.026, 1.734, 0.394), 0.051);
            k.side(GLASS, p + Vec3::X * 0.017, vec3(0.029, 1.697, 0.365), 0.047);
        }
        k.side(
            GOLD,
            vec3(1.146, 0.444, z),
            vec3(0.021, 0.046, 0.847),
            0.015,
        );
    }
    // Emergency roof escape hatch between the air-handling units.
    k.graphic(
        vec3(1.132, 0.733, 1.934),
        Vec3::X,
        vec2(0.446, 0.216),
        [1536, 768, 512, 256],
    );
    k.panel(
        SATIN,
        vec3(0., 2.811, 1.863),
        vec3(0.952, 0.048, 0.683),
        0.056,
    );
    k.panel(
        IVORY,
        vec3(0., 2.848, 1.863),
        vec3(0.863, 0.051, 0.602),
        0.054,
    );
    for z in [0.347, 3.354] {
        k.panel(SATIN, vec3(0., 2.813, z), vec3(1.584, 0.097, 2.018), 0.181);
        k.panel(IVORY, vec3(0., 2.894, z), vec3(1.534, 0.159, 1.912), 0.213);
        for x in [-0.355, 0.355] {
            let p = vec3(x, 2.963, z + 0.214);
            k.tube(INK, p, p + Vec3::Y * 0.021, 0.311);
            for i in 1..=5 {
                k.hoop(
                    GRAPHITE,
                    p + Vec3::Y * 0.024,
                    Vec3::Y,
                    i as f32 * 0.057,
                    0.009,
                );
            }
            for i in -5..=5 {
                k.block(
                    GRAPHITE,
                    vec3(x + 0.057 * i as f32, 2.976, z - 0.484),
                    vec3(0.032, 0.009, 0.381),
                );
            }
        }
    }
}

fn semi(k: &mut Kit) {
    equipment::tractor_unit(k);
    // Aerodynamic roof cap, sleeper back wall and skirted battery pack.
    k.body(
        LIVERY,
        &[
            (2.683, 2.048, -1.397, 0.563, 0.151),
            (2.799, 2.002, -1.231, 0.578, 0.153),
            (2.933, 1.976, -1.045, 0.588, 0.154),
            (3.111, 1.961, -0.768, 0.591, 0.158),
            (3.202, 1.94, -0.509, 0.581, 0.168),
            (3.245, 1.892, -0.346, 0.558, 0.177),
            (3.26, 1.818, -0.153, 0.501, 0.184),
        ],
    );
    k.face(
        LIVERY,
        vec3(0., 1.928, 0.5),
        vec3(2.019, 1.689, 0.17),
        0.089,
    );
    for s in SIDES {
        k.line(
            LIVERY,
            &[
                vec3(0.552 * s, 2.744, -1.388),
                vec3(0.548 * s, 2.838, -1.184),
                vec3(0.552 * s, 3.11, -0.744),
                vec3(0.59 * s, 3.241, -0.349),
                vec3(0.61 * s, 3.258, 0.353),
            ],
            0.029,
        );
        k.side(
            INK,
            vec3(1.055 * s, 1.955, 0.378),
            vec3(0.033, 0.776, 0.101),
            0.048,
        );
        k.tube(
            STEEL,
            vec3(1.085 * s, 1.633, 0.38),
            vec3(1.085 * s, 2.286, 0.38),
            0.024,
        );
        k.graphic(
            vec3(1.099 * s, 1.193, -0.938),
            Vec3::X * s,
            vec2(0.458, 0.185),
            [0, 651, 240, 115],
        );

        k.side(
            LIVERY,
            vec3(1.016 * s, 1.977, 0.227),
            vec3(0.099, 1.232, 0.531),
            0.067,
        );
        k.side(
            LIVERY,
            vec3(0.979 * s, 2.042, 0.489),
            vec3(0.128, 1.246, 0.178),
            0.068,
        );
        for i in 0..5 {
            k.side(
                GRAPHITE,
                vec3(1.066 * s, 1.615 + 0.048 * i as f32, 0.276),
                vec3(0.019, 0.024, 0.361),
                0.011,
            );
        }
        k.side(
            INK,
            vec3(1.002 * s, 0.661, 0.736),
            vec3(0.162, 0.56, 0.801),
            0.082,
        );
        k.side(
            LIVERY,
            vec3(1.049 * s, 0.676, 0.741),
            vec3(0.099, 0.48, 0.736),
            0.071,
        );
        for j in 0..3 {
            k.side(
                IVORY,
                vec3(1.096 * s, 0.574 + 0.064 * j as f32, 0.736),
                vec3(0.019, 0.031, 0.512),
                0.014,
            );
        }
    }
    coupling(k);
}

fn coupling(k: &mut Kit) {
    // Saddle, two cast trunnions and the kingpin bearing. The lower and
    // upper plates meet on a horizontal plane above both drive mudguards.
    let center = vec3(0., 0., HITCH);
    k.panel(
        GRAPHITE,
        center + Vec3::Y * 0.767,
        vec3(1.189, 0.107, 0.957),
        0.071,
    );
    for s in SIDES {
        let journal = center + vec3(s * 0.327, 0.841, 0.);
        k.panel(INK, journal, vec3(0.139, 0.146, 0.623), 0.061);
        k.tube(SATIN, journal, journal + Vec3::X * (s * 0.106), 0.062);
        k.tube(
            STEEL,
            journal + Vec3::X * (s * 0.105),
            journal + Vec3::X * (s * 0.126),
            0.034,
        );
        // Rear axle cross tube.
        k.tube(
            GRAPHITE,
            center + Vec3::Y * 0.427,
            center + vec3(s * 0.89, 0.427, 0.),
            0.094,
        );
        // Ribbed tread plate in the walk space behind the sleeper.
        k.panel(
            GRAPHITE,
            vec3(s * 0.323, 0.795, 0.893),
            vec3(0.621, 0.067, 0.486),
            0.022,
        );
        for i in 0..6 {
            k.panel(
                SATIN,
                vec3(s * 0.323, 0.833, 0.701 + 0.074 * i as f32),
                vec3(0.569, 0.014, 0.037),
                0.011,
            );
        }
    }
    k.lathe(
        GRAPHITE,
        center,
        Vec3::Y,
        &[
            (0.882, 0.322),
            (0.904, 0.419),
            (0.923, 0.437),
            (0.953, 0.436),
            (0.961, 0.427),
        ],
        40,
        true,
    );
    k.tube(
        SEAL,
        center + Vec3::Y * 0.961,
        center + Vec3::Y * SADDLE_HEIGHT,
        0.418,
    );
}

pub(super) fn trailer() -> Kit {
    let mut k = Kit::default();
    let rear = bounds(Semi).1 - 0.086;
    equipment::cargo_box(&mut k, rear);
    tail(&mut k, rear, Semi);
    k.wheel_arch_set(Semi, &RIG[TRACTOR_AXLES..]);
    let pin = vec3(0., SADDLE_HEIGHT, HITCH);
    k.tube(SATIN, pin, pin + Vec3::Y * 0.035, 0.427);
    // Set the landing gear and deep frame back from the cab's turning
    // envelope. The upper sill alone sweeps over the tractor axle.
    k.panel(
        INK,
        vec3(0., 0.712, 5.314),
        vec3(1.583, 0.472, 3.678),
        0.126,
    );
    for i in &RIG[TRACTOR_AXLES..] {
        k.tube(
            GRAPHITE,
            vec3(-0.915, i.radius, i.z),
            vec3(0.915, i.radius, i.z),
            0.097,
        );
    }
    for s in SIDES {
        k.beam(
            GRAPHITE,
            vec3(0.658 * s, 0.872, 3.377),
            vec3(0.658 * s, 0.872, rear - 0.038),
            0.137,
            0.293,
        );
        k.panel(
            GRAPHITE,
            vec3(0.723 * s, 0.638, 3.399),
            vec3(0.189, 0.731, 0.141),
            0.034,
        );
        k.panel(
            STEEL,
            vec3(0.723 * s, 0.282, 3.399),
            vec3(0.342, 0.058, 0.277),
            0.024,
        );
        k.beam(
            INK,
            vec3(0.723 * s, 0.435, 3.436),
            vec3(0.723 * s, 0.877, 3.874),
            0.071,
            0.084,
        );
        k.beam(
            INK,
            vec3(0.687 * s, 0.443, 3.436),
            vec3(0.109 * s, 0.901, 3.436),
            0.069,
            0.079,
        );
        k.beam(
            GRAPHITE,
            vec3(0.658 * s, 0.866, rear - 0.145),
            vec3(0.658 * s, 0.43, rear - 0.146),
            0.142,
            0.151,
        );
        k.tube(
            SATIN,
            vec3(0.824 * s, 0.632, 3.545),
            vec3(0.824 * s, 0.632, 4.201),
            0.251,
        );
        for z in [3.619, 4.068] {
            k.tube(
                GRAPHITE,
                vec3(0.824 * s, 0.632, z),
                vec3(0.824 * s, 0.632, z + 0.053),
                0.263,
            );
        }
        k.side(
            GRAPHITE,
            vec3(0.856 * s, 0.718, 4.527),
            vec3(0.386, 0.489, 0.501),
            0.071,
        );
        for y in [0.391, 0.589] {
            k.side(
                STEEL,
                vec3(1.081 * s, y, 4.076),
                vec3(0.067, 0.086, 1.43),
                0.028,
            );
        }
        for z in [3.442, 4.649] {
            k.beam(
                SATIN,
                vec3(1.028 * s, 0.391, z),
                vec3(1.028 * s, 0.907, z),
                0.059,
                0.066,
            );
            k.beam(
                GRAPHITE,
                vec3(1.027 * s, 0.906, z),
                vec3(0.649 * s, 0.906, z),
                0.079,
                0.064,
            );
        }
    }
    let length = rear - TRAILER_FRONT;
    let mid = (rear + TRAILER_FRONT) * 0.5;
    k.panel(
        IVORY,
        vec3(0., 2.219, mid),
        vec3(2.186, 2.345, length - 0.049),
        0.099,
    );
    k.panel(
        STEEL,
        vec3(0., 1.057, mid),
        vec3(2.218, 0.129, length),
        0.091,
    );
    k.panel(
        SATIN,
        vec3(0., 3.381, mid),
        vec3(2.219, 0.078, length),
        0.076,
    );
    k.panel(
        IVORY,
        vec3(0., 3.426, mid),
        vec3(2.141, 0.029, length - 0.086),
        0.056,
    );
    for s in SIDES {
        k.graphic(
            vec3(1.112 * s, 2.442, mid),
            Vec3::X * s,
            vec2(4.31, 1.059),
            [0, 0, 1024, 240],
        );
        k.graphic(
            vec3(1.114 * s, 1.862, 6.565),
            Vec3::X * s,
            vec2(0.619, 0.242),
            [256, 655, 239, 111],
        );
        k.line(
            SATIN,
            &[
                vec3(1.054 * s, 3.413, TRAILER_FRONT + 0.092),
                vec3(1.054 * s, 3.413, 7.072),
            ],
            0.021,
        );
        for i in 0..12 {
            let z = TRAILER_FRONT + (i as f32 + 0.5) * (length / 12.);
            k.block(
                (1, 0xd6d8d4),
                vec3(s * 1.095, 2.217, z),
                vec3(0.014, 2.217, 0.024),
            );
            for y in [1.196, 1.628, 2.771, 3.207] {
                k.tube(SATIN, vec3(1.102 * s, y, z), vec3(1.111 * s, y, z), 0.011);
            }
            k.side(
                if i % 2 == 0 { RED } else { IVORY },
                vec3(1.113 * s, 1.068, z),
                vec3(0.014, 0.054, length / 12. - 0.012),
                0.016,
            );
        }
        k.side(
            LIVERY,
            vec3(s * 1.111, 1.441, mid),
            vec3(0.016, 0.234, length - 0.17),
            0.027,
        );
        k.side(
            (3, 0xe48f29),
            vec3(s * 1.111, 1.612, mid),
            vec3(0.016, 0.051, length - 0.17),
            0.018,
        );
        for z in [TRAILER_FRONT + 0.119, 2.78, mid, 5.632, 7.063] {
            k.side(
                AMBER,
                vec3(1.126 * s, 1.069, z),
                vec3(0.031, 0.067, 0.123),
                0.026,
            );
            k.side(
                AMBER,
                vec3(1.114 * s, 3.375, z),
                vec3(0.026, 0.034, 0.082),
                0.016,
            );
        }
        k.face(
            SATIN,
            vec3(0.522 * s, 2.208, rear),
            vec3(1.036, 2.241, 0.046),
            0.021,
        );
        k.face(
            IVORY,
            vec3(0.522 * s, 2.208, rear + 0.023),
            vec3(0.986, 2.174, 0.031),
            0.027,
        );
        for x in [0.224, 0.814] {
            k.tube(
                STEEL,
                vec3(x * s, 1.142, rear + 0.061),
                vec3(x * s, 3.255, rear + 0.061),
                0.019,
            );
        }
    }
    k
}

fn fire(k: &mut Kit, rear: f32) {
    equipment::fire(k, rear);
    k.face(
        LIVERY,
        vec3(0., 1.938, 0.801),
        vec3(2.039, 1.131, 0.203),
        0.066,
    );
    k.panel(
        LIVERY,
        vec3(0., 1.528, 3.259),
        vec3(2.161, 1.614, 4.61),
        0.114,
    );
    k.panel(
        STEEL,
        vec3(0., 2.336, 3.259),
        vec3(2.187, 0.093, 4.657),
        0.061,
    );
    k.panel(
        INK,
        vec3(0., 2.391, 3.259),
        vec3(1.924, 0.056, 4.489),
        0.046,
    );
    // Two low-profile roof horns flank the water monitor pedestal.
    k.panel(
        GRAPHITE,
        vec3(0., 2.548, 0.27),
        vec3(0.85, 0.074, 0.728),
        0.067,
    );
    k.panel(
        LIVERY,
        vec3(0., 2.594, 0.27),
        vec3(0.787, 0.059, 0.667),
        0.069,
    );
    for s in SIDES {
        k.tube(
            INK,
            vec3(0.693 * s, 2.511, 0.373),
            vec3(0.693 * s, 2.622, 0.373),
            0.055,
        );
        let bell = vec3(0.693 * s, 2.621, 0.461);
        k.lathe(
            STEEL,
            bell,
            Vec3::NEG_Z,
            &[(0., 0.039), (0.278, 0.034), (0.477, 0.071), (0.51, 0.091)],
            24,
            true,
        );
        k.tube(INK, bell - Vec3::Z * 0.505, bell - Vec3::Z * 0.515, 0.073);
    }
    let swivel = super::super::FIRE_MONITOR;
    k.lathe(
        STEEL,
        swivel,
        Vec3::Y,
        &[
            (-0.342, 0.213),
            (-0.273, 0.213),
            (-0.253, 0.142),
            (-0.051, 0.142),
            (-0.039, 0.173),
            (-0.011, 0.173),
        ],
        28,
        true,
    );
    k.tube(
        SEAL,
        swivel - Vec3::Y * 0.022,
        swivel + Vec3::Y * 0.014,
        0.162,
    );
    for i in 0..8 {
        let (s, c) = (TAU * i as f32 / 8.).sin_cos();
        let bolt = swivel + vec3(c * 0.187, -0.272, s * 0.187);
        k.tube(
            GRAPHITE,
            bolt - Vec3::Y * 0.01,
            bolt + Vec3::Y * 0.011,
            0.012,
        );
    }
    // Illuminated light bar with individual sealed lenses.
    k.panel(
        INK,
        vec3(0., 2.557, -1.204),
        vec3(1.755, 0.092, 0.312),
        0.111,
    );
    for i in -5..=5 {
        k.panel(
            if i == 0 { HEAD } else { TAIL },
            vec3(0.148 * i as f32, 2.639, -1.204),
            vec3(0.139, 0.104, 0.272),
            0.054,
        );
    }
    k.graphic(
        vec3(0., 1.638, rear + 0.019),
        Vec3::Z,
        vec2(1.944, 0.669),
        [0, 768, 1024, 256],
    );
    for s in SIDES {
        k.graphic(
            vec3(1.104 * s, 1.297, -0.883),
            Vec3::X * s,
            vec2(0.474, 0.198),
            [256, 268, 255, 194],
        );
        k.graphic(
            vec3(1.113 * s, 1.108, 0.011),
            Vec3::X * s,
            vec2(0.269, 0.293),
            [0, 256, 256, 256],
        );

        k.side(
            IVORY,
            vec3(s * 1.095, 1.087, -0.384),
            vec3(0.019, 0.131, 2.357),
            0.037,
        );
        k.side(
            GOLD,
            vec3(s * 1.094, 1.187, -0.384),
            vec3(0.018, 0.026, 2.358),
            0.012,
        );
        k.tube(
            STEEL,
            vec3(s * 1.069, 1.037, 0.701),
            vec3(s * 1.036, 2.369, 0.722),
            0.023,
        );
        k.seat(vec3(s * 0.514, 1.114, 0.373), 0.467);
        for (locker, z) in [1.745, 3.223, 4.713].into_iter().enumerate() {
            k.side(
                SEAL,
                vec3(1.081 * s, 1.539, z),
                vec3(0.064, 1.163, 1.371),
                0.052,
            );
            k.side(
                SATIN,
                vec3(1.113 * s, 1.541, z),
                vec3(0.021, 1.097, 1.297),
                0.022,
            );
            if s < 0. && locker == 0 {
                equipment::pump(k);
                continue;
            }
            for i in 0..14 {
                let y = 1.019 + 0.075 * i as f32;
                k.side(
                    STEEL,
                    vec3(1.122 * s, y, z),
                    vec3(0.021, 0.052, 1.254),
                    0.019,
                );
            }
            k.side(
                INK,
                vec3(1.146 * s, 1.191, z),
                vec3(0.039, 0.107, 0.326),
                0.033,
            );
            k.tube(
                STEEL,
                vec3(1.174 * s, 1.194, z - 0.126),
                vec3(1.174 * s, 1.194, z + 0.126),
                0.021,
            );
            let id = [0, 2, 3][locker];
            k.graphic(
                vec3(1.138 * s, 1.9, z),
                Vec3::X * s,
                vec2(0.398, 0.14),
                [1024 + id * 256, 672, 256, 96],
            );
            k.side(
                AMBER,
                vec3(s * 1.091, 2.215, z),
                vec3(0.038, 0.067, 0.147),
                0.026,
            );
        }
        k.side(
            IVORY,
            vec3(s * 1.084, 2.214, 3.235),
            vec3(0.027, 0.123, 4.399),
            0.029,
        );
        k.side(
            GOLD,
            vec3(s * 1.091, 2.122, 3.235),
            vec3(0.024, 0.028, 4.391),
            0.011,
        );
        k.panel(
            STEEL,
            vec3(0.441 * s, 2.449, 3.291),
            vec3(0.081, 0.088, 4.436),
            0.026,
        );
        k.panel(
            STEEL,
            vec3(0.441 * s, 2.654, 3.291),
            vec3(0.081, 0.074, 4.436),
            0.026,
        );
        for i in 0..14 {
            let z = 1.174 + 0.302 * i as f32;
            k.beam(
                STEEL,
                vec3(0.441 * s, 2.449, z),
                vec3(0.441 * s, 2.654, z + 0.131),
                0.038,
                0.042,
            );
        }
        for i in 0..3 {
            k.tube(
                if i == 1 { RED } else { (3, 0xc6bd92) },
                vec3(s * (0.589 + i as f32 * 0.142), 2.506, 1.181),
                vec3(s * (0.589 + i as f32 * 0.142), 2.506, 5.354),
                0.068,
            );
        }
        for z in [1.337, 3.161, 5.249] {
            k.block(
                GRAPHITE,
                vec3(0.743 * s, 2.582, z),
                vec3(0.491, 0.041, 0.078),
            );
        }
        for z in [1.213, 5.181] {
            k.side(
                TAIL,
                vec3(1.102 * s, 2.216, z),
                vec3(0.037, 0.097, 0.162),
                0.024,
            );
        }
        k.face(
            LIVERY,
            vec3(0.741 * s, 1.483, rear - 0.069),
            vec3(0.584, 1.441, 0.151),
            0.072,
        );
    }
    for i in 0..14 {
        k.tube(
            STEEL,
            vec3(-0.411, 2.515, 1.228 + 0.309 * i as f32),
            vec3(0.411, 2.515, 1.228 + 0.309 * i as f32),
            0.027,
        );
    }
}

/// A separate moving assembly so the stream leaves the physical outlet.
pub(super) fn monitor() -> Kit {
    let mut k = Kit::default();
    let end = super::super::FIRE_OUTLET;
    let axis = end.normalize();
    let len = end.length();
    k.tube(LIVERY, Vec3::Y * 0.007, Vec3::Y * 0.053, 0.151);
    k.tube(STEEL, -Vec3::X * 0.179, Vec3::X * 0.179, 0.075);
    for s in SIDES {
        let side = Vec3::X * s;
        k.tube(LIVERY, side * 0.104, side * 0.147, 0.114);
        k.tube(INK, side * 0.147, side * 0.192, 0.047);
        k.tube(STEEL, side * 0.191, side * 0.199, 0.028);
    }
    k.lathe(
        LIVERY,
        Vec3::ZERO,
        axis,
        &[
            (-0.112, 0.069),
            (-0.071, 0.118),
            (0.071, 0.118),
            (0.206, 0.084),
            (0.262, 0.093),
        ],
        24,
        true,
    );
    k.tube(STEEL, axis * 0.242, axis * 0.331, 0.098);
    k.lathe(
        INK,
        Vec3::ZERO,
        axis,
        &[(0.314, 0.106), (0.342, 0.117), (0.399, 0.116), (len, 0.083)],
        28,
        true,
    );
    k.hoop(STEEL, end - axis * 0.007, axis, 0.079, 0.009);
    k.tube(SEAL, end - axis * 0.004, end + axis * 0.001, 0.068);
    k
}
