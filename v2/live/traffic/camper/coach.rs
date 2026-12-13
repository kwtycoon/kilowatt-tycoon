//! The shell is lofted in horizontal sections. Window and sill bands remain
//! open through the cabin, including the space swept by the driver's door.
use super::*;

pub(super) fn shell(k: &mut Kit, leaf: &mut Kit) {
    let screen = wipers::Screen::new(CamperVan);
    k.cab_shell(
        LIVERY,
        &[
            (0.771, 2.013, -1.775, 4.042, 0.191),
            (0.802, 2.032, -1.795, 4.055, 0.214),
            (0.911, 2.032, -1.785, 4.055, 0.213),
            (1.011, 2.032, -1.703, 4.055, 0.192),
            (1.066, 2.032, -1.603, 4.055, 0.161),
            (1.134, 2.029, -1.425, 4.055, 0.154),
            (1.214, 2.016, -1.244, 4.044, 0.142),
            (WAIST, 2.002, screen.front(WAIST), 4.038, 0.132),
        ],
    );
    // A layered gasket conceals the frit at the bottom of the glass.
    k.cab_shell(
        SEAL,
        &[
            (
                WAIST - 0.009,
                2.011,
                screen.front(WAIST - 0.009),
                4.042,
                0.134,
            ),
            (
                WAIST + 0.029,
                2.005,
                screen.front(WAIST + 0.029),
                4.041,
                0.134,
            ),
        ],
    );
    k.cab_shell(
        GLASS,
        &[
            (WAIST, 1.993, screen.front(WAIST), 4.034, 0.127),
            (1.692, 1.937, screen.front(1.692), 4.021, 0.128),
            (EAVE, 1.879, screen.front(EAVE), 4.009, 0.136),
        ],
    );
    for s in SIDES {
        // An outboard rocker with a real void behind it for each tyre.
        k.side(
            LIVERY,
            vec3(0.971 * s, 0.579, 0.867),
            vec3(0.079, 0.44, 2.867),
            0.032,
        );
        k.side(
            MARINE,
            vec3(0.982 * s, 0.409, 0.867),
            vec3(0.063, 0.098, 2.864),
            0.015,
        );
        k.side(
            INK,
            vec3(0.949 * s, 0.317, 0.868),
            vec3(0.119, 0.104, 2.803),
            0.028,
        );
    }
    k.partition(
        leaf,
        &[
            vec4(-1., 0., 0., -0.861),
            vec4(0., 1., 0., -SILL),
            vec4(0., -1., 0., EAVE),
            vec4(0., 0., 1., -PIVOT),
            vec4(0., 0., -1., LATCH),
        ],
    );

    // Rolled high top, with a short brow above the raked windscreen and
    // an inset rain channel on each side of the moulded roof panel.
    k.body(
        SEAL,
        &[
            (2.078, 1.891, -0.651, 4.013, 0.132),
            (2.113, 1.901, -0.632, 4.019, 0.137),
        ],
    );
    k.body(
        PORCELAIN,
        &[
            (2.106, 1.898, -0.634, 4.018, 0.135),
            (2.124, 1.915, -0.627, 4.026, 0.139),
            (2.166, 1.923, -0.603, 4.033, 0.152),
            (2.232, 1.914, -0.557, 4.035, 0.161),
            (2.379, 1.874, -0.444, 4.022, 0.181),
            (2.511, 1.803, -0.283, 3.997, 0.204),
            (2.578, 1.729, -0.149, 3.951, 0.206),
            (2.612, 1.627, -0.013, 3.906, 0.214),
            (2.625, 1.479, 0.094, 3.818, 0.229),
        ],
    );
    // Crossmembers, traction pack and floor pan.
    k.panel(
        SEAL,
        vec3(0., 0.284, 1.088),
        vec3(1.357, 0.176, 5.403),
        0.152,
    );
    k.panel(
        GRAPHITE,
        vec3(0., 0.263, 0.841),
        vec3(1.731, 0.108, 2.679),
        0.057,
    );
    k.panel(
        VINYL,
        vec3(0., SILL - 0.047, 1.497),
        vec3(1.776, 0.094, 4.098),
        0.061,
    );
    for axle in &AXLES {
        k.tube(
            SEAL,
            vec3(-0.862, axle.radius, axle.z),
            vec3(0.862, axle.radius, axle.z),
            0.057,
        );
        for s in SIDES {
            k.wing(LIVERY, s * 1.009, axle.radius, axle.z, 0.81);
        }
    }
    k.wheel_arch_set(CamperVan, &AXLES);
    for s in SIDES {
        // Fixed front quarter light with an outboard mirror. Leave the lid
        // and the cable sweep clear below the mirror arm.
        screen.boss(k, s);
        let mut pillar = vec![];
        for j in 0..=4 {
            let t = j as f32 * 0.25;
            let y = WAIST + (EAVE - WAIST) * t;
            pillar.push(vec3(s * (0.958 - 0.057 * t), y, screen.front(y) + 0.031));
        }
        for p in pillar.windows(2) {
            k.tube(SEAL, p[0], p[1], 0.05);
            let shift = vec3(s * 0.019, 0., -0.011);
            k.tube(PORCELAIN, p[0] + shift, p[1] + shift, 0.039);
        }
        mirror(k, s);
        // Inner handhold and fixed B post. The grab point is also used by
        // the boarding rig while transferring weight to the outer tread.
        let h = door().grab.with_x(door().grab.x.abs() * s);
        k.line(
            SATIN,
            &[
                h + vec3(0.044 * s, -0.122, 0.037),
                h - Vec3::Y * 0.103,
                h + Vec3::Y * 0.112,
                h + vec3(0.044 * s, 0.141, 0.037),
            ],
            0.013,
        );
        k.side(
            SEAL,
            vec3(s * 0.961, 0.841, 0.548),
            vec3(0.091, 0.743, 0.051),
            0.015,
        );
        k.panel(
            VINYL,
            vec3(s * 0.901, 0.455, 0.),
            vec3(0.184, 0.072, 1.018),
            0.021,
        );
        let tread = door().step.unwrap().with_x(1.054 * s);
        k.panel(
            INK,
            tread - Vec3::Y * 0.031,
            vec3(0.199, 0.056, 0.956),
            0.032,
        );
        k.panel(
            SATIN,
            tread + vec3(s * 0.052, -0.025, 0.),
            vec3(0.109, 0.028, 0.91),
            0.013,
        );
        for i in -5..=5 {
            k.block(
                RUBBER,
                tread + vec3(0., -0.005, i as f32 * 0.081),
                vec3(0.147, 0.01, 0.034),
            );
        }
        // Outside of the closing door, followed by its interior card.
        let panel = if s < 0. { &mut *leaf } else { &mut *k };
        panel.handle(door().handle.with_x(1.029 * s), s);
        for z in [PIVOT + 0.013, LATCH - 0.013] {
            panel.line(
                SEAL,
                &[
                    vec3(s * 1.012, SILL, z),
                    vec3(s * 1.017, 0.786, z),
                    vec3(s * 1.018, 1.077, z),
                    vec3(s * 1.004, WAIST, z),
                ],
                0.006,
            );
            panel.tube(
                SEAL,
                vec3(0.995 * s, WAIST, z),
                vec3(0.937 * s, EAVE, z),
                0.025,
            );
        }
        panel.tube(
            SEAL,
            vec3(s * 1.013, SILL, PIVOT),
            vec3(s * 1.013, SILL, LATCH),
            0.006,
        );
        panel.side(
            VINYL,
            vec3(s * 0.962, 0.848, 0.),
            vec3(0.094, 0.697, 1.018),
            0.053,
        );
        panel.side(
            (0, 0x5f5b54),
            vec3(s * 0.904, 0.918, 0.029),
            vec3(0.037, 0.255, 0.866),
            0.056,
        );
        panel.side(
            INK,
            vec3(s * 0.881, 0.887, 0.054),
            vec3(0.081, 0.081, 0.689),
            0.028,
        );
        panel.side(
            SATIN,
            vec3(s * 0.884, 1.047, -0.18),
            vec3(0.046, 0.034, 0.161),
            0.015,
        );
        panel.side(
            RED,
            vec3(s * 0.911, 0.578, 0.393),
            vec3(0.016, 0.03, 0.109),
            0.01,
        );
    }
    nose(k);
    rear(k);
}

fn mirror(k: &mut Kit, s: f32) {
    let p = vec3(s * 1.102, 1.379, -0.746);
    k.side(
        SEAL,
        vec3(0.998 * s, 1.287, -0.737),
        vec3(0.067, 0.126, 0.194),
        0.044,
    );
    k.tube(
        INK,
        vec3(1.017 * s, 1.279, -0.736),
        p - Vec3::Y * 0.045,
        0.023,
    );
    k.face(SEAL, p, vec3(0.132, 0.291, 0.129), 0.054);
    k.face(
        MARINE,
        p - Vec3::Z * 0.038,
        vec3(0.131, 0.256, 0.091),
        0.051,
    );
    k.face(
        signal(s),
        p + vec3(0., 0.012, -0.084),
        vec3(0.097, 0.017, 0.012),
        0.008,
    );
    for (y, h) in [(0.033, 0.182), (-0.092, 0.061)] {
        k.face(
            (1, 0xa2b6bd),
            p + vec3(0., y, 0.065),
            vec3(0.114, h, 0.012),
            0.022,
        );
    }
}

fn nose(k: &mut Kit) {
    k.body(
        MARINE,
        &[
            (0.247, 1.756, -1.718, -1.381, 0.108),
            (0.331, 1.967, -1.83, -1.366, 0.144),
            (0.41, 2.015, -1.85, -1.368, 0.16),
            (0.531, 2.022, -1.823, -1.37, 0.173),
        ],
    );
    k.body(
        LIVERY,
        &[
            (0.505, 2.013, -1.819, -1.371, 0.169),
            (0.581, 2.024, -1.827, -1.367, 0.178),
            (0.712, 2.025, -1.812, -1.369, 0.201),
            (0.809, 2.014, -1.785, -1.369, 0.183),
        ],
    );
    // Cooling slot and a stepped skid plate under the closed electric mask.
    k.face(
        SEAL,
        vec3(0., 0.549, -1.818),
        vec3(1.103, 0.226, 0.044),
        0.071,
    );
    // Two louver stacks leave a solid, unobstructed plate mount in the
    // centre. Its lower edge sits above the bumper's leading lip.
    for side in SIDES {
        for i in -2..=2 {
            k.block(
                GRAPHITE,
                vec3(side * 0.353, 0.557 + i as f32 * 0.034, -1.842),
                vec3(0.325, 0.007, 0.011),
            );
        }
    }
    k.face(
        SATIN,
        vec3(0., 0.332, -1.811),
        vec3(1.459, 0.064, 0.063),
        0.017,
    );
    k.plate(vec3(0., 0.548, -1.828), Pickup);
    k.face(
        MARINE,
        vec3(0., 0.865, -1.781),
        vec3(1.655, 0.174, 0.059),
        0.061,
    );
    k.face(
        HEAD,
        vec3(0., 0.911, -1.813),
        vec3(1.512, 0.012, 0.009),
        0.005,
    );
    k.face(
        SATIN,
        vec3(0., 0.849, -1.814),
        vec3(0.125, 0.064, 0.017),
        0.016,
    );
    k.face(
        MARINE,
        vec3(0., 0.849, -1.824),
        vec3(0.102, 0.038, 0.006),
        0.012,
    );
    for s in SIDES {
        let center = vec3(s * 0.674, 0.856, -1.812);
        k.face(SEAL, center, vec3(0.379, 0.151, 0.038), 0.041);
        k.face(
            HEAD,
            center + vec3(0., 0.054, -0.018),
            vec3(0.329, 0.017, 0.014),
            0.007,
        );
        for u in [-0.079, 0.016] {
            let lamp = center + vec3(s * u, -0.009, -0.015);
            k.tube(SATIN, lamp, lamp - Vec3::Z * 0.013, 0.042);
            k.tube(HEAD, lamp - Vec3::Z * 0.011, lamp - Vec3::Z * 0.016, 0.031);
        }
        k.face(
            signal(s),
            center + vec3(s * 0.139, -0.011, -0.019),
            vec3(0.028, 0.079, 0.011),
            0.009,
        );
        let fog = vec3(s * 0.774, 0.579, -1.819);
        k.face(INK, fog, vec3(0.167, 0.224, 0.029), 0.041);
        k.face(
            HEAD,
            fog - Vec3::Z * 0.014,
            vec3(0.098, 0.024, 0.012),
            0.009,
        );
        k.line(
            GRAPHITE,
            &[
                vec3(s * 0.852, 0.951, -1.731),
                vec3(s * 0.836, 1.061, -1.612),
                vec3(s * 0.802, 1.16, -1.373),
                vec3(s * 0.845, 1.221, -1.237),
            ],
            0.006,
        );
    }
    k.panel(
        SEAL,
        vec3(0., 1.212, -1.233),
        vec3(1.596, 0.021, 0.077),
        0.029,
    );
}

fn rear(k: &mut Kit) {
    k.body(
        LIVERY,
        &[
            (0.357, 1.966, 3.091, 4.044, 0.159),
            (0.446, 2.014, 3.092, 4.051, 0.17),
            (0.766, 2.019, 3.09, 4.047, 0.182),
            (0.813, 2.011, 3.091, 4.042, 0.181),
        ],
    );
    k.panel(
        MARINE,
        vec3(0., 0.332, 3.957),
        vec3(2.03, 0.154, 0.378),
        0.071,
    );
    k.panel(
        SEAL,
        vec3(0., 0.403, 4.079),
        vec3(1.316, 0.038, 0.133),
        0.023,
    );
    k.plate(vec3(0.372, 0.686, 4.058), Pickup);
    k.face(
        SEAL,
        vec3(0., 0.846, 4.056),
        vec3(0.009, 0.848, 0.009),
        0.002,
    );
    k.face(
        INK,
        vec3(0.17, 1.078, 4.056),
        vec3(0.229, 0.083, 0.039),
        0.023,
    );
    k.face(
        SATIN,
        vec3(0.17, 1.083, 4.08),
        vec3(0.147, 0.028, 0.021),
        0.01,
    );
    k.face(
        BRAKE,
        vec3(0., 2.224, 4.031),
        vec3(0.448, 0.042, 0.019),
        0.018,
    );
    for s in SIDES {
        let x = 0.89 * s;
        k.face(
            SEAL,
            vec3(x, 1.036, 4.007),
            vec3(0.135, 1.023, 0.119),
            0.054,
        );
        k.face(TAIL, vec3(x, 1.11, 4.066), vec3(0.079, 0.782, 0.017), 0.031);
        for y in [1.022, 1.135, 1.248, 1.361] {
            k.face(BRAKE, vec3(x, y, 4.075), vec3(0.066, 0.076, 0.011), 0.019);
        }
        k.face(
            signal(s),
            vec3(x, 0.926, 4.075),
            vec3(0.083, 0.062, 0.012),
            0.017,
        );
        k.face(
            REVERSE,
            vec3(x, 0.818, 4.075),
            vec3(0.083, 0.059, 0.012),
            0.017,
        );
        k.face(
            RED,
            vec3(s * 0.87, 0.354, 4.141),
            vec3(0.162, 0.031, 0.014),
            0.011,
        );
    }
}
