//! Wheeled spares cart standing fully on the charger slab. Each removed
//! assembly has a matching empty cradle below its replacement.
use super::*;
use Plane::{Front, Left, Side, Top};
use motion::{CART, LOWER, UPPER};

pub(crate) const CART_CENTER: Vec3 = vec3(CART, 0., 0.569);

/// The one travelling frame also holds the cassettes in Garage. The
/// cradle spacing and cover lugs adjust to the equipment being serviced.
pub(crate) fn cart_frame(model: usize) -> (Mesh, Mesh) {
    let l = Layout::new(model);
    let mut g = Group::new(Joint::Frame, None);
    let p = &mut g.parts;
    let center = CART_CENTER;
    let at = |x, y, z| center + vec3(x, y, z);
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            caster(p, at(x * 0.277, 0., z * 0.209), x);
            let h = if z < 0. { 1.235 } else { UPPER + 0.014 };
            p.steel.case(
                Top,
                at(x * 0.317, (h + 0.149) * 0.5, z * 0.248),
                vec3(0.031, h - 0.149, 0.031),
                0.009,
                0x56636a,
            );
            p.rubber.case(
                Top,
                at(x * 0.317, h, z * 0.248),
                vec3(0.033, 0.009, 0.033),
                0.008,
                0x131f27,
            );
            for y in [LOWER, UPPER] {
                p.rubber.case(
                    Top,
                    at(x * 0.317, y - 0.018, z * 0.248),
                    vec3(0.052, 0.082, 0.052),
                    0.018,
                    0x22313a,
                );
                p.steel.screw(
                    if z > 0. { Front } else { Plane::Rear },
                    at(x * 0.317, y - 0.018, z * 0.274),
                    0.005,
                );
            }
        }
    }
    for (index, y) in [LOWER, UPPER].into_iter().enumerate() {
        let accent = if index == 0 { 0xa0452c } else { 0x07796d };
        p.rubber.case(
            Top,
            at(0., y - 0.032, 0.),
            vec3(0.664, 0.055, 0.535),
            0.015,
            0x1d2933,
        );
        p.steel.case(
            Top,
            at(0., y - 0.005, 0.),
            vec3(0.66, 0.007, 0.527),
            0.013,
            0x778686,
        );
        p.rubber.case(
            Top,
            at(0., y - 0.001, 0.),
            vec3(0.634, 0.004, 0.511),
            0.01,
            0x253338,
        );
        p.enamel.case(
            Front,
            at(0., y - 0.022, 0.268),
            vec3(0.606, 0.067, 0.013),
            0.007,
            accent,
        );
        g.ink.decal(
            Front,
            at(0., y - 0.022, 0.275),
            0.121,
            0.045,
            [index * 256, 288, 256, 96],
        );
        for x in [-1., 1.] {
            p.steel.screw(Front, at(x * 0.273, y - 0.022, 0.275), 0.006);
            p.steel.case(
                Front,
                at(x * 0.179, y - 0.022, 0.275),
                vec3(0.120, 0.006, 0.003),
                0.001,
                0xabb9b6,
            );
            p.enamel.case(
                Top,
                at(x * 0.326, y - 0.014, 0.),
                vec3(0.016, 0.072, 0.482),
                0.004,
                accent,
            );
        }
        for i in 0..14 {
            p.rubber.case(
                Top,
                at(0., y + 0.001, i as f32 * 0.032 - 0.215),
                vec3(0.604, 0.003, 0.009),
                0.001,
                0x354249,
            );
        }
        for head in 0..if dual(l.model) { 2 } else { 1 } {
            let stop = l.cart_stop(head, index == 1);
            let k = l.k;
            for side in [-1., 1.] {
                // The rubber saddles contact the ribs on the underside,
                // at the same angle the worker puts the cartridge down.
                let x = 0.068 * side;
                let base = vec3(stop.translation.x + x * k, y, stop.translation.z);
                p.rubber.case(
                    Top,
                    base + vec3(0., 0.027, -0.117) * k,
                    vec3(0.037, 0.05, 0.204) * k,
                    0.006,
                    0x141e26,
                );
                for depth in [-0.187, -0.059] {
                    let top = stop.transform_point(vec3(x, -0.0805, depth));
                    let axis = stop.rotation * Vec3::Y;
                    let h = top.y - y;
                    p.steel.case(
                        Top,
                        vec3(top.x, y + h * 0.5, top.z),
                        vec3(0.031 * k, h - 0.022 * k, 0.037 * k),
                        0.005,
                        0x778998,
                    );
                    p.steel.turned(
                        top,
                        axis,
                        &[
                            (-0.018 * k, 0.012 * k),
                            (-0.009 * k, 0.017 * k),
                            (-0.006 * k, 0.017 * k),
                        ],
                        0xb1bfbf,
                    );
                    p.rubber.turned(
                        top,
                        axis,
                        &[
                            (-0.007 * k, 0.017 * k),
                            (-0.002 * k, 0.017 * k),
                            (0., 0.015 * k),
                        ],
                        0x1a2327,
                    );
                }
            }
            if dual(l.model) {
                // Match the cart positions to the engraved identifiers
                // on the cassettes. Empty slots remain unambiguous.
                let face = vec3(stop.translation.x, y - 0.022, 0.845);
                p.rubber
                    .case(Front, face, vec3(0.047, 0.050, 0.007), 0.005, 0x1b3236);
                g.ink.decal(
                    Front,
                    face + Vec3::Z * 0.004,
                    0.030,
                    0.037,
                    [(head + 10) * 64, 864, 64, 96],
                );
            }
        }
    }
    // Elevated shield rest keeps the two cassette trays free.
    p.rubber.case(
        Front,
        at(0., 1.104, -0.267),
        vec3(0.629, 0.226, 0.024),
        0.012,
        0x29373f,
    );
    p.steel.case(
        Front,
        at(0., 1.104, -0.253),
        vec3(0.606, 0.205, 0.005),
        0.005,
        0x697a7c,
    );
    g.ink.decal(
        Front,
        at(0., 1.104, -0.249),
        0.152,
        0.057,
        [512, 288, 256, 96],
    );
    for x in [-1., 1.] {
        for row in -3..=3 {
            p.rubber.case(
                Front,
                at(x * 0.189, 1.104 + row as f32 * 0.022, -0.25),
                vec3(0.18, 0.005, 0.002),
                0.001,
                0x293339,
            );
        }
        let seat = l
            .cover_rest()
            .transform_point(l.cover_lug(x) - Vec3::Y * (l.k * 0.0215));
        p.steel.case(
            Top,
            vec3(seat.x, seat.y - 0.0055, 0.353),
            vec3(0.063 * l.k, 0.011, 0.085),
            0.003,
            0x829193,
        );
        p.rubber.case(
            Front,
            vec3(seat.x, seat.y + 0.001, 0.395),
            vec3(0.059 * l.k, 0.028, 0.014),
            0.004,
            0x202931,
        );
        p.steel
            .screw(Front, vec3(seat.x, seat.y + 0.002, 0.402), 0.0055);
    }
    let grip = at(0., 1.232, -0.248);
    p.steel
        .turned(grip, Vec3::X, &[(-0.311, 0.013), (0.311, 0.013)], 0xb9c2c4);
    p.rubber.turned(
        grip,
        Vec3::X,
        &[
            (-0.162, 0.014),
            (-0.157, 0.019),
            (0.157, 0.019),
            (0.162, 0.014),
        ],
        0x1c2530,
    );
    // This frame changes visibility independently of the cabinet. Keep
    // the castings in one vertex-coloured draw, plus the printed legends.
    join(&mut p.enamel, &mut p.steel);
    join(&mut p.enamel, &mut p.rubber);
    for batch in [&mut p.enamel, &mut g.ink] {
        for pos in &mut batch.positions {
            *pos = (Vec3::from_array(*pos) - CART_CENTER).to_array();
        }
    }
    (g.parts.enamel.finish(), g.ink.finish())
}

fn caster(p: &mut Parts, center: Vec3, x: f32) {
    let hub = center + Vec3::Y * 0.055;
    p.rubber.turned(
        hub,
        Vec3::X,
        &[
            (-0.022, 0.049),
            (-0.016, 0.055),
            (0.016, 0.055),
            (0.022, 0.049),
        ],
        0x171b20,
    );
    p.steel
        .turned(hub, Vec3::X, &[(-0.023, 0.031), (0.023, 0.031)], 0x929fa6);
    for s in [-1., 1.] {
        p.steel.case(
            Side,
            hub + vec3(s * 0.026, 0.036, 0.),
            vec3(0.005, 0.115, 0.044),
            0.012,
            0x6f7984,
        );
    }
    p.steel.screw(
        if x < 0. { Left } else { Side },
        hub + Vec3::X * (x * 0.029),
        0.010,
    );
    p.steel.case(
        Top,
        center + Vec3::Y * 0.149,
        vec3(0.073, 0.013, 0.073),
        0.004,
        0xbcc1bf,
    );
}

const COLORS: [u32; 4] = [0x39d3b1, 0xf4aa36, 0xe5e7dc, 0xf8693c];

pub(crate) fn case_seat(index: usize) -> Vec3 {
    let x = if index.is_multiple_of(2) { -0.14 } else { 0.14 };
    let y = if index < 2 { UPPER } else { LOWER };
    vec3(x, y + 0.211, 0.)
}

pub(crate) fn travel_case(index: usize) -> Mesh {
    let mut b = Batch::default();
    let color = COLORS[index];
    let c = case_seat(index);
    b.case(Top, c, vec3(0.249, 0.232, 0.428), 0.029, color);
    b.case(
        Top,
        c + Vec3::Y * 0.073,
        vec3(0.255, 0.019, 0.431),
        0.027,
        0x1f3038,
    );
    for z in [-0.142, 0.142] {
        b.case(
            Top,
            c + Vec3::Z * z,
            vec3(0.255, 0.243, 0.028),
            0.006,
            0x24333c,
        );
    }
    b.case(
        Top,
        c + Vec3::Y * 0.135,
        vec3(0.038, 0.035, 0.14),
        0.012,
        0x152534,
    );
    b.case(
        Front,
        c + Vec3::Z * 0.215,
        vec3(0.155, 0.063, 0.009),
        0.008,
        0x1f3038,
    );
    for i in 0..=index {
        let x = (i as f32 - index as f32 * 0.5) * 0.031;
        b.case(
            Front,
            c + vec3(x, 0., 0.221),
            vec3(0.018, 0.039, 0.004),
            0.002,
            0xfff4cc,
        );
    }
    b.finish()
}

/// Open-front steel stores cabinet with lipped bins and a striped canopy.
pub(crate) fn locker_slot(index: usize) -> Vec3 {
    vec3(0., 0.384 + (COLORS.len() - 1 - index) as f32 * 0.389, 0.058)
}

pub(crate) fn parts_locker() -> Mesh {
    let mut p = Batch::default();
    p.case(
        Top,
        vec3(0., 0.089, 0.),
        vec3(1.56, 0.175, 0.68),
        0.046,
        0x23333f,
    );
    p.case(
        Front,
        vec3(0., 1.12, -0.242),
        vec3(1.48, 1.92, 0.105),
        0.042,
        0x1b2c35,
    );
    for side in [-1., 1.] {
        p.case(
            Top,
            vec3(side * 0.706, 1.12, 0.),
            vec3(0.097, 1.92, 0.61),
            0.028,
            0x176f6a,
        );
        p.case(
            Top,
            vec3(side * 0.706, 1.12, 0.31),
            vec3(0.083, 1.92, 0.034),
            0.01,
            0x39bdaa,
        );
    }
    for (index, color) in COLORS.into_iter().enumerate() {
        let slot = locker_slot(index);
        let y = slot.y - 0.154;
        p.case(
            Top,
            vec3(0., y, 0.061),
            vec3(1.34, 0.051, 0.51),
            0.02,
            0x89999a,
        );
        for i in -2..=2 {
            let c = slot + Vec3::X * (i as f32 * 0.256);
            p.case(Top, c, vec3(0.234, 0.25, 0.465), 0.017, color);
            p.case(
                Top,
                c + Vec3::Y * 0.124,
                vec3(0.196, 0.008, 0.422),
                0.008,
                0x162631,
            );
            p.case(
                Front,
                c + Vec3::Z * 0.236,
                vec3(0.24, 0.036, 0.041),
                0.008,
                0x21323b,
            );
            p.case(
                Front,
                c + vec3(0., -0.067, 0.235),
                vec3(0.135, 0.048, 0.007),
                0.004,
                0xfff8e5,
            );
        }
    }
    p.case(
        Top,
        vec3(0., 1.973, 0.03),
        vec3(1.65, 0.328, 0.783),
        0.054,
        0x154447,
    );
    p.case(
        Top,
        vec3(0., 2.16, 0.03),
        vec3(1.68, 0.066, 0.805),
        0.061,
        0xf6b844,
    );
    // A stencilled cross on the supply flag and safety stripes on both sides.
    for size in [vec3(0.227, 0.075, 0.015), vec3(0.075, 0.227, 0.016)] {
        p.case(Front, vec3(0., 1.976, 0.429), size, 0.009, 0xfaf1d9);
    }
    for x in [-1., 1.] {
        for i in 0..6 {
            p.case(
                Front,
                vec3(x * (0.24 + i as f32 * 0.092), 1.976, 0.429),
                vec3(0.049, 0.136, 0.012),
                0.008,
                0xf9b441,
            );
        }
    }
    p.finish()
}
