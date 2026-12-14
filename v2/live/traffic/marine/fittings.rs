//! The deck hardware, inlet coaming, fenders, and parked-only warps.
use super::*;

// Forward eye on the inside fascia below the pier, aft horn on deck.
// Both positions are shared by all six fingers of the floating quay.
pub(super) const DOCK: [Vec3; 2] = [vec3(1.20, -0.08, -1.31), vec3(1.43, 0.1, 4.35)];

// Back the aperture with a recessed, watertight carrier. The common
// combo socket and the boat-specific gasket slide into it from outside.
fn inlet_coaming(y: &mut Yard) {
    let face = inlet();
    y.panel(
        INK,
        face.transform_point(vec3(0., -0.025, -0.071)),
        vec3(0.187, 0.241, 0.052),
        0.039,
        face.rotation,
    );
}

fn cleat(y: &mut Yard, foot: Vec3) {
    let p = |h, z| foot + vec3(0., h, z);
    y.pad(INK, foot, vec3(0.064, 0.012, 0.196), 0.028);
    y.pad(STEEL, p(0.011, 0.), vec3(0.06, 0.018, 0.191), 0.026);
    for s in SIDES {
        y.tube(STEEL, p(0.015, s * 0.043), p(0.061, s * 0.031), 0.016);
        y.tube(TRIM, p(0.019, s * 0.071), p(0.021, s * 0.071), 0.0055);
    }
    y.sweep(
        STEEL,
        &[
            (p(0.078, -0.13), 0.006),
            (p(0.077, -0.127), 0.011),
            (p(0.064, -0.066), 0.016),
            (p(0.063, 0.), 0.017),
            (p(0.064, 0.066), 0.016),
            (p(0.077, 0.127), 0.011),
            (p(0.078, 0.13), 0.006),
        ],
        12,
        true,
    );
}

fn warp(y: &mut Yard, start: Vec3, end: Vec3) {
    // Three laid strands between cleats. The aft loop passes over
    // the rub rail before the slack settles toward the dock.
    let axis = (end - start).normalize();
    let u = Vec3::Y.cross(axis).normalize();
    let v = axis.cross(u);
    let bow = end.z < 0.;
    for strand in 0..3 {
        let phase = strand as f32 * TAU / 3.;
        let mut rope = Vec::with_capacity(97);
        for i in 0..=96 {
            let t = i as f32 / 96.;
            let (s, c) = (phase + t * TAU * 10.).sin_cos();
            // Lift clear of the gunwale, then lead the bow line down
            // through the eye, leaving the entire deck for the cable.
            let (rise, sag, bend) = if bow {
                (1.13, 0.105, 0.259 * t.powi(4) * (1. - t))
            } else {
                (0.68, 0.052, 0.)
            };
            let lift = rise * t * (1. - t).powi(7);
            let mid = start.lerp(end, t) + vec3(0., lift - sag * t * (1. - t), bend);
            rope.push(mid + (u * c + v * s) * 0.0043);
        }
        y.rail(LINE, &rope, 0.0047);
    }
    for p in [start, end] {
        let looped = (0..=24)
            .map(|i| {
                let (s, c) = (i as f32 * TAU / 24.).sin_cos();
                if bow && p == end {
                    // One side crosses the eye's centre, the other
                    // returns around the inside of the 44 mm ring.
                    p + vec3(0.044 * (s - 1.), 0., 0.029 * c)
                } else {
                    p + vec3(0.025 * s, -0.004 * s, 0.062 * c)
                }
            })
            .collect::<Vec<_>>();
        y.rail(LINE, &looped, 0.0085);
    }
}

fn moorings(y: &mut Yard) {
    for (i, z) in [-1.03, 3.887].into_iter().enumerate() {
        let height = hull::sheer(z, 1.);
        let x = hull::beam(z) - 0.107;
        for s in SIDES {
            let point = vec3(s * x, height + 0.006, z);
            cleat(y, point);
            if s > 0. {
                warp(y, point + Vec3::Y * 0.043, DOCK[i]);
            }
        }
    }
    // Keep the deck eyes in place when the crew stow the fenders.
    // Tie lines and fluted air chambers are one independently visible mesh.
    for z in [0.164, 3.332] {
        let x = hull::beam(z);
        let rail = hull::sheer(z, 1.);
        let at = |height| vec3(x + 0.101, height, z);
        let tie = vec3(x - 0.088, rail, z);
        y.hoop(STEEL, tie + Vec3::Y * 0.015, Vec3::X, 0.024, 0.006);
        y.rail(
            (FENDER, 0xd7cec0),
            &[
                tie + Vec3::Y * 0.038,
                tie + vec3(0.056, 0.025, 0.),
                tie + vec3(0.141, 0.014, 0.),
                at(rail - 0.052),
                at(0.206),
            ],
            0.007,
        );
        y.sweep(
            (FENDER, LINEN.1),
            &[
                (at(-0.298), 0.034),
                (at(-0.284), 0.057),
                (at(-0.251), 0.077),
                (at(-0.209), 0.08),
                (at(0.114), 0.08),
                (at(0.154), 0.077),
                (at(0.177), 0.056),
                (at(0.184), 0.032),
            ],
            20,
            true,
        );
        for i in 0..12 {
            let (s, c) = (i as f32 * TAU / 12.).sin_cos();
            let rib = vec3(0.078 * c, 0., 0.078 * s);
            y.tube(
                (FENDER, 0xe4dbc8),
                at(-0.234) + rib,
                at(0.146) + rib,
                0.0034,
            );
        }
        for (a, b) in [(-0.296, -0.254), (0.153, 0.19)] {
            y.tube((FENDER, TRIM.1), at(a), at(b), 0.06);
            y.hoop((FENDER, PEARL.1), at(a), Vec3::Y, 0.058, 0.003);
        }
        for h in [-0.307, 0.205] {
            y.hoop((FENDER, TRIM.1), at(h), Vec3::Z, 0.025, 0.012);
        }
    }
}

fn propulsion(y: &mut Yard) {
    // Compact inboard electric drive below the walkable swim platform.
    y.pad(
        TRIM,
        vec3(0., -0.557, 4.08),
        vec3(0.212, 0.477, 0.196),
        0.063,
    );
    y.pad(
        INK,
        vec3(0., -0.746, 4.17),
        vec3(0.349, 0.034, 0.343),
        0.057,
    );
    y.sweep(
        TRIM,
        &[
            (vec3(0., -0.86, 4.03), 0.086),
            (vec3(0., -0.86, 4.162), 0.09),
            (vec3(0., -0.86, 4.344), 0.061),
        ],
        18,
        true,
    );
    let hub = vec3(0., -0.86, 4.36);
    y.tube(STEEL, hub - Vec3::Z * 0.042, hub + Vec3::Z * 0.056, 0.045);
    for i in 0..3 {
        let angle = TAU * i as f32 / 3.;
        y.patch(BRONZE, [7, 5], Vec3::Z, |u, v| {
            let (s, c) = (angle + v * 0.55).sin_cos();
            let w = (u - 0.5) * (0.041 + 0.099 * (PI * v).sin());
            hub + vec3(c, s, 0.) * (0.036 + 0.144 * v) + vec3(-s, c, 0.45) * w
        });
    }
}

fn ornaments(y: &mut Yard) {
    for s in SIDES {
        let z = -1.389;
        let x = hull::beam(z) - 0.054;
        let p = vec3(s * x, hull::sheer(z, s) + 0.01, z);
        let axis = Quat::from_rotation_y(0.61 * s);
        y.panel(STEEL, p, vec3(0.094, 0.027, 0.151), 0.038, axis);
        y.panel(
            if s > 0. { GREEN } else { RED },
            p + Vec3::Y * 0.02,
            vec3(0.088, 0.029, 0.118),
            0.033,
            axis,
        );
        y.panel(
            TRIM,
            p + Vec3::Y * 0.036,
            vec3(0.075, 0.012, 0.118),
            0.033,
            axis,
        );
        // Four flush chrome gills above the swage, set to the hull taper.
        for i in 0..4 {
            let z = 2.826 + i as f32 * 0.083;
            let panel = |u: f32, v: f32| {
                let p = canted(z, u, v);
                vec3(s * p.x, p.y, p.z)
            };
            y.patch(TRIM, [1, 4], Vec3::X * s, panel);
            y.tube(STEEL, panel(0., 0.), panel(0., 1.), 0.006);
        }
    }
    y.pad(
        TRIM,
        vec3(0., 0.145, 4.048),
        vec3(0.535, 0.047, 0.026),
        0.017,
    );
    y.pad(
        DISPLAY,
        vec3(0., 0.145, 4.062),
        vec3(0.32, 0.019, 0.006),
        0.008,
    );
    y.pad(
        TRIM,
        vec3(0., 0.246, 4.05),
        vec3(0.354, 0.131, 0.024),
        0.034,
    );
    // Swept double-wave emblem on the transom.
    for d in [-0.018, 0.018] {
        let line = (0..=20)
            .map(|i| {
                let t = i as f32 / 20.;
                vec3(
                    (t - 0.5) * 0.238,
                    0.246 + d + 0.017 * (TAU * t).sin(),
                    4.068,
                )
            })
            .collect::<Vec<_>>();
        y.rail(if d < 0. { STEEL } else { BRONZE }, &line, 0.007);
    }
}

fn canted(z: f32, u: f32, v: f32) -> Vec3 {
    let z = z + v * 0.108 + u * 0.049;
    let h = 0.127 + v * 0.118;
    vec3(hull::beam(z) + 0.003 - 0.012 * v, h, z)
}

pub(super) fn build(y: &mut Yard) {
    inlet_coaming(y);
    moorings(y);
    propulsion(y);
    ornaments(y);
}
