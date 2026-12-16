//! Recessed wireways. Only occupied positions get a dressed loom.
//! Fixed parts bake into the same three draws as the cabinet shell.
use super::*;

pub(super) fn install(m: &mut Layers, b: Layout) {
    let width = b.width() - 0.222;
    let cols = b.columns();
    let top = b.slot(0);
    let duct_top = top.translation.y + 0.212 * top.scale.x;
    let clear_top = b.height() - 0.475;
    let y = if b.rows() == 1 {
        duct_top + 0.043
    } else {
        duct_top + (clear_top - duct_top) * 0.48
    };
    let h = if b.rows() == 1 {
        0.038
    } else {
        ((clear_top - duct_top) * 0.55).clamp(0.024, 0.075)
    };
    duct(m, width, y, h);
    for row in 0..b.rows() {
        let at = b.slot(row * cols);
        let scale = at.scale.x;
        let y = at.translation.y;
        let edge = y - 0.120 * scale;
        let next = if row + 1 < b.rows() {
            y - b.row_pitch() + 0.212 * scale
        } else {
            0.567
        };
        let gap = (edge - next).max(0.012);
        let high = (gap * 0.37).clamp(0.014, 0.066);
        let duct_center = next + high * 0.65;
        m.enamel.plate(
            vec3(0., (next + edge) * 0.5, 0.096),
            vec3(width, gap * 1.02, 0.007),
            0.003,
            0x16242d,
        );
        duct(m, width, duct_center, high);
        for index in row * cols..((row + 1) * cols).min(b.schedule.count) {
            let x = b.slot(index).translation.x;
            dress(m, x, edge, duct_center + high * 0.46, scale);
        }
        if row < b.schedule.row_switches() {
            let seat = b.mount(b.schedule.index(Circuit::Row(row)));
            dress(
                m,
                seat.translation.x,
                y - 0.12 * seat.scale.x,
                duct_center + high * 0.46,
                seat.scale.x,
            );
        }
    }
}

fn duct(m: &mut Layers, width: f32, y: f32, h: f32) {
    let plane = vec3(0., y, 0.113);
    let p = &mut m.enamel;
    p.plate(plane, vec3(width, h, 0.024), 0.004, 0x151f26);
    p.plate(
        plane + Vec3::Z * 0.010,
        vec3(width - 0.005, h * 0.92, 0.016),
        0.004,
        0x637883,
    );
    // The slots have the same pitch on narrow and wide cabinets.
    let n = (width / 0.58).round().max(1.) as usize;
    let span = (width - 0.078) / n as f32;
    for i in 0..n {
        let x = span * (i as f32 - (n - 1) as f32 * 0.5);
        m.ink.label(
            plane + vec3(x, 0., 0.019),
            vec2(span, h * 0.58),
            false,
            [1024, 1664, 1024, 128],
        );
    }
    for side in [-1., 1.] {
        m.steel.plate(
            plane + vec3(0., side * h * 0.415, 0.017),
            vec3(width - 0.012, (h * 0.115).min(0.005), 0.007),
            0.001,
            0x9eaba9,
        );
        m.steel.screw(
            plane + vec3(side * (width * 0.5 - 0.019), 0., 0.019),
            (h * 0.28).min(0.008),
        );
    }
}

fn dress(m: &mut Layers, x: f32, edge: f32, bottom: f32, scale: f32) {
    let drop = edge - bottom;
    if drop <= 0.005 {
        return;
    }
    let reach = drop.min(0.105 * scale);
    let collar = vec3(x, edge, 0.108 + 0.019 * scale);
    let width = 0.278 * scale;
    let p = &mut m.enamel;
    p.plate(
        collar + Vec3::Y * 0.005,
        vec3(width, 0.02, 0.031),
        0.004,
        0x1a222a,
    );
    // Relaxed arcs, coloured cable jackets and compression sleeves at both ends.
    for (j, jacket) in [0x20292f, 0x415364, 0x783e2f, 0x1f3039]
        .into_iter()
        .enumerate()
    {
        let dx = scale * (j as f32 - 1.5) * 0.056;
        let pos = collar + Vec3::X * dx;
        let radius = 0.0125 * scale;
        let curve = |t: f32| {
            pos + vec3(
                -dx * t * t * (reach / scale) * 2.9,
                -drop * t,
                (std::f32::consts::PI * t).sin() * reach * 0.245 - t * 0.005,
            )
        };
        let path = std::array::from_fn::<_, 11, _>(|i| curve(i as f32 / 10.));
        p.tube(&path, radius, jacket);
        p.tube(
            &[curve(-0.02), curve(0.12), curve(0.245)],
            radius * 1.32,
            0x111922,
        );
        p.tube(
            &[curve(0.75), curve(0.875), curve(1.08)],
            radius * 1.24,
            0x141f26,
        );
        if drop > 0.055 {
            p.rod(curve(0.80), curve(0.84), radius * 1.32, 0x37444c);
            p.rod(curve(0.89), curve(0.935), radius * 1.32, 0x37444c);
        }
        if drop > 0.032 {
            let stripe = if j == 1 { 0x718f9a } else { 0xadaea0 };
            p.rod(curve(0.27), curve(0.36), radius * 1.09, stripe);
        }
    }
}
