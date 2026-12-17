//! Deep chevron treads, two-piece rims, hubs and wet clay squeezed into
//! the shoulders. Each assembly turns on its hub and casts a contact patch.
use super::*;
const HAUL_WIDTH: f32 = 0.729;
fn nut(i: usize, m: Vec3, h: f32, r: f32) -> Vec3 {
    let (s, c) = (i as f32 * TAU / 14.).sin_cos();
    m * h * 0.857 + vec3(0., s, c) * r * 0.281
}
pub(in crate::live) fn stud(i: usize) -> Vec3 {
    let hub = hubs(HaulTruck)[0];
    let m = Vec3::NEG_X;
    hub.with_x(-hub.x) + nut(i, m, HAUL_WIDTH * 0.5, hub.y) + m * 0.052
}

pub(super) fn tyres(g: &mut Geometry, kind: VehicleType) {
    for (i, hub) in hubs(kind).into_iter().enumerate() {
        let twin = kind == HaulTruck && i == 1;
        let width = if twin {
            0.604
        } else if kind == HaulTruck {
            HAUL_WIDTH
        } else {
            0.638
        };
        for side in SIDES {
            let at = vec3(if twin { 1.632 } else { hub.x } * side, hub.y, hub.z);
            let mut k = Kit::default();
            let r = hub.y;
            let m = Vec3::X * side;
            let h = width * 0.5;
            tread(&mut k, Vec3::ZERO, m, h, r, side);
            markings::tyre(&mut k, m, h, r);
            if twin {
                tread(&mut k, -m * (width + 0.055), m, h, r, -side);
            }
            k.lathe(
                SHADE,
                Vec3::ZERO,
                m,
                &[
                    (-h, 0.48 * r),
                    (h * 0.57, 0.48 * r),
                    (h * 0.84, 0.52 * r),
                    (h * 1.035, 0.52 * r),
                    (h * 1.05, 0.443 * r),
                    (h * 0.81, 0.395 * r),
                    (h * 0.73, 0.32 * r),
                    (h * 0.75, 0.023 * r),
                ],
                40,
                true,
            );
            k.hoop(LIP, m * (h * 1.017), m, 0.478 * r, 0.023);
            k.lathe(
                FRAME,
                Vec3::ZERO,
                m,
                &[
                    (h * 0.56, r * 0.321),
                    (h * 0.85, r * 0.319),
                    (h * 0.9, r * 0.251),
                    (h * 1.039, r * 0.211),
                    (h * 1.069, r * 0.162),
                ],
                28,
                true,
            );
            k.tube(PLATE, m * h * 1.04, m * h * 1.086, 0.15 * r);
            k.tube(INK, m * h * 1.086, m * h * 1.1, 0.113 * r);
            k.tube(LIP, m * h * 1.099, m * h * 1.115, 0.068 * r);
            for i in 0..14 {
                let (s, c) = (i as f32 * TAU / 14.).sin_cos();
                let normal = vec3(0., s, c);
                let cap = nut(i, m, h, r);
                k.lathe(
                    STEEL,
                    cap,
                    m,
                    &[(0., 0.034), (0.043, 0.032), (0.052, 0.026)],
                    6,
                    true,
                );
                let port = m * h * 0.77 + normal * r * 0.379;
                k.tube(INK, port, port + m * 0.031, 0.042 * r);
            }
            g.moving.push((Part::Roller { at, steer: i == 0 }, k));
        }
    }
}

fn tread(k: &mut Kit, p: Vec3, m: Vec3, h: f32, r: f32, sign: f32) {
    let rad = |v: f32| v * r;
    k.lathe(
        RUBBER,
        p,
        m,
        &[
            (-h, rad(0.465)),
            (-h * 1.025, rad(0.699)),
            (-h * 0.963, rad(0.845)),
            (-h * 0.771, rad(0.91)),
            (-h * 0.51, rad(0.932)),
            (h * 0.51, rad(0.932)),
            (h * 0.771, rad(0.91)),
            (h * 0.963, rad(0.845)),
            (h * 1.025, rad(0.699)),
            (h, rad(0.48)),
            // Return to the bead. A cap across this ring would bury
            // the wheel dish, ports and fourteen working fasteners.
            (-h, rad(0.465)),
        ],
        44,
        false,
    );
    k.hoop((0, 0x292626), p + m * h * 1.005, m, r * 0.694, 0.023);
    k.hoop((0, 0x2e2825), p + m * h * 1.015, m, r * 0.551, 0.016);
    let n = 32;
    for i in 0..n {
        let a = TAU * i as f32 / n as f32;
        let q = Quat::from_rotation_x(a);
        let soil = (i * 79 + if sign < 0. { 3 } else { 0 }) % 17;
        let clay = match soil {
            0..=3 => (0, 0x443028),
            4..=9 => (0, 0x5f4133),
            10..=12 => (0, 0x392e27),
            _ => (0, 0x784730),
        };
        for s in SIDES {
            let off = s * h;
            let outer = p + q * vec3(off * 0.48, r * 0.956, s * 0.012);
            let toe = Quat::from_rotation_y(0.32 * s * sign);
            k.cushion(
                if soil % 5 == 1 { clay } else { (0, 0x262425) },
                outer,
                vec3(h * 1.035, r * 0.073, r * 0.117),
                0.009,
                q * toe,
            );
            k.cushion(
                if soil % 3 == 0 { clay } else { (0, 0x302a26) },
                p + q * vec3(off * 0.895, r * 0.894, -sign * 0.078),
                vec3(h * 0.385, r * 0.116, r * 0.112),
                0.009,
                q * Quat::from_rotation_z(-0.54 * s),
            );
            if soil % 4 != 1 {
                k.cushion(
                    clay,
                    p + q * vec3(off * 0.577, r * 0.942, r * 0.086),
                    vec3(h * (0.25 + 0.028 * soil as f32), 0.044, 0.085),
                    0.,
                    q * toe,
                );
            }
        }
        let scale = 0.018 + (soil as f32) * 0.003;
        let v = p + q * Vec3::Y * (r * 0.802) + m * h;
        k.cushion(
            if soil < 6 { clay } else { (0, 0x393431) },
            v,
            vec3(0.037, r * 0.123, 0.076),
            0.,
            q,
        );
        if soil % 3 != 0 {
            let v = p + q * Vec3::Y * (r * (0.566 + scale * 3.)) + m * h * 1.022;
            k.cushion(clay, v, vec3(0.031, scale, scale * 2.11), 0., q);
        }
    }
}
