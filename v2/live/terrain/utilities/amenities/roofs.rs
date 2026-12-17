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
    let cover = match kind {
        AmenityWifiRestrooms => 0xbdced1,
        AmenityRestaurant => 0x675851,
        AmenityLoungeSnacks => 0x97613b,
        _ => 0x313c43,
    };
    b.fixtures.block(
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
        AmenityWifiRestrooms => pavilion(house, b),
        AmenityLoungeSnacks => terrace(house, b),
        AmenityRestaurant => diner(house, b),
        AmenityDriverRestLounge => lodge(house, b),
        _ => unreachable!("non-amenity roof"),
    }
}

/// The icon faces up on a flat roof or follows the pitch of an angled fascia.
fn medallion(house: &House, b: &mut Block, base: Vec3, q: Quat, scale: f32) {
    let up = |y| base + q * Vec3::Y * y * scale;
    b.fixtures
        .rod(up(-0.08), up(0.049), 2.2 * scale, house.accent);
    b.paint.rod(up(0.047), up(0.102), 2.073 * scale, house.trim);
    let mut icon = Batch::default();
    emblem(&mut icon, Vec3::ZERO, house.kind);
    if let Some(mesh) = icon.0 {
        b.windows.add(mesh, up(0.165), Vec3::splat(scale), q, IVORY);
    }
}

fn pavilion(house: &House, b: &mut Block) {
    let &House {
        x, z, w, d, trim, ..
    } = house;
    // Translucent clerestory strips and a silver raised ventilation spine.
    for s in [-1., 1.] {
        let v = z + s * (d * 0.5 - 0.722);
        b.fixtures
            .block([x, 4.335, v], [w - 0.887, 0.205, 0.852], trim);
        for i in -3..=3 {
            let u = x + i as f32 * 1.297;
            b.windows
                .block([u, 4.449, v], [1.235, 0.11, 0.729], 0x3286ae);
            b.fixtures
                .block([u, 4.516, v], [0.047, 0.05, 0.809], 0xcddae0);
        }
    }
    medallion(house, b, vec3(x - 1.598, DECK, z), Quat::IDENTITY, 1.077);
    let u = x + 2.382;
    b.fixtures
        .block([u, 4.452, z], [1.98, 0.405, 3.936], 0x687c8c);
    for s in [-1., 1.] {
        fan(b, vec3(u, 4.657, z + s * 0.953), 0.824);
        let post = x + 4.064;
        let v = z + s * 1.531;
        b.fixtures.post(post, v, DECK, 4.99, 0.149, 0x8799a4);
        b.fixtures.post(post, v, 4.971, 5.13, 0.227, trim);
        b.fixtures.post(post, v, 5.13, 5.16, 0.242, IVORY);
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
        for u in [-3.957, 2.12] {
            let v = z + side * 2.712;
            table(b, x + u, DECK, v);
            parasol(b, x + u, v, if u < 0. { 0xf2b250 } else { trim });
        }
    }
    // The rooftop café has an enclosed stair and a lit exit to the deck.
    let u = x + rx - 1.128;
    b.walls
        .block([u, DECK + 1.07, z], [1.864, 2.14, 3.444], trim);
    b.fixtures
        .block([u, DECK + 2.15, z], [2.103, 0.14, 3.706], 0xdbc999);
    b.fixtures
        .block([u - 0.944, 5.271, z], [0.068, 2.022, 1.095], IRON);
    b.windows
        .block([u - 0.994, 5.616, z], [0.056, 0.983, 0.815], 0x4a635b);
    b.lights
        .block([u - 1.012, 6.304, z], [0.067, 0.065, 1.141], IVORY);
    medallion(
        house,
        b,
        vec3(x - 0.794, DECK + 0.024, z),
        Quat::IDENTITY,
        0.908,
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
        let v = z + s * 2.303;
        let u = x + w * 0.313;
        b.fixtures
            .block([u, 4.571, v], [3.243, 0.682, 1.889], 0x98a3a5);
        fan(b, vec3(u - 0.68, 4.923, v), 0.746);
        b.fixtures.post(u + 0.817, v, 4.897, 5.606, 0.396, 0x747c80);
        b.fixtures.post(u + 0.817, v, 5.439, 5.566, 0.534, IRON);
        b.fixtures.post(u + 0.817, v, 5.561, 5.728, 0.573, 0xc6cbc8);
    }
    medallion(house, b, vec3(x - w * 0.246, DECK, z), Quat::IDENTITY, 1.26);
    // A two-sided roadside sign. Its bulbs are baked into the lamp batch.
    let u = x + 0.94;
    for side in [-1., 1.] {
        b.fixtures
            .post(u + side * 2.087, z, DECK, 5.458, 0.11, IRON);
        let q = facing(side);
        let face = vec3(u, 6.04, z + side * 0.205);
        panel(&mut b.fixtures, face, vec3(5.951, 1.695, 0.145), q, accent);
        panel(
            &mut b.paint,
            face + side * Vec3::Z * 0.076,
            vec3(5.759, 1.509, 0.063),
            q,
            trim,
        );
        label(
            &mut b.windows,
            "DINER",
            face + side * Vec3::Z * 0.121,
            vec2(5.158, 0.988),
            q,
        );
        for k in -8..=8 {
            for t in [-1., 1.] {
                let p = face + vec3(k as f32 * crate::live::mm(318), t * 0.641, side * 0.115);
                b.lights.rod(p, p + Vec3::Z * side * 0.062, 0.047, IVORY);
            }
        }
    }
    b.fixtures.block([u, 6.04, z], [5.887, 1.613, 0.383], IRON);
}

fn lodge(house: &House, b: &mut Block) {
    let &House {
        x, z, w, d, accent, ..
    } = house;
    // Raised glazed dormer with pitched copper-coloured standing seams.
    let pitch = 0.398_f32;
    let run = d * 0.5 - 0.162;
    let rise = run * pitch.tan();
    let length = run / pitch.cos();
    for s in [-1., 1.] {
        let q = Quat::from_rotation_x(s * pitch);
        let at = |u, y, v| vec3(x + u, DECK + rise, z) + q * vec3(0., y, v * s);
        panel(
            &mut b.fixtures,
            at(0., 0., length * 0.5),
            vec3(w + 0.137, 0.157, length),
            q,
            0x434c54,
        );
        for i in -7..=7 {
            panel(
                &mut b.fixtures,
                at(i as f32 * 0.715, 0.097, length * 0.5),
                vec3(0.039, 0.036, length),
                q,
                0x839090,
            );
        }
        panel(
            &mut b.fixtures,
            at(0., 0., length - 0.028),
            vec3(w + 0.205, 0.204, 0.147),
            q,
            accent,
        );
        medallion(
            house,
            b,
            at(-1.928 * s, 0.179, length * 0.5),
            q * facing(s),
            0.862,
        );
        for i in 0..3 {
            let u = s * (1.033 + 1.039 * i as f32);
            panel(
                &mut b.fixtures,
                at(u, 0.179, length * 0.5),
                vec3(0.987, 0.174, 2.129),
                q,
                IRON,
            );
            for j in [-1., 1.] {
                panel(
                    &mut b.windows,
                    at(u, 0.27, length * 0.5 + j * 0.501),
                    vec3(0.842, 0.042, 0.944),
                    q,
                    0x3a6977,
                );
            }
        }
        let gable = x + s * (w * 0.5 - 0.085);
        for k in 0..10 {
            let h = (k as f32 + 0.5) * rise / 10.;
            b.walls.block(
                [gable, DECK + h, z],
                [0.119, rise / 10. + 0.009, (rise - h) * 2. / pitch.tan()],
                OAK,
            );
        }
    }
    b.fixtures.block(
        [x, DECK + rise + 0.087, z],
        [w + 0.242, 0.134, 0.226],
        accent,
    );
}
