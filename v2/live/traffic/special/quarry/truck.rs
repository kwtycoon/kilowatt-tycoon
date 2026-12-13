//! Rigid electric hauler. Twin rear wheels straddle the traction motors.
//! The tray tips about the exposed pin directly behind the rear axle.
use super::*;
pub(super) const HINGE: Vec3 = vec3(0., 2.374, 6.591);
pub(super) const TIP: Vec3 = vec3(0., 3.796, 7.892);

pub(super) fn build(g: &mut Geometry) {
    rubber::tyres(g, HaulTruck);
    let k = &mut g.undercarriage;
    for hub in hubs(HaulTruck) {
        let p = hub.with_x(0.);
        k.axle_pin(p, 0.301, 1.24);
        k.panel(INK, p, vec3(1.643, 0.777, 0.925), 0.144);
        k.tube(PLATE, p - Vec3::Z * 0.487, p + Vec3::Z * 0.547, 0.312);
        for side in SIDES {
            let pad = p + Vec3::X * (side * 0.5);
            k.tube(FRAME, pad, pad + Vec3::Y * 0.694, 0.19);
            k.tube(CHROME, pad + Vec3::Y * 0.65, pad + Vec3::Y * 1.189, 0.122);
        }
    }
    for s in SIDES {
        k.panel(
            FRAME,
            vec3(s * 0.644, 1.846, 2.547),
            vec3(0.305, 0.613, 8.15),
            0.123,
        );
        k.panel(
            SHADE,
            vec3(s * 0.644, 2.107, 2.547),
            vec3(0.324, 0.115, 8.187),
            0.054,
        );
        k.panel(
            PAINT,
            vec3(s * 1.276, 2.293, 0.136),
            vec3(1.234, 0.147, 2.823),
            0.087,
        );
        k.side(
            LIP,
            vec3(s * 1.88, 2.315, 0.04),
            vec3(0.054, 0.082, 2.813),
            0.024,
        );
        k.panel(
            INK,
            vec3(s * 1.42, 1.495, 1.404),
            vec3(0.833, 1.464, 0.045),
            0.02,
        );
        let guard = vec3(s * 1.54, 0.837, 6.949);
        k.block(RUBBER, guard, vec3(0.74, 1.07, 0.059));
        k.block(PLATE, guard + Vec3::Y * 0.48, vec3(0.742, 0.124, 0.073));
        k.rear_markers(guard + Vec3::Y * 0.847);
        let jack = vec3(s * 0.924, 1.17, 3.211);
        k.axle_pin(jack, 0.157, 0.196);
        let head = vec3(s * 1.127, 1.331, -1.812);
        k.face(INK, head, vec3(0.524, 0.454, 0.137), 0.043);
        for y in [-0.09, 0.06] {
            k.face(
                HEAD,
                head + vec3(0., y, -0.068),
                vec3(0.364, 0.118, 0.051),
                0.027,
            );
        }
        k.face(
            signal(s),
            head + vec3(s * 0.25, 0., -0.04),
            vec3(0.07, 0.309, 0.081),
            0.015,
        );
        k.block(
            INK,
            vec3(s * 1.428, 1.026, -1.711),
            vec3(0.115, 0.611, 0.149),
        );
        k.block(
            STEEL,
            vec3(s * 0.82, 0.675, -1.887),
            vec3(0.07, 0.244, 0.126),
        );
    }
    k.axle_pin(HINGE, 0.182, 1.47);
    k.battery(vec3(0., 1.409, 3.087), vec3(3.251, 1.186, 1.622));
    k.panel(
        SHADE,
        vec3(0., 0.781, 3.079),
        vec3(3.334, 0.193, 1.711),
        0.065,
    );
    for s in SIDES {
        let p = vec3(s * 1.674, 1.425, 3.09);
        k.side(PAINT, p, vec3(0.048, 1.164, 0.416), 0.03);
        k.block(BLUE, p + Vec3::X * (s * 0.031), vec3(0.028, 0.964, 0.16));
    }
    // Inset radiator pack, tow points, marker bars and catwalk.
    k.panel(
        SHADE,
        vec3(0., 1.67, -1.421),
        vec3(2.803, 1.245, 0.731),
        0.115,
    );
    k.face(
        FRAME,
        vec3(0., 0.86, -1.712),
        vec3(3.075, 0.412, 0.377),
        0.085,
    );
    k.face(
        PAINT,
        vec3(0., 0.868, -1.907),
        vec3(2.792, 0.217, 0.07),
        0.033,
    );
    k.face(
        INK,
        vec3(0., 1.701, -1.794),
        vec3(1.636, 1.072, 0.134),
        0.057,
    );
    for i in -5..=5 {
        k.block(
            GRAPHITE,
            vec3(0., 1.699 + i as f32 * 0.084, -1.877),
            vec3(1.51, 0.031, 0.047),
        );
    }
    for x in [-0.62, -0.3, 0.3, 0.62] {
        k.block(INK, vec3(x, 1.699, -1.918), vec3(0.037, 0.952, 0.043));
    }
    k.face(
        BLUE,
        vec3(0., 1.694, -1.927),
        vec3(0.341, 0.075, 0.019),
        0.009,
    );
    k.panel(
        PAINT,
        vec3(0., 2.347, -0.227),
        vec3(3.696, 0.133, 3.309),
        0.097,
    );
    k.battery(vec3(0.696, 2.794, 0.237), vec3(1.585, 0.759, 1.637));
    k.panel(
        PAINT,
        vec3(0.721, 3.209, 0.227),
        vec3(1.652, 0.103, 1.712),
        0.072,
    );
    for i in 0..=9 {
        k.block(
            INK,
            vec3(0.763, 3.263, -0.458 + i as f32 * 0.104),
            vec3(1.074, 0.02, 0.046),
        );
    }
    k.line(
        LIP,
        &[
            vec3(-1.492, 2.402, -1.798),
            vec3(-1.492, 3.198, -1.798),
            vec3(1.792, 3.198, -1.798),
            vec3(1.792, 3.198, 1.121),
            vec3(1.792, 2.42, 1.121),
        ],
        0.027,
    );
    for x in [-0.516, 0.432, 1.796] {
        k.tube(PAINT, vec3(x, 2.406, -1.798), vec3(x, 3.205, -1.798), 0.025);
    }
    k.tube(
        PAINT,
        vec3(-1.477, 2.807, -1.798),
        vec3(1.793, 2.807, -1.798),
        0.021,
    );
    for s in SIDES {
        g.ram(
            (Pin::Frame, vec3(s * 0.924, 1.17, 3.211)),
            (Pin::Lift, vec3(s * 1.064, 2.427, 2.196)),
            0.157,
        );
    }
    g.moving.push((Part::Rigid(Pin::Lift), tray()));
    g.moving.push((
        Part::Load,
        earth::load(vec3(0., 3.868, 4.455), vec3(1.741, 1.021, 3.103), 251),
    ));
}

fn tray() -> Kit {
    let mut k = Kit::default();
    // Inward-sloping side sheets, a kick-up at the rear and stepped cap.
    k.panel(
        SHADE,
        vec3(0., 2.475, 4.159),
        vec3(3.323, 0.225, 5.429),
        0.084,
    );
    k.cushion(
        PAINT,
        vec3(0., 2.823, 7.209),
        vec3(3.686, 0.179, 1.486),
        0.064,
        Quat::from_rotation_x(-0.487),
    );
    k.cushion(
        PAINT,
        vec3(0., 3.446, 1.291),
        vec3(3.727, 2.154, 0.16),
        0.046,
        Quat::from_rotation_x(-0.236),
    );
    k.panel(
        PAINT,
        vec3(0., 4.496, -0.389),
        vec3(3.904, 0.177, 2.872),
        0.093,
    );
    k.panel(
        LIP,
        vec3(0., 4.562, -1.819),
        vec3(3.949, 0.104, 0.13),
        0.044,
    );
    for i in -2..=2 {
        k.block(
            SHADE,
            vec3(i as f32 * 0.724, 4.369, -0.37),
            vec3(0.123, 0.135, 2.836),
        );
    }
    for s in SIDES {
        let x = 1.781 * s;
        let profile = [
            (4.547, 0.974),
            (2.434, 1.622),
            (2.39, 6.619),
            (3.07, 7.829),
            (3.968, 7.836),
            (4.031, 1.903),
        ];
        // Rise above the tyre and flare out at the lip.
        let at = |j: usize, w: f32| {
            let (y, z) = profile[j];
            vec3(x + s * ((y - 3.) * 0.086 + w), y, z)
        };
        let center = vec3(x + s * 0.009, 3.108, 4.483);
        for j in 0..profile.len() {
            let n = (j + 1) % profile.len();
            for d in SIDES {
                let mut pts = [
                    center + Vec3::X * (d * s * 0.054),
                    at(j, d * 0.054),
                    at(n, d * 0.054),
                    center + Vec3::X * (d * s * 0.054),
                ];
                if s * d < 0. {
                    pts.swap(1, 2);
                }
                k.quad(if d < 0. { SHADE } else { PAINT }, pts);
            }
            k.beam(
                if j == 4 { LIP } else { SHADE },
                at(j, 0.),
                at(n, 0.),
                0.211,
                0.13,
            );
        }
        for i in 0..=6 {
            let z = 1.759 + 0.922 * i as f32;
            let y = if i == 6 { 2.916 } else { 2.509 };
            let a = vec3(1.796 * s, y, z + 0.147);
            let b = vec3(1.914 * s, 3.978, z);
            k.beam(SHADE, a, b, 0.118, 0.168);
            k.beam(
                (3, 0xffba35),
                a + Vec3::X * (0.033 * s),
                b + Vec3::X * (0.033 * s),
                0.075,
                0.091,
            );
            let bolt = a + Vec3::Y * 0.096;
            k.tube(PLATE, bolt, bolt + Vec3::X * (0.112 * s), 0.043);
        }
        k.side(
            FRAME,
            vec3(s * 1.892, 3.267, 2.758),
            vec3(0.095, 0.956, 1.938),
            0.106,
        );
        k.fleet_id(vec3(s * 1.946, 3.276, 2.758), 0.663, 86);
        for i in 0..13 {
            let p = vec3(1.887 * s, 3.954, 1.843 + i as f32 * 0.473);
            k.block(
                if i % 2 == 0 { IVORY } else { RED },
                p,
                vec3(0.131, 0.086, 0.373),
            );
        }
        k.rear_markers(vec3(1.512 * s, 3.147, 7.85));
    }
    k.face(
        SHADE,
        vec3(0., 3.468, 7.737),
        vec3(3.686, 0.791, 0.112),
        0.037,
    );
    k.block(LIP, vec3(0., 3.889, 7.746), vec3(3.778, 0.109, 0.166));
    markings::tail(&mut k);
    k
}
