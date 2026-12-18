//! The sailing club occupies the two wings of the harbour outside the
//! turning basin. Hull sections are measured from the vessel's waterline.
use super::*;

const TRIM: [u32; 6] = [0x083458, 0x326875, 0x206592, 0x823428, 0x1a545c, 0x172f49];

/// A variable beam, raked stem and sheer keep the shape legible even from
/// above. Port and starboard sides share the same station table.
fn hull(b: &mut Block, length: f32, beam: f32, color: u32) {
    let station = [
        (-0.50, 0.674, 0.761),
        (-0.453, 0.807, 0.74),
        (-0.339, 0.931, 0.703),
        (-0.19, 0.994, 0.688),
        (-0.057, 1., 0.707),
        (0.073, 0.943, 0.749),
        (0.211, 0.789, 0.809),
        (0.312, 0.592, 0.888),
        (0.391, 0.398, 0.955),
        (0.46, 0.149, 1.045),
        (0.5, 0.013, 1.113),
    ];
    let rim = |(u, w, sheer): (f32, f32, f32), side, fraction: f32| {
        let f = fraction;
        let rake = if u > 0. { -0.167 } else { 0.15 };
        vec3(
            beam * w * side * (1. - f * f * 0.13),
            sheer - 0.97 * f,
            length * u + f * rake,
        )
    };
    for side in [-1., 1.] {
        for (lo, hi, paint) in [
            (0., 0.049, 0x695442),
            (0.049, 0.116, MILK),
            (0.116, 0.163, color),
            (0.163, 0.687, MILK),
            (0.687, 0.742, ENAMEL),
            (0.742, 1.45, 0x58271c),
        ] {
            let pairs = station.map(|s| [rim(s, side, lo), rim(s, side, hi)]);
            skin(&mut b.paint, &pairs, Vec3::X * side, paint);
        }
        // Teak toe rail, pulpit and stanchions on bow and quarter.
        let mut last = None;
        for (k, s) in station.into_iter().enumerate() {
            let foot = rim(s, side, 0.);
            let top = foot + Vec3::Y * 0.414;
            if k % 2 == 0 || k == 9 {
                b.fixtures.rod(foot, top, 0.018, ALLOY);
            }
            if let Some(prev) = last {
                beam_line(
                    b,
                    prev,
                    top,
                    if !(3..7).contains(&k) { 0.021 } else { 0.011 },
                    ALLOY,
                );
            }
            last = Some(top);
        }
        for u in [-0.12, 0.032] {
            let p = rim((u, if u < 0. { 1. } else { 0.97 }, 0.439), side, 0.);
            b.fixtures.add(
                Sphere::new(1.).mesh().uv(8, 5),
                p,
                vec3(0.017, 0.076, 0.203),
                Quat::IDENTITY,
                IRON,
            );
        }
    }
    let deck = station.map(|s| [rim(s, -1., 0.), rim(s, 1., 0.)]);
    skin(&mut b.paint, &deck, Vec3::Y, 0xded8bf);
    for (s, face) in [(station[0], Vec3::NEG_Z), (station[10], Vec3::Z)] {
        let edges = [0., 0.494, 1.45].map(|h| [rim(s, -1., h), rim(s, 1., h)]);
        skin(&mut b.paint, &edges, face, MILK);
    }
}

pub(in super::super) fn clubhouse_sloop(length: f32, color: u32, sailing: bool) -> Block {
    let mut b = Block::default();
    let w = length * 0.162;
    hull(&mut b, length, w, color);
    let mast_z = length * 0.094;
    let high = length * 1.23;
    let boom = length * 0.276;
    let cross = Vec3::Z * mast_z;
    // A tapered cabin meets an open cockpit, with a glazed clerestory
    // strip above the cabin ports and a spray hood over the companionway.
    let coach = [
        (-0.206, 0.717, 1.316),
        (-0.107, 0.69, 1.376),
        (0.054, 0.61, 1.358),
        (0.132, 0.51, 1.291),
        (0.199, 0.42, 1.024),
        (0.251, 0.393, 0.822),
    ];
    let cabin = |(t, span, roof): (f32, f32, f32), side: f32, u: f32| {
        vec3(
            side * w * span * (1. - 0.14 * u),
            0.65 + (roof - 0.65) * u,
            length * t,
        )
    };
    for side in [-1., 1.] {
        for (lo, hi, tint) in [(0., 0.44, MILK), (0.44, 0.83, 0x23353e), (0.83, 1., MILK)] {
            let wall = coach.map(|s| [cabin(s, side, lo), cabin(s, side, hi)]);
            skin(&mut b.paint, &wall, Vec3::X * side, tint);
        }
        for &s in &[coach[1], coach[3]] {
            beam(
                &mut b.paint,
                cabin(s, side, 0.38),
                cabin(s, side, 0.94),
                0.052,
                0.059,
                IVORY,
            );
        }
        b.paint.block(
            [side * w * 0.446, 0.827, -0.322 * length],
            [w * 0.332, 0.253, length * 0.223],
            IVORY,
        );
        b.fixtures.rod(
            vec3(side * w * 0.945, 0.687, -0.116 * length),
            cross + Vec3::Y * (high * 0.936),
            0.012,
            ALLOY,
        );
        b.fixtures.rod(
            vec3(0., 0.81, side * length * 0.459),
            cross + Vec3::Y * (high * 0.949),
            0.013,
            0x94928b,
        );
    }
    let coach_top = coach.map(|s| [cabin(s, -1., 1.), cabin(s, 1., 1.)]);
    skin(&mut b.paint, &coach_top, Vec3::Y, MILK);
    for s in [coach[0], coach[5]] {
        let end = [0., 1.].map(|v| [cabin(s, -1., v), cabin(s, 1., v)]);
        skin(&mut b.paint, &end, Vec3::Z * s.0.signum(), OAK);
    }
    b.walls
        .block([0., 0.975, -0.206 * length], [0.683, 0.511, 0.081], IRON);
    b.fixtures
        .block([0., 1.394, 0.011], [0.615, 0.072, 0.692], 0x708083);
    b.fixtures.post(0., mast_z, 1.019, high, 0.056, MILK);
    b.fixtures.rod(
        vec3(-w, 0.516 * high, mast_z),
        vec3(w, 0.516 * high, mast_z),
        0.036,
        ALLOY,
    );
    b.fixtures.rod(
        vec3(0., boom, mast_z),
        vec3(0., boom, -length * 0.365),
        0.041,
        ALLOY,
    );
    if sailing {
        // A convex, reef-banded mainsail and a smaller headsail. The
        // edges meet the spars and stays rather than floating beside them.
        for left in [true, false] {
            let width = if left { -length * 0.447 } else { length * 0.37 };
            let low = if left { boom } else { 0.99 };
            let mut prev = 0.;
            for (upper, tint) in [
                (0.13, IVORY),
                (0.22, color),
                (0.257, MILK),
                (0.283, color),
                (0.986, MILK),
            ] {
                let strip = |t: f32, bend: f32| {
                    let q = if left { 1. - t } else { t };
                    vec3(
                        (bend * PI).sin() * length * 0.066 * (1. - t),
                        low + (high * 0.947 - low) * t,
                        mast_z
                            + width * (1. - t) * (if left { bend } else { 1. - bend })
                            + q * 0.035,
                    )
                };
                let panels = std::array::from_fn::<_, 7, _>(|i| {
                    let s = i as f32 / 6.;
                    [strip(prev, s), strip(upper, s)]
                });
                for face in [-Vec3::X, Vec3::X] {
                    skin(&mut b.walls, &panels, face, tint);
                }
                prev = upper;
            }
        }
    } else {
        b.walls.add(
            Sphere::new(1.).mesh().uv(12, 6),
            vec3(0., boom + 0.099, -length * 0.135),
            vec3(0.166, 0.197, length * 0.224),
            Quat::IDENTITY,
            color,
        );
        for z in [-0.3, -0.155, -0.024] {
            b.fixtures.block(
                [0., boom + 0.119, z * length],
                [0.294, 0.315, 0.033],
                0xdacfb2,
            );
        }
        // Rolled headsail and laced canvas on the boom.
        b.walls.rod(
            vec3(0., 1.06, length * 0.46),
            cross + Vec3::Y * (high * 0.874),
            0.046,
            color,
        );
    }
    b.paint.add(
        Cuboid::default().into(),
        vec3(-0.213, high - 0.184, mast_z),
        vec3(0.495, 0.207, 0.012),
        Quat::from_rotation_y(-0.344),
        color,
    );
    b
}

// Narrow rails and mooring ropes are square-section at this scale.
fn beam_line(b: &mut Block, a: Vec3, c: Vec3, w: f32, tint: u32) {
    beam(&mut b.fixtures, a, c, w, w, tint);
}

fn service_post(b: &mut Block, p: Vec3) {
    let x = p.x;
    let z = p.z;
    b.fixtures.block([x, 0.104, z], [0.491, 0.208, 0.488], IRON);
    b.paint.block([x, 0.587, z], [0.331, 0.832, 0.361], MILK);
    b.fixtures
        .block([x, 0.955, z], [0.362, 0.141, 0.38], ENAMEL);
    b.lights.block([x, 1.014, z], [0.322, 0.036, 0.391], MILK);
    for side in [-1., 1.] {
        let pipe = p + vec3(side * 0.22, 0.67, 0.063);
        b.fixtures
            .rod(pipe, pipe - Vec3::X * side * 0.106, 0.068, 0x374962);
        b.fixtures
            .rod(pipe, pipe + Vec3::X * side * 0.033, 0.061, 0x266697);
    }
    b.fixtures.rod(
        p + vec3(0., 0.223, 0.),
        p + vec3(0., 0.223, -0.281),
        0.042,
        0xb78651,
    );
    ring(
        &mut b.fixtures,
        p + vec3(0., 0.423, 0.218),
        Vec3::Z,
        0.203,
        0.027,
        ENAMEL,
    );
}

/// The first western slip is the transient holding pocket. Keep the entire
/// berth and its approach free, with the float on the far side of the hull.
fn waiting_buoy(b: &mut Block) {
    let p = vec3(-44.75, LAKE, -23.);
    const ORANGE: u32 = 0xfc671e;
    // Rounded float with a dark waterline, orange belt, seam and collar.
    for (base, top, low, high, tint) in [
        (0.193, 0.344, -0.245, 0.025, 0xb2562c),
        (0.344, 0.377, 0.025, 0.13, ORANGE),
        (0.377, 0.371, 0.13, 0.209, ORANGE),
        (0.371, 0.327, 0.209, 0.324, MILK),
        (0.327, 0.259, 0.324, 0.399, MILK),
        (0.259, 0.166, 0.399, 0.454, MILK),
        (0.166, 0.127, 0.454, 0.533, ORANGE),
        (0.127, 0.104, 0.533, 0.548, ORANGE),
    ] {
        b.paint.add(
            frustum(base, top, high - low, 24),
            p + Vec3::Y * ((low + high) * 0.5),
            Vec3::ONE,
            Quat::IDENTITY,
            tint,
        );
    }
    ring(
        &mut b.paint,
        p + Vec3::Y * 0.132,
        Vec3::Y,
        0.377,
        0.009,
        0xe9530f,
    );
    b.fixtures
        .post(p.x, p.z, p.y + 0.547, p.y + 0.585, 0.068, IRON);
    ring(
        &mut b.fixtures,
        p + Vec3::Y * 0.665,
        radial(0.764),
        0.099,
        0.018,
        ALLOY,
    );
}

pub(super) fn club(b: &mut Block) {
    waiting_buoy(b);
    for side in [-1., 1.] {
        let s = side;
        b.stone
            .block([s * 69., -0.367, -10.], [41.991, 0.721, 4.], 0xaeaa9f);
        b.walls
            .block([s * 69., -0.248, -12.061], [41.982, 0.352, 0.142], OAK);
        for i in 0..6 {
            if s < 0. && i == 0 {
                continue;
            }
            let x = s * (40.7 + i as f32 * 8.8);
            let edge = x - s * 0.62;
            let z = -18.26;
            // Shared floats with enamelled shore-power pedestals, dock
            // boxes and matching guide collars at the far ends.
            b.stone
                .block([x, -0.32, z], [1.334, 0.624, 12.11], 0xbcb7a8);
            for sign in [-1., 1.] {
                b.walls
                    .block([x + sign * 0.68, -0.154, z], [0.097, 0.286, 12.13], OAK);
            }
            for k in 0..7 {
                b.paint.block(
                    [x, -0.001, z + 1.5 * (k as f32 - 3.)],
                    [1.298, 0.005, 0.024],
                    0x897c71,
                );
            }
            quay::guide(b, edge + s * 0.354, -23.936);
            service_post(b, vec3(x, 0., -13.38));
            b.fixtures
                .block([x, 0.216, -14.96], [0.736, 0.453, 1.101], 0xb9c3bf);
            b.paint
                .block([x, 0.463, -14.96], [0.811, 0.091, 1.174], MILK);
            if i == 2 || i == 5 {
                continue;
            }
            let length = match (side > 0., i) {
                (true, 1) | (false, 3) => 10.9,
                (_, 4) => 7.95,
                _ => 9.36,
            };
            let bx = x + s * (1.16 + 0.162 * length);
            let style = (i + if s < 0. { 0 } else { 2 }) % TRIM.len();
            turn_row(
                b,
                clubhouse_sloop(length, TRIM[style], false),
                vec3(bx, LAKE, z),
                0.,
            );
            for dz in [-2.011, 0.018, 2.47] {
                quay::fender(b, x + 0.131 + s * 0.792, z + dz);
            }
            for aft in [-1., 1.] {
                let cleat = vec3(x + s * 0.549, 0.081, z + aft * length * 0.494);
                let stern = vec3(bx - s * 0.28, 0.346 + 0.154 * aft, z + aft * length * 0.441);
                b.fixtures
                    .block(cleat.to_array(), [0.089, 0.106, 0.311], ALLOY);
                beam_line(b, cleat, stern, 0.031, 0xbca880);
            }
        }
    }
    for (k, (x, z, length, yaw)) in [
        (-19., -93., 10.2, 0.72),
        (26., -145., 13.7, -0.68),
        (73., -100., 8.6, -0.4),
        (-107., -69., 12.9, 0.91),
    ]
    .into_iter()
    .enumerate()
    {
        turn_row(
            b,
            clubhouse_sloop(length, TRIM[k], true),
            vec3(x, LAKE, z),
            yaw,
        );
    }
}
