//! Fixtures mounted to individual panels so the lettering, vents, cable
//! clips and sill all leave with the piece carrying them.
use super::*;

const ALLOY: u32 = 0xb0b3aa;
const STEEL_BLUE: u32 = 0x476166;
const MASTIC: u32 = 0x272e30;
const RUST: u32 = 0x915630;
const RED: u32 = 0xb6331d;

fn rivet(f: &mut Batch, x: f32, y: f32, z: f32) {
    f.rod(vec3(x, y, z), vec3(x, y, z + 0.008), 0.013, STEEL_BLUE);
    f.rod(vec3(x, y, z + 0.008), vec3(x, y, z + 0.013), 0.009, ALLOY);
}

pub(super) fn rail(b: &mut Block) {
    let f = &mut b.fixtures;
    for s in SIDES {
        for y in [0.458, 0.531] {
            f.block([0., y, s * 1.517], [6.374, 0.018, 0.076], STEEL_BLUE);
        }
        for n in 0..13 {
            let x = n as f32 * 0.51 - 3.06;
            if (-0.42..1.32).contains(&x) {
                continue;
            }
            f.block(
                [x, 0.553, s * 1.563],
                [0.47, 0.046, 0.012],
                if n % 2 == 0 { RED } else { 0xeee5cf },
            );
            f.block([x, 0.509, s * 1.531], [0.046, 0.111, 0.039], INK);
        }
        for x in [-3.127, -1.361, 1.501, 3.127] {
            f.block([x, 0.599, s * 1.573], [0.156, 0.081, 0.032], MASTIC);
            b.windows.block(
                [x, 0.599, s * 1.594],
                [0.119, 0.043, 0.016],
                if x > 3. { RED } else { GOLD },
            );
        }
    }
    for i in 0..9 {
        let x = i as f32 * 0.728 - 2.912;
        f.block([x, 0.494, 0.], [0.064, 0.094, 2.375], STEEL);
    }
    // Sill nosing left behind when the steps tear away.
    f.block([-2.364, 0.635, 1.614], [1.28, 0.064, 0.14], ALLOY);
    for i in 0..13 {
        f.block(
            [-2.93 + i as f32 * 0.093, 0.639, 1.689],
            [0.092, 0.046, 0.015],
            if i % 2 == 0 { GOLD } else { INK },
        );
    }
}

pub(super) fn roof(b: &mut Block, s: f32) {
    let f = &mut b.fixtures;
    // Box gutter, drip rail and amber marker lamps.
    f.block([s * 1.711, 3.226, 1.649], [3.418, 0.067, 0.158], MASTIC);
    f.block([s * 1.711, 3.284, 1.727], [3.418, 0.033, 0.031], STEEL_BLUE);
    for n in 0..7 {
        let x = s * (0.172 + 0.49 * n as f32);
        f.block([x, 3.302, 1.731], [0.037, 0.093, 0.021], 0x496569);
        rivet(f, x, 3.305, 1.743);
    }
    for x in [0.21, 3.253] {
        f.block([s * x, 3.299, 1.756], [0.176, 0.078, 0.042], INK);
        b.windows
            .block([s * x, 3.298, 1.788], [0.136, 0.05, 0.024], 0xff862e);
    }
    // Low exhaust cowl with a skirt, insect screen and overhanging cap.
    let x = s * 2.072;
    f.block([x, 3.428, 0.209], [0.674, 0.064, 0.535], STEEL);
    f.block([x, 3.508, 0.209], [0.543, 0.169, 0.399], INK);
    for i in 0..4 {
        f.block(
            [x, 3.47 + i as f32 * 0.034, 0.209],
            [0.586, 0.019, 0.436],
            ALLOY,
        );
    }
    f.block([x, 3.599, 0.209], [0.659, 0.039, 0.493], WHITE);
}

pub(super) fn door(b: &mut Block) {
    let f = &mut b.fixtures;
    let x = -2.365;
    // Push plate, narrow frosted lite, deadbolt and toe guard.
    f.block([x, 0.84, 1.692], [1.015, 0.278, 0.022], ALLOY);
    for side in SIDES {
        for y in [0.724, 0.948] {
            rivet(f, x + 0.468 * side, y, 1.704);
        }
        f.block([x + 0.361 * side, 2.291, 1.736], [0.033, 0.777, 0.017], TIN);
        f.block([x, 2.291 + side * 0.376, 1.736], [0.753, 0.031, 0.017], TIN);
        f.block(
            [x + 0.538 * side, 1.811, 1.679],
            [0.021, 2.281, 0.019],
            MASTIC,
        );
    }
    b.glass
        .block([x, 2.292, 1.735], [0.665, 0.711, 0.013], 0x5186a3);
    for i in 0..4 {
        f.block(
            [x, 2.601 - i as f32 * 0.053, 1.749],
            [0.668, 0.019, 0.017],
            0x7b8480,
        );
    }
    f.block([-1.97, 1.662, 1.717], [0.129, 0.298, 0.028], STEEL);
    f.rod(
        vec3(-1.97, 1.756, 1.728),
        vec3(-1.97, 1.756, 1.759),
        0.043,
        TIN,
    );
    f.block([-1.97, 1.756, 1.762], [0.009, 0.033, 0.005], INK);
    f.block([-2.594, 2.876, 1.72], [0.412, 0.108, 0.092], ALLOY);
    f.block([-2.822, 2.877, 1.719], [0.061, 0.106, 0.094], MASTIC);
    // Red badge below the lite and a second plate on the inside.
    f.block([x, 1.734, 1.701], [0.553, 0.196, 0.027], IVORY);
    f.block([x, 1.734, 1.72], [0.535, 0.176, 0.013], RED);
    decal(
        b,
        crate::live::dirtworks::lettering("STAFF ONLY", "PERSONNEL"),
        vec3(x, 1.733, 1.731),
        vec2(0.467, 0.081),
        Quat::IDENTITY,
        IVORY,
    );
    b.fixtures
        .block([x, 2.235, 1.542], [0.686, 0.715, 0.042], STEEL_BLUE);
    b.fixtures
        .block([x, 2.235, 1.517], [0.619, 0.65, 0.017], 0x294052);
    b.fixtures
        .block([x, 0.852, 1.529], [1.052, 0.281, 0.025], ALLOY);
}

pub(super) fn entrance(b: &mut Block) {
    let f = &mut b.fixtures;
    f.block([-2.35, 3.096, 1.626], [0.651, 0.191, 0.084], INK);
    // Rain hood and guards on the bulkhead light.
    f.block([-2.35, 3.208, 1.69], [0.764, 0.027, 0.22], STEEL_BLUE);
    for i in 0..5 {
        let x = -2.516 + i as f32 * 0.111;
        f.post(x, 1.706, 3.019, 3.178, 0.009, STEEL_BLUE);
    }
    for x in [-3.049, -1.692] {
        f.block([x, 1.832, 1.603], [0.032, 2.342, 0.018], ALLOY);
        for i in 0..6 {
            rivet(f, x, 0.749 + 0.428 * i as f32, 1.616);
        }
    }
    // Surface-mounted call button and armoured supply.
    f.post(-1.565, 1.623, 1.942, 3.145, 0.018, ALLOY);
    f.rod(
        vec3(-1.565, 3.145, 1.623),
        vec3(-2.136, 3.145, 1.623),
        0.018,
        ALLOY,
    );
    f.block([-1.565, 1.853, 1.635], [0.146, 0.248, 0.094], INK);
    f.block([-1.565, 1.853, 1.69], [0.119, 0.229, 0.026], STEEL_BLUE);
    for n in 0..3 {
        f.block(
            [-1.565, 1.884 + 0.016 * n as f32, 1.707],
            [0.087, 0.01, 0.008],
            MASTIC,
        );
    }
    f.rod(
        vec3(-1.565, 1.798, 1.703),
        vec3(-1.565, 1.798, 1.722),
        0.036,
        GOLD,
    );
    for y in [2.106, 2.583, 3.042] {
        f.block([-1.565, y, 1.631], [0.08, 0.039, 0.032], STEEL);
    }
}

pub(super) fn hatch(b: &mut Block) {
    let f = &mut b.fixtures;
    // Stainless pass-through ledge and brackets.
    f.block([0.661, 1.324, 1.799], [3.129, 0.062, 0.038], STEEL_BLUE);
    f.block([0.661, 1.398, 1.782], [3.109, 0.017, 0.049], ALLOY);
    for x in [-0.662, 0.233, 1.113, 1.989] {
        plank(
            f,
            vec3(x, 1.117, 1.561),
            vec3(x, 1.334, 1.758),
            0.041,
            0.047,
            STEEL,
        );
        f.block([x, 1.223, 1.594], [0.056, 0.262, 0.057], STEEL);
        rivet(f, x, 1.131, 1.623);
    }
    for y in [1.435, 2.719] {
        f.block([0.762, y, 1.603], [2.679, 0.019, 0.055], MASTIC);
    }
    // Glazing track and weather seal left in the open position.
    for x in [-0.577, 2.093] {
        f.block([x, 2.085, 1.544], [0.029, 1.264, 0.041], MASTIC);
        f.block([x, 2.085, 1.569], [0.016, 1.264, 0.012], ALLOY);
    }
    for x in [-1.354, 1.841] {
        for y in [2.856, 3.214] {
            rivet(f, x, y, 1.653);
        }
    }
    // Sand abrasion at the foot of the corrugations, not over the sign.
    for n in 0..27 {
        let x = -1.377 + 0.129 * n as f32;
        let k = ((n * 37) % 19) as f32 / 19.;
        let h = 0.03 + 0.074 * k;
        f.block(
            [x, 0.679 + 0.5 * h, 1.588],
            [0.024, h, 0.005],
            if n % 5 == 0 { RUST } else { 0xb8aa91 },
        );
        if n % 2 == 0 {
            rivet(f, x, 1.036, 1.589);
        }
    }
}

pub(super) fn plate(b: &mut Block) {
    let f = &mut b.fixtures;
    for x in [2.355, 3.012] {
        for y in [1.796, 2.344] {
            rivet(f, x, y, 1.643);
        }
    }
    // Rain louvres, folded drip edge and the scuffed inspection tag.
    f.block([2.686, 1.323, 1.599], [0.683, 0.453, 0.042], ALLOY);
    f.block([2.686, 1.322, 1.625], [0.621, 0.394, 0.022], MASTIC);
    for i in 0..6 {
        let y = 1.169 + i as f32 * 0.061;
        f.add(
            Cuboid::default().into(),
            vec3(2.686, y, 1.649),
            vec3(0.611, 0.028, 0.071),
            Quat::from_rotation_x(0.491),
            STEEL_BLUE,
        );
    }
    f.block([2.667, 2.615, 1.595], [0.329, 0.112, 0.033], 0xd3c29a);
    f.block([2.552, 2.615, 1.616], [0.061, 0.062, 0.013], RED);
    for i in 0..13 {
        f.block(
            [2.599 + i as f32 * 0.016, 2.615, 1.615],
            [0.004 + (i % 3) as f32 * 0.003, 0.06, 0.011],
            INK,
        );
    }
    f.block([3.111, 1.957, 1.581], [0.067, 2.588, 0.039], STEEL_BLUE);
    for n in 0..6 {
        rivet(f, 3.111, 0.846 + n as f32 * 0.428, 1.61);
    }
}

pub(super) fn lockers(b: &mut Block) {
    let f = &mut b.fixtures;
    // The open door looks all the way through to the staff lockers.
    for n in 0..3 {
        let x = -2.958 + n as f32 * 0.432;
        f.block([x, 1.684, -1.257], [0.433, 1.983, 0.408], STEEL);
        f.block([x, 1.695, -1.036], [0.391, 1.884, 0.038], 0x446167);
        for j in 0..5 {
            f.block(
                [x, 2.263 + j as f32 * 0.049, -1.012],
                [0.273, 0.021, 0.016],
                INK,
            );
        }
        f.block([x, 2.061, -1.008], [0.197, 0.076, 0.015], 0xdad7c0);
        f.block([x - 0.13, 1.578, -0.977], [0.04, 0.181, 0.052], TIN);
    }
    // A high-visibility jacket draped over a peg.
    f.post(-2.827, -0.896, 2.271, 2.399, 0.019, TIN);
    for s in SIDES {
        let x = -2.821 + s * 0.123;
        let coat = Quat::from_rotation_z(0.071 * s);
        f.add(
            Cuboid::default().into(),
            vec3(x, 1.943, -0.947),
            vec3(0.226, 0.715, 0.053),
            coat,
            0xde5511,
        );
        f.add(
            Cuboid::default().into(),
            vec3(x, 1.943, -0.912),
            vec3(0.046, 0.71, 0.023),
            coat,
            0xdfdc94,
        );
        for y in [1.735, 1.823] {
            f.add(
                Cuboid::default().into(),
                vec3(x + s * 0.014, y, -0.899),
                vec3(0.234, 0.037, 0.012),
                coat,
                0xdacb71,
            );
        }
    }
}
