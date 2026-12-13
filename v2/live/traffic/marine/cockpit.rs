//! Open helm with a curved wraparound screen. Leave the low starboard
//! walk-through unobstructed. Seat, footrest and rim use the driver rig.
use super::*;

fn windscreen(y: &mut Yard) {
    // Sweep the upper rail back over the console and dip both wings to
    // the grab handles. The bright insert sits outside the dark gasket.
    let pane = |u: f32, t: f32| {
        let (s, c) = ((u - 0.5) * PI).sin_cos();
        vec3(
            s * (0.968 - 0.025 * t),
            0.458 + 0.032 * c + t * (0.155 + 0.441 * c),
            0.405 - 0.962 * c + 0.469 * c * t,
        )
    };
    y.patch(GLASS, [40, 5], Vec3::NEG_Z, pane);
    let edge = |t: f32, d: f32| {
        (0..=48)
            .map(|i| {
                let u = i as f32 / 48.;
                let p = pane(u, t);
                p + vec3(p.x, 0., p.z - 0.405).normalize() * d
            })
            .collect::<Vec<_>>()
    };
    y.rail(INK, &edge(0., 0.), 0.029);
    y.rail(STEEL, &edge(0.016, 0.023), 0.008);
    y.rail(TRIM, &edge(1., 0.), 0.019);
    y.rail(STEEL, &edge(1.016, 0.007), 0.011);
    for u in [0., 0.255, 0.745, 1.] {
        let d = if u == 0. || u == 1. { 0.022 } else { 0.009 };
        y.tube(TRIM, pane(u, 0.), pane(u, 1.), d + 0.005);
        let bias = vec3((u - 0.5) * d, 0., -d);
        y.tube(STEEL, pane(u, 0.) + bias, pane(u, 1.) + bias, d);
    }
    for s in SIDES {
        let p = GRAB.with_x(GRAB.x * s);
        let bottom = p.with_y(0.438);
        y.rail(
            STEEL,
            &[
                bottom,
                p - Vec3::Y * 0.022,
                p,
                p - Vec3::Z * 0.05,
                p - vec3(0.018 * s, -0.019, 0.109),
            ],
            0.015,
        );
        y.tube(INK, bottom, bottom + Vec3::Y * 0.049, 0.031);
    }
    let wiper = |u, t| pane(u, t) - Vec3::Z * 0.024;
    y.tube(TRIM, wiper(0.535, 0.06), wiper(0.624, 0.255), 0.008);
    let blade = (0..=14)
        .map(|i| wiper(0.55 + i as f32 * 0.011, 0.224 + 0.0036 * i as f32))
        .collect::<Vec<_>>();
    y.rail(INK, &blade, 0.009);
}

// Rounded captain's chairs with an exposed pedestal, contrast bolster
// panels and a tapered, upholstered insert between the raised piping.
fn chair(y: &mut Yard, hip: Vec3) {
    let x = hip.x;
    let z = hip.z;
    let at = |height| vec3(x, height, z);
    y.sweep(
        STEEL,
        &[
            (at(FLOOR), 0.183),
            (at(0.035), 0.18),
            (at(0.047), 0.132),
            (at(0.072), 0.103),
            (at(0.271), 0.083),
            (at(0.304), 0.124),
            (at(0.33), 0.131),
        ],
        20,
        true,
    );
    y.tube(INK, at(0.089), at(0.114), 0.105);
    y.pad(TRIM, at(0.338), vec3(0.42, 0.068, 0.419), 0.048);
    y.pad(PEARL, at(0.371), vec3(0.565, 0.073, 0.506), 0.106);
    y.pad(
        SADDLE,
        hip - vec3(0., 0.061, 0.018),
        vec3(0.562, 0.10, 0.52),
        0.093,
    );
    y.pad(
        LINEN,
        hip - vec3(0., 0.028, 0.036),
        vec3(0.393, 0.056, 0.486),
        0.041,
    );
    let q = Quat::from_rotation_x(0.143);
    let back = hip + vec3(0., 0.211, 0.248);
    let here = |x, y, z| back + q * vec3(x, y, z);
    y.panel(PEARL, back, vec3(0.569, 0.624, 0.125), 0.115, q);
    y.panel(
        SADDLE,
        here(0., 0., -0.043),
        vec3(0.549, 0.599, 0.126),
        0.091,
        q,
    );
    y.panel(
        LINEN,
        here(0., -0.021, -0.092),
        vec3(0.396, 0.537, 0.066),
        0.065,
        q,
    );
    for s in SIDES {
        y.panel(
            SADDLE,
            here(0.221 * s, -0.008, -0.098),
            vec3(0.095, 0.479, 0.11),
            0.042,
            q,
        );
        y.rail(
            LINEN,
            &[
                hip + vec3(0.196 * s, -0.01, -0.226),
                hip + vec3(0.196 * s, -0.006, 0.064),
                here(0.188 * s, -0.166, -0.137),
                here(0.186 * s, -0.052, -0.139),
                here(0.186 * s, 0.17, -0.139),
                here(0.175 * s, 0.211, -0.126),
            ],
            0.004,
        );
        y.tube(
            STEEL,
            here(s * 0.117, 0.048, 0.067),
            here(s * 0.117, 0.132, 0.097),
            0.011,
        );
    }
    y.tube(
        STEEL,
        here(-0.127, 0.132, 0.097),
        here(0.127, 0.132, 0.097),
        0.011,
    );
    y.panel(
        LINEN,
        here(0., 0.212, -0.099),
        vec3(0.391, 0.129, 0.085),
        0.048,
        q,
    );
    for i in 0..5 {
        let v = i as f32 * 0.061 - 0.13;
        y.tube(
            (3, 0xc9af91),
            here(-0.162, v, -0.125),
            here(0.162, v, -0.125),
            0.002,
        );
    }
    for offset in [-0.12, 0., 0.12] {
        y.tube(
            (3, 0xd7bea0),
            hip + vec3(offset, 0., -0.222),
            hip + vec3(offset, 0., 0.029),
            0.0019,
        );
    }
}

fn cup(y: &mut Yard, at: Vec3) {
    y.tube(INK, at - Vec3::Y * 0.008, at, 0.044);
    y.hoop(STEEL, at, Vec3::Y, 0.042, 0.004);
    y.hoop(TRIM, at, Vec3::Y, 0.029, 0.002);
}

fn controls(y: &mut Yard) {
    y.pad(
        PEARL,
        vec3(0., 0.402, 0.162),
        vec3(1.74, 0.261, 0.313),
        0.067,
    );
    // Pull the upper shoulders of the binnacle back inside the screen.
    // The wing curves towards the helm as the glass rakes aft.
    y.pad(
        TRIM,
        vec3(0., 0.555, 0.224),
        vec3(1.664, 0.164, 0.278),
        0.081,
    );
    y.pad(
        INK,
        vec3(0.34, 0.654, 0.219),
        vec3(0.842, 0.223, 0.324),
        0.066,
    );
    y.pad(
        SADDLE,
        vec3(-0.489, 0.531, 0.357),
        vec3(0.652, 0.122, 0.067),
        0.052,
    );
    y.pad(
        TRIM,
        vec3(-0.489, 0.548, 0.396),
        vec3(0.146, 0.026, 0.011),
        0.009,
    );
    for s in SIDES {
        y.tube(
            STEEL,
            vec3(-0.49 + s * 0.202, 0.424, crate::live::mm(318)),
            vec3(-0.49 + s * 0.202, 0.466, 0.451),
            0.014,
        );
    }
    y.tube(
        STEEL,
        vec3(-0.692, 0.466, 0.451),
        vec3(-0.288, 0.466, 0.451),
        0.017,
    );
    for x in [-0.7, -0.576] {
        cup(y, vec3(x, 0.638, 0.23));
    }

    // Slightly laid back glass helm chart with depth contours and heading.
    let q = Quat::from_rotation_x(-0.263);
    let center = vec3(0.194, 0.779, 0.312);
    let screen = |a, b, c| center + q * vec3(a, b, c);
    y.panel(STEEL, center, vec3(0.394, 0.231, 0.033), 0.021, q);
    y.panel(
        INK,
        screen(0., 0., 0.015),
        vec3(0.387, 0.223, 0.022),
        0.019,
        q,
    );
    y.panel(
        (3, 0x104866),
        screen(0., 0., 0.028),
        vec3(0.353, 0.194, 0.007),
        0.009,
        q,
    );
    for i in 0..4 {
        let d = i as f32 * 0.022;
        y.rail(
            (3, 0x47aab2),
            &[
                screen(-0.162, -0.018 + d, 0.033),
                screen(-0.107, -0.037 + d, 0.033),
                screen(-0.053, -0.036 + d, 0.033),
                screen(0.051, -0.071 + d, 0.033),
            ],
            0.0018,
        );
    }
    y.rail(
        DISPLAY,
        &[
            screen(-0.131, -0.064, 0.036),
            screen(-0.061, 0.047, 0.036),
            screen(0.043, 0.062, 0.036),
        ],
        0.0024,
    );
    y.tube(
        BRONZE,
        screen(-0.061, 0.047, 0.034),
        screen(-0.061, 0.047, 0.039),
        0.009,
    );
    y.hoop(
        DISPLAY,
        screen(0.112, 0.018, 0.035),
        q * Vec3::Z,
        0.044,
        0.003,
    );
    y.tube(
        GREEN,
        screen(0.112, 0.018, 0.036),
        screen(0.13, 0.046, 0.036),
        0.004,
    );
    for i in 0..8 {
        y.panel(
            if i < 6 { GREEN } else { TRIM },
            screen(0.074 + 0.011 * i as f32, -0.059, 0.036),
            vec3(0.009, 0.017, 0.003),
            0.002,
            q,
        );
    }
    for i in 0..6 {
        let p = vec3(0.061 + i as f32 * 0.044, 0.596, 0.383);
        y.tube(STEEL, p - Vec3::Z * 0.009, p + Vec3::Z * 0.008, 0.015);
        y.tube(TRIM, p, p + Vec3::Z * 0.013, 0.011);
    }
    // Steering boss, three brushed spokes, leather rim and drive selector.
    let n = vec3(0., 0.386, 0.922).normalize();
    let up = n.cross(Vec3::X);
    y.tube(TRIM, HELM - n * 0.329, HELM, 0.056);
    y.hoop(INK, HELM, n, RIM, 0.018);
    y.hoop((3, 0x8a5a38), HELM + n * 0.017, n, RIM, 0.002);
    for a in [-0.08_f32, PI + 0.08, -FRAC_PI_2] {
        let dir = Vec3::X * a.cos() + up * a.sin();
        y.tube(STEEL, HELM, HELM + dir * RIM, 0.018);
        y.tube(
            INK,
            HELM + dir * 0.067 + n * 0.016,
            HELM + dir * 0.136 + n * 0.016,
            0.005,
        );
    }
    y.tube(STEEL, HELM - n * 0.036, HELM + n * 0.026, 0.069);
    y.tube(INK, HELM + n * 0.026, HELM + n * 0.034, 0.055);
    y.hoop(BRONZE, HELM + n * 0.034, n, 0.035, 0.003);
    y.pad(
        TRIM,
        vec3(0.757, 0.616, 0.435),
        vec3(0.114, 0.13, 0.272),
        0.036,
    );
    y.tube(
        STEEL,
        vec3(0.754, 0.67, 0.44),
        vec3(0.754, 0.796, 0.471),
        0.014,
    );
    y.pad(
        INK,
        vec3(0.754, 0.795, 0.471),
        vec3(0.081, 0.064, 0.127),
        0.029,
    );
}

fn lounge(y: &mut Yard) {
    // Port-side chaise and aft settee. The passage to the transom
    // stays on the same side as the swim-step grab rail.
    y.pad(
        PEARL,
        vec3(-0.181, 0.18, 3.284),
        vec3(1.311, 0.349, 1.476),
        0.077,
    );
    y.pad(
        PEARL,
        vec3(-0.615, 0.181, 2.116),
        vec3(0.474, 0.342, 0.962),
        0.068,
    );
    y.pad(
        SADDLE,
        vec3(-0.618, 0.386, 2.123),
        vec3(0.481, 0.124, 0.941),
        0.052,
    );
    y.pad(
        LINEN,
        vec3(-0.588, 0.439, 2.123),
        vec3(0.397, 0.042, 0.89),
        0.046,
    );
    y.pad(
        SADDLE,
        vec3(-0.799, 0.51, 2.18),
        vec3(0.126, 0.347, 1.14),
        0.064,
    );
    let q = Quat::from_rotation_x(0.162);
    y.pad(
        SADDLE,
        vec3(-0.168, 0.371, 2.88),
        vec3(1.331, 0.131, 0.665),
        0.061,
    );
    y.panel(
        SADDLE,
        vec3(-0.169, 0.571, 3.156),
        vec3(1.325, 0.472, 0.151),
        0.063,
        q,
    );
    for i in 0..3 {
        let x = -0.598 + i as f32 * 0.431;
        y.pad(
            LINEN,
            vec3(x, 0.421, 2.819),
            vec3(0.416, 0.068, 0.453),
            0.034,
        );
        y.panel(
            LINEN,
            vec3(x, 0.597, 3.076),
            vec3(0.416, 0.319, 0.076),
            0.035,
            q,
        );
        y.pad(
            LINEN,
            vec3(x, 0.427, 3.622),
            vec3(0.417, 0.152, 0.717),
            0.052,
        );
        for j in [-1., 0., 1.] {
            let p = vec3(x + 0.097 * j, 0.503, 3.622);
            y.tube(
                (3, 0xd0b99b),
                p - Vec3::Z * 0.266,
                p + Vec3::Z * 0.266,
                0.0021,
            );
        }
    }
    for (z, h) in [(3.48, 0.14), (3.841, 0.343)] {
        y.pad(PEARL, vec3(0.64, h * 0.5, z), vec3(0.341, h, 0.366), 0.026);
        for i in 0..5 {
            y.pad(
                (3, 0xb78859),
                vec3(0.511 + i as f32 * 0.062, h, z),
                vec3(0.057, 0.013, 0.316),
                0.006,
            );
        }
    }
    for s in SIDES {
        let ledge = vec3(s * 0.864, 0.376, 2.53);
        y.pad(PEARL, ledge, vec3(0.201, 0.081, 0.392), 0.044);
        for dz in [-0.085, 0.085] {
            cup(y, ledge + vec3(0., 0.041, dz));
        }
        let p = vec3(s * 0.829, 0.203, 1.829);
        let out = -Vec3::X * s;
        y.tube(INK, p - out * 0.063, p + out * 0.02, 0.109);
        y.hoop(STEEL, p + out * 0.021, out, 0.103, 0.007);
        for i in -4..=4 {
            let h = i as f32 * 0.021;
            let z = (0.0093 - h * h).sqrt();
            let k = p + out * 0.023 + Vec3::Y * h;
            y.tube(TRIM, k - Vec3::Z * z, k + Vec3::Z * z, 0.006);
        }
    }
}

pub(super) fn build(y: &mut Yard) {
    windscreen(y);
    controls(y);
    let hip = driver_seat().hip;
    for s in SIDES {
        chair(y, hip.with_x(s * hip.x));
    }
    lounge(y);
}
