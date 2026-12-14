//! Touring equipment. The cassette is secured against the passenger side,
//! and both roof modules sit on the same crossbars as the extractor housing.
use super::*;

pub(super) fn conversion(k: &mut Kit) {
    glazing(k);
    graphics(k);
    roof(k);
    awning(k);
    ladder(k);
    galley(k);
}

fn glazing(k: &mut Kit) {
    // The side lites have tapered reveals. Align the posts to the rake
    // of the greenhouse so the leather trim meets the inside of the glass.
    for s in SIDES {
        let q = Quat::from_rotation_z(s * 0.065);
        for (z, w, tint) in [
            (0.616, 0.183, SEAL),
            (2.219, 0.227, MARINE),
            (3.758, 0.302, PORCELAIN),
        ] {
            k.cushion(
                tint,
                vec3(s * 0.96, 1.672, z),
                vec3(0.092, 0.89, w),
                0.027,
                q,
            );
        }
        for (start, end) in [(0.695, 2.116), (2.32, 3.618)] {
            let center = (start + end) * 0.5;
            let d = end - start;
            for (y, h) in [(1.319, 0.144), (2.013, 0.153)] {
                let x = 0.966 - 0.065 * (y - 1.672);
                k.cushion(
                    SEAL,
                    vec3(s * x, y, center),
                    vec3(0.071, h, d + 0.023),
                    0.016,
                    q,
                );
            }
            for z in [start, end] {
                k.cushion(
                    SEAL,
                    vec3(s * 0.963, 1.661, z),
                    vec3(0.082, 0.832, 0.058),
                    0.019,
                    q,
                );
            }
            k.cushion(
                SEAL,
                vec3(s * 0.957, 1.655, center + 0.158),
                vec3(0.079, 0.566, 0.027),
                0.008,
                q,
            );
            k.cushion(
                GRAPHITE,
                vec3(s * 0.993, 1.391, center),
                vec3(0.039, 0.019, d - 0.048),
                0.006,
                q,
            );
        }
        k.side(
            SEAL,
            vec3(s * 0.986, 1.161, 3.783),
            vec3(0.071, 0.019, 0.204),
            0.008,
        );
        k.side(
            AMBER,
            vec3(s * 1.016, 0.526, 3.77),
            vec3(0.022, 0.037, 0.118),
            0.016,
        );
        k.side(
            AMBER,
            vec3(s * 1.015, 0.53, 0.854),
            vec3(0.02, 0.033, 0.129),
            0.015,
        );
        // Passenger-side sliding entry, rail and serviceable outer pull.
        if s > 0. {
            for z in [0.669, 2.203] {
                k.line(
                    SEAL,
                    &[
                        vec3(1.012, 0.477, z),
                        vec3(1.018, 0.786, z),
                        vec3(1.018, 1.074, z),
                        vec3(1.003, 1.247, z),
                    ],
                    0.005,
                );
            }
            k.side(
                INK,
                vec3(1.016, 1.121, 2.974),
                vec3(0.021, 0.047, 1.479),
                0.015,
            );
            k.side(
                GRAPHITE,
                vec3(1.028, 1.118, 2.974),
                vec3(0.008, 0.013, 1.457),
                0.006,
            );
            k.handle(vec3(1.026, 1.131, 0.877), 1.);
            k.panel(
                INK,
                vec3(1.056, 0.283, 1.424),
                vec3(0.218, 0.064, 1.353),
                0.032,
            );
            k.panel(
                SATIN,
                vec3(1.142, 0.291, 1.424),
                vec3(0.039, 0.045, 1.339),
                0.012,
            );
        }
    }
    // Two rear door apertures, meeting stile and seals.
    for x in [-0.754, 0., 0.754] {
        k.cushion(
            PORCELAIN,
            vec3(x, 1.669, 4.019),
            vec3(0.113, 0.844, 0.083),
            0.027,
            Quat::from_rotation_x(-0.031),
        );
    }
    k.face(
        SEAL,
        vec3(0., 1.657, 4.068),
        vec3(0.011, 0.878, 0.016),
        0.004,
    );
    for y in [1.32, 2.018] {
        k.face(SEAL, vec3(0., y, 4.019), vec3(1.514, 0.151, 0.055), 0.016);
    }
    for x in [-0.79, 0.79] {
        for y in [0.692, 1.83] {
            k.face(
                GRAPHITE,
                vec3(x, y, 4.053),
                vec3(0.108, 0.062, 0.042),
                0.012,
            );
            k.tube(
                SATIN,
                vec3(x, y - 0.042, 4.071),
                vec3(x, y + 0.042, 4.071),
                0.014,
            );
        }
    }
}

fn graphics(k: &mut Kit) {
    // Two fine waves in the paint follow the waist of the van. Keep both
    // on the straight section between the cab door and the rear lamps.
    for side in SIDES {
        for (line, lo, thick) in [(MARINE, 0., 0.091), (COPPER, 0.109, 0.015)] {
            let point = |i, upper: bool| {
                let t = i as f32 / 23.;
                let height = 0.829 + 0.163 * t + 0.034 * (TAU * t + 0.528).sin();
                vec3(
                    side * (PAINT_X + 0.003),
                    height
                        + lo
                        + if upper {
                            thick * (0.454 + 0.54 * t)
                        } else {
                            0.
                        },
                    0.555 + t * 3.231,
                )
            };
            for i in 0..23 {
                let mut points = [
                    point(i, false),
                    point(i + 1, false),
                    point(i + 1, true),
                    point(i, true),
                ];
                if side > 0. {
                    points.swap(1, 3);
                }
                k.quad(line, points);
            }
        }
        // Circular compass emblem with raised metal dial.
        let c = vec3(side * 1.011, 0.658, 1.931);
        let out = Vec3::X * side;
        k.lathe(
            MARINE,
            c,
            out,
            &[(-0.004, 0.077), (0.008, 0.077), (0.011, 0.073)],
            24,
            true,
        );
        k.lathe(
            COPPER,
            c,
            out,
            &[(0.01, 0.071), (0.014, 0.07), (0.014, 0.064)],
            24,
            false,
        );
        let center = c + out * 0.014;
        for sign in SIDES {
            let high = center + vec3(0., 0.053, -0.022) * sign;
            k.beam(
                if sign > 0. { PORCELAIN } else { COPPER },
                center,
                high,
                0.008,
                0.017,
            );
        }
    }
}

fn galley(k: &mut Kit) {
    // Flush locker with a real door reveal, a foldaway latch, and an
    // extractor grille on the outside wall behind the kitchenette.
    k.side(
        INK,
        vec3(-1.011, 0.647, 1.068),
        vec3(0.023, 0.316, 0.659),
        0.041,
    );
    k.side(
        LIVERY,
        vec3(-1.022, 0.647, 1.068),
        vec3(0.018, 0.292, 0.636),
        0.031,
    );
    k.side(
        GRAPHITE,
        vec3(-1.032, 0.639, 1.309),
        vec3(0.017, 0.066, 0.038),
        0.009,
    );
    for z in [0.821, 1.297] {
        k.tube(
            SATIN,
            vec3(-1.038, 0.778, z - 0.044),
            vec3(-1.038, 0.778, z + 0.044),
            0.007,
        );
    }
    let vent = vec3(-1.012, 1.154, 1.563);
    k.side(SEAL, vent, vec3(0.033, 0.119, 0.521), 0.022);
    for i in -2..=2 {
        k.block(
            GRAPHITE,
            vent + vec3(-0.016, 0.019 * i as f32, 0.),
            vec3(0.019, 0.009, 0.469),
        );
    }
    // Hook-up locker well behind the traction inlet.
    let c = vec3(-1.006, 0.691, 3.386);
    k.side(SEAL, c, vec3(0.043, 0.193, 0.178), 0.029);
    k.side(
        MARINE,
        c - Vec3::X * 0.022,
        vec3(0.008, 0.164, 0.156),
        0.024,
    );
    k.tube(
        SATIN,
        c + vec3(-0.028, 0.08, -0.051),
        c + vec3(-0.028, 0.08, 0.051),
        0.009,
    );
}

fn roof(k: &mut Kit) {
    for s in SIDES {
        k.tube(
            INK,
            vec3(s * 0.793, 2.607, 0.151),
            vec3(s * 0.793, 2.607, 3.71),
            0.016,
        );
        k.line(
            SATIN,
            &[
                vec3(s * 0.78, 2.605, 0.201),
                vec3(s * 0.78, 2.681, 0.35),
                vec3(s * 0.78, 2.681, 3.631),
                vec3(s * 0.78, 2.599, 3.792),
            ],
            0.021,
        );
        for z in [0.416, 1.119, 1.564, 2.136, 2.535, 3.396] {
            k.panel(
                SEAL,
                vec3(s * 0.679, 2.636, z),
                vec3(0.105, 0.044, 0.089),
                0.017,
            );
        }
    }
    for z in [0.416, 1.119, 1.564, 2.136, 2.535, 3.396] {
        k.block(GRAPHITE, vec3(0., 2.664, z), vec3(1.587, 0.022, 0.038));
    }
    // Two independently framed solar modules with individual cells,
    // interconnects and a routed cable to the watertight roof gland.
    for z in [0.766, 1.861] {
        k.panel(STEEL, vec3(0., 2.689, z), vec3(1.427, 0.041, 1.041), 0.019);
        k.block((1, 0x566779), vec3(0., 2.709, z), vec3(1.396, 0.008, 1.009));
        for x in 0..8 {
            for j in 0..6 {
                let u = (x as f32 - 3.5) * 0.174;
                let v = z + (j as f32 - 2.5) * 0.167;
                let tint = [(1, 0x172942), (1, 0x182e4b), (1, 0x1b314f)][(x + 2 * j) % 3];
                k.block(tint, vec3(u, 2.713, v), vec3(0.17, 0.008, 0.163));
            }
            for u in [-0.035, 0.035] {
                k.block(
                    (1, 0x465979),
                    vec3((x as f32 - 3.5) * 0.174 + u, crate::live::mm(2718), z),
                    vec3(0.002, 0.003, 0.997),
                );
            }
        }
    }
    k.panel(
        PORCELAIN,
        vec3(-0.577, 2.653, 2.714),
        vec3(0.106, 0.056, 0.132),
        0.023,
    );
    k.line(
        SEAL,
        &[
            vec3(-0.583, 2.681, 2.309),
            vec3(-0.583, 2.643, 2.408),
            vec3(-0.579, 2.643, 2.678),
        ],
        0.011,
    );
    // The slim cooling unit has a domed front, intake fins and round
    // extraction grille. Its top is the highest point of the conversion.
    k.panel(
        SEAL,
        vec3(0., 2.684, 2.941),
        vec3(0.881, 0.065, 1.008),
        0.117,
    );
    k.body(
        PORCELAIN,
        &[
            (2.684, 0.883, 2.436, 3.429, 0.132),
            (2.736, 0.928, 2.41, 3.448, 0.138),
            (2.789, 0.914, 2.481, 3.429, 0.124),
            (2.815, 0.841, 2.604, 3.384, 0.116),
        ],
    );
    let fan = vec3(0., 2.813, 3.032);
    k.tube(SEAL, fan, fan + Vec3::Y * 0.008, 0.241);
    for i in -6..=6 {
        let delta = i as f32 * 0.034;
        let h = (0.23 * 0.23 - delta * delta).sqrt();
        k.block(
            GRAPHITE,
            fan + vec3(0., 0.011, delta),
            vec3(h * 2., 0.008, 0.009),
        );
    }
    for s in SIDES {
        for j in -2..=2 {
            k.block(
                GRAPHITE,
                vec3(0.461 * s, 2.748, 2.907 + j as f32 * 0.076),
                vec3(0.009, 0.046, 0.031),
            );
        }
    }
    k.panel(
        INK,
        vec3(0., 2.648, 3.693),
        vec3(0.649, 0.068, 0.282),
        0.069,
    );
    k.panel(
        (1, 0x394956),
        vec3(0., 2.694, 3.693),
        vec3(0.57, 0.036, 0.209),
        0.042,
    );
}

fn awning(k: &mut Kit) {
    // Closed cassette and porch light over the sliding passenger entry.
    for z in [0.585, 1.584, 2.806, 3.693] {
        k.panel(
            GRAPHITE,
            vec3(0.947, 2.333, z),
            vec3(0.116, 0.106, 0.182),
            0.029,
        );
    }
    k.side(
        MARINE,
        vec3(1.014, 2.326, 2.139),
        vec3(0.158, 0.166, 3.441),
        0.072,
    );
    k.side(
        PORCELAIN,
        vec3(1.064, 2.343, 2.139),
        vec3(0.069, 0.119, 3.322),
        0.051,
    );
    k.side(
        COPPER,
        vec3(1.091, 2.293, 2.139),
        vec3(0.014, 0.016, 3.187),
        0.007,
    );
    k.side(
        INK,
        vec3(0.953, 2.164, 1.336),
        vec3(0.083, 0.053, 0.871),
        0.022,
    );
    k.block(
        (3, 0xffdd9f),
        vec3(0.974, 2.141, 1.336),
        vec3(0.041, 0.011, 0.811),
    );
}

fn ladder(k: &mut Kit) {
    // Folded ladder sits on the left rear door, inside the bumper line.
    for x in [-0.645, -0.241] {
        k.line(
            GRAPHITE,
            &[
                vec3(x, 0.611, 4.046),
                vec3(x, 0.656, 4.127),
                vec3(x, 2.354, 4.127),
                vec3(x, 2.386, 4.009),
            ],
            0.017,
        );
        for y in [1.142, 1.983] {
            k.tube(INK, vec3(x, y, 4.015), vec3(x, y, 4.115), 0.016);
        }
    }
    for j in 0..6 {
        k.panel(
            SATIN,
            vec3(-0.443, 0.796 + j as f32 * 0.284, 4.12),
            vec3(0.42, 0.034, 0.043),
            0.013,
        );
    }
}
