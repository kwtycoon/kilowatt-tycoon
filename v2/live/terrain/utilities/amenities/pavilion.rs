//! A roadside waiting room. The opaque west wing keeps the restrooms private
//! while drivers in the glazed east corner can see the forecourt.
use super::*;
use kilowatt_tycoon::helpers::amenity::ROOF_HEIGHT_M as DECK;

const MINT: u32 = 0x6ce3b2;
const TEAL: u32 = 0x08746f;
const PORCELAIN: u32 = 0xfff5df;
const CEDAR: u32 = 0xde8744;

pub(super) fn build(h: &House, b: &mut Block) {
    let &House {
        x, z, w, d, trim, ..
    } = h;
    let west = x - w * 0.5;
    let east = x + w * 0.5;
    let wing = w * 0.5 - 1.12;
    b.walls.block([x, 0.14, z], [w, 0.095, d], 0xd6ac80);
    b.walls
        .block([west + wing * 0.5, 1.97, z], [wing, 3.75, d], PORCELAIN);
    // A band of dark framing carries the canopy over the corner glass.
    b.fixtures
        .block([x, 3.53, z], [w + 0.09, 0.78, d + 0.1], trim);
    b.fixtures
        .block([x, 3.84, z], [w + 0.33, 0.14, d + 0.29], MINT);
    b.fixtures.block([east, 0.25, z], [0.16, 0.32, d], trim);
    b.glass.block([east, 1.78, z], [0.016, 2.8, d], 0xc3e3f3);
    b.fixtures.block([east, 2.57, z], [0.12, 0.07, d], trim);
    for i in -2..=2 {
        b.fixtures
            .block([east, 1.78, z + d * i as f32 / 4.], [0.15, 2.8, 0.11], trim);
    }
    label(
        &mut b.windows,
        "KILOWATT TYCOON",
        vec3(east + 0.071, 3.47, z),
        vec2(d - 1.59, 0.44),
        Quat::from_rotation_y(FRAC_PI_2),
    );
    // Carry the roof stripe down the solid end, with a smaller wall sign.
    for y in [1.66, 2.14] {
        b.paint
            .block([west - 0.02, y, z], [0.05, 0.12, d - 0.12], TEAL);
    }
    roofs::medallion(
        h,
        b,
        vec3(west - 0.05, 1.9, z),
        Quat::from_rotation_y(-FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_2),
        0.54,
    );
    // Timber fins turn the corner onto each porch.
    for s in [-1., 1.] {
        let face = z + s * d * 0.5;
        for i in 0..7 {
            b.walls.block(
                [west - 0.067, 1.9, face - s * (0.05 + i as f32 * 0.21)],
                [0.16, 3.59, 0.124],
                CEDAR,
            );
        }
        // Interior doors face the clear aisle between the two entrances.
        let v = z + s * 1.93;
        b.fixtures
            .block([west + wing, 1.36, v], [0.12, 2.42, 1.26], trim);
        b.walls
            .block([west + wing + 0.06, 1.33, v], [0.052, 2.32, 1.09], OAK);
        b.fixtures.block(
            [west + wing + 0.11, 1.14, v - 0.32],
            [0.09, 0.05, 0.23],
            IVORY,
        );
        frontage(h, b, face, s);
        lounge(h, b, face, s);
    }
    // Window counter and stools between the two seating groups.
    b.walls
        .block([east - 0.38, 1.19, z], [0.61, 0.1, 3.75], CEDAR);
    for k in -1..=1 {
        let v = z + k as f32 * 1.16;
        b.fixtures.post(east - 1., v, 0.18, 0.86, 0.06, trim);
        b.walls.post(east - 1., v, 0.81, 0.91, 0.27, h.accent);
        b.fixtures
            .block([east - 0.16, 0.66, v], [0.09, 1., 0.08], trim);
    }
    canopy(h, b);
}

fn frontage(h: &House, b: &mut Block, face: f32, s: f32) {
    let &House {
        x, w, trim, accent, ..
    } = h;
    let at = |u, y, out: f32| vec3(x + u, y, face + s * out);
    let width = w * 0.5 - 1.12;
    let mid = 1.12 + width * 0.5;
    // A dark recess between the battens makes their rhythm visible at game scale.
    b.fixtures.block(
        at(-mid, 1.63, 0.04).to_array(),
        [width, 3.08, 0.1],
        0x793f28,
    );
    for i in 0..19 {
        let u = -mid + (i - 9) as f32 * width / 19.;
        b.walls
            .block(at(u, 1.63, 0.127).to_array(), [0.145, 3.06, 0.145], CEDAR);
    }
    b.fixtures
        .block(at(-mid, 2.05, 0.25).to_array(), [1.56, 0.91, 0.13], trim);
    label(
        &mut b.windows,
        "WC",
        at(-mid, 2.05, 0.33),
        vec2(1.1, 0.53),
        facing(s),
    );
    b.paint
        .block(at(-mid, 1.568, 0.25).to_array(), [1.56, 0.06, 0.13], accent);

    entry(b, at(0., 0., 0.), s, 2.24, trim);
    b.fixtures
        .block(at(0., 3.04, 0.).to_array(), [2.28, 0.24, 0.19], trim);
    b.lights
        .block(at(0., 2.91, 0.08).to_array(), [2.04, 0.04, 0.12], IVORY);
    for t in [-1., 1.] {
        b.fixtures
            .block(at(t * 1.12, 1.63, 0.).to_array(), [0.14, 3.08, 0.23], trim);
        b.paint.block(
            at(t * 1.12, 1.63, 0.124).to_array(),
            [0.059, 3.08, 0.035],
            accent,
        );
        let u = x + t * (w * 0.5 - 0.24);
        b.fixtures
            .block([u, 1.98, face + s * 1.29], [0.15, 3.79, 0.16], trim);
        b.stone
            .block([u, 0.32, face + s * 1.29], [0.26, 0.45, 0.27], STONE);
    }
    b.glass
        .block(at(mid, 1.78, 0.).to_array(), [width, 2.8, 0.018], 0xc3e3f3);
    b.fixtures
        .block(at(mid, 0.25, 0.).to_array(), [width, 0.32, 0.16], trim);
    b.fixtures
        .block(at(mid, 1.78, 0.).to_array(), [0.091, 2.8, 0.134], trim);
    b.fixtures
        .block(at(mid, 2.57, 0.).to_array(), [width, 0.07, 0.134], trim);

    bench(b, x - mid - 0.47, face + s * 0.77, s);
    planter(b, x - 1.94, 0.094, face + s * 1.27);
    planter(b, x + 3.96, 0.094, face + s * 1.27);
    table(b, x + 2.28, 0.094, face + s * 1.04);
}

fn lounge(h: &House, b: &mut Block, face: f32, s: f32) {
    let x = h.x + 3.08;
    let z = face - s * 0.99;
    b.fixtures.post(x, z, 0.18, 0.71, 0.087, IRON);
    b.walls.post(x, z, 0.68, 0.76, 0.49, PORCELAIN);
    for t in [-1., 1.] {
        let u = x + t * 1.02;
        // Curved, fluted backs wrap around the round seat cushions.
        b.fixtures.post(u, z, 0.18, 0.36, 0.35, IRON);
        b.walls.post(u, z, 0.32, 0.61, 0.47, MINT);
        for i in -4..=4 {
            let (sin, cos) = (i as f32 * 0.38).sin_cos();
            b.walls.post(
                u + t * cos * 0.47,
                z + sin * 0.47,
                0.32,
                0.86 + cos * 0.32,
                0.107,
                TEAL,
            );
        }
        b.fixtures.post(u, z, 2.31, 3.16, 0.018, IRON);
        b.fixtures.post(u, z, 2.19, 2.42, 0.25, h.accent);
        b.lights.post(u, z, 2.14, 2.2, 0.226, IVORY);
    }
}

fn canopy(h: &House, b: &mut Block) {
    let &House {
        x,
        z,
        w,
        d,
        trim,
        accent,
        ..
    } = h;
    let span = w + 0.93;
    let depth = d + 3.45;
    b.walls
        .block([x, DECK - 0.25, z], [span - 0.13, 0.22, depth - 0.13], TEAL);
    b.fixtures
        .block([x, DECK - 0.085, z], [span, 0.17, depth], PORCELAIN);
    for s in [-1., 1.] {
        let v = z + s * (d * 0.5 + 1.29);
        b.fixtures.block([x, 3.81, v], [w + 0.25, 0.19, 0.2], trim);
        b.lights
            .block([x, 3.704, v], [w - 0.95, 0.041, 0.123], IVORY);
        // Sloping, pill-shaped sign on the leading edge of each canopy.
        let q = facing(s) * Quat::from_rotation_x(-0.962);
        let at = |u, y, f| vec3(x, DECK + 0.32, v) + q * vec3(u, y, f);
        panel(
            &mut b.fixtures,
            at(0., 0., 0.),
            vec3(6.65, 1.29, 0.18),
            q,
            trim,
        );
        for t in [-1., 1.] {
            b.fixtures.rod(
                at(t * 3.32, 0., -0.089),
                at(t * 3.32, 0., 0.089),
                0.645,
                trim,
            );
        }
        logo(b, at(-3.09, 0., 0.104), q, trim, accent);
        label(
            &mut b.windows,
            h.title,
            at(0.47, 0., 0.104),
            vec2(5.73, 0.77),
            q,
        );
        for t in [-1., 1.] {
            b.fixtures.block(
                [x + 2.81 * t, DECK + 0.13, v - 0.19 * s],
                [0.12, 0.54, 0.34],
                trim,
            );
        }
        for k in 1..=5 {
            let u = x + s * k as f32 * 0.96;
            b.fixtures
                .block([u, DECK + 0.017, z], [0.046, 0.044, depth - 0.16], 0xd6d5c9);
        }
        b.paint
            .block([x, DECK + 0.048, z + s * 0.44], [span, 0.026, 0.22], MINT);
    }
    b.paint
        .block([x, DECK + 0.048, z], [span, 0.026, 0.48], trim);
    roofs::medallion(h, b, vec3(x, DECK + 0.07, z), Quat::IDENTITY, 1.24);
}

// Kilowatt Tycoon's four-bolt mark (assets/ui/logo_mark.png), built into
// the same painted mesh as the trim so it needs no extra texture or draw.
fn logo(b: &mut Block, center: Vec3, q: Quat, ink: u32, gold: u32) {
    let at = |u, v, f| center + q * vec3(u, v, f);
    panel(&mut b.paint, center, vec3(0.94, 0.6, 0.028), q, gold);
    panel(&mut b.paint, center, vec3(0.6, 0.94, 0.026), q, gold);
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            b.paint.rod(
                at(x * 0.3, y * 0.3, -0.012),
                at(x * 0.3, y * 0.3, 0.012),
                0.17,
                gold,
            );
            let bolt = at(x * 0.197, y * 0.197, 0.025);
            for t in [-1., 1.] {
                let half = Triangle2d::new(
                    vec2(-0.196, -0.02) * t,
                    vec2(0.02, -0.02) * t,
                    vec2(0.02, 0.196) * t,
                );
                b.paint.add(half.into(), bolt, Vec3::ONE, q, ink);
            }
        }
    }
}
