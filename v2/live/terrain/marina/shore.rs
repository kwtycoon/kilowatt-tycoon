//! The public side of the seawall. The west and east roads align with
//! the two simulated lanes. The forecourt, host and pedestrian loops need
//! continuous, level ground and sightlines back to the water.
use super::*;

const MAPLE: [u32; 6] = [0x172c22, 0x283e24, 0x395928, 0x48642a, 0x668637, 0x84a341];

fn paving(b: &mut Block) {
    b.paving
        .block([0., -0.172, 116.], [494., 0.306, 248.], 0xe1dfdb);
    // Keep the canal side open. Concrete returns at the wings, beyond
    // the club floats. Only the launching lane descends into the lake.
    for side in [-1., 1.] {
        let extent = if side > 0. { 101. } else { 90. };
        b.stone.block(
            [side * (extent + 246.) * 0.5, -0.63, -9.996],
            [246. - extent, 1.30, 3.996],
            0x968977,
        );
        // Avoid a continuous stone slab across the active 96 m play area.
        for (at, len) in [(10., 36.), (42., 12.)] {
            b.gravel
                .block([side * 145., -0.038, at], [194., 0.137, len], 0x9b9989);
            b.stone
                .block([side * 51., 0.025, at], [6., 0.21, len], 0xbcb3a4);
            b.stone
                .block([side * 54.09, 0.052, at], [0.198, 0.185, len], 0xa3937d);
        }
        b.stone
            .block([side * 76., 0.018, -1.03], [43.78, 0.201, 13.72], 0xbeb4a1);
        // Jointed pavers and a pair of grated curb drains.
        for step in -3..14 {
            b.paint.block(
                [side * 51., 0.131, 2. * step as f32],
                [5.98, 0.002, 0.016],
                0x827663,
            );
        }
        for z in [28., 36.] {
            let inner = z + if z > 32. { 0.076 } else { -0.076 };
            b.stone
                .block([side * 137., 0.05, inner], [177.94, 0.161, 0.152], 0xbab2a1);
            b.paint.block(
                [side * 148., -0.013, 32. + (z - 32.) * 0.906],
                [199.97, 0.008, 0.113],
                IVORY,
            );
            for i in 0..11 {
                b.fixtures.block(
                    [
                        side * (52.24 + 0.064 * i as f32),
                        -0.012,
                        32. + (z - 32.) * 0.934,
                    ],
                    [0.044, 0.011, 0.39],
                    0x333539,
                );
            }
        }
        for dz in [-0.122, 0.122] {
            b.paint.block(
                [side * 148., -0.013, 32. + dz],
                [199.97, 0.008, 0.095],
                0xc99b3c,
            );
        }
        for i in -9..=9 {
            b.paint.block(
                [side * 50.862, -0.012, 32. + i as f32 * 0.403],
                [2.233, 0.01, 0.148],
                MILK,
            );
        }
        for x in [49.44, 51.83] {
            for z in [27.48, 36.52] {
                b.stone
                    .block([side * x, 0.133, z], [0.483, 0.021, 0.631], 0xc18538);
            }
        }
        // Keep a grassy tree belt between rental cottages and road.
        b.walls
            .block([side * 151., 0.026, 16.18], [184., 0.031, 20.077], 0x768246);
    }
    b.stone
        .block([0., 0.025, 46.], [95.99, 0.21, 3.983], 0xc3b9a6);
    b.stone
        .block([0., 0.062, 47.998], [448., 0.163, 0.163], 0xa8a28e);
    for i in -10..=10 {
        b.paint.block(
            [i as f32 * 7.556, -0.013, 52.338],
            [3.493, 0.007, 0.12],
            0xd3a550,
        );
    }
    // The east-west public strolling loop is at z=60.75, y=0.13.
    b.stone
        .block([0., 0.021, 60.65], [315., 0.218, 8.37], 0xb2a897);
    b.stone
        .block([0., 0.062, 56.499], [315., 0.161, 0.207], 0xa8a28e);
    for i in -28..=28 {
        b.paint.block(
            [2.021 * i as f32, 0.131, 60.72],
            [0.021, 0.002, 8.153],
            0x918373,
        );
    }
    b.walls
        .block([0., -0.061, 157.23], [395., 0.236, 184.75], 0x596c3f);
}

fn slipway(b: &mut Block) {
    let front = vec3(95., 0.084, -7.92);
    let back = vec3(95., -1.543, -19.18);
    beam(
        &mut b.stone,
        front - Vec3::Y * 0.117,
        back - Vec3::Y * 0.117,
        11.83,
        0.223,
        0x908577,
    );
    for step in 0..=16 {
        let at = front.lerp(back, step as f32 * 0.0212);
        b.walls
            .block([at.x, at.y - 0.003, at.z], [11.729, 0.012, 0.048], 0x706859);
    }
    for side in [-1., 1.] {
        let x = side * 5.72;
        beam(
            &mut b.paint,
            front + Vec3::X * x,
            back + Vec3::X * x,
            0.154,
            0.064,
            GOLD,
        );
    }
    // Two handrails, stiffened aluminium landing and dock-edge rollers.
    let mut a = vec3(101.93, 0.125, -8.03);
    let mut z = vec3(101.93, 0., -15.286);
    b.fixtures
        .block([101.93, -0.037, -11.658], [1.64, 0.098, 7.27], IRON);
    for k in 0..29 {
        let p = a.lerp(z, (k as f32 + 0.5) / 29.);
        b.fixtures.block(p.to_array(), [1.601, 0.094, 0.237], ALLOY);
    }
    for offset in [-0.746, 1.492] {
        a.x += offset;
        z.x += offset;
        for y in [0.187, 0.546, 1.043] {
            beam(
                &mut b.fixtures,
                a + Vec3::Y * y,
                z + Vec3::Y * y,
                0.052,
                0.073,
                ALLOY,
            );
        }
        for i in 0..7 {
            let p = a.lerp(z, i as f32 / 6.);
            b.fixtures.post(p.x, p.z, p.y, p.y + 1.053, 0.029, ALLOY);
        }
    }
    b.stone
        .block([101.93, -0.324, -19.41], [2.16, 0.634, 8.243], 0xbab5a9);
    quay::guide(b, 102.57, -23.);
}

fn maple(b: &mut Block, trees: &mut streets::Trees, rng: &mut StdRng, x: f32, z: f32) {
    let p = vec3(x, 0.295, z);
    let h = rng.random_range(5.83..8.42);
    b.stone
        .block([x, 0.195, z], [3.088, 0.137, 1.638], 0xb9a98d);
    b.mulch.block([x, 0.268, z], [2.891, 0.04, 1.452], 0xa49b8e);
    tree(trees.at(p, h), rng, p, h, MAPLE);
    for k in [-1., 1.] {
        shrubs(b, rng, p + Vec3::X * k * 0.951, 0.501, 0.497);
    }
}

/// Colourful cedar paddling boats in two tiers, visible past the far
/// end of the last berth. Widen the sheer at both stems.
fn canoe_rack(b: &mut Block, x: f32, z: f32) {
    for side in [-1., 1.] {
        let post = x + side * 1.307;
        b.walls
            .block([post, 0.849, z - 0.471], [0.11, 1.697, 0.114], OAK);
        for y in [0.418, 1.096] {
            b.walls.block([post, y, z], [0.103, 0.137, 1.073], OAK);
        }
    }
    for (height, color) in [(0.481, PORT), (1.167, 0xe6a12c)] {
        let point = |u: f32, side: f32, f: f32| {
            vec3(
                x + u * 2.54,
                height + f * 0.313 + u * u * 0.32,
                z + side * (1.026 - u * u) * (0.224 + 0.194 * f),
            )
        };
        for side in [-1., 1.] {
            for (lo, hi, paint) in [(0., 0.917, color), (0.917, 1., 0x55331b)] {
                let strip = std::array::from_fn::<_, 11, _>(|i| {
                    let u = i as f32 * 0.2 - 1.;
                    [point(u, side, lo), point(u, side, hi)]
                });
                skin(&mut b.paint, &strip, Vec3::Z * side, paint);
                skin(&mut b.walls, &strip, -Vec3::Z * side, OAK);
            }
            let p = point(side * 0.353, 1., 0.784);
            b.walls.block([p.x, p.y, z], [0.18, 0.036, 0.652], OAK);
        }
        let floor = std::array::from_fn::<_, 11, _>(|i| {
            let u = i as f32 * 0.2 - 1.;
            [point(u, -1., 0.), point(u, 1., 0.)]
        });
        skin(&mut b.walls, &floor, Vec3::Y, 0x855336);
    }
}

fn picnic(b: &mut Block, x: f32, z: f32, color: u32) {
    let p = vec3(x, 0., z);
    b.fixtures.post(x, z, 0.115, 2.74, 0.033, ALLOY);
    b.walls.post(x, z, 0.916, 0.978, 0.682, OAK);
    let edge = |k: f32| p + radial(k * TAU / 12.) * 1.456 + Vec3::Y * 2.263;
    for i in 0..12 {
        let shade = if i % 2 == 0 { MILK } else { color };
        let panel = [
            [
                edge(i as f32) - Vec3::Y * 0.133,
                edge(i as f32 + 1.) - Vec3::Y * 0.133,
            ],
            [edge(i as f32), edge(i as f32 + 1.)],
            [
                p + Vec3::Y * 2.753 + radial(i as f32 * TAU / 12.) * 0.034,
                p + Vec3::Y * 2.753 + radial((i + 1) as f32 * TAU / 12.) * 0.034,
            ],
        ];
        skin(
            &mut b.walls,
            &panel,
            Vec3::Y + radial((i as f32 + 0.5) * TAU / 12.),
            shade,
        );
        skin(
            &mut b.walls,
            &panel,
            -Vec3::Y - radial((i as f32 + 0.5) * TAU / 12.),
            shade,
        );
    }
    for i in 0..4 {
        let q = Quat::from_rotation_y(i as f32 * FRAC_PI_2);
        let at = p + q * Vec3::Z * 0.942;
        b.fixtures.post(at.x, at.z, 0.12, 0.586, 0.041, IRON);
        b.walls.add(
            Cuboid::default().into(),
            at + Vec3::Y * 0.564,
            vec3(0.508, 0.073, 0.438),
            q,
            color,
        );
        b.walls.add(
            Cuboid::default().into(),
            at + Vec3::Y * 0.827 + q * Vec3::Z * 0.216,
            vec3(0.488, 0.423, 0.055),
            q,
            color,
        );
    }
}

pub(super) fn town(
    b: &mut Block,
    trees: &mut streets::Trees,
    lamps: &mut Vec<Vec3>,
    rng: &mut StdRng,
) {
    paving(b);
    slipway(b);
    for side in [-1., 1.] {
        for i in 0..5 {
            let x = side * (54.52 + 8.8 * i as f32);
            lamps.push(vec3(x, 4.43, -10.75));
            maple(b, trees, rng, x, 24.2);
        }
        for x in [51.134, 68.194, 78.411, 89.147] {
            maple(b, trees, rng, side * x, -5.516);
        }
        for i in 0..16 {
            let h = rng.random_range(5.31..13.32);
            lake::pine(
                b,
                rng,
                vec3(side * (97.1 + 5.75 * i as f32), 0.043, 15.38),
                h,
            );
        }
        for i in 0..4 {
            lamps.push(vec3(side * (7.3 + 11.7 * i as f32), 4.43, 46.54));
        }
    }
    for n in -5..=5 {
        maple(b, trees, rng, n as f32 * 8.673, 58.03);
    }
    for n in -3..=3 {
        maple(b, trees, rng, n as f32 * 12.11, 46.11);
    }
    for i in 0..3 {
        picnic(
            b,
            55.41 + i as f32 * 4.48,
            -4.975,
            if i == 1 { PORT } else { ENAMEL },
        );
    }
    canoe_rack(b, -58.31, -4.237);
    canoe_rack(b, -69.23, -4.32);
    for side in [-1., 1.] {
        for x in [50.73, 70.06, 81.68] {
            quay::lifesaver(b, vec3(x * side, 0., -11.556));
        }
    }
    frontage::shops(b);
}
