//! Sealed electric undercarriages. Both track runs pay out over a pair of
//! drive drums, with the upper links moving opposite the ground course.
use super::*;
pub(super) const TURRET: Vec3 = vec3(0., 1.173, 3.915);
pub(super) const BASE: Vec3 = vec3(0.523, 1.878, 2.893);
pub(super) const ELBOW: Vec3 = vec3(0.523, 4.358, 0.084);
pub(super) const WRIST: Vec3 = vec3(0.523, 0.777, -0.538);
pub(super) const TIP: Vec3 = vec3(0.523, 0.205, -1.766);
pub(super) const PUSH: Vec3 = vec3(0., 0.627, 2.258);
pub(super) const BLADE: Vec3 = vec3(0., 0.159, -1.885);

#[expect(clippy::approx_constant, reason = "Model dimensions in metres")]
pub(super) fn build(g: &mut Geometry, kind: VehicleType) {
    let [a, b] = hubs(kind);
    let span = b.z - a.z;
    let pitch = span / 21.;
    let mid = a.midpoint(b);
    let d = kind == Bulldozer;
    let pad = if d { 0.636 } else { 0.723 };
    for s in SIDES {
        let x = mid.x * s;
        let p = mid.with_x(x);
        let k = &mut g.undercarriage;
        k.panel(
            FRAME,
            p,
            vec3(pad * 0.791, mid.y * 1.46, span + 0.21),
            0.071,
        );
        k.panel(
            RUBBER,
            p.with_y(0.083),
            vec3(pad * 0.854, 0.08, span),
            0.017,
        );
        k.panel(
            RUBBER,
            p.with_y(mid.y * 2. - 0.074),
            vec3(pad * 0.857, 0.074, span),
            0.014,
        );
        for i in 0..8 {
            let z = a.z + 0.61 + (span - 1.22) * i as f32 / 7.;
            let roller = vec3(x, mid.y * 0.627, z);
            k.tube(
                GRAPHITE,
                roller,
                roller + Vec3::X * s * pad * 0.428,
                mid.y * 0.362,
            );
            k.tube(
                PLATE,
                roller + Vec3::X * s * pad * 0.422,
                roller + Vec3::X * s * pad * 0.459,
                mid.y * 0.259,
            );
            k.tube(
                FRAME,
                roller + Vec3::X * s * pad * 0.441,
                roller + Vec3::X * s * pad * 0.479,
                mid.y * 0.164,
            );
        }
        let edge = Vec3::X * s * pad * 0.407;
        k.side(
            if d { PAINT } else { PLATE },
            p + edge + Vec3::Y * 0.106,
            vec3(0.08, 0.238, span - 0.831),
            0.064,
        );
        for j in 0..14 {
            let bolt = p + edge + vec3(0., 0.12, (j as f32 - 6.5) * (span - 1.09) / 13.);
            k.tube(INK, bolt, bolt + Vec3::X * s * 0.061, 0.021);
        }
        for (hub, nose) in [(a, true), (b, false)] {
            let at = hub.with_x(x);
            let r = hub.y;
            let mut drum = Kit::default();
            let y = Vec3::X * s;
            drum.lathe(
                GRAPHITE,
                Vec3::ZERO,
                y,
                &[
                    (-0.29, r * 0.761),
                    (-0.26, r * 0.892),
                    (0.249, r * 0.892),
                    (0.295, r * 0.751),
                ],
                32,
                true,
            );
            drum.tube(SHADE, y * 0.294, y * 0.318, r * 0.622);
            drum.tube(PLATE, y * 0.318, y * 0.361, r * 0.296);
            drum.tube(INK, y * 0.362, y * 0.37, r * 0.15);
            for j in 0..12 {
                let q = Quat::from_rotation_x(TAU * j as f32 / 12.);
                let cap = y * 0.32 + q * Vec3::Y * (r * 0.463);
                drum.tube(FRAME, cap, cap + y * 0.022, 0.036);
            }
            g.moving.push((Part::Roller { at, steer: false }, drum));
            let count = (PI * r / pitch).round() as i32;
            for j in 0..count {
                let angle = (j as f32 + 0.5) * PI / count as f32 * if nose { -1. } else { 1. };
                let q = Quat::from_rotation_x(angle);
                shoe(k, at + q * Vec3::Y * (r - 0.052), q, pad, pitch, j);
            }
        }
        for top in [false, true] {
            let mut belt = Kit::default();
            for j in 0..21 {
                let pos = vec3(
                    x,
                    if top { mid.y * 2. - 0.052 } else { 0.052 },
                    a.z + pitch * (j as f32 + if top { 0. } else { 1. }),
                );
                shoe(
                    &mut belt,
                    pos,
                    Quat::from_rotation_x(if top { 0. } else { PI }),
                    pad,
                    pitch,
                    j,
                );
            }
            g.moving.push((
                Part::Track(Run {
                    side: x,
                    pitch,
                    top,
                }),
                belt,
            ));
        }
    }
    let k = &mut g.undercarriage;
    k.panel(
        FRAME,
        mid.with_x(0.) + Vec3::Y * 0.136,
        vec3(2.161, 0.628, span - 0.578),
        0.135,
    );
    for z in [a.z + 0.37, b.z - 0.47] {
        k.axle_pin(vec3(0., 0.575, z), 0.219, 1.173);
    }
    if d { dozer(g) } else { excavator(g) }
}

fn shoe(k: &mut Kit, p: Vec3, q: Quat, pad: f32, pitch: f32, i: i32) {
    k.cushion(
        if i % 3 == 0 {
            (1, 0x665a4e)
        } else {
            (1, 0x53504a)
        },
        p,
        vec3(pad, 0.068, pitch * 0.906),
        0.,
        q,
    );
    k.cushion(
        (1, 0x897965),
        p + q * Vec3::Y * 0.039,
        vec3(pad * 0.988, 0.023, pitch * 0.195),
        0.,
        q,
    );
    k.cushion(
        (0, 0x382d23),
        p - q * Vec3::Y * 0.065,
        vec3(pad * 0.637, 0.073, pitch * 0.982),
        0.,
        q,
    );
}

fn excavator(g: &mut Geometry) {
    let k = &mut g.undercarriage;
    k.tube(GRAPHITE, TURRET - Vec3::Y * 0.325, TURRET, 1.142);
    k.tube(
        PLATE,
        TURRET - Vec3::Y * 0.17,
        TURRET - Vec3::Y * 0.074,
        1.219,
    );
    let k = &mut g.house;
    k.panel(
        SHADE,
        vec3(0., 1.287, 4.255),
        vec3(3.118, 0.19, 4.989),
        0.17,
    );
    k.battery(vec3(-0.236, 1.961, 4.725), vec3(2.526, 1.24, 2.572));
    k.panel(
        PAINT,
        vec3(0., 2.584, 4.742),
        vec3(2.91, 0.201, 2.488),
        0.185,
    );
    k.panel(PAINT, vec3(0., 2.037, 6.263), vec3(3.27, 1.48, 1.91), 0.533);
    k.panel(
        FRAME,
        vec3(0., 1.569, 6.526),
        vec3(3.301, 0.534, 1.321),
        0.429,
    );
    k.panel(
        BLUE,
        vec3(0., 1.824, 6.516),
        vec3(3.293, 0.055, 1.378),
        0.415,
    );
    for s in SIDES {
        k.fleet_id(vec3(s * 1.647, 2.25, 6.312), 0.382, 38);
        k.rear_markers(vec3(0.972 * s, 1.428, 7.162));
        let a = vec3(s * 1.255, 2.671, 4.07);
        k.line(
            LIP,
            &[
                a,
                a + Vec3::Y * 0.574,
                a + vec3(0., 0.574, 1.649),
                a + Vec3::Z * 1.649,
            ],
            0.023,
        );
    }
    for i in 0..11 {
        k.block(
            INK,
            vec3(0.13, 2.695, 4.082 + i as f32 * 0.112),
            vec3(1.311, 0.023, 0.051),
        );
    }
    k.axle_pin(BASE, 0.239, 0.57);
    for s in SIDES {
        k.beam(
            FRAME,
            BASE + Vec3::X * s * 0.403,
            vec3(BASE.x + 0.403 * s, 1.385, 3.449),
            0.174,
            0.594,
        );
    }
    let mut boom = Kit::default();
    let knee = vec3(BASE.x, 4.031, 1.509);
    for (a, b) in [(BASE, knee), (knee, ELBOW)] {
        boom.beam(SHADE, a, b, 0.655, 0.701);
        boom.beam(PAINT, a + Vec3::Y * 0.065, b + Vec3::Y * 0.065, 0.682, 0.61);
        for s in SIDES {
            let q = Vec3::X * s * 0.348;
            boom.beam(SHADE, a + q, b + q, 0.044, 0.321);
            boom.tube(
                HYDRO,
                a + q + Vec3::Y * 0.134,
                b + q + Vec3::Y * 0.134,
                0.031,
            );
        }
    }
    boom.axle_pin(knee, 0.336, 0.362);
    boom.axle_pin(ELBOW, 0.258, 0.407);
    for s in SIDES {
        let x = Vec3::X * s * 0.498;
        g.ram(
            (Pin::House, BASE + x + vec3(0., -0.37, -0.776)),
            (Pin::Lift, knee + x - Vec3::Y * 0.263),
            0.114,
        );
    }
    g.moving.push((Part::Rigid(Pin::Lift), boom));
    let mut stick = Kit::default();
    stick.beam(SHADE, ELBOW, WRIST, 0.45, 0.527);
    stick.beam(
        PAINT,
        ELBOW - Vec3::Z * 0.027,
        WRIST - Vec3::Z * 0.027,
        0.484,
        0.428,
    );
    let toe = ELBOW + vec3(0., 0.448, -0.307);
    stick.beam(PAINT, toe, ELBOW, 0.502, 0.354);
    stick.axle_pin(toe, 0.128, 0.321);
    stick.axle_pin(WRIST, 0.179, 0.627);
    for s in SIDES {
        let off = Vec3::X * s * 0.27;
        stick.axle_pin(ELBOW + off, 0.164, 0.121);
        stick.tube(GRAPHITE, ELBOW + off, WRIST + off, 0.026);
    }
    g.moving.push((Part::Rigid(Pin::Stick), stick));
    g.ram(
        (Pin::Lift, knee + vec3(0., 0.331, 0.277)),
        (Pin::Stick, toe),
        0.117,
    );
    let mut bucket = Kit::default();
    loader::scoop(
        &mut bucket,
        0.679,
        &[
            (-1.712, 0.228),
            (-1.217, 0.146),
            (-0.709, 0.213),
            (-0.391, 0.449),
            (-0.448, 0.868),
            (-0.913, 1.124),
        ],
        TIP.with_x(0.),
        5,
    );
    bucket.shift(Vec3::X * BASE.x);
    let eye = vec3(BASE.x, 1.107, -1.074);
    bucket.axle_pin(eye, 0.119, 0.443);
    for s in SIDES {
        let shift = Vec3::X * s * 0.383;
        bucket.beam(PLATE, WRIST + shift, eye + shift, 0.132, 0.205);
    }
    g.ram(
        (Pin::Stick, ELBOW + vec3(0., -0.442, -0.386)),
        (Pin::Bucket, eye),
        0.093,
    );
    g.moving.push((Part::Rigid(Pin::Bucket), bucket));
    g.moving.push((
        Part::Load,
        earth::load(vec3(BASE.x, 0.601, -1.074), vec3(0.593, 0.438, 0.418), 66),
    ));
}

fn dozer(g: &mut Geometry) {
    let k = &mut g.undercarriage;
    k.panel(
        SHADE,
        vec3(0., 1.376, 2.587),
        vec3(2.809, 0.47, 4.725),
        0.195,
    );
    k.panel(
        FRAME,
        vec3(0., 1.636, 2.873),
        vec3(2.958, 0.153, 3.179),
        0.087,
    );
    k.battery(vec3(0., 1.899, 1.106), vec3(1.988, 1.094, 2.134));
    k.panel(
        PAINT,
        vec3(0., 2.479, 1.086),
        vec3(2.056, 0.223, 2.285),
        0.131,
    );
    k.face(
        FRAME,
        vec3(0., 1.927, 0.004),
        vec3(1.995, 1.063, 0.146),
        0.13,
    );
    for i in -6..=6 {
        k.block(
            PLATE,
            vec3(0.139 * i as f32, 1.979, -0.066),
            vec3(0.043, 0.829, 0.061),
        );
    }
    k.panel(
        PAINT,
        vec3(0., 1.839, 4.649),
        vec3(2.391, 1.229, 1.473),
        0.251,
    );
    k.axle_pin(vec3(0., 0.896, 5.226), 0.196, 1.239);
    for s in SIDES {
        k.fleet_id(vec3(s * 1.07, 2.082, 1.203), 0.397, 60);
        k.rear_markers(vec3(0.766 * s, 1.821, 5.366));
        let mast = vec3(s * 1.113, 1.329, 0.286);
        k.tube(FRAME, mast, mast + Vec3::Y * 1.277, 0.143);
        k.face(
            HEAD,
            mast + Vec3::Y * 1.305,
            vec3(0.296, 0.194, 0.127),
            0.042,
        );
    }
    k.panel(
        FRAME,
        vec3(0., 0.963, 5.777),
        vec3(2.745, 0.366, 0.663),
        0.07,
    );
    for i in -1..=1 {
        let a = vec3(i as f32 * 1.021, 1.279, 5.817);
        k.beam(SHADE, a, a + vec3(0., -0.893, 0.366), 0.199, 0.274);
        k.beam(
            PLATE,
            a + vec3(0., -0.867, 0.361),
            a + vec3(0., -1.097, 0.191),
            0.165,
            0.231,
        );
    }
    for s in SIDES {
        let mast = vec3(s * 1.113, 1.329, 0.286);
        g.ram(
            (Pin::Frame, mast + Vec3::Y * 1.109),
            (Pin::Lift, vec3(s * 1.137, 0.873, -1.392)),
            0.102,
        );
    }
    let mut blade = Kit::default();
    let mut last = BLADE;
    for j in 1..=14 {
        let t = j as f32 / 14.;
        let v = BLADE + vec3(0., 1.614 * t, 0.351 * (t * PI).sin() + 0.066 * t);
        let a = last;
        let c = a.midpoint(v);
        blade.cushion(
            if j < 3 { STEEL } else { PLATE },
            c,
            vec3(3.824, a.distance(v) + 0.017, 0.088),
            0.,
            Quat::from_rotation_arc(Vec3::Y, (v - a).normalize()),
        );
        for s in SIDES {
            let offset = Vec3::X * (1.893 * s);
            blade.beam(SHADE, a + offset, v + offset, 0.093, 0.164);
        }
        last = v;
    }
    blade.panel(PAINT, last, vec3(3.868, 0.159, 0.24), 0.039);
    blade.panel(STEEL, BLADE, vec3(3.892, 0.181, 0.164), 0.032);
    for i in 0..19 {
        let center = BLADE + vec3((i as f32 - 9.) * 0.194, 0., -0.086);
        blade.tube(FRAME, center, center + Vec3::Z * 0.043, 0.024);
    }
    for i in 0..65 {
        let t = (i * 59 % 73) as f32 / 73.;
        let v = BLADE
            + vec3(
                (i * 29 % 67) as f32 * 0.052 - 1.731,
                1.614 * t,
                0.351 * (t * PI).sin() + 0.066 * t - 0.051,
            );
        blade.tube(
            if i % 3 == 0 { STEEL } else { DUST },
            v,
            v + vec3(0.034 + 0.031 * (i % 6) as f32, 0.008, 0.),
            0.004,
        );
    }
    for side in SIDES {
        let a = vec3(1.724 * side, PUSH.y, PUSH.z);
        let b = a.with_z(-1.468);
        blade.beam(SHADE, a, b, 0.226, 0.24);
        blade.axle_pin(a, 0.147, 0.146);
        blade.beam(PAINT, b, b + vec3(0., 0.925, -0.131), 0.243, 0.214);
        blade.beam(
            FRAME,
            b + Vec3::Z * 0.773,
            b + vec3(0., 0.849, -0.103),
            0.161,
            0.185,
        );
    }
    g.moving.push((Part::Rigid(Pin::Lift), blade));
}
