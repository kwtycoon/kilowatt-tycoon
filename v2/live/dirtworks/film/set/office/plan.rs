//! The dispatcher's expansion drawing foreshadows the punchline. Six
//! rectangles, survey contour lines and a grease-pencil mark over the office.
use super::*;
use crate::live::dirtworks::lettering;

const CYAN: u32 = 0xb6e6e5;
const RED: u32 = 0xe64023;

fn drawing(b: &mut Block) {
    let base = vec3(-0.031, 2.141, -1.344);
    let at = |x, y, z| base + vec3(x, y, z);
    let f = &mut b.paint;
    f.block(
        at(0.008, -0.017, -0.017).to_array(),
        [1.807, 1.207, 0.011],
        0x5c3921,
    );
    f.block(base.to_array(), [1.817, 1.218, 0.011], 0x215083);
    for i in -8..=8 {
        f.block(
            at(i as f32 * 0.1, 0., 0.006).to_array(),
            [0.002, 1.112, 0.002],
            0x3871a0,
        );
    }
    for i in -5..=5 {
        f.block(
            at(0., i as f32 * 0.1, 0.006).to_array(),
            [1.73, 0.002, 0.002],
            0x3871a0,
        );
    }
    for s in SIDES {
        f.block(
            at(0., 0.558 * s, 0.009).to_array(),
            [1.737, 0.008, 0.003],
            CYAN,
        );
        f.block(
            at(0.864 * s, 0., 0.009).to_array(),
            [0.008, 1.122, 0.003],
            CYAN,
        );
        f.block(
            at(0., s * 0.243, 0.012).to_array(),
            [1.589, 0.014, 0.003],
            WHITE,
        );
        // The irregular terraces of the dig appear in plan at the north edge.
        for j in 0..3 {
            let p = |i: f32| {
                at(
                    0.151 + i * 0.063,
                    0.372 + s * 0.029 + 0.039 * j as f32 + 0.043 * (i * 0.756).sin(),
                    0.012,
                )
            };
            for i in 0..10 {
                f.rod(p(i as f32), p(i as f32 + 1.), 0.003, 0x77aabd);
            }
        }
    }
    for i in 0..6 {
        let x = -0.627 + i as f32 * 0.251;
        let c = if i == 5 { 0xffd34f } else { CYAN };
        for s in SIDES {
            f.block(
                at(x + 0.101 * s, 0.006, 0.011).to_array(),
                [0.011, 0.374, 0.003],
                c,
            );
            f.block(at(x, s * 0.184, 0.011).to_array(), [0.213, 0.01, 0.003], c);
        }
        f.block(at(x, 0.143, 0.014).to_array(), [0.094, 0.034, 0.005], c);
    }
    // The red loop is deliberately imperfect, like a pen mark.
    let loop_pt = |a: f32| {
        at(
            0.635 + 0.185 * a.cos() + 0.009 * (2. * a).cos(),
            0.209 * a.sin() - 0.019 * a.cos(),
            0.027,
        )
    };
    for i in 0..31 {
        f.rod(
            loop_pt(i as f32 * 0.222),
            loop_pt((i + 1) as f32 * 0.222),
            0.016,
            RED,
        );
    }
    f.rod(
        at(0.267, -0.434, 0.039),
        at(0.536, -0.159, 0.039),
        0.018,
        RED,
    );
    for (x, y) in [(0.431, -0.196), (0.536, -0.266)] {
        f.rod(at(x, y, 0.039), at(0.536, -0.159, 0.039), 0.015, RED);
    }
    f.block(
        at(-0.204, -0.402, 0.024).to_array(),
        [1.078, 0.199, 0.008],
        RED,
    );
    for i in 0..6 {
        let x = -0.627 + i as f32 * 0.251;
        decal(
            b,
            &format!("{:02}", i + 1),
            at(x, -0.03, 0.018),
            vec2(0.162, 0.118),
            Quat::IDENTITY,
            WHITE,
        );
    }
    decal(
        b,
        "PHASE 2",
        at(-0.374, 0.396, 0.018),
        vec2(0.767, 0.155),
        Quat::IDENTITY,
        WHITE,
    );
    decal(
        b,
        lettering("YOU ARE HERE", "VOUS ÊTES ICI"),
        at(-0.2, -0.403, 0.034),
        vec2(0.953, 0.101),
        Quat::IDENTITY,
        0xfffdf0,
    );
    for s in SIDES {
        for edge in SIDES {
            b.fixtures.rod(
                at(0.839 * s, 0.545 * edge, 0.01),
                at(0.839 * s, 0.545 * edge, 0.042),
                0.024,
                if s == edge { RED } else { GOLD },
            );
        }
    }
}

fn roster(b: &mut Block, p: Vec3, i: usize) {
    let q = Quat::from_rotation_z(0.116 * (i as f32 * 2.049).sin());
    let mut panel = |x, y, z, w, h, c| {
        b.paint.add(
            Cuboid::default().into(),
            p + q * vec3(x, y, z),
            vec3(w, h, 0.004),
            q,
            c,
        )
    };
    let dark = if i % 2 == 1 { TEAL } else { 0x6b624c };
    panel(0.012, -0.009, -0.008, 0.314, 0.391, 0x6c4325);
    panel(
        0.,
        0.,
        0.,
        0.319,
        0.39,
        if i == 3 { 0xffc846 } else { IVORY },
    );
    panel(
        0.,
        0.129,
        0.005,
        0.283,
        0.041,
        if i == 4 { RED } else { TEAL },
    );
    for j in 0..7 {
        let y = 0.064 - 0.034 * j as f32;
        let w = 0.097 + 0.016 * ((i * 3 + j * 7) % 6) as f32;
        panel(-0.084 + w * 0.5, y, 0.005, w, 0.009, dark);
        panel(
            -0.118,
            y,
            0.005,
            0.021,
            0.018,
            if j % 3 == 0 { RED } else { TIN },
        );
    }
    b.fixtures.rod(
        p + vec3(0., 0.157, 0.),
        p + vec3(0., 0.157, 0.033),
        0.017,
        if i % 2 == 1 { RED } else { GOLD },
    );
}

pub(super) fn board(b: &mut Block) {
    let f = &mut b.fixtures;
    f.block([0.209, 2.141, -1.417], [3.434, 1.429, 0.068], 0xa07141);
    for s in SIDES {
        f.block(
            [0.209 + s * 1.708, 2.141, -1.383],
            [0.047, 1.443, 0.061],
            WOOD,
        );
        f.block(
            [0.209, 2.141 + 0.696 * s, -1.383],
            [3.462, 0.054, 0.062],
            0x754525,
        );
    }
    drawing(b);
    for (i, x) in [-1.216, 1.168, 1.641].into_iter().enumerate() {
        for j in 0..3 {
            roster(b, vec3(x, 1.693 + j as f32 * 0.441, -1.355), 3 * i + j);
        }
    }
    let f = &mut b.fixtures;
    let c = vec3(2.549, 2.556, -1.397);
    let q = Quat::from_rotation_x(FRAC_PI_2);
    for (r, z, m) in [
        (0.326, 0., INK),
        (0.309, 0.017, TIN),
        (0.293, 0.026, 0xfff2dc),
    ] {
        f.add(
            Cylinder::new(r, 0.071).mesh().resolution(42).build(),
            c + Vec3::Z * z,
            Vec3::ONE,
            q,
            m,
        );
    }
    for i in 0..12 {
        let angle = Quat::from_rotation_z(i as f32 * PI / 6.);
        f.add(
            Cuboid::default().into(),
            c + angle * vec3(0., 0.252, 0.065),
            vec3(0.017, 0.056, 0.008),
            angle,
            INK,
        );
    }
    let pin = c + Vec3::Z * 0.076;
    for (v, r, col) in [
        (vec3(-0.143, -0.071, 0.), 0.016, INK),
        (vec3(0.025, 0.216, 0.), 0.011, INK),
        (vec3(0.18, -0.117, 0.01), 0.007, RED),
    ] {
        f.rod(pin, pin + v, r, col);
    }
    f.rod(pin, pin + Vec3::Z * 0.018, 0.024, RED);
}
