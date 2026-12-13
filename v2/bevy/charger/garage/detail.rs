//! Inspection geometry, in the same material batches as the parent part.
//! Flat inlays sit beside raised hardware that catches the work light.
use super::*;
use Plane::{Front, Rear, Top};

pub(super) fn stamp(batch: &mut Batch, axis: Plane, at: Vec3, w: f32, h: f32, paint: u32) {
    let base = batch.offset();
    let n = axis.map(0., 0., 1.);
    for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
        batch.vertex(at + axis.map(x * w, y * h, 0.), n, tint(paint));
    }
    batch
        .indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

// A folded channel or contact finger needs a real silhouette but not
// the rounded profile used for a breaker housing.
pub(super) fn strip(b: &mut Batch, at: Vec3, size: Vec3, colour: u32) {
    let [w, h, d] = size.to_array();
    for (axis, a, u, v) in [
        (Front, Vec3::Z * d, w, h),
        (Rear, Vec3::NEG_Z * d, w, h),
        (Top, Vec3::Y * h, w, d),
        (Plane::Left, Vec3::NEG_X * w, d, h),
        (Plane::Side, Vec3::X * w, d, h),
    ] {
        stamp(b, axis, at + a * 0.5, u, v, colour);
    }
}

pub(super) fn tag(ink: &mut Batch, axis: Plane, at: Vec3, width: f32, index: usize) {
    ink.decal(
        axis,
        at,
        width,
        width * 32. / 72.,
        [256 + index * 64, 832, 64, 32],
    );
}

/// Moulded plugs and a short, sleeved loom. The central diagnostic
/// socket stays vacant and its individual contacts remain visible.
pub(super) fn controller(l: Layout, g: &mut Group) {
    let k = l.k;
    let a = l.controller();
    let v = |x, y, z| a + vec3(x, y, z) * k;
    let p = &mut g.parts;
    tag(&mut g.ink, Front, v(-0.092, 0.010, 0.049), 0.050 * k, 6);
    tag(&mut g.ink, Front, v(-0.063, -0.089, 0.039), 0.030 * k, 7);
    stamp(
        &mut p.steel,
        Front,
        v(-0.103, -0.008, 0.049),
        0.026 * k,
        0.002 * k,
        0xc5b99c,
    );
    for (x, y) in [
        (-0.162, 0.087),
        (0.044, 0.087),
        (0.044, -0.089),
        (-0.161, -0.089),
    ] {
        p.steel.screw(Front, v(x, y, 0.039), 0.005 * k);
    }
    for i in 0..5 {
        let x = -0.118 + i as f32 * 0.015;
        for (w, h) in [(0.0014, 0.008), (0.008, 0.0014)] {
            stamp(
                &mut p.steel,
                Front,
                v(x, 0.069, 0.0524),
                k * w,
                k * h,
                0x636e70,
            );
        }
    }
    // The opening door shares the grey clamp at the left end of the PCB.
    p.steel.case(
        Front,
        v(-0.144, -0.064, 0.044),
        vec3(0.046, 0.033, 0.018) * k,
        0.004,
        0x687d80,
    );
    p.rubber.case(
        Front,
        v(-0.146, -0.064, 0.053),
        vec3(0.031, 0.025, 0.006) * k,
        0.003,
        0x15242b,
    );
    p.rubber.case(
        Front,
        v(-0.005, -0.064, 0.060),
        vec3(0.038, 0.020, 0.011) * k,
        0.002,
        0x142029,
    );
    p.steel.case(
        Front,
        v(-0.005, -0.056, 0.062),
        vec3(0.022, 0.010, 0.010) * k,
        0.002,
        0xb9b4a8,
    );
    // A short return for the AC controller, a branch to each DC fan.
    let x = 0.081;
    let y = if l.ac { -0.119 } else { -0.133 };
    for side in [-1_f32, 1.] {
        let target = x * side;
        let end = v(target, y, 0.036);
        p.rubber.case(
            Front,
            v(target, y, 0.009),
            vec3(0.044, 0.022, 0.055) * k,
            0.002,
            0x182631,
        );
        let strands = [
            (0x26353a, 0.0039),
            (if side < 0. { 0xeea059 } else { 0x5cb8ae }, 0.0026),
            (0xdfd8b8, 0.0021),
        ];
        for (j, (paint, r)) in strands.into_iter().enumerate() {
            let shift = (j as f32 - 1.) * 0.006;
            let start = v(-0.005 + side * (0.009 + shift), -0.066, 0.064);
            let last = end + Vec3::X * (side * shift * k);
            let path: [(Vec3, f32); 11] = std::array::from_fn(|i| {
                let t = i as f32 / 10.;
                let u = 1. - t;
                let b = start + vec3(0., -0.052 + shift, 0.012) * k;
                let c = last + vec3(-side * 0.025, shift, 0.028) * k;
                (
                    start * (u * u * u)
                        + b * (3. * u * u * t)
                        + c * (3. * u * t * t)
                        + last * (t * t * t),
                    r * k,
                )
            });
            p.rubber.tube(&path, paint);
        }
        p.steel.case(
            Front,
            v(target, y, 0.038),
            vec3(0.036, 0.020, 0.009) * k,
            0.002,
            0xb2bebe,
        );
        tag(
            &mut g.ink,
            Front,
            v(target, y, 0.043),
            0.031 * k,
            if l.ac { 7 } else { 8 },
        );
    }
}

/// The AC housing has room for a narrow status rail. The two-lead
/// compact cabinet uses that space for the twin fan bridge instead.
pub(super) fn equipment(l: Layout, g: &mut Group) {
    let a = l.controller();
    let k = l.k;
    let v = |x, y, z| a + vec3(x, y, z) * k;
    let p = &mut g.parts;
    if l.ac {
        p.steel.case(
            Front,
            v(0.204, 0., 0.034),
            vec3(0.044, 0.190, 0.031) * k,
            0.003,
            0x96a4a0,
        );
        p.rubber.case(
            Front,
            v(0.204, 0., 0.051),
            vec3(0.036, 0.154, 0.011) * k,
            0.003,
            0x22313c,
        );
        tag(&mut g.ink, Front, v(0.204, 0.054, 0.057), 0.031 * k, 0);
        for sign in [-1_f32, 1.] {
            p.steel
                .screw(Front, v(0.204, sign * 0.086, 0.050), 0.005 * k);
            let b = v(0.204, -0.019 + sign * 0.027, 0.057);
            p.steel.bore(
                b,
                Vec3::Z,
                &[
                    (0., 0.012 * k),
                    (0.004 * k, 0.012 * k),
                    (0.004 * k, 0.009 * k),
                    (0., 0.009 * k),
                ],
                0xaeb8b0,
            );
            stamp(
                &mut p.glass,
                Front,
                b + Vec3::Z * 0.0005,
                0.011 * k,
                0.010 * k,
                if sign > 0. { 0x94d6af } else { 0xe68c4c },
            );
        }
        return;
    }
    p.steel.case(
        Front,
        v(0., -0.133, -0.004),
        vec3(0.381, 0.030, 0.035) * k,
        0.003,
        0x7d8d91,
    );
    p.rubber.case(
        Front,
        v(0., -0.133, 0.017),
        vec3(0.075, 0.029, 0.011) * k,
        0.003,
        0x142935,
    );
    tag(
        &mut g.ink,
        Front,
        v(0., -0.133, 0.023),
        0.057 * k,
        l.model - 1,
    );
    for side in [-1_f32, 1.] {
        p.steel
            .screw(Front, v(0.172 * side, -0.133, 0.014), 0.006 * k);
        if l.model >= 3 {
            side_duct(l, p, side);
        }
    }
}

/// Wide units reserve a chase on each side of the controller and fans.
/// Stack and media cabinets have clipped cable runs. The largest unit
/// carries a wider pair of hoses with ferrules and a fluid sight gauge.
fn side_duct(l: Layout, p: &mut Parts, side: f32) {
    let k = l.k;
    let a = l.controller() + Vec3::X * (0.224 * k * side);
    let v = |x, y, z| a + vec3(x, y, z) * k;
    let flow = matches!(l.model, 4 | MCS);
    let media = l.model == 5;
    let metal = if media { 0x8f9c99 } else { 0x71818a };
    p.steel.case(
        Front,
        v(0., -0.118, 0.002),
        vec3(0.053, 0.450, 0.073) * k,
        0.005,
        metal,
    );
    p.rubber.case(
        Front,
        v(0., -0.114, 0.039),
        vec3(0.045, 0.415, 0.005) * k,
        0.003,
        0x1b2a33,
    );
    for y in [0.099, -0.331] {
        p.steel.screw(Front, v(0., y, 0.039), 0.005 * k);
    }
    // Curved tails dip into the grommets instead of ending in midair.
    for lane in [-1_f32, 1.] {
        let x = 0.009 * lane;
        let paint = match (l.model, lane > 0.) {
            (3, true) => 0xd57635,
            (4, true) if side > 0. => 0x317f9e,
            (4, true) => 0x9f5941,
            (5, true) => 0xb6bab2,
            _ => 0x2f393e,
        };
        let r = if flow {
            0.0083
        } else if media {
            0.004
        } else {
            0.0065
        };
        let curve = [
            (0.064, 0.035),
            (0.059, 0.048),
            (0.048, 0.054),
            (0.035, 0.055),
            (-0.199, 0.055),
            (-0.225, 0.053),
            (-0.239, 0.048),
            (-0.244, 0.035),
        ]
        .map(|(y, z)| (v(x, y, z), r * k));
        p.rubber.tube(&curve, paint);
        if flow {
            for y in [0.013, -0.185] {
                p.steel.bore(
                    v(x, y, 0.055),
                    Vec3::Y,
                    &[
                        (-0.014 * k, 0.008 * k),
                        (-0.011 * k, 0.009 * k),
                        (0.011 * k, 0.009 * k),
                        (0.014 * k, 0.008 * k),
                    ],
                    0xb9bfb9,
                );
            }
        }
    }
    for y in [0.066, -0.245] {
        p.rubber.case(
            Front,
            v(0., y, 0.046),
            vec3(0.042, 0.031, 0.020) * k,
            0.003,
            0x465855,
        );
        stamp(
            &mut p.steel,
            Front,
            v(0., y, 0.0565),
            0.034 * k,
            0.005 * k,
            0xc8cdc3,
        );
    }
    for y in [-0.048, -0.143] {
        p.steel.case(
            Front,
            v(0., y, 0.054),
            vec3(0.046, 0.012, 0.021) * k,
            0.002,
            0x9ca8a8,
        );
        p.steel.screw(Front, v(-side * 0.013, y, 0.065), 0.004 * k);
    }
    if flow {
        let b = v(0., -0.289, 0.045);
        p.steel.bore(
            b,
            Vec3::Z,
            &[
                (0., 0.021 * k),
                (0.012 * k, 0.021 * k),
                (0.015 * k, 0.018 * k),
                (0.015 * k, 0.016 * k),
                (0., 0.016 * k),
            ],
            0xb9c2bd,
        );
        p.glass.turned(
            b,
            Vec3::Z,
            &[(0., 0.015 * k), (0.010 * k, 0.015 * k)],
            0x1a6891,
        );
        for j in 0..3 {
            stamp(
                &mut p.steel,
                Front,
                v(0., -0.296 + (j as f32) * 0.007, 0.0555),
                if j == 1 { 0.021 * k } else { 0.012 * k },
                0.002 * k,
                0xb5e5ec,
            );
        }
    } else if media {
        p.rubber.case(
            Front,
            v(0., -0.29, 0.046),
            vec3(0.037, 0.049, 0.020) * k,
            0.003,
            0x81928d,
        );
        for sign in [-1_f32, 1.] {
            stamp(
                &mut p.steel,
                Front,
                v(0., -0.29 + sign * 0.010, 0.0565),
                0.026 * k,
                0.011 * k,
                0x1f2d31,
            );
            stamp(
                &mut p.led,
                Front,
                v(0., -0.29 + sign * 0.010, 0.057),
                0.019 * k,
                0.004 * k,
                0xa2f1d7,
            );
        }
    } else {
        for i in 0..4 {
            p.steel.case(
                Front,
                v(0., -0.271 - 0.012 * i as f32, 0.046),
                vec3(0.040, 0.004, 0.015) * k,
                0.001,
                0x92a5ad,
            );
        }
    }
}
