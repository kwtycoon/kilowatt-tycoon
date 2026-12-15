//! Door, metering and mechanical hardware for a fictional service panel.
use super::*;
use std::f32::consts::PI;

const BODY: u32 = 0x929c9e;
const IVORY: u32 = 0xdad8cb;
const EDGE: u32 = 0x485761;
const SLATE: u32 = 0x22333d;
const SEAL: u32 = 0x151c22;
const CHROME: u32 = 0xd1cfc3;
const RED: u32 = 0xd73522;
const GOLD: u32 = 0xf9b537;

pub(super) fn enclosure(m: &mut Layers) {
    let p = &mut m.enamel;
    // Separate the cast footing, bent sheet skirt and recessed face.
    p.plate(
        vec3(0., 0.032, 0.),
        vec3(1.060, 0.064, 0.622),
        0.012,
        0x96958d,
    );
    p.plate(vec3(0., 0.094, 0.), vec3(0.968, 0.060, 0.548), 0.009, SLATE);
    p.plate(vec3(0., 0.342, 0.), vec3(0.835, 0.454, 0.447), 0.014, EDGE);
    p.plate(
        vec3(0., 0.339, 0.228),
        vec3(0.781, 0.369, 0.013),
        0.006,
        SEAL,
    );
    p.plate(
        vec3(0., 0.339, 0.234),
        vec3(0.769, 0.357, 0.015),
        0.006,
        0x818b8e,
    );
    for j in 0..6 {
        let y = 0.244 + j as f32 * 0.035;
        p.plate(vec3(0., y, 0.241), vec3(0.537, 0.017, 0.01), 0.005, SLATE);
        p.plate(
            vec3(0., y + 0.008, 0.25),
            vec3(0.54, 0.012, 0.024),
            0.005,
            BODY,
        );
    }
    p.plate(
        vec3(0., 1.197, -0.07),
        vec3(0.912, 1.268, 0.337),
        0.021,
        BODY,
    );
    p.plate(
        vec3(0., 1.185, 0.099),
        vec3(0.837, 1.174, 0.017),
        0.008,
        SLATE,
    );
    p.plate(
        vec3(0., 1.20, 0.107),
        vec3(0.802, 1.119, 0.022),
        0.008,
        IVORY,
    );
    for s in [-1., 1.] {
        // Form the return flange from four independent rails to retain the cavity.
        p.plate(
            vec3(s * 0.436, 1.198, 0.167),
            vec3(0.040, 1.25, 0.204),
            0.006,
            BODY,
        );
        p.plate(
            vec3(s * 0.428, 1.20, 0.268),
            vec3(0.029, 1.19, 0.012),
            0.004,
            SEAL,
        );
        p.plate(
            vec3(0., 1.20 + s * 0.594, 0.16),
            vec3(0.853, 0.068, 0.219),
            0.005,
            BODY,
        );
        p.plate(
            vec3(0., 1.20 + s * 0.581, 0.268),
            vec3(0.842, 0.018, 0.012),
            0.005,
            SEAL,
        );
        for y in [0.205, 0.475] {
            m.steel.screw(vec3(s * 0.341, y, 0.242), 0.011);
        }
        for y in [0.688, 0.892, 1.311, 1.683] {
            m.steel.screw(vec3(s * 0.378, y, 0.119), 0.009);
        }
        for z in [-0.20, 0.20] {
            m.steel.post(s * 0.441, z, 0.121, 0.134, 0.022, CHROME);
            m.steel.post(s * 0.441, z, 0.132, 0.15, 0.015, 0xa19e91);
        }
        // Sheltered side vents and channels, also visible during the walk up.
        for y in [0.75, 1.51] {
            p.plate(
                vec3(s * 0.457, y, -0.07),
                vec3(0.011, 0.288, 0.205),
                0.005,
                EDGE,
            );
            for j in 0..8 {
                p.plate(
                    vec3(s * 0.468, y + 0.033 * (j as f32 - 3.5), -0.07),
                    vec3(0.021, 0.017, 0.184),
                    0.006,
                    BODY,
                );
            }
        }
    }
    for y in [0.891, 1.301] {
        p.plate(vec3(0., y, 0.12), vec3(0.682, 0.006, 0.006), 0.002, BODY);
    }
    p.plate(vec3(0., 1.837, 0.), vec3(0.938, 0.024, 0.542), 0.006, EDGE);
    p.plate(
        vec3(0., 1.869, 0.012),
        vec3(0.976, 0.051, 0.603),
        0.01,
        0xd4d1c6,
    );
    m.steel.plate(
        vec3(0., 1.845, 0.309),
        vec3(0.978, 0.014, 0.019),
        0.005,
        CHROME,
    );
    for y in [0.785, 1.196, 1.615] {
        p.plate(
            vec3(HINGE.x, y, 0.273),
            vec3(0.037, 0.139, 0.042),
            0.005,
            EDGE,
        );
        m.steel
            .post(HINGE.x, HINGE.z, y - 0.079, y + 0.079, 0.011, CHROME);
        for s in [-1., 1.] {
            let yc = y + s * 0.057;
            m.steel
                .post(HINGE.x, HINGE.z, yc - 0.018, yc + 0.018, 0.017, 0xb1aea3);
        }
    }

    // The numbered branch labels use physical decals, no floating UI.
    p.plate(
        vec3(0., 1.698, 0.121),
        vec3(0.69, 0.093, 0.012),
        0.005,
        SLATE,
    );
    m.ink.label(
        vec3(0., 1.698, 0.128),
        vec2(0.666, 0.083),
        false,
        [0, 384, 1024, 128],
    );
    m.ink.label(
        vec3(0., 0.706, 0.119),
        vec2(0.664, 0.060),
        false,
        [0, 912, 1024, 112],
    );
    m.ink.label(
        vec3(-0.226, 0.798, 0.119),
        vec2(0.128, 0.064),
        false,
        [1792, 0, 256, 128],
    );
    for j in 0..8 {
        let x = 0.05 + j as f32 * 0.034;
        p.plate(
            vec3(x, 0.793, 0.123),
            vec3(0.021, 0.052, 0.012),
            0.005,
            EDGE,
        );
        p.plate(
            vec3(x, 0.796, 0.130),
            vec3(0.014, 0.040, 0.005),
            0.003,
            SEAL,
        );
    }

    // Mechanical meter with separate needle, and press-to-check indicator.
    for (p0, label) in [
        (GAUGE, [1792, 384, 256, 128]),
        (CHECK, [1536, 384, 256, 128]),
    ] {
        m.ink
            .label(vec3(p0.x, 1.587, 0.12), vec2(0.128, 0.053), false, label);
    }
    p.plate(
        GAUGE - Vec3::Z * 0.028,
        vec3(0.168, 0.168, 0.052),
        0.011,
        SLATE,
    );
    m.ink.label(
        GAUGE - Vec3::Z * 0.001,
        Vec2::splat(0.147),
        false,
        [1536, 512, 256, 256],
    );
    m.steel
        .disc(GAUGE + Vec3::Z * 0.004, 0.009, 0.012, 0x525f5e);
    for (depth, radius, h, rgb) in [
        (0.132, 0.071, 0.034, EDGE),
        (0.156, 0.059, 0.018, SEAL),
        (0.173, 0.045, 0.023, 0x324349),
    ] {
        p.disc(vec3(CHECK.x, CHECK.y, depth), radius, h, rgb);
    }
    m.steel
        .disc(vec3(CHECK.x, CHECK.y, 0.148), 0.066, 0.021, CHROME);
    p.disc(CHECK - Vec3::Z * 0.003, 0.038, 0.003, 0x64818e);
}

fn tick(p: &mut Batch, pos: Vec3, color: u32) {
    let knee = pos + vec3(-0.005, -0.012, 0.);
    p.rod(pos + vec3(-0.02, 0.001, 0.), knee, 0.004, color);
    p.rod(knee, pos + vec3(0.019, 0.016, 0.), 0.004, color);
}

pub(super) fn needle() -> Layers {
    let mut m = Layers::default();
    m.enamel
        .rod(Vec3::Z * 0.002, vec3(0., 0.049, 0.002), 0.002, RED);
    m
}

pub(super) fn check_light() -> Layers {
    let mut m = Layers::default();
    m.lit.disc(Vec3::Z * 0.005, 0.04, 0.002, 0x15ec9a);
    tick(&mut m.lit, Vec3::Z * 0.007, 0x15332b);
    m
}

pub(super) fn door(numbers: [Option<usize>; 2]) -> Layers {
    let mut m = Layers::default();
    let p = &mut m.enamel;
    let center = -HINGE.x;
    p.plate(
        vec3(center, 0., 0.),
        vec3(0.874, 1.192, 0.041),
        0.008,
        0xa6afb0,
    );
    p.plate(
        vec3(center, 0., 0.021),
        vec3(0.825, 1.134, 0.016),
        0.007,
        0xb4bcba,
    );
    p.plate(
        vec3(center, 0., -0.025),
        vec3(0.810, 1.125, 0.013),
        0.005,
        EDGE,
    );
    p.plate(
        vec3(center, 0., -0.03),
        vec3(0.782, 1.095, 0.011),
        0.004,
        BODY,
    );
    for y in [-0.414, 0., 0.414] {
        p.plate(vec3(0.039, y, 0.02), vec3(0.089, 0.069, 0.017), 0.006, EDGE);
        for x in [0.034, 0.065] {
            m.steel.screw(vec3(x, y, 0.03), 0.009);
        }
        m.steel.post(0., 0., y - 0.031, y + 0.031, 0.017, 0x9da3a1);
    }
    // Directory is riveted to the back of the leaf. Bay numbers are read
    // from inside, so the first branch is on the higher local X side.
    let directory = vec3(center, 0.071, -0.042);
    p.plate(
        directory + Vec3::Z * 0.0035,
        vec3(0.526, 0.655, 0.006),
        0.003,
        SLATE,
    );
    m.ink
        .label(directory, vec2(0.49, 0.6125), true, [1024, 384, 512, 640]);
    // Print only the branches present. From the outside the same pair of
    // numbered plates identifies the right cabinet before the door opens.
    let span = if numbers[1].is_some() { 0.134 } else { 0. };
    if span > 0. {
        let line = directory + vec3(0., 0.052, -0.0005);
        p.block(line.to_array(), [span * 2. + 0.009, 0.009, 0.001], 0x102430);
    }
    for (s, id) in [1., -1.].into_iter().zip(numbers) {
        if let Some(id) = id {
            let stem = directory + vec3(s * span, 0.029, -0.0005);
            p.block(stem.to_array(), [0.009, 0.046, 0.001], 0x102430);
            m.ink
                .number(directory + vec3(s * span, -0.062, -0.001), 0.161, true, id);
            let plate = vec3(center - s * span, 0.130, 0.030);
            p.plate(plate, vec3(0.227, 0.077, 0.01), 0.004, SLATE);
            m.ink.label(
                plate + vec3(-0.055, 0., 0.006),
                vec2(0.097, 0.055),
                false,
                [960, 256, 256, 128],
            );
            m.ink
                .number(plate + vec3(0.051, 0., 0.006), 0.095, false, id);
        }
        m.steel.plate(
            directory + vec3(s * 0.243, 0.28, -0.003),
            vec3(0.039, 0.075, 0.012),
            0.003,
            CHROME,
        );
        p.plate(
            vec3(center + s * 0.313, -0.025, -0.044),
            vec3(0.021, 0.89, 0.02),
            0.006,
            EDGE,
        );
        for z in [0.032, -0.039] {
            for y in [-0.522, 0.52] {
                m.steel.screw(vec3(center + s * 0.349, y, z), 0.009);
            }
        }
    }
    m.ink.label(
        vec3(center, -0.392, -0.037),
        vec2(0.228, 0.152),
        true,
        [768, 0, 384, 256],
    );

    m.ink.label(
        vec3(center, 0.319, 0.030),
        vec2(0.644, 0.214),
        false,
        [0, 0, 768, 256],
    );
    m.ink.label(
        vec3(center, -0.049, 0.030),
        vec2(0.286, 0.19),
        false,
        [768, 0, 384, 256],
    );
    m.ink.label(
        vec3(0.211, -0.315, 0.03),
        vec2(0.154, 0.077),
        false,
        [1792, 0, 256, 128],
    );
    m.ink.label(
        vec3(center, -0.44, 0.03),
        vec2(0.706, 0.077),
        false,
        [0, 912, 1024, 112],
    );
    // Die-cast pull and captive barrel, in the same local frame as target().
    p.plate(
        HANDLE - Vec3::Z * 0.024,
        vec3(0.066, 0.247, 0.032),
        0.011,
        SLATE,
    );
    for y in [-0.091, 0.091] {
        m.steel.plate(
            HANDLE + Vec3::Y * y,
            vec3(0.033, 0.024, 0.038),
            0.006,
            CHROME,
        );
    }
    m.steel.plate(
        HANDLE + Vec3::Z * 0.017,
        vec3(0.031, 0.203, 0.024),
        0.008,
        0xacaea9,
    );
    p.plate(
        HANDLE + Vec3::Z * 0.029,
        vec3(0.028, 0.148, 0.009),
        0.004,
        EDGE,
    );
    m.steel
        .disc(HANDLE + vec3(0., -0.151, -0.021), 0.019, 0.013, CHROME);
    p.block([HANDLE.x, -0.151, 0.039], [0.017, 0.004, 0.003], SEAL);
    m
}

pub(super) fn branch(m: &mut Layers, index: usize, present: bool, number: Option<usize>) {
    let p = &mut m.enamel;
    let c = axle(index);
    let base = vec3(c.x, c.y, 0.123);
    // A blanking plate has no live handle or bay label.
    p.plate(base, vec3(0.342, 0.192, 0.021), 0.009, EDGE);
    for dx in [-0.154, 0.154] {
        for dy in [-0.08, 0.08] {
            m.steel.screw(base + vec3(dx, dy, 0.011), 0.006);
        }
    }
    if !present {
        p.plate(
            base + Vec3::Z * 0.012,
            vec3(0.277, 0.167, 0.018),
            0.009,
            BODY,
        );
        if index == 2 {
            m.ink.label(
                base + Vec3::Z * 0.022,
                vec2(0.202, 0.135),
                false,
                [768, 0, 384, 256],
            );
        } else {
            m.ink.label(
                base + Vec3::Z * 0.022,
                vec2(0.162, 0.076),
                false,
                [1792, 128, 256, 128],
            );
        }
        return;
    }
    p.plate(
        base + Vec3::Z * 0.01,
        vec3(0.306, 0.177, 0.023),
        0.01,
        SLATE,
    );
    let cap = base + vec3(0., 0.132, 0.);
    p.plate(cap, vec3(0.252, 0.075, 0.016), 0.006, SLATE);
    if let Some(number) = number {
        m.ink.label(
            cap + vec3(-0.055, 0., 0.009),
            vec2(0.108, 0.056),
            false,
            [960, 256, 256, 128],
        );
        m.ink
            .number(cap + vec3(0.059, 0., 0.009), 0.098, false, number);
    } else {
        m.ink.label(
            cap + Vec3::Z * 0.009,
            vec2(0.212, 0.062),
            false,
            [1216, 256, 384, 128],
        );
    }
    p.plate(c - Vec3::Z * 0.012, vec3(0.126, 0.171, 0.027), 0.009, SEAL);
    for (s, x) in [(1., 1792), (-1., 1920)] {
        m.ink.label(
            c + vec3(-0.117, s * 0.043, -0.015),
            Vec2::splat(0.067),
            false,
            [x, 512, 128, 128],
        );
        p.plate(
            c + vec3(s * 0.048, 0., 0.004),
            vec3(0.016, 0.147, 0.026),
            0.005,
            EDGE,
        );
    }
    m.steel
        .rod(c - Vec3::X * 0.061, c + Vec3::X * 0.061, 0.014, CHROME);
    m.steel
        .disc(c + vec3(0.104, 0., -0.011), 0.028, 0.019, CHROME);
    p.disc(c + vec3(0.104, 0., -0.001), 0.021, 0.008, 0x624430);
}

pub(super) fn lever() -> Layers {
    let mut m = Layers::default();
    m.enamel.plate(
        vec3(0., 0., 0.036),
        vec3(0.068, 0.035, 0.079),
        0.008,
        0x9c2720,
    );
    m.enamel.plate(
        GRIP - Vec3::Z * 0.009,
        vec3(0.104, 0.042, 0.031),
        0.009,
        RED,
    );
    for j in -4..=4 {
        m.enamel.plate(
            GRIP + vec3(j as f32 * 0.0105, 0., 0.007),
            vec3(0.006, 0.026, 0.005),
            0.002,
            0xff5941,
        );
    }
    m.steel.disc(EYE, 0.012, 0.009, CHROME);
    m.enamel.disc(EYE + Vec3::Z * 0.004, 0.006, 0.002, SEAL);
    m
}

pub(super) fn lamp() -> Layers {
    let mut m = Layers::default();
    let center = vec3(0.104, 0., 0.004);
    m.lit.disc(center, 0.019, 0.004, 0xce6217);
    m.lit.disc(center + Vec3::Z * 0.002, 0.016, 0.004, GOLD);
    m.lit
        .disc(center + vec3(-0.005, 0.005, 0.004), 0.006, 0.002, 0xffe78b);
    m
}

pub(super) fn outline() -> Layers {
    let mut m = Layers::default();
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let pt = vec3(x * 0.174, y * 0.100, -0.024);
            m.lit.rod(pt, pt - Vec3::Y * (y * 0.043), 0.004, 0x43eed3);
            m.lit.rod(pt, pt - Vec3::X * (x * 0.041), 0.004, 0x43eed3);
        }
    }
    m
}

pub(super) fn padlock() -> Layers {
    let mut m = Layers::default();
    // Chrome U rises from the body. Its apex passes through the lever eye.
    let mut last = vec3(-0.021, -0.04, LOCK.z);
    for i in 0..=14 {
        let angle = i as f32 * PI / 14.;
        let next = LOCK
            + vec3(
                -0.021 * angle.cos(),
                0.042 + 0.021 * angle.sin(),
                -0.004 * angle.sin(),
            );
        m.steel.rod(last, next, 0.0047, CHROME);
        last = next;
    }
    m.steel
        .rod(last, vec3(0.021, -0.04, LOCK.z), 0.0047, CHROME);
    m.enamel.plate(LOCK, vec3(0.078, 0.068, 0.034), 0.009, RED);
    m.steel.plate(
        LOCK + Vec3::Y * 0.027,
        vec3(0.077, 0.009, 0.034),
        0.004,
        CHROME,
    );
    m.ink.label(
        LOCK + Vec3::Z * 0.018,
        vec2(0.061, 0.030),
        false,
        [1792, 640, 256, 128],
    );
    m.steel
        .disc(LOCK + vec3(0., -0.023, 0.016), 0.006, 0.005, 0xd8b86b);
    m.enamel
        .block([0., LOCK.y - 0.023, 0.023], [0.006, 0.0019, 0.002], SEAL);
    m
}

pub(super) fn tag() -> Layers {
    let mut m = Layers::default();
    m.enamel
        .plate(CARD, vec3(0.125, 0.197, 0.004), 0.002, 0xe2dfc5);
    m.steel.disc(EYELET, 0.008, 0.005, 0xe4ca84);
    m.enamel.disc(EYELET + Vec3::Z * 0.003, 0.004, 0.002, SEAL);
    m
}

pub(super) fn cord() -> Layers {
    let mut m = Layers::default();
    for s in [-1., 1.] {
        let bend = vec3(0.052, -0.008 + 0.011 * s, 0.023);
        m.enamel.rod(Vec3::ZERO, bend, 0.0019, 0xe9e3c7);
        m.enamel
            .rod(bend, EYELET + Vec3::Z * 0.004, 0.0022, 0xe9e3c7);
    }
    m
}

pub(super) fn signature(index: usize) -> Layers {
    let mut m = Layers::default();
    for side in [-1., 1.] {
        m.ink.label(
            CARD + Vec3::Z * (side * 0.0025),
            vec2(0.124, 0.196),
            side < 0.,
            [index * 256, 512, 256, 400],
        );
    }
    m
}
