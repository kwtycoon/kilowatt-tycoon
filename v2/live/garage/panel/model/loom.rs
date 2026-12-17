//! Dead-front covers over each horizontal wireway. The ribbed covers and
//! section joints are part of the fixed shell, never interactive components.
use super::*;

pub(super) fn install(m: &mut Layers, b: Layout) {
    let width = b.width() - 0.222;
    let cols = b.columns();
    let top = b.slot(0);
    let duct_top = top.translation.y + 0.212 * top.scale.x;
    let clear_top = b.height() - if b.rows() == 1 { 0.639 } else { 0.475 };
    duct(m, width, duct_top, clear_top);
    for row in 0..b.rows() {
        let at = b.slot(row * cols);
        let y = at.translation.y;
        let edge = y - 0.151 * at.scale.x;
        let next = if row + 1 < b.rows() {
            y - b.row_pitch() + 0.212 * at.scale.x
        } else {
            0.567
        };
        duct(m, width, next, edge);
        if b.lineup {
            for column in 1..cols {
                let x = (b.slot(column - 1).translation.x + b.slot(column).translation.x) * 0.5;
                let rail = vec3(x, y + 0.032 * at.scale.x, 0.118);
                let height = at.scale.x * 0.348;
                m.enamel
                    .plate(rail, vec3(0.021, height, 0.029), 0.005, SEAL);
                m.steel.plate(
                    rail + Vec3::Z * 0.016,
                    vec3(0.012, height, 0.009),
                    0.003,
                    0x879ba3,
                );
            }
        }
    }
}

fn duct(m: &mut Layers, width: f32, low: f32, high: f32) {
    let h = high - low;
    if h < 0.012 {
        return;
    }
    let plane = vec3(0., (low + high) * 0.5, 0.113);
    let p = &mut m.enamel;
    p.plate(plane, vec3(width, h, 0.024), 0.004, 0x151f26);
    p.plate(
        plane + Vec3::Z * 0.010,
        vec3(width - 0.005, h - 0.004, 0.016),
        0.004,
        0x637883,
    );
    for side in [-1., 1.] {
        m.steel.plate(
            plane + vec3(0., side * h * 0.365, 0.017),
            vec3(width - 0.012, (h * 0.115).min(0.005), 0.007),
            0.001,
            0x9eaba9,
        );
        m.steel.screw(
            plane + vec3(side * (width * 0.5 - 0.019), 0., 0.019),
            (h * 0.28).min(0.008),
        );
    }
    // Stamped stiffeners keep large unused areas visibly covered.
    if h >= 0.085 {
        for sign in [-1., 1.] {
            p.plate(
                plane + vec3(sign * width * 0.232, 0., 0.017),
                vec3(width * 0.376, 0.021, 0.01),
                0.004,
                0x52646e,
            );
        }
    }
}
