//! Painted clapboard over stone, with inset shop windows on the square.
//! The style varies by frontage. Parts share the district material batches.
use super::*;

pub(super) fn build(h: &House, index: usize) -> Block {
    let mut b = Block::default();
    let (w, d) = (h.width, h.depth);
    let eave = h.floors as f32 * 2.91 + 1.04;
    let shops = !h.shop.is_empty();
    let bays = (w / 2.98).round() as i32;
    let step = w / bays as f32;
    let center = |i| step * (i as f32 + 0.5) - w * 0.5;
    let cross = index % 3 == 1;
    let trim = if index % 4 == 1 { 0xf2d4a1 } else { LINEN };
    let inset = if shops { 1.55 } else { 0. };
    let base = if shops { 3.22 } else { 1.42 };
    let z = -(d + inset) * 0.5;
    b.stone.block(
        [0., -0.64, z],
        [w + 0.14, 4.32, d - inset + 0.154],
        0x9e8677,
    );
    b.timber.block(
        [0., (base + eave) * 0.5, -d * 0.5],
        [w, eave - base + 0.05, d],
        h.trim,
    );
    b.stone
        .block([0., 2.42, z], [w + 0.09, 2.13, d - inset + 0.1], 0x978478);
    if shops {
        b.timber.block([0., 2.97, -0.727], [w, 0.78, 1.56], h.trim);
        for side in [-1., 1.] {
            b.stone.block(
                [side * (w * 0.5 - 0.069), 0.418, -0.764],
                [0.27, 5.816, 1.61],
                0xb5947f,
            );
        }
    }
    for y in [3.4, eave - 0.15, eave + 0.05] {
        b.walls
            .block([0., y, -d * 0.5], [w + 0.29, 0.174, d + 0.375], trim);
    }
    for side in [-1., 1.] {
        for z in [-0.08, 0.08 - d] {
            b.walls.block(
                [side * (w * 0.5 - 0.045), 0.5 * eave, z],
                [0.328, eave, 0.426],
                trim,
            );
        }
        let rot = Quat::from_rotation_y(side * FRAC_PI_2);
        for floor in 0..h.floors {
            for k in 0..3 {
                let at = vec3(
                    side * (w * 0.5 + 0.12),
                    2.17 + floor as f32 * 2.91,
                    -(k as f32 + 0.5) * d / 3.,
                );
                pane(
                    &mut b,
                    at,
                    rot,
                    1.21,
                    1.62,
                    trim,
                    (k + floor + index as u32) % 4 != 1,
                    false,
                );
            }
        }
    }
    // Deep reveals, divided lights and half-height shutters.
    for i in 0..bays {
        let x = center(i);
        for floor in 1..h.floors {
            let at = vec3(x, 2.21 + floor as f32 * 2.91, 0.054);
            let lit = (17 * i + 7 * floor as i32 + index as i32).rem_euclid(7) < 4;
            let tall = (index.is_multiple_of(2) || index == 3) && floor == 1;
            pane(
                &mut b,
                at,
                Quat::IDENTITY,
                1.31,
                if tall { 2.04 } else { 1.78 },
                trim,
                lit,
                true,
            );
            if tall {
                balcony(&mut b, x, at.y - 1.09, step * 0.77, h.roof);
            } else if shops {
                for s in [-1., 1.] {
                    b.paint
                        .block([x + s * 0.917, at.y, 0.066], [0.337, 1.61, 0.11], h.roof);
                    for light in [-0.58, 0.58] {
                        b.fixtures.block(
                            [x + s * 0.917, at.y + light, 0.136],
                            [0.28, 0.063, 0.058],
                            IRON,
                        );
                    }
                }
            }
        }
        let door = i == bays / 2;
        let span = if door { 1.52 } else { step - 0.47 };
        if shops {
            display::store(&mut b, h, x, step, span, door);
            continue;
        }
        pane(
            &mut b,
            vec3(x, if door { 1.31 } else { 1.59 }, 0.113),
            Quat::IDENTITY,
            span,
            if door { 2.6 } else { 2.02 },
            IRON,
            true,
            true,
        );
        if door {
            for s in [-1., 1.] {
                b.fixtures
                    .post(x + s * 0.17, 0.301, 0.87, 1.33, 0.025, GOLD);
            }
            b.stone
                .block([x, 0.054, 0.37], [2.24, 0.18, 0.803], 0xbc9b85);
        }
    }
    if shops {
        // Rows of siding catch the afternoon light over striped canvas.
        let count = ((eave - 3.51) / 0.235) as usize;
        for j in 0..count {
            b.walls.block(
                [0., 3.62 + 0.235 * j as f32, 0.015],
                [w, 0.031, 0.038],
                h.trim,
            );
        }
        b.paint
            .block([0., 3.18, 0.179], [w - 0.17, 0.807, 0.32], h.roof);
        for y in [2.821, 3.535] {
            b.paint.block([0., y, 0.351], [w - 0.23, 0.04, 0.041], GOLD);
        }
        decal(
            &mut b,
            h.shop,
            vec3(0., 3.172, 0.353),
            vec2(w - 1.22, 0.496),
            Quat::IDENTITY,
            LINEN,
        );
        for i in 0..bays {
            if i == bays / 2 {
                continue;
            }
            let width = step * 0.92;
            for k in -2..=2 {
                let tint = if k % 2 == 0 { h.roof } else { LINEN };
                let x = center(i) + width * k as f32 / 5.;
                b.walls.add(
                    Cuboid::default().into(),
                    vec3(x, 2.483, 0.708),
                    vec3(width / 5., 0.086, 1.229),
                    Quat::from_rotation_x(0.358),
                    tint,
                );
                b.walls
                    .block([x, 2.192, 1.263], [width / 5., 0.202, 0.082], tint);
            }
            for side in [-1., 1.] {
                let x = center(i) + side * width * 0.42;
                b.fixtures
                    .rod(vec3(x, 1.928, 0.179), vec3(x, 2.25, 1.188), 0.034, IRON);
            }
        }
    }
    let rise = if cross { 3.87 } else { 2.98 };
    let ridge = vec3(0., eave + rise, -d * 0.5);
    roof(&mut b, ridge, w, d, rise, h.roof, index);
    if index != 0 || h.x < 0. {
        let n = if cross { 1 } else { (w / 4.55).round() as i32 };
        let spacing = w / n as f32;
        let size = if cross { w.min(11.) * 0.54 } else { 2.39 };
        for k in 0..n {
            let x = (k as f32 + 0.5) * spacing - 0.5 * w;
            dormer(
                &mut b,
                vec3(x, eave - 0.11, -0.19),
                size,
                if cross { 2.16 } else { 1.51 },
                h,
            );
        }
    }
    let x = if index % 2 == 1 { -0.34 * w } else { 0.31 * w };
    let p = ridge + vec3(x, 0.06, -1.45);
    b.brick.block(p.to_array(), [0.967, 3.51, 0.953], 0xc5977a);
    b.fixtures
        .block((p + Vec3::Y * 1.781).to_array(), [1.24, 0.196, 1.23], IRON);
    b.walls.block(
        (p + Vec3::Y * 1.956).to_array(),
        [1.211, 0.186, 1.204],
        SNOW,
    );
    b.fixtures.post(p.x, p.z, p.y + 2., p.y + 2.41, 0.21, IRON);
    b
}

#[allow(clippy::too_many_arguments)]
fn pane(b: &mut Block, p: Vec3, q: Quat, w: f32, h: f32, trim: u32, lit: bool, detail: bool) {
    let panel = |batch: &mut Batch, x, y, depth, width, height, tint| {
        batch.add(
            Cuboid::default().into(),
            p + q * vec3(x, y, depth),
            vec3(width, height, 0.071),
            q,
            tint,
        );
    };
    panel(&mut b.walls, 0., 0., 0., w + 0.232, h + 0.204, trim);
    if lit {
        let gold = [0xfba644, 0xffdca1, 0xeb872b, 0xf8e3bc]
            [(p.x * 11. + p.y * 7. + p.z * 3.).abs() as usize % 4];
        panel(&mut b.windows, 0., 0., 0.034, w, h, gold);
        if detail {
            for side in [-1., 1.] {
                panel(
                    &mut b.paint,
                    side * w * 0.426,
                    0.,
                    0.053,
                    0.14 * w,
                    h,
                    0xc37e54,
                );
            }
        }
    } else {
        panel(&mut b.paint, 0., 0., 0.034, w, h, 0x30506b);
    }
    panel(&mut b.walls, 0., 0., 0.076, 0.067, h, IRON);
    if detail {
        panel(&mut b.walls, 0., h * 0.19, 0.075, w, 0.065, IRON);
        b.walls.add(
            Cuboid::default().into(),
            p + q * vec3(0., -0.5 * h - 0.038, 0.121),
            vec3(w + 0.38, 0.124, 0.217),
            q,
            SNOW,
        );
    }
}

fn balcony(b: &mut Block, x: f32, y: f32, w: f32, accent: u32) {
    for (dy, tint) in [(0., IRON), (0.12, SNOW)] {
        b.walls.block([x, y + dy, 0.563], [w, 0.148, 1.109], tint);
    }
    for i in -4..=4 {
        b.fixtures.block(
            [x + w * i as f32 * 0.116, y + 0.514, 1.027],
            [0.057, 0.819, 0.059],
            IRON,
        );
    }
    for (dy, tint) in [(0.94, accent), (1.024, SNOW)] {
        b.walls.block([x, y + dy, 1.025], [w, 0.103, 0.149], tint);
        for s in [-1., 1.] {
            b.walls
                .block([x + s * w * 0.466, y + dy, 0.54], [0.1, 0.101, 1.013], tint);
        }
    }
}

// Exposed standing seams just below the snow line keep the painted metal
// visible. Roof caps slide lower on the sheltered side of the ridge.
fn roof(b: &mut Block, top: Vec3, w: f32, d: f32, h: f32, tint: u32, index: usize) {
    let a = h.atan2(0.5 * d);
    let run = h.hypot(0.5 * d) + 0.64;
    for s in [-1., 1.] {
        let rot = Quat::from_rotation_x(s * a);
        let part = |x, y, f| top + rot * vec3(x, y, s * f * run);
        let span = w + 0.812;
        b.paint.add(
            Cuboid::default().into(),
            part(0., 0., 0.5),
            vec3(span, 0.286, run),
            rot,
            tint,
        );
        let snow = if s < 0. {
            0.87
        } else {
            0.45 + 0.084 * (index % 3) as f32
        };
        b.walls.add(
            Cuboid::default().into(),
            part(0., 0.186, snow * 0.5),
            vec3(span + 0.066, 0.235, run * snow + 0.152),
            rot,
            SNOW,
        );
        for k in 1..(w / 0.77) as i32 {
            b.paint.add(
                Cuboid::default().into(),
                part(w * 0.5 - k as f32 * 0.77, 0.135, 0.5),
                vec3(0.043, 0.096, run),
                rot,
                tint,
            );
        }
        b.walls.block(
            part(0., -0.16, 0.998).to_array(),
            [span + 0.12, 0.205, 0.138],
            LINEN,
        );
        let q = Quat::from_rotation_y(FRAC_PI_2 * s);
        b.walls.add(
            Triangle3d::new(vec3(-d * 0.5, -h, 0.), vec3(d * 0.5, -h, 0.), Vec3::ZERO).into(),
            top + Vec3::X * s * w * 0.5,
            Vec3::ONE,
            q,
            tint,
        );
    }
    b.walls
        .block(top.to_array(), [w + 0.91, 0.686, 0.477], SNOW);
}

fn dormer(b: &mut Block, base: Vec3, w: f32, h: f32, house: &House) {
    let peak = base + Vec3::Y * h;
    let rise = w * 0.417;
    let d = house.depth * 0.459;
    b.walls.block(
        (base + vec3(0., h * 0.5 - 0.16, -0.5 * d)).to_array(),
        [w, h + 0.36, d],
        house.trim,
    );
    b.walls.add(
        Triangle3d::new(
            vec3(-w * 0.5, 0., 0.),
            vec3(w * 0.5, 0., 0.),
            vec3(0., rise, 0.),
        )
        .into(),
        peak,
        Vec3::ONE,
        Quat::IDENTITY,
        house.trim,
    );
    let a = rise.atan2(w * 0.5);
    let run = rise.hypot(w * 0.5) + 0.258;
    for s in [-1., 1.] {
        let q = Quat::from_rotation_z(-s * a);
        let p = peak + vec3(0., rise, -0.5 * d + 0.19) + q * Vec3::X * run * 0.5 * s;
        for (y, tint) in [(0., house.roof), (0.163, SNOW)] {
            b.walls.add(
                Cuboid::default().into(),
                p + q * Vec3::Y * y,
                vec3(run + 0.12, 0.157, d + 0.52),
                q,
                tint,
            );
        }
    }
    pane(
        b,
        base + vec3(0., h * 0.55, 0.071),
        Quat::IDENTITY,
        1.176,
        h - 0.365,
        LINEN,
        true,
        true,
    );
}
