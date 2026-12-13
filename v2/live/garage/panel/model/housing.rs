//! Fixed cabinet, weatherproof plinth and the rails behind each bank.
use super::*;

pub(in super::super) fn enclosure(m: &mut Layers, b: Layout) {
    let (w, h, y) = (b.width(), b.height(), b.center());
    let stack = h - 0.39;
    let p = &mut m.enamel;
    // Continuous folded shell, insulating liner, dark reveal and two lips
    // around the opening. Keep the backplate behind the removable modules.
    p.plate(
        vec3(0., y, -0.093),
        vec3(w - 0.046, stack, 0.348),
        0.016,
        BODY,
    );
    p.plate(
        vec3(0., y, 0.081),
        vec3(w - 0.094, stack - 0.084, 0.017),
        0.006,
        SEAL,
    );
    p.plate(
        vec3(0., y, 0.09),
        vec3(w - 0.158, stack - 0.136, 0.01),
        0.005,
        0x68767a,
    );
    for s in [-1., 1.] {
        let x = s * (w * 0.5 - 0.046);
        p.plate(vec3(x, y, -0.01), vec3(0.078, stack, 0.557), 0.009, BODY);
        p.plate(
            vec3(x - s * 0.036, y, 0.183),
            vec3(0.014, stack - 0.131, 0.169),
            0.006,
            EDGE,
        );
        p.plate(
            vec3(x, y, 0.282),
            vec3(0.032, stack - 0.037, 0.032),
            0.005,
            SEAL,
        );
        let yt = y + s * (stack * 0.5 - 0.045);
        p.plate(
            vec3(0., yt, 0.157),
            vec3(w - 0.148, 0.078, 0.222),
            0.008,
            BODY,
        );
        p.plate(
            vec3(0., yt, 0.282),
            vec3(w - 0.09, 0.029, 0.032),
            0.006,
            SEAL,
        );
        for t in [-1., 1.] {
            m.steel.screw(
                vec3(x + s * 0.028, y + t * (stack * 0.5 - 0.114), 0.269),
                0.008,
            );
        }
        // Side louvres have a recessed shadow behind each pressed vane.
        for level in [0.765, h - 0.343] {
            p.plate(
                vec3(s * w * 0.5, level, -0.044),
                vec3(0.014, 0.233, 0.313),
                0.005,
                SEAL,
            );
            for j in 0..7 {
                p.plate(
                    vec3(
                        s * (w * 0.5 + 0.009),
                        level + 0.032 * (j as f32 - 3.),
                        -0.044,
                    ),
                    vec3(0.026, 0.024, 0.302),
                    0.009,
                    0x879497,
                );
            }
        }
        for at in [-0.33 * stack, 0., 0.33 * stack] {
            let pivot = b.hinge(s) + Vec3::Y * at;
            p.plate(
                pivot - Vec3::Z * 0.048,
                vec3(0.038, 0.157, 0.077),
                0.006,
                EDGE,
            );
            m.steel.post(
                pivot.x,
                pivot.z,
                pivot.y - 0.082,
                pivot.y + 0.082,
                0.010,
                CHROME,
            );
            for dir in [-1., 1.] {
                let v = pivot.y + dir * 0.059;
                m.steel
                    .post(pivot.x, pivot.z, v - 0.018, v + 0.018, 0.017, 0x989d99);
            }
        }
    }
    // Drip edge, painted keyline and a continuous work light under the hood.
    p.plate(
        vec3(0., h + 0.005, 0.),
        vec3(w + 0.016, 0.041, 0.632),
        0.007,
        SLATE,
    );
    p.plate(
        vec3(0., h + 0.039, 0.014),
        vec3(w + 0.103, 0.055, 0.726),
        0.011,
        0xc7c9c2,
    );
    p.plate(
        vec3(0., h + 0.022, 0.371),
        vec3(w + 0.097, 0.026, 0.023),
        0.006,
        b.accent(),
    );
    m.steel.plate(
        vec3(0., h - 0.09, 0.22),
        vec3(w - 0.24, 0.023, 0.061),
        0.008,
        SLATE,
    );
    m.lit.plate(
        vec3(0., h - 0.101, 0.226),
        vec3(w - 0.29, 0.014, 0.046),
        0.006,
        0xfff3d7,
    );
    plinth(m, b);
    banks(m, b);
    loom::install(m, b);
    // The short last row at Dirtworks ends in solid steel. These are
    // permanent blanks, distinct from spare ways that can take a charger.
    for i in b.schedule.slots..b.rows() * b.columns() {
        let at = b.slot(i);
        let k = at.scale.x;
        let c = at.transform_point(vec3(0., 0.034, -0.022));
        m.enamel
            .plate(c, vec3(0.355, 0.320, 0.025) * k, 0.007 * k, EDGE);
        m.enamel.plate(
            c + Vec3::Z * (0.013 * k),
            vec3(0.341, 0.306, 0.016) * k,
            0.006 * k,
            0x76868b,
        );
        for y in [-1., 1.] {
            m.enamel.plate(
                c + vec3(0., y * 0.091, 0.021) * k,
                vec3(0.25, 0.013, 0.007) * k,
                0.003 * k,
                0x60727b,
            );
            for x in [-1., 1.] {
                m.steel
                    .screw(c + vec3(x * 0.144, y * 0.129, 0.022) * k, 0.009 * k);
            }
        }
    }
}

fn plinth(m: &mut Layers, b: Layout) {
    let w = b.width();
    let p = &mut m.enamel;
    p.plate(
        vec3(0., 0.035, 0.),
        vec3(w + 0.263, 0.07, 0.861),
        0.018,
        0xa6a394,
    );
    p.plate(
        vec3(0., 0.102, 0.),
        vec3(w + 0.037, 0.071, 0.68),
        0.011,
        SLATE,
    );
    p.plate(
        vec3(0., 0.258, 0.),
        vec3(w - 0.087, 0.289, 0.517),
        0.012,
        EDGE,
    );
    p.plate(
        vec3(0., 0.267, 0.26),
        vec3(w - 0.177, 0.215, 0.024),
        0.009,
        SEAL,
    );
    p.plate(
        vec3(0., 0.267, 0.271),
        vec3(w - 0.19, 0.202, 0.018),
        0.006,
        0x67747a,
    );
    let vents = if w > 1.5 { 2 } else { 1 };
    let gap = (w - 0.323) / vents as f32;
    for i in 0..vents {
        let x = gap * (i as f32 - (vents - 1) as f32 * 0.5);
        m.ink.label(
            vec3(x, 0.267, 0.281),
            vec2(gap * 0.84, 0.135),
            false,
            [1024, 1792, 1024, 256],
        );
        for j in [-1., 0., 1.] {
            p.plate(
                vec3(x, 0.267 + 0.043 * j, 0.285),
                vec3(gap * 0.88, 0.016, 0.023),
                0.006,
                0x859096,
            );
        }
    }
    for s in [-1., 1.] {
        for sign in [-1., 1.] {
            let x = s * (w * 0.5 - 0.053);
            let z = sign * 0.292;
            m.steel.post(x, z, 0.135, 0.15, 0.034, CHROME);
            m.steel.post(x, z, 0.15, 0.174, 0.021, EDGE);
            m.steel.screw(
                vec3(s * (w * 0.5 - 0.122), 0.267 + sign * 0.071, 0.282),
                0.011,
            );
        }
    }
}

fn banks(m: &mut Layers, b: Layout) {
    let w = b.width() - 0.212;
    let p = &mut m.enamel;
    let pitch = b.row_pitch();
    for j in 0..b.rows() {
        let mount = b.slot(j * b.columns());
        let y = mount.translation.y;
        if b.rows() > 1 {
            let x = -b.width() * 0.5 + 0.394;
            p.plate(
                vec3(x, y + 0.018, 0.105),
                vec3(0.026, pitch * 0.86, 0.023),
                0.005,
                EDGE,
            );
            p.plate(
                vec3(x, y + 0.018, 0.116),
                vec3(0.009, pitch * 0.74, 0.006),
                0.002,
                GOLD,
            );
            if j >= b.schedule.row_switches() {
                m.ink.label(
                    vec3(x - 0.146, y, 0.107),
                    vec2(0.186, 0.047),
                    false,
                    [1536, 1408, 512, 128],
                );
            }
        }
        let scale = mount.scale.x;
        let rail = vec3(0., y + 0.032 * scale, 0.097);
        p.plate(rail, vec3(w, 0.346 * scale, 0.01), 0.004, 0x31424c);
        p.plate(
            rail - Vec3::Y * (0.032 * scale) + Vec3::Z * 0.001,
            vec3(w - 0.018, 0.121 * scale, 0.011),
            0.004,
            0x0e181e,
        );
        m.steel.plate(
            rail + vec3(0., 0.171 * scale, 0.006),
            vec3(w - 0.012, 0.007, 0.013),
            0.002,
            0x849397,
        );
        for s in [-1., 1.] {
            m.steel.plate(
                vec3(0., y + 0.058 * scale * s, 0.103),
                vec3(w - 0.01, 0.008, 0.009),
                0.003,
                CHROME,
            );
            for x in [-w * 0.5 + 0.012, w * 0.5 - 0.012] {
                m.steel
                    .screw(vec3(x, y + 0.12 * scale * s + 0.032 * scale, 0.102), 0.006);
            }
        }
    }
    p.plate(vec3(0., 0.53, 0.116), vec3(w, 0.061, 0.04), 0.008, SLATE);
    // Repeat the printed tape rather than stretching the chevrons.
    let strips = if b.columns() > 2 { 3 } else { 2 };
    let d = (w - 0.095) / strips as f32;
    for j in 0..strips {
        m.ink.label(
            vec3((j as f32 - (strips - 1) as f32 * 0.5) * d, 0.53, 0.137),
            vec2(d, 0.041),
            false,
            [0, 912, 1024, 112],
        );
    }
    for side in [-1., 1.] {
        m.steel
            .screw(vec3((w * 0.5 - 0.023) * side, 0.53, 0.137), 0.008);
    }
}
