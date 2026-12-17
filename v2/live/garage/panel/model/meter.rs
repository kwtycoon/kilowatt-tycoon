//! The utility gauge and charger output measure different sides of the site.
//! Each LED segment is an instance of the same little light pipe.
use super::*;

const RECESSED: u32 = 0x0a141a;
const GHOST: u32 = 0x1b372f;
const DARK: u32 = 0x141f27;
const SIGNAL: u32 = 0x93ffcf;
const PITCH: f32 = 0.043;
const STEP: f32 = 0.0276;
const HALF_STROKE: f32 = 0.0049;

// One flat, tapered light pipe. The previous 5.8 mm strips could disappear
// between pixel centres on a 1× phone. Keep the stroke wide and bevel the
// ends so adjacent bars need no overlapping coplanar faces.
fn pipe() -> Mesh {
    use bevy::{
        asset::RenderAssetUsages,
        mesh::{Indices, PrimitiveTopology},
    };
    let tip = STEP * 0.5 - 0.0008;
    let y = HALF_STROKE;
    let x = tip - y;
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-tip, 0., 0.],
            [-x, -y, 0.],
            [x, -y, 0.],
            [tip, 0., 0.],
            [x, y, 0.],
            [-x, y, 0.],
        ],
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0f32, 0., 1.]; 6])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0f32; 2]; 6])
    .with_inserted_indices(Indices::U32(vec![0, 1, 5, 5, 1, 2, 2, 4, 5, 2, 3, 4]))
}

fn display(b: Layout) -> Vec3 {
    let g = b.gauge();
    g - vec3(if b.columns() == 2 { 0.255 } else { 0.286 }, 0.018, 0.011)
}

pub(in super::super) fn segment() -> Layers {
    let mut m = Layers::default();
    m.lit
        .add(pipe(), Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, SIGNAL);
    m
}

pub(in super::super) fn led(b: Layout, digit: usize, bar: usize) -> Transform {
    let (x, y, vertical) = [
        (0., 1., false),
        (0.5, 0.5, true),
        (0.5, -0.5, true),
        (0., -1., false),
        (-0.5, -0.5, true),
        (-0.5, 0.5, true),
        (0., 0., false),
    ][bar];
    let scale = if b.columns() == 2 { 0.86 } else { 1. };
    let pos = display(b) + vec3((2. - digit as f32) * PITCH + x * STEP, y * STEP, 0.002) * scale;
    Transform::from_translation(pos)
        .with_scale(Vec3::splat(scale))
        .with_rotation(Quat::from_rotation_z(if vertical { PI * 0.5 } else { 0. }))
}

pub(in super::super) fn lit(kw: f32, place: usize, bar: usize) -> bool {
    const DIGITS: [u8; 10] = [0x3f, 6, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 7, 0x7f, 0x6f];
    let number = kw.round().clamp(0., 99_999.) as usize / 10_usize.pow(place as u32);
    (number != 0 || place == 0) && (DIGITS[number % 10] & (1 << bar)) != 0
}

pub(in super::super) fn needle() -> Layers {
    let mut m = Layers::default();
    m.enamel.rod(
        vec3(0., -0.014, 0.002),
        vec3(0., 0.055, 0.002),
        0.0021,
        0xde4125,
    );
    m
}

fn instruments(m: &mut Layers, b: Layout) {
    let p = &mut m.enamel;
    let g = b.gauge();
    p.plate(
        g - Vec3::Z * 0.028,
        vec3(0.201, 0.201, 0.044),
        0.013,
        RECESSED,
    );
    m.steel
        .plate(g - Vec3::Z * 0.012, vec3(0.187, 0.187, 0.02), 0.008, CHROME);
    p.plate(g - Vec3::Z * 0.006, vec3(0.178, 0.178, 0.009), 0.004, SLATE);
    m.ink.label(
        g - Vec3::Z * 0.001,
        Vec2::splat(0.164),
        false,
        [1536, 512, 256, 256],
    );
    m.steel.disc(g + Vec3::Z * 0.004, 0.0105, 0.011, 0x43575e);
    p.disc(g + Vec3::Z * 0.010, 0.006, 0.003, SEAL);
    let at = display(b);
    let width = if b.columns() == 2 { 0.214 } else { 0.253 };
    p.plate(
        at + vec3(0., 0.023, -0.023),
        vec3(width, 0.18, 0.041),
        0.008,
        RECESSED,
    );
    p.plate(
        at + vec3(0., 0.023, -0.009),
        vec3(width - 0.009, 0.171, 0.014),
        0.007,
        EDGE,
    );
    p.plate(
        at + vec3(0., 0.023, -0.005),
        vec3(width - 0.019, 0.16, 0.006),
        0.003,
        SLATE,
    );
    m.ink.label(
        at + vec3(0., 0.078, 0.),
        vec2(0.119, 0.034),
        false,
        [1600, 256, 448, 128],
    );
    m.lit.plate(
        at - Vec3::Z * 0.003,
        vec3(width - 0.031, 0.095, 0.005),
        0.002,
        0x0b1917,
    );
    let unlit = pipe();
    for place in 0..5 {
        for i in 0..7 {
            let t = led(b, place, i);
            m.lit.add(
                unlit.clone(),
                t.translation - Vec3::Z * 0.0017,
                t.scale,
                t.rotation,
                GHOST,
            );
        }
    }
    for sign in [-1., 1.] {
        m.steel.screw(
            at + vec3(sign * (width * 0.5 - 0.022), 0.078, -0.001),
            0.006,
        );
    }
}

pub(in super::super) fn meter(m: &mut Layers, b: Layout, bus_amps: u16) {
    let g = b.gauge();
    let width = b.width() - 0.218;
    let ctr = vec3(0., g.y, 0.105);
    let p = &mut m.enamel;
    p.plate(
        ctr - Vec3::Z * 0.006,
        vec3(width, 0.334, 0.015),
        0.007,
        SEAL,
    );
    p.plate(ctr, vec3(width - 0.018, 0.315, 0.011), 0.005, 0x273b44);
    for sign in [-1., 1.] {
        for t in [-1., 1.] {
            m.steel.screw(
                ctr + vec3(sign * (width * 0.5 - 0.019), 0.136 * t, 0.006),
                0.008,
            );
        }
        m.steel.plate(
            ctr + vec3(0., 0.151 * sign, 0.007),
            vec3(width - 0.088, 0.004, 0.008),
            0.002,
            0x677679,
        );
    }
    let main = b.mount(b.schedule.count).translation;
    let vx = main.x + 0.16;
    p.plate(
        vec3(vx, g.y, 0.115),
        vec3(0.012, 0.281, 0.014),
        0.004,
        0x101f29,
    );
    p.plate(vec3(vx, g.y, 0.123), vec3(0.005, 0.261, 0.006), 0.002, GOLD);
    let compact = b.columns() == 2;
    let sticker = if compact {
        display(b) + vec3(0., -0.100, -0.02)
    } else {
        vec3(vx + 0.112, g.y + 0.018, 0.123)
    };
    p.plate(sticker, vec3(0.194, 0.089, 0.021), 0.005, DARK);
    m.ink.label(
        sticker + vec3(0., 0.024, 0.011),
        vec2(0.085, 0.025),
        false,
        [0, 2960, 512, 112],
    );
    ratings::amps(
        &mut m.ink,
        sticker + vec3(0., -0.014, 0.011),
        0.155,
        bus_amps,
    );
    if !compact {
        m.ink.label(
            sticker + vec3(0., -0.077, 0.),
            vec2(0.179, 0.043),
            false,
            [1536, 1536, 512, 128],
        );
    }
    let left = vx + 0.252;
    let right = display(b).x - 0.167;
    let size = if compact {
        0.576
    } else {
        (right - left).min(0.79)
    };
    let label = if compact {
        vec3(0., g.y - 0.268, 0.128)
    } else {
        vec3((left + right) * 0.5, g.y, 0.128)
    };
    let height = size / 6.4;
    p.plate(
        label - Vec3::Z * 0.016,
        vec3(size + 0.036, height + 0.042, 0.025),
        0.006,
        DARK,
    );
    m.steel.plate(
        label - Vec3::Z * 0.005,
        vec3(size + 0.019, height + 0.023, 0.015),
        0.006,
        0x8c9d9d,
    );
    m.ink.label(
        label + Vec3::Z * 0.004,
        vec2(size, height),
        false,
        [0, 1024 + b.plate() * 160, 1024, 160],
    );
    p.plate(
        label - Vec3::Y * (height * 0.5 + 0.021),
        vec3(size + 0.01, 0.008, 0.012),
        0.003,
        b.accent(),
    );
    if !compact {
        for side in [-1., 1.] {
            let space = ((right - left - size) * 0.5 - 0.062).max(0.);
            for i in 0..(space / 0.022) as usize {
                let x = label.x + side * (size * 0.5 + 0.049 + 0.022 * i as f32);
                p.plate(vec3(x, g.y, 0.112), vec3(0.012, 0.126, 0.007), 0.003, SEAL);
            }
        }
    }
    instruments(m, b);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn display_fits_the_lens_and_survives_phone_sampling() {
        let pipe = pipe();
        let vertices = pipe
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .unwrap()
            .as_float3()
            .unwrap();
        for slots in [2, 6, 8, 12, 24, 36] {
            let layout = Layout {
                schedule: Board::new(slots, slots, 0),
                ..default()
            };
            let width = if layout.columns() == 2 { 0.214 } else { 0.253 } - 0.031;
            for pos in 0..5 {
                for i in 0..7 {
                    let t = led(layout, pos, i);
                    let mut min = Vec2::splat(f32::INFINITY);
                    let mut max = -min;
                    for &v in vertices {
                        let p = (t.transform_point(Vec3::from(v)) - display(layout)).truncate();
                        min = min.min(p);
                        max = max.max(p);
                        assert!(p.x.abs() < width * 0.5 && p.y.abs() < 0.0475);
                    }
                    // First Street fills ~130 px per metre at 844×390.
                    assert!((max - min).min_element() * 120. >= 1.);
                }
            }
        }
    }

    #[test]
    fn display_rounds_real_kw_and_blanks_unused_positions() {
        let read = |kw, place| (0..7).fold(0, |mask, i| mask | (u8::from(lit(kw, place, i)) << i));
        assert_eq!(read(0., 0), 0x3f);
        assert_eq!(read(0., 1), 0);
        assert_eq!(read(79.8, 1), 0x7f);
        assert_eq!(read(79.8, 0), 0x3f);
        assert_eq!(read(12345., 4), 6);
        assert_eq!(read(-0.4, 0), 0x3f);
    }
}
