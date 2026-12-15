//! A shallow AC control compartment, or the off-board conversion and
//! cooling rack behind the fast charger. The AC pedestal omits both
//! the cooling assembly and the serviceable DC module bays.
use super::*;
use Plane::Front;

pub(super) fn build(l: Layout, groups: &mut Vec<Group>) {
    let mut board = Group::new(Joint::Frame, Some(Part::Controller));
    controller(l, &mut board);
    detail::controller(l, &mut board);
    detail::equipment(l, &mut board);
    groups.push(board);
    if l.ac {
        return;
    }
    let mut cool = Group::new(Joint::Frame, Some(Part::Fan));
    for i in 0..2 {
        fan(l, &mut cool, i);
        groups.push(impeller(i));
    }
    filter(l, &mut cool);
    power::build(l, groups);
    groups.push(cool);
}

fn controller(l: Layout, g: &mut Group) {
    let at = l.controller();
    let k = l.k;
    let p = &mut g.parts;
    let v = |x, y, z| at + vec3(x, y, z) * k;
    let w = l.width - 0.044;
    p.steel.case(
        Front,
        v(0., 0., -0.018),
        vec3(w, 0.236 * k, 0.086 * k),
        0.011,
        0x717f88,
    );
    p.rubber.case(
        Front,
        v(0., 0., 0.018),
        vec3(w - 0.015, 0.221 * k, 0.019 * k),
        0.008,
        0x27343b,
    );
    let ctrl = v(-0.059, 0., 0.031);
    p.rubber
        .case(Front, ctrl, vec3(0.229, 0.201, 0.013) * k, 0.006, 0x155447);
    g.ink.decal(
        Front,
        ctrl + Vec3::Z * 0.007 * k,
        0.222 * k,
        0.192 * k,
        [512, 576, 512, 256],
    );

    // Separate package lids, strain clamps, a radio can, and a bank of
    // capacitors casting a real silhouette over the silk-screen traces.
    for (x, y, s) in [
        (-0.092, 0.011, 0.061),
        (-0.027, 0.038, 0.038),
        (-0.026, -0.012, 0.036),
        (-0.144, 0.048, 0.023),
    ] {
        let a = v(x, y, 0.042);
        p.rubber.case(
            Front,
            a,
            vec3(s + 0.006, s + 0.006, 0.003) * k,
            0.001,
            0x9aa9a4,
        );
        p.rubber.case(
            Front,
            a + Vec3::Z * 0.0035 * k,
            vec3(s, s, 0.006) * k,
            0.002,
            0x1b222b,
        );
        p.steel
            .screw(Front, a + vec3(s * 0.32, s * 0.32, 0.0065) * k, 0.0016 * k);
    }
    for i in 0..5 {
        let q = v(-0.118 + i as f32 * 0.015, 0.069, 0.038);
        p.steel.turned(
            q,
            Vec3::Z,
            &[
                (0., 0.006 * k),
                (0.013 * k, 0.006 * k),
                (0.014 * k, 0.005 * k),
            ],
            0xabbabe,
        );
        p.rubber.bore(
            q,
            Vec3::Z,
            &[(0.001 * k, 0.0064 * k), (0.011 * k, 0.0064 * k)],
            0x163343,
        );
    }
    for i in 0..3 {
        let q = v(-0.121 + i as f32 * 0.058, -0.064, 0.046);
        p.steel
            .case(Front, q, vec3(0.047, 0.031, 0.022) * k, 0.003, 0xc3c7c5);
        p.rubber.case(
            Front,
            q + Vec3::Z * 0.011 * k,
            vec3(0.039, 0.021, 0.003) * k,
            0.002,
            0x0c171c,
        );
        for j in -3..=3 {
            let pin = q + vec3(0.005 * j as f32, -0.004, 0.013) * k;
            p.steel
                .case(Front, pin, vec3(0.0015, 0.011, 0.001) * k, 0.0006, 0xc49d65);
        }
    }
    for row in 0..2 {
        for i in 0..4 {
            let q = v(0.021 + i as f32 * 0.007, 0.042 - row as f32 * 0.021, 0.041);
            p.rubber
                .case(Front, q, vec3(0.005, 0.013, 0.006) * k, 0.0016, 0xb8aa81);
        }
    }
    // Auxiliary supply, its heat spreader, separate communications lamps.
    let supply = v(0.121, 0., 0.043);
    p.steel.case(
        Front,
        supply,
        vec3(0.112, 0.201, 0.038) * k,
        0.007,
        0xadb5b4,
    );
    p.rubber.case(
        Front,
        v(0.121, 0.041, 0.062),
        vec3(0.092, 0.087, 0.002) * k,
        0.002,
        0x283439,
    );
    for i in -5..=5 {
        p.steel.case(
            Front,
            v(0.121 + i as f32 * 0.008, 0.041, 0.066),
            vec3(0.003, 0.082, 0.013) * k,
            0.001,
            0x929fa0,
        );
    }
    g.ink.decal(
        Front,
        v(0.121, -0.031, 0.063),
        0.092 * k,
        0.0345 * k,
        [0, 96, 256, 96],
    );
    for i in -1..=1 {
        let a = v(0.121 + 0.021 * i as f32, -0.071, 0.062);
        p.rubber.turned(
            a,
            Vec3::Z,
            &[(0., 0.006 * k), (0.003 * k, 0.006 * k)],
            0x1a282e,
        );
        let lights = if i > 0 { &mut p.glass } else { &mut p.led };
        lights.turned(
            a,
            Vec3::Z,
            &[(0.003 * k, 0.004 * k), (0.005 * k, 0.003 * k)],
            0x79ead2,
        );
    }
    for side in [-1., 1.] {
        for y in [-0.104, 0.104] {
            p.steel.screw(
                Front,
                at + vec3(side * (w * 0.5 - 0.008), y * k, 0.027 * k),
                0.006 * k,
            );
        }
    }
    g.accent.case(
        Front,
        v(0., 0.112, 0.027),
        vec3(0.106, 0.004, 0.003) * k,
        0.001,
        0xffffff,
    );
}

fn fan(l: Layout, g: &mut Group, head: usize) {
    let a = l.fan(head);
    let k = l.k;
    let p = &mut g.parts;
    p.steel.case(
        Front,
        a - Vec3::Z * 0.037 * k,
        vec3(0.192, 0.192, 0.057) * k,
        0.009,
        0x747f85,
    );
    p.rubber.case(
        Front,
        a - Vec3::Z * 0.013 * k,
        vec3(0.186, 0.186, 0.019) * k,
        0.006,
        0x1f2c35,
    );
    p.rubber.turned(
        a,
        Vec3::Z,
        &[(-0.005 * k, 0.083 * k), (-0.002 * k, 0.083 * k)],
        0x070e13,
    );
    p.steel.bore(
        a,
        Vec3::Z,
        &[
            (-0.004 * k, 0.083 * k),
            (0.016 * k, 0.083 * k),
            (0.017 * k, 0.086 * k),
            (-0.004 * k, 0.086 * k),
        ],
        0x535e62,
    );
    for r in [0.030, 0.043, 0.057, 0.072, 0.082] {
        let ring: [(Vec3, f32); 49] = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / 48.).sin_cos();
            (a + vec3(c * r, s * r, 0.026) * k, 0.00142 * k)
        });
        p.steel.tube(&ring, 0xabb6b7);
    }
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let boss = a + vec3(x * 0.081, y * 0.081, -0.003) * k;
            p.steel.turned(
                boss,
                Vec3::Z,
                &[(0., 0.008 * k), (0.021 * k, 0.008 * k)],
                0x63727b,
            );
            p.steel.screw(Front, boss + Vec3::Z * 0.022 * k, 0.0055 * k);
            let wire = [
                (a + vec3(x * 0.014, y * 0.014, 0.029) * k, 0.002 * k),
                (a + vec3(x * 0.064, y * 0.064, 0.029) * k, 0.002 * k),
                (boss + Vec3::Z * 0.020 * k, 0.002 * k),
            ];
            p.steel.tube(&wire, 0xa5adaf);
        }
    }
    p.steel.turned(
        a,
        Vec3::Z,
        &[
            (0.021 * k, 0.023 * k),
            (0.028 * k, 0.023 * k),
            (0.033 * k, 0.018 * k),
        ],
        0xb9c3bf,
    );
    p.rubber.turned(
        a,
        Vec3::Z,
        &[(0.033 * k, 0.015 * k), (0.034 * k, 0.015 * k)],
        0x263744,
    );
    g.ink.decal(
        Front,
        a + Vec3::Z * 0.0345 * k,
        0.021 * k,
        0.021 * k,
        [256, 384, 96, 96],
    );
}

fn impeller(head: usize) -> Group {
    let mut g = Group::new(Joint::Fan(head), Some(Part::Fan));
    let b = &mut g.parts.rubber;
    b.turned(
        Vec3::ZERO,
        Vec3::Z,
        &[(-0.001, 0.025), (0.013, 0.024), (0.018, 0.021)],
        0x4b555c,
    );
    // A pitch change and a swept trailing edge give each blade a distinct
    // highlight through the guard. The guard never turns with the hub.
    for vane in 0..7 {
        let base = b.offset();
        for j in 0..=8 {
            let t = j as f32 / 8.;
            let r = 0.019 + 0.061 * t;
            for u in [0., 0.5, 1.] {
                let angle = TAU * vane as f32 / 7. - 0.62 * t * t + u * (0.64 - 0.26 * t);
                let (s, c) = angle.sin_cos();
                let normal = vec3(s * 0.46, -c * 0.46, 1.).normalize();
                let tip = if j == 8 {
                    0.004 * (u - 0.5_f32).abs() * 2.
                } else {
                    0.
                };
                b.vertex(
                    vec3((r - tip) * c, (r - tip) * s, 0.003 + u * 0.010 + t * 0.002),
                    normal,
                    // A balance mark keeps rotation legible when the
                    // frame rate aliases the seven repeating blades.
                    tint(if vane == 0 && j >= 7 {
                        0xffd478
                    } else if u == 0. {
                        0x31424c
                    } else if u == 1. {
                        0xb3c0b7
                    } else {
                        0x7d9292
                    }),
                );
            }
        }
        for i in 0..8 {
            for j in 0..2 {
                let k = base + i * 3 + j;
                b.indices.extend([k, k + 3, k + 4, k, k + 4, k + 1]);
            }
        }
    }
    g
}

fn filter(l: Layout, g: &mut Group) {
    let k = l.k;
    let w = l.width - 0.045;
    let a = l.fan(0).with_x(0.) + vec3(0., -0.128, 0.037) * k;
    let p = &mut g.parts;
    p.steel
        .case(Front, a, vec3(w, 0.052 * k, 0.045 * k), 0.006, 0x96a1a4);
    p.rubber.case(
        Front,
        a + Vec3::Z * 0.023 * k,
        vec3(w - 0.013, 0.039 * k, 0.003 * k),
        0.002,
        0x253844,
    );
    // Folded pleats across the replaceable filter medium. Alternate
    // light and dark faces catch the inspection lamp as the camera orbits.
    for i in 0..46 {
        let pitch = (w - 0.042) / 46.;
        let dx = (i as f32 - 22.5) * pitch;
        let q = a + vec3(dx, 0., 0.0245 * k);
        let base = p.steel.offset();
        for (x, z, c) in [
            (-0.39, 0., 0x464e49),
            (-0.17, 0.005, 0xc2cabb),
            (0.17, 0.005, 0x99a899),
            (0.39, 0., 0x465654),
        ] {
            let norm = vec3(x, 0., 0.36).normalize();
            for y in [-0.017, 0.017] {
                p.steel
                    .vertex(q + vec3(x * pitch, y * k, z * k), norm, tint(c));
            }
        }
        for col in 0..3 {
            let j = base + col * 2;
            p.steel
                .indices
                .extend([j, j + 2, j + 1, j + 1, j + 2, j + 3]);
        }
    }
    for side in [-1_f32, 1.] {
        let clip = a + vec3(side * (w * 0.5 - 0.015), 0., 0.026 * k);
        p.steel
            .case(Front, clip, vec3(0.019, 0.043 * k, 0.008), 0.003, 0x93a4a7);
        p.steel.screw(Front, clip + Vec3::Z * 0.004, 0.006 * k);
    }
    p.rubber.case(
        Front,
        a + Vec3::Z * 0.033 * k,
        vec3(0.128, 0.046, 0.011) * k,
        0.004,
        0x1b2e36,
    );
    g.ink.decal(
        Front,
        a + Vec3::Z * 0.039 * k,
        0.097 * k,
        0.036 * k,
        [768, 192, 256, 96],
    );
    g.accent.case(
        Front,
        a + vec3(0., -0.022, 0.04) * k,
        vec3(0.116, 0.004, 0.002) * k,
        0.001,
        0xffffff,
    );
}
