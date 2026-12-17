//! Paired leaves keep the sweep inside the service pad. Coordinates are
//! relative to a hinge pin, including the back-facing rivets and card pocket.
use super::*;

pub(in super::super) fn door(b: Layout, numbers: &[usize], side: f32) -> Layers {
    let mut m = Layers::default();
    let p = &mut m.enamel;
    let w = b.width() * 0.5 - 0.039;
    let h = b.height() - 0.426;
    let x = -side * w * 0.5;
    let at = vec3(x, 0., 0.);
    p.plate(at, vec3(w, h, 0.057), 0.009, 0x889396);
    p.plate(
        at + Vec3::Z * 0.029,
        vec3(w - 0.041, h - 0.044, 0.017),
        0.007,
        0xb7bfba,
    );
    p.plate(
        at - Vec3::Z * 0.029,
        vec3(w - 0.051, h - 0.05, 0.013),
        0.005,
        SEAL,
    );
    p.plate(
        at - Vec3::Z * 0.035,
        vec3(w - 0.075, h - 0.077, 0.012),
        0.005,
        BODY,
    );
    for s in [-1., 1.] {
        p.plate(
            vec3(x + s * (w * 0.5 - 0.072), 0., -0.048),
            vec3(0.029, h - 0.212, 0.019),
            0.005,
            EDGE,
        );
        for t in [-1., 1.] {
            let pp = vec3(x + s * (w * 0.5 - 0.052), t * (h * 0.5 - 0.065), 0.);
            m.steel.screw(pp + Vec3::Z * 0.038, 0.009);
            m.steel.screw(pp - Vec3::Z * 0.042, 0.009);
        }
    }
    for y in [-0.33 * (h + 0.036), 0., 0.33 * (h + 0.036)] {
        p.plate(
            vec3(-side * 0.042, y, 0.031),
            vec3(0.092, 0.067, 0.025),
            0.005,
            EDGE,
        );
        for k in [0.031, 0.068] {
            m.steel.screw(vec3(-side * k, y, 0.045), 0.009);
        }
        m.steel.post(0., 0., y - 0.039, y + 0.039, 0.017, 0x9da3a1);
    }
    let label = |y| vec3(x, y, 0.038);
    let plaque = (w - 0.15).min(0.774);
    let center = label(h * 0.30);
    let (rect, ratio) = if side < 0. {
        let badge = if b.lineup {
            [1024, 2736, 1024, 224]
        } else if b.columns() == 2 {
            [0, 2736, 1024, 224]
        } else {
            [0, 2048, 1024, 224]
        };
        (badge, 224. / 1024.)
    } else {
        ([0, 1024 + b.plate() * 160, 1024, 160], 160. / 1024.)
    };
    p.plate(
        center,
        vec3(plaque + 0.023, plaque * ratio + 0.019, 0.014),
        0.005,
        SLATE,
    );
    m.ink.label(
        center + Vec3::Z * 0.008,
        vec2(plaque, plaque * ratio),
        false,
        rect,
    );
    p.plate(
        label(h * 0.42),
        vec3(w - 0.16, 0.023, 0.006),
        0.002,
        b.accent(),
    );
    if side < 0. {
        let danger = 0.267f32.min(w - 0.216);
        m.ink.label(
            label(0.056),
            vec2(danger, danger / 1.5),
            false,
            [768, 0, 384, 256],
        );
        m.ink.label(
            label(-0.173),
            vec2(0.179, 0.0895),
            false,
            [1536, 1024, 512, 256],
        );
    } else if let Some(&first) = numbers.first() {
        let c = label(0.042);
        let r = plaque.min(0.42);
        p.plate(c, vec3(r, r * 0.31, 0.012), 0.006, SLATE);
        let c = c + Vec3::Z * 0.007;
        m.ink.label(
            c - Vec3::X * (r * 0.302),
            vec2(r * 0.30, r * 0.144),
            false,
            [1536, 384, 256, 128],
        );
        if numbers.len() > 1 {
            m.ink.number(c, r * 0.206, false, first);
            m.ink.number(
                c + Vec3::X * r * 0.339,
                r * 0.206,
                false,
                *numbers.last().unwrap(),
            );
            p.plate(
                c + Vec3::X * r * 0.17,
                vec3(r * 0.075, 0.009, 0.004),
                0.002,
                IVORY,
            );
        } else {
            m.ink
                .number(c + Vec3::X * (r * 0.102), r * 0.26, false, first);
        }
        m.ink.label(
            label(-0.18),
            vec2(plaque.min(0.376), plaque.min(0.376) * 0.188),
            false,
            [1536, 2384, 512, 96],
        );
    }
    // Each leaf has its own pressed recess, louvres and warning tape.
    let vent = label(-h * 0.26);
    let length = w - 0.172;
    p.plate(vent, vec3(length, 0.168, 0.011), 0.005, EDGE);
    for j in 0..5 {
        p.plate(
            vent + vec3(0., 0.031 * (j as f32 - 2.), 0.012),
            vec3(length - 0.018, 0.021, 0.023),
            0.007,
            0x939e9d,
        );
    }
    m.ink.label(
        label(-h * 0.412),
        vec2(length, 0.043),
        false,
        [0, 912, 1024, 112],
    );
    grip(&mut m, b, side);
    pocket(&mut m, b, numbers, side, at, w);
    m
}

fn grip(m: &mut Layers, b: Layout, side: f32) {
    let handle = b.handle(side);
    let p = &mut m.enamel;
    p.plate(
        handle - Vec3::Z * 0.018,
        vec3(0.069, 0.32, 0.033),
        0.011,
        SLATE,
    );
    for y in [-0.098, 0.098] {
        m.steel.plate(
            handle + Vec3::Y * y,
            vec3(0.038, 0.027, 0.051),
            0.006,
            CHROME,
        );
    }
    m.steel.plate(
        handle + Vec3::Z * 0.025,
        vec3(0.033, 0.219, 0.023),
        0.009,
        0xccc9bd,
    );
    p.plate(
        handle + Vec3::Z * 0.037,
        vec3(0.031, 0.177, 0.009),
        0.004,
        EDGE,
    );
    m.steel
        .disc(handle + vec3(0., -0.133, 0.), 0.018, 0.014, CHROME);
    p.block([handle.x, -0.133, 0.065], [0.017, 0.004, 0.003], SEAL);
    // Captive rod and guides inside the door.
    m.steel.post(handle.x, -0.056, -0.586, 0.586, 0.008, CHROME);
    for y in [-0.51, 0., 0.51] {
        p.plate(
            vec3(handle.x, y, -0.053),
            vec3(0.039, 0.067, 0.032),
            0.008,
            EDGE,
        );
    }
}

fn pocket(m: &mut Layers, b: Layout, numbers: &[usize], side: f32, at: Vec3, w: f32) {
    let p = &mut m.enamel;
    let wide = (w - 0.207).min(0.56);
    let high = wide * 1.25;
    let sheet = at + vec3(0., 0.096, -0.056);
    p.plate(
        sheet + Vec3::Z * 0.006,
        vec3(wide + 0.034, high + 0.036, 0.011),
        0.004,
        SLATE,
    );
    let rect = if side < 0. {
        [1024, 384, 512, 640]
    } else {
        [1024, 1024, 512, 640]
    };
    m.ink.label(sheet, vec2(wide, high), true, rect);
    if side < 0. {
        let cols = b.columns();
        let rows = b.rows();
        let dx = wide * 0.876 / cols as f32;
        let dy = (high * 0.333 / rows as f32).min(high * 0.175);
        for i in 0..b.schedule.slots {
            let col = (i % cols) as f32 - (cols - 1) as f32 * 0.5;
            let row = (i / cols) as f32 - (rows - 1) as f32 * 0.5;
            let loc = sheet + vec3(-col * dx, -high * 0.068 - row * dy, -0.001);
            let size = (dx * 0.86).min(dy * 1.27);
            if let Some(&n) = numbers.get(i) {
                m.ink.number(loc, size, true, n);
            } else {
                p.plate(loc, vec3(size * 0.58, 0.004, 0.001), 0.0003, EDGE);
            }
        }
    } else {
        // The small diagram on the log is generated from the same installed
        // directory as the handles. A single strip fans out directly to bays.
        let rows = b.schedule.row_switches();
        let count = if rows == 0 { numbers.len() } else { rows };
        let pt = |x: f32, y: f32| sheet + vec3(-x * wide, y * wide, -0.001);
        let ink = &mut m.ink;
        ink.label(
            pt(0., 0.292),
            vec2(0.28, 0.074) * wide,
            true,
            [1536, 1280, 512, 128],
        );
        let pitch = (0.785 / count.max(1) as f32).min(0.32);
        let span = pitch * count.saturating_sub(1) as f32;
        let mut trace = |x, y, w, h| {
            p.block(pt(x, y).to_array(), [wide * w, wide * h, 0.0005], SLATE);
        };
        trace(0., 0.20, 0.009, 0.11);
        if count > 1 {
            trace(0., 0.145, span + 0.008, 0.009);
        }
        for (i, &n) in numbers.iter().take(count).enumerate() {
            let x = pitch * i as f32 - span * 0.5;
            let (label, number) = if rows > 0 {
                ([1216, 256, 384, 128], i + 1)
            } else {
                ([960, 256, 256, 128], n)
            };
            trace(x, 0.105, 0.009, 0.08);
            ink.label(pt(x, 0.032), vec2(0.138, 0.065) * wide, true, label);
            ink.number(pt(x, -0.055), 0.126 * wide, true, number);
        }
    }
    for s in [-1., 1.] {
        let clip = sheet + vec3(s * wide * 0.393, high * 0.5, -0.003);
        m.steel.plate(clip, vec3(0.038, 0.049, 0.01), 0.004, CHROME);
    }
    m.ink.label(
        at + vec3(0., -0.427, -0.042),
        vec2(0.211, 0.14),
        true,
        [768, 0, 384, 256],
    );
}
