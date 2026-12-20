//! Give each amenity a recognisable roof from the normal station camera.
//! The tall features sit behind the signs on both approaches.
use super::*;

use kilowatt_tycoon::helpers::amenity::{ROOF_HEIGHT_M as DECK, ROOF_OVERHANG_M};

pub(super) fn build(house: &House, b: &mut Block) {
    let &House {
        x,
        z,
        w,
        d,
        accent,
        kind,
        ..
    } = house;
    if kind == AmenityDriverRestLounge {
        lodge(house, b);
        return;
    }
    let cover = if kind == AmenityRestaurant {
        0x435764
    } else {
        0x986035
    };
    b.walls.block(
        [x, DECK - 0.068, z],
        [w + ROOF_OVERHANG_M.x, 0.136, d + ROOF_OVERHANG_M.y],
        cover,
    );
    for s in [-1., 1.] {
        b.fixtures.block(
            [x + s * (w * 0.5 + 0.183), DECK, z],
            [0.116, 0.169, d + 0.38],
            accent,
        );
    }
    match kind {
        AmenityLoungeSnacks => terrace(house, b),
        AmenityRestaurant => diner(house, b),
        _ => unreachable!("non-amenity roof"),
    }
}

/// The icon faces up on a flat roof or follows the pitch of an angled fascia.
pub(super) fn medallion(house: &House, b: &mut Block, base: Vec3, q: Quat, scale: f32) {
    let up = |y| base + q * Vec3::Y * y * scale;
    b.fixtures
        .rod(up(-0.08), up(0.049), 2.2 * scale, house.accent);
    // Satin enamel keeps the pictogram readable even on the pitched lodge roof.
    let enamel = if house.kind == AmenityWifiRestrooms {
        &mut b.paint
    } else {
        &mut b.walls
    };
    enamel.rod(up(0.047), up(0.102), 2.073 * scale, house.trim);
    let mut icon = Batch::default();
    emblem(&mut icon, Vec3::ZERO, house.kind);
    if let Some(mesh) = icon.0 {
        b.windows.add(mesh, up(0.165), Vec3::splat(scale), q, IVORY);
    }
}

fn terrace(house: &House, b: &mut Block) {
    let &House {
        x, z, w, d, trim, ..
    } = house;
    let (rx, rz) = (w * 0.5 - 0.241, d * 0.5 - 0.263);
    for i in -15..=15 {
        b.walls.block(
            [x, DECK + 0.011, z + i as f32 * 0.372],
            [2. * rx, 0.022, 0.021],
            0x5c4030,
        );
    }
    // Timber deck with metal balustrades. Leave a gap around the stair door.
    for side in [-1., 1.] {
        for delta in -4_i32..=4 {
            b.fixtures.post(
                x + delta as f32 * rx / 4.,
                z + side * rz,
                DECK,
                5.26,
                0.041,
                trim,
            );
            if delta.abs() != 4 {
                b.fixtures.post(
                    x + side * rx,
                    z + delta as f32 * rz / 4.,
                    DECK,
                    5.26,
                    0.041,
                    trim,
                );
            }
        }
        for h in [4.59, 4.94, 5.26] {
            let color = if h > 5. { IVORY } else { IRON };
            b.fixtures
                .block([x, h, z + side * rz], [2. * rx, 0.066, 0.074], color);
            b.fixtures
                .block([x + side * rx, h, z], [0.074, 0.066, 2. * rz], color);
        }
        for offset in [-4.7, 0., 4.7] {
            planter(b, x + offset, DECK, z + side * (rz - 0.535));
        }
        let v = z + side * 3.18;
        table(b, x + 3.79, DECK, v);
        parasol(b, x + 3.79, v, if side > 0. { trim } else { GOLD });
        table(b, x - 4.51, DECK, z + side * 1.87);
    }
    // Open-sided cedar pergola with a shaded row of seats and glowing festoons.
    let bay = x - 4.54;
    for side in [-1., 1.] {
        let u = bay + side * 1.52;
        for end in [-1., 1.] {
            b.fixtures
                .block([u, DECK + 1.19, z + end * 3.54], [0.151, 2.38, 0.151], NAVY);
        }
        b.walls.block([u, DECK + 2.36, z], [0.18, 0.25, 7.71], OAK);
        planter(b, bay, DECK, z + side * 3.55);
    }
    for i in -7..=7 {
        let v = z + i as f32 * 0.53;
        b.walls
            .block([bay, DECK + 2.57, v], [3.81, 0.19, 0.29], CEDAR);
        if i % 2 == 0 {
            b.lights
                .post(bay + 1.52, v, DECK + 2.03, DECK + 2.24, 0.089, GOLD);
        }
    }
    // The rooftop café has an enclosed stair and a lit exit to the deck.
    let u = x + rx - 1.128;
    b.walls
        .block([u, DECK + 1.07, z], [1.864, 2.14, 3.444], trim);
    b.fixtures
        .block([u, DECK + 2.15, z], [2.103, 0.14, 3.706], MINT);
    for s in [-1., 1.] {
        for k in -3..=3 {
            b.walls.block(
                [u + 0.242 * k as f32, DECK + 1.07, z + 1.74 * s],
                [0.101, 2.08, 0.08],
                CEDAR,
            );
        }
        planter(b, u, DECK, z + s * 2.32);
    }
    b.fixtures
        .block([u - 0.944, 5.271, z], [0.068, 2.022, 1.095], IRON);
    b.windows
        .block([u - 0.994, 5.616, z], [0.056, 0.983, 0.815], 0x4a635b);
    b.lights
        .block([u - 1.012, 6.304, z], [0.067, 0.065, 1.141], IVORY);
    medallion(
        house,
        b,
        vec3(x - 0.32, DECK + 0.024, z),
        Quat::IDENTITY,
        1.18,
    );
}

fn parasol(b: &mut Block, x: f32, z: f32, color: u32) {
    b.fixtures
        .post(x, z, DECK + 0.78, DECK + 2.631, 0.036, IVORY);
    let top = vec3(x, DECK + 2.528, z);
    // Eight sloped, alternating canvas panels meet at the finial.
    for k in 0..8 {
        let q = Quat::from_rotation_y(k as f32 * std::f32::consts::FRAC_PI_4);
        let fabric = if k % 2 == 0 { color } else { 0xfff2c9 };
        let slope = q * Quat::from_rotation_x(0.322);
        let triangle = Triangle3d::new(Vec3::ZERO, vec3(-0.582, 0., 1.481), vec3(0.582, 0., 1.481));
        b.walls.add(triangle.into(), top, Vec3::ONE, slope, fabric);
        let hem = top + slope * vec3(0., 0., 1.481);
        panel(
            &mut b.walls,
            hem - Vec3::Y * 0.073,
            vec3(1.164, 0.146, 0.041),
            q,
            fabric,
        );
    }
    b.fixtures.post(x, z, top.y, top.y + 0.121, 0.083, IRON);
}

fn diner(house: &House, b: &mut Block) {
    let &House {
        x,
        z,
        w,
        d,
        trim,
        accent,
        ..
    } = house;
    for s in [-1., 1.] {
        // Chrome trim, a continuous red parapet and a service strip.
        for (dy, h, color) in [(0.115, 0.211, trim), (0.229, 0.046, IVORY)] {
            b.fixtures.block(
                [x + s * (w * 0.5 - 0.103), DECK + dy, z],
                [0.172, h, d - 0.169],
                color,
            );
            b.fixtures.block(
                [x, DECK + dy, z + s * (d * 0.5 - 0.143)],
                [w - 0.211, h, 0.156],
                color,
            );
        }
        // Paired extract hoods and round duct caps over the kitchens.
        let v = z + s * 2.15;
        let u = x + w * 0.355;
        b.fixtures
            .block([u, 4.571, v], [3.243, 0.682, 1.889], 0x98a3a5);
        fan(b, vec3(u - 0.68, 4.923, v), 0.746);
        b.fixtures.post(u + 0.817, v, 4.897, 5.606, 0.396, 0x747c80);
        b.fixtures.post(u + 0.817, v, 5.439, 5.566, 0.534, IRON);
        b.fixtures.post(u + 0.817, v, 5.561, 5.728, 0.573, 0xc6cbc8);
    }
    // Wide stainless ribs beside a single screened kitchen plant.
    for k in -9..=9 {
        b.fixtures.block(
            [x + k as f32 * 0.91, DECK + 0.023, z],
            [0.042, 0.057, d - 0.51],
            0xb9ccd1,
        );
    }
    let plant = x + w * 0.355;
    for side in [-1., 1.] {
        for (y, height, tint) in [(4.78, 1.04, 0x244254), (5.32, 0.095, PORCELAIN)] {
            b.fixtures
                .block([plant + side * 1.86, y, z], [0.13, height, 6.94], tint);
            b.fixtures
                .block([plant, y, z + side * 3.44], [3.7, height, 0.13], tint);
        }
    }
    medallion(
        house,
        b,
        vec3(x - w * 0.285, DECK + 0.052, z),
        Quat::IDENTITY,
        1.32,
    );

    // Roadside marquee, with chrome speed lines extending beyond the enamel.
    let u = x + 0.81;
    b.fixtures.block([u, 6.02, z], [7.79, 2.08, 0.44], NAVY);
    for k in 0..3 {
        b.paint.block(
            [u, 5.67 + k as f32 * 0.32, z],
            [8.55 + k as f32 * 0.42, 0.148, 0.214],
            if k == 1 { PORCELAIN } else { CORAL },
        );
    }
    for s in [-1., 1.] {
        b.fixtures.post(u + s * 2.67, z, DECK, 5.06, 0.136, STEEL);
        let q = facing(s);
        let at = |a, y, f| vec3(u, 6.02, z) + q * vec3(a, y, f);
        panel(
            &mut b.paint,
            at(0., 0., 0.228),
            vec3(7.58, 1.92, 0.07),
            q,
            accent,
        );
        panel(
            &mut b.paint,
            at(0., 0., 0.27),
            vec3(7.39, 1.74, 0.06),
            q,
            trim,
        );
        let bulb_base = 0.306;
        label(
            &mut b.windows,
            "KILOWATT",
            at(0., 0., bulb_base + 0.012),
            vec2(6.76, 1.01),
            q,
        );
        for k in -10..=10 {
            for t in [-1., 1.] {
                let p = at(k as f32 * 0.338, t * 0.716, bulb_base);
                b.lights.rod(p, p + Vec3::Z * s * 0.069, 0.057, IVORY);
            }
        }
    }
}

fn lodge(house: &House, b: &mut Block) {
    let &House {
        x, z, w, d, trim, ..
    } = house;
    let run = w * 0.5 + 0.35;
    let rise = 2.51_f32;
    let pitch = rise.atan2(run);
    let length = run.hypot(rise);
    let depth = d + 3.16;
    let ridge = vec3(x, DECK + rise, z);
    // The ridge runs between the two doors. Carry both slopes past the
    // walls to shelter the porches and hang the lanterns from exposed beams.
    b.walls
        .block([x, DECK - 0.11, z], [w + 0.18, 0.22, depth - 0.16], OAK);
    for s in [-1., 1.] {
        let q = Quat::from_rotation_z(-s * pitch);
        let at = |u, y, v| ridge + q * vec3(u * s, y, v);
        panel(
            &mut b.walls,
            at(length * 0.5, 0., 0.),
            vec3(length, 0.19, depth),
            q,
            trim,
        );
        for k in -7..=7 {
            panel(
                &mut b.fixtures,
                at(length * 0.5, 0.108, k as f32 * 0.76),
                vec3(length, 0.051, 0.048),
                q,
                0x4e6a83,
            );
        }
        for end in [-1., 1.] {
            panel(
                &mut b.walls,
                at(length * 0.5, -0.035, end * depth * 0.5),
                vec3(length + 0.18, 0.29, 0.19),
                q,
                CEDAR,
            );
        }
        medallion(house, b, at(2.97, 0.151, s * 2.27), q * facing(s), 1.016);
        for k in 0..3 {
            let v = -s * (1.13 + k as f32 * 1.32);
            panel(
                &mut b.fixtures,
                at(2.98, 0.169, v),
                vec3(2.93, 0.14, 1.22),
                q,
                NAVY,
            );
            for delta in [-0.68, 0.68] {
                panel(
                    &mut b.walls,
                    at(2.98 + delta, 0.252, v),
                    vec3(1.28, 0.043, 1.03),
                    q,
                    0x366c89,
                );
            }
        }

        let face = z + s * (depth * 0.5 - 0.16);
        b.walls.add(
            Extrusion::new(
                Triangle2d::new(vec2(-run, 0.), vec2(run, 0.), vec2(0., rise)),
                0.17,
            )
            .into(),
            vec3(x, DECK, face),
            Vec3::ONE,
            Quat::IDENTITY,
            trim,
        );
        // Crescent inset and warm light in each gable.
        let moon = |u, y, out| vec3(x + s * u, DECK + y, face + s * out);
        b.windows
            .rod(moon(0., 1., 0.09), moon(0., 1., 0.137), 0.73, GOLD);
        b.walls.add(
            Circle::new(0.651).into(),
            moon(0.33, 1.24, 0.154),
            Vec3::ONE,
            facing(s),
            trim,
        );
        for t in [-1., 1.] {
            for i in 0..4 {
                let h = 1.46 - i as f32 * 0.27;
                b.walls.block(
                    moon(t * (1.64 + i as f32 * 0.58), h * 0.5, 0.11).to_array(),
                    [0.12, h, 0.12],
                    OAK,
                );
            }
            b.lights.post(
                x + 1.13 * t,
                face + 0.16 * s,
                DECK + 0.81,
                DECK + 1.02,
                0.076,
                IVORY,
            );
        }
    }
    b.fixtures.block(
        [x, DECK + rise + 0.081, z],
        [0.26, 0.16, depth + 0.18],
        0xc9874a,
    );
}
