//! Same wayfinding on both approaches, a different canopy for each service.
use super::*;

pub(super) fn build(h: &House, b: &mut Block, s: f32) {
    let &House {
        x, z, w, d, trim, ..
    } = h;
    let face = z + s * d * 0.5;
    let lip = face + 1.68 * s;
    let center = face + 0.84 * s;
    let light = if h.kind == AmenityDriverRestLounge {
        lip - 0.56 * s
    } else {
        lip
    };
    b.lights
        .block([x, 3.04, light], [w - 0.6, 0.046, 0.106], IVORY);
    match h.kind {
        AmenityLoungeSnacks => {
            // The café deck continues out over the serving windows.
            let deck_y = 3.19;
            b.fixtures
                .block([x, deck_y, center], [w + 0.55, 0.26, 1.82], TEAL);
            b.paint
                .block([x, 3.36, center], [w + 0.58, 0.093, 1.85], MINT);
            for side in [-1., 1.] {
                for i in 0..6 {
                    let u = x + side * (4.51 + i as f32 * 0.48);
                    b.walls.block([u, 3.48, center], [0.21, 0.15, 1.91], CEDAR);
                }
                let u = x + side * (w * 0.5 - 0.31);
                b.fixtures.block([u, 1.62, lip], [0.145, 3.06, 0.145], NAVY);
                b.fixtures.rod(
                    vec3(u, 2.32, lip),
                    vec3(u - side * 0.78, deck_y - 0.05, lip),
                    0.058,
                    TEAL,
                );
            }
            sign(h, b, s, face + 1.16 * s, 3.78, 7.69);
        }
        AmenityDriverRestLounge => {
            // Set back the lintel so the orbit camera can see the sign.
            b.walls
                .block([x, 3.57, face + 0.34 * s], [w + 0.12, 1.0, 0.74], trim);
            b.walls
                .block([x, 3.11, lip - 0.56 * s], [w + 0.32, 0.11, 0.21], CEDAR);
            for side in [-1., 1.] {
                let u = x + side * (w * 0.5 - 0.20);
                b.walls.block([u, 2.09, lip], [0.25, 4.0, 0.25], OAK);
                b.walls.rod(
                    vec3(u, 3.24, lip),
                    vec3(u - side * 0.92, 4.08, lip - 0.38 * s),
                    0.104,
                    OAK,
                );
                b.stone.block([u, 0.46, lip], [0.36, 0.74, 0.34], STONE);
                let v = u - side * 0.68;
                b.walls
                    .block([v, 3.11, lip - 0.25 * s], [0.127, 0.12, 0.73], CEDAR);
                b.fixtures.post(v, lip, 2.57, 3.16, 0.026, NAVY);
                b.lights.post(v, lip, 2.19, 2.66, 0.14, GOLD);
                for y in [2.19, 2.67] {
                    b.fixtures.post(v, lip, y - 0.047, y + 0.047, 0.18, NAVY);
                }
            }
            sign(h, b, s, face + 1.35 * s, 3.30, 5.88);
        }
        AmenityRestaurant => {
            // Horizontal chrome and enamel fins wrap the rounded canopy ends.
            for (y, height, color) in [
                (3.12, 0.11, 0xadc8d5),
                (3.32, 0.3, CORAL),
                (3.51, 0.085, PORCELAIN),
                (3.62, 0.14, CORAL),
                (3.74, 0.105, 0xc4d5de),
            ] {
                b.fixtures
                    .block([x, y, center], [w - 0.92, height, 1.88], color);
                for t in [-1., 1.] {
                    b.fixtures.post(
                        x + t * (w * 0.5 - 0.47),
                        center,
                        y - height * 0.496,
                        y + height * 0.496,
                        0.94,
                        color,
                    );
                }
            }
            for t in [-1., 1.] {
                let u = x + t * (w * 0.5 - 0.69);
                b.fixtures
                    .post(u, lip - 0.25 * s, 0.094, 3.13, 0.082, STEEL);
                for i in 0..9 {
                    let bulb = x + t * (4.41 + i as f32 * 0.49);
                    b.lights
                        .post(bulb, lip + s * 0.11, 3.255, 3.39, 0.071, IVORY);
                }
            }
            sign(h, b, s, face + 1.22 * s, 4.15, 6.50);
        }
        _ => unreachable!("the pavilion has its own canopy"),
    }
}

/// Pitch the lettering towards the orbit camera, with a fixed-size KWT mark.
pub(super) fn sign(h: &House, b: &mut Block, side: f32, z: f32, y: f32, width: f32) {
    let q = facing(side) * Quat::from_rotation_x(-0.962);
    let at = |u, f| vec3(h.x, y, z) + q * vec3(u, 0., f);
    panel(
        &mut b.fixtures,
        at(0., 0.),
        vec3(width, 1.29, 0.18),
        q,
        NAVY,
    );
    for t in [-1., 1.] {
        let u = t * (width * 0.5 - 0.005);
        b.fixtures.rod(at(u, -0.089), at(u, 0.089), 0.645, NAVY);
    }
    logo(b, at(0.235 - width * 0.5, 0.104), q, 1.);
    label(
        &mut b.windows,
        h.title,
        at(0.47, 0.104),
        vec2(width - 0.92, 0.77),
        q,
    );
}
