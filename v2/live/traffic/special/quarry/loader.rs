//! Twin lift arms with a crowd link and a replaceable bucket cutting edge.
use super::*;
pub(super) const ROOT: Vec3 = vec3(0., 1.993, 2.061);
pub(super) const WRIST: Vec3 = vec3(0., 0.631, -0.573);
pub(super) const TIP: Vec3 = vec3(0., 0.224, -1.887);

pub(super) fn build(g: &mut Geometry) {
    rubber::tyres(g, WheelLoader);
    let k = &mut g.undercarriage;
    k.panel(
        FRAME,
        vec3(0., 0.996, 3.191),
        vec3(1.566, 0.827, 5.802),
        0.155,
    );
    k.panel(
        SHADE,
        vec3(0., 1.218, 0.924),
        vec3(1.236, 1.172, 1.932),
        0.094,
    );
    k.panel(
        PAINT,
        vec3(0., 1.589, 3.202),
        vec3(2.678, 0.22, 1.584),
        0.092,
    );
    k.tube(
        GRAPHITE,
        vec3(0., 0.532, 2.406),
        vec3(0., 1.982, 2.406),
        0.386,
    );
    k.axle_pin(ROOT, 0.194, 0.782);
    for (i, hub) in hubs(WheelLoader).into_iter().enumerate() {
        k.axle_pin(hub.with_x(0.), 0.238, 1.19);
        for s in SIDES {
            let q = hub.with_x(hub.x * s);
            k.panel(
                if i == 0 { FRAME } else { SHADE },
                q + Vec3::Y * 0.973,
                vec3(0.805, 0.108, 1.238),
                0.079,
            );
            for z in SIDES {
                if i == 0 && z > 0. {
                    continue;
                }
                k.cushion(
                    FRAME,
                    q + vec3(0., 0.785, z * 0.745),
                    vec3(0.767, 0.094, 0.591),
                    0.044,
                    Quat::from_rotation_x(0.782 * z),
                );
            }
        }
    }
    k.battery(vec3(0., 2.108, 5.26), vec3(2.346, 0.933, 2.112));
    k.panel(
        PAINT,
        vec3(0., 2.565, 5.228),
        vec3(2.469, 0.213, 2.293),
        0.155,
    );
    k.panel(
        PAINT,
        vec3(0., 1.316, 6.344),
        vec3(2.886, 0.787, 0.689),
        0.229,
    );
    k.panel(
        FRAME,
        vec3(0., 1.101, 6.416),
        vec3(2.751, 0.25, 0.552),
        0.203,
    );
    k.face(
        INK,
        vec3(0., 2.099, 6.312),
        vec3(1.845, 0.867, 0.073),
        0.117,
    );
    for i in -5..=5 {
        k.block(
            GRAPHITE,
            vec3(i as f32 * 0.144, 2.091, 6.36),
            vec3(0.026, 0.721, 0.044),
        );
    }
    k.block(BLUE, vec3(0., 2.13, 6.383), vec3(1.56, 0.052, 0.013));
    for s in SIDES {
        k.rear_markers(vec3(1.061 * s, 1.416, 6.633));
        k.fleet_id(vec3(s * 1.247, 2.261, 5.224), 0.446, 42);
        let fence = vec3(s * 1.161, 2.673, 4.194);
        k.line(
            LIP,
            &[
                fence,
                fence + Vec3::Y * 0.435,
                fence + vec3(0., 0.435, 1.47),
                fence + Vec3::Z * 1.47,
            ],
            0.028,
        );
        k.tube(
            STEEL,
            vec3(0.515 * s, 0.978, 1.953),
            vec3(0.812 * s, 1.26, 2.467),
            0.105,
        );
    }
    let mut lift = Kit::default();
    for side in SIDES {
        let shift = Vec3::X * 0.479 * side;
        let elbow = vec3(0., 1.732, 0.246) + shift;
        for (a, b) in [(ROOT + shift, elbow), (elbow, WRIST + shift)] {
            lift.beam(SHADE, a, b, 0.242, 0.378);
            lift.beam(PAINT, a + Vec3::Y * 0.04, b + Vec3::Y * 0.04, 0.254, 0.315);
            let offset = Vec3::X * (side * 0.144) + Vec3::Y * 0.032;
            lift.tube(HYDRO, a + offset, b + offset, 0.026);
            lift.tube(
                CHROME,
                a + offset + Vec3::Y * 0.056,
                b + offset + Vec3::Y * 0.056,
                0.014,
            );
        }
        lift.axle_pin(elbow, 0.133, 0.15);
        g.ram(
            (Pin::Frame, vec3(side * 0.348, 0.693, 1.547)),
            (Pin::Lift, elbow - Vec3::X * 0.162 * side),
            0.117,
        );
    }
    lift.axle_pin(vec3(0., 1.511, 0.233), 0.137, 0.64);
    lift.axle_pin(WRIST, 0.185, 0.778);
    lift.beam(
        FRAME,
        vec3(0., 1.438, 0.267),
        vec3(0., 2.252, 0.23),
        0.175,
        0.157,
    );
    g.ram(
        (Pin::Lift, vec3(0., 2.268, 0.223)),
        (Pin::Bucket, vec3(0., 1.269, -0.69)),
        0.098,
    );
    g.moving.push((Part::Rigid(Pin::Lift), lift));
    let mut k = Kit::default();
    scoop(
        &mut k,
        1.708,
        &[
            (-1.836, 0.241),
            (-1.041, 0.332),
            (-0.733, 0.45),
            (-0.648, 0.71),
            (-0.786, 1.348),
            (-0.94, 1.427),
        ],
        TIP,
        9,
    );
    k.axle_pin(vec3(0., 1.259, -0.68), 0.117, 0.213);
    for s in SIDES {
        k.beam(
            PAINT,
            vec3(0.479 * s, 0.618, -0.496),
            vec3(0.479 * s, 1.345, -0.696),
            0.154,
            0.258,
        );
        k.tube(
            LIP,
            vec3(1.714 * s, 0.284, -1.809),
            vec3(1.714 * s, 1.406, -0.921),
            0.022,
        );
    }
    g.moving.push((Part::Rigid(Pin::Bucket), k));
    g.moving.push((
        Part::Load,
        earth::load(vec3(0., 0.816, -1.177), vec3(1.539, 0.623, 0.383), 96),
    ));
}

/// Folded steel shared by the loader scoop and excavator bucket.
/// The profile runs from lip to back in the Z/Y plane.
pub(super) fn scoop(k: &mut Kit, half: f32, profile: &[(f32, f32)], tip: Vec3, teeth: usize) {
    let pos = |s: f32, (z, y): (f32, f32)| vec3(s * half, y, z);
    for (i, seg) in profile.windows(2).enumerate() {
        let a = pos(0., seg[0]);
        let b = pos(0., seg[1]);
        k.cushion(
            if i == 0 { PLATE } else { FRAME },
            a.midpoint(b),
            vec3(2. * half, 0.083, a.distance(b) + 0.055),
            0.008,
            Quat::from_rotation_arc(Vec3::Z, (b - a).normalize()),
        );
        for s in SIDES {
            let a = pos(s, seg[0]);
            let b = pos(s, seg[1]);
            k.beam(PLATE, a, b, 0.057, 0.097);
            let anchor = pos(s, profile[0]);
            if i > 0 {
                let pts = [anchor, a, b, anchor];
                k.quad(FRAME, pts);
                k.quad(FRAME, [anchor, b, a, anchor]);
            }
        }
    }
    for i in 0..teeth {
        let at = tip + Vec3::X * (((i as f32 + 0.5) / teeth as f32 - 0.5) * 1.858 * half);
        k.cushion(
            STEEL,
            at,
            vec3(0.149, 0.073, 0.162),
            0.016,
            Quat::from_rotation_x(-0.162),
        );
        k.tube(
            GRAPHITE,
            at + vec3(0., 0.028, 0.047),
            at + vec3(0., 0.064, 0.047),
            0.025,
        );
    }
}
