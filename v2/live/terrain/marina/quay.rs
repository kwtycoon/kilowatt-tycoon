//! The playing surface. All low details stay on the dry side of the rub
//! rail, including the mooring rings shared with the animated bow and stern.
use super::*;

pub(super) fn build(b: &mut Block, lamps: &mut Vec<Vec3>) {
    // Four-metre floating apron on the harbour side of a stone bulkhead.
    b.stone
        .block([0., -0.72, -8.28], [96., 1.39, 0.56], 0x827a6d);
    b.walls
        .block([0., -0.36, -10.21], [96., 0.652, 3.29], 0x524b3f);
    for i in 0..24 {
        let x = -46. + 4. * i as f32;
        for (z, width, tint) in [
            (-8.24, 0.467, 0xbcb5a6),
            (-10.13, 3.29, 0xdbd7cb),
            (-11.817, 0.074, 0x888783),
        ] {
            b.stone.block([x, -0.063, z], [3.989, 0.126, width], tint);
        }
        b.walls
            .block([x, -0.159, -11.918], [3.986, 0.315, 0.136], OAK);
        b.fixtures
            .block([x, -0.129, -11.993], [3.994, 0.11, 0.014], IRON);
        b.walls
            .block([x, -0.442, -11.838], [3.993, 0.149, 0.06], 0x373c30);
        for dx in [-1.68, -0.56, 0.56, 1.68] {
            b.fixtures.rod(
                vec3(x + dx, -0.254, -11.986),
                vec3(x + dx, -0.254, -11.997),
                0.019,
                ALLOY,
            );
        }
    }
    for (i, x) in BERTHS.into_iter().enumerate() {
        finger(b, x, i + 1);
    }
    // Keep the high flagstaff at the end of the club landing, visible
    // from the fairway but outside the occupied slips and cable paths.
    ensign(b, vec3(-49.56, 0., -11.39));
    for x in [-36., -24., -12., 0., 12., 24., 36.] {
        if x == -24. || x == 0. || x == 24. {
            lifesaver(b, vec3(x, 0., -11.47));
        } else {
            lamps.push(vec3(x, 4.43, -11.54));
        }
        // Cast access plates on the landside cable chase.
        hatch(b, x, -8.67);
    }
}

fn hatch(b: &mut Block, x: f32, z: f32) {
    b.fixtures.block([x, 0.002, z], [0.612, 0.006, 0.368], IRON);
    b.fixtures
        .block([x, 0.005, z], [0.587, 0.004, 0.346], ALLOY);
    for side in [-1., 1.] {
        b.fixtures
            .block([x + side * 0.218, 0.008, z], [0.039, 0.003, 0.117], STEEL);
    }
    for slot in -3..=3 {
        b.fixtures.block(
            [x + slot as f32 * 0.046, 0.008, z],
            [0.012, 0.003, 0.223],
            0x556366,
        );
    }
}

fn finger(b: &mut Block, x: f32, number: usize) {
    let c = x - 2.19;
    // The 1.84 m deck puts the fender strip precisely at x - 1.27.
    b.walls
        .block([c, -0.396, -16.07], [1.557, 0.697, 8.01], 0x615e54);
    for (i, color) in [0xd9d5c7, 0xcfcbbf, 0xd8d4c7, 0xd2cec0]
        .into_iter()
        .enumerate()
    {
        let z = -13.0825 - 1.991 * i as f32;
        b.stone.block([c, -0.096, z], [1.566, 0.192, 1.98], color);
        for side in [-1., 1.] {
            let edge = c + side * 0.624;
            b.walls
                .block([edge, 0.0007, z], [0.019, 0.002, 1.962], 0xa49980);
            for dz in [-0.933, 0.933] {
                b.fixtures
                    .block([edge, 0.002, z + dz], [0.027, 0.003, 0.028], 0x6c716a);
            }
        }
    }
    for side in [-1., 1.] {
        let x1 = c + side * 0.835;
        // Timber waler, stainless cap, black rub strip, wet edge at the
        // lake datum. The boat-side face never exceeds the 1.27 m line.
        b.walls
            .block([x1, -0.146, -16.066], [0.114, 0.289, 8.066], OAK);
        b.walls
            .block([x1, -0.328, -16.066], [0.109, 0.071, 8.066], 0x704629);
        b.walls.block(
            [c + side * 0.77, -0.464, -16.07],
            [0.038, 0.1, 7.989],
            0x323933,
        );
        b.fixtures.block(
            [c + side * 0.9, -0.101, -16.07],
            [0.04, 0.163, 8.077],
            0x21282d,
        );
        b.fixtures.block(
            [c + side * 0.888, -0.005, -16.07],
            [0.029, 0.014, 8.079],
            ALLOY,
        );
        for k in 0..7 {
            let q = vec3(x1, -0.237, -12.34 - k as f32 * 1.24);
            b.fixtures.rod(q, q + Vec3::X * side * 0.07, 0.023, ALLOY);
        }
        // Two flexible hinges bridge the slab joint at the headwalk.
        b.fixtures.block(
            [c + side * 0.494, 0.004, -12.047],
            [0.153, 0.011, 0.191],
            ALLOY,
        );
        let hinge = vec3(c + side * 0.494, 0.008, -12.037);
        b.fixtures.rod(
            hinge - Vec3::X * 0.093,
            hinge + Vec3::X * 0.093,
            0.013,
            STEEL,
        );
        for dz in [-0.061, 0.061] {
            for dx in [-0.044, 0.044] {
                b.fixtures.block(
                    [hinge.x + dx, 0.011, hinge.z + dz],
                    [0.018, 0.005, 0.018],
                    0x596567,
                );
            }
        }
    }
    b.fixtures
        .block([c, -0.144, -20.084], [1.779, 0.273, 0.058], 0x1e262a);
    // Repeat the berth number on the lake side; it is legible on final
    // approach even with the driver's silhouette over the deck stencil.
    let mark = format!("A{number:02}");
    label(
        b,
        &mark,
        vec3(c, -0.142, -20.12),
        vec2(0.622, 0.163),
        Quat::from_rotation_y(PI),
        MILK,
    );
    for side in [-1., 1.] {
        b.paint.block(
            [c + side * 0.692, -0.086, -20.116],
            [0.224, 0.081, 0.008],
            GOLD,
        );
        b.paint.block(
            [c + side * 0.692, 0.002, -19.995],
            [0.188, 0.006, 0.091],
            GOLD,
        );
    }
    bow_eye(b, Vec3::X * x + BOW_EYE);
    cleat(b, Vec3::X * x + STERN_CLEAT);
    let badge = vec3(c, 0.006, -12.546);
    b.paint
        .block(badge.to_array(), [0.837, 0.009, 0.427], ENAMEL);
    label(
        b,
        &mark,
        badge + Vec3::Y * 0.007,
        vec2(0.731, 0.264),
        Quat::from_rotation_x(-FRAC_PI_2),
        MILK,
    );
    hatch(b, c, -19.42);
    guide(b, c - 0.617, -19.27);
    if number % 2 == 1 {
        ladder(b, vec3(c - 0.867, 0., -16.24));
    }
    for z in [-14.62, -17.69] {
        fender(b, c - 0.894, z);
    }
}

// Boarding ladders are folded over the outside rail of alternating
// fingers. Both rungs and grab handles leave the inner walkway clear.
fn ladder(b: &mut Block, p: Vec3) {
    for side in [-1., 1.] {
        let q = p + Vec3::Z * side * 0.287;
        b.fixtures
            .block([q.x + 0.116, 0.017, q.z], [0.152, 0.032, 0.093], ALLOY);
        let mut prev = q + Vec3::X * 0.111;
        for i in 0..=7 {
            let yaw = i as f32 * PI / 7.;
            let next = q + vec3(-0.094 + yaw.cos() * 0.205, 0.285 + yaw.sin() * 0.205, 0.);
            b.fixtures.rod(prev, next, 0.024, ALLOY);
            prev = next;
        }
        b.fixtures.post(prev.x, prev.z, -1.6, prev.y, 0.024, ALLOY);
    }
    for k in 0..5 {
        let step = p + vec3(-0.3, -0.083 - k as f32 * 0.323, 0.);
        b.fixtures
            .block(step.to_array(), [0.12, 0.028, 0.574], ALLOY);
        b.fixtures.block(
            (step + Vec3::Y * 0.017).to_array(),
            [0.082, 0.007, 0.446],
            IRON,
        );
    }
}

/// Set the bow eye below the rubber cap. The line passes through in
/// the Z direction without crossing the cable or the walking surface.
fn bow_eye(b: &mut Block, p: Vec3) {
    let plate = p - Vec3::X * 0.07;
    b.fixtures.rod(
        plate - Vec3::X * 0.004,
        plate + Vec3::X * 0.01,
        0.041,
        ALLOY,
    );
    b.fixtures.rod(plate, p - Vec3::X * 0.044, 0.015, STEEL);
    ring(&mut b.fixtures, p, Vec3::Z, 0.044, 0.011, ALLOY);
}

/// Stainless two-horn castings with an eye through the saddle.
fn cleat(b: &mut Block, p: Vec3) {
    let base = p - Vec3::Y * 0.089;
    b.fixtures
        .block(base.to_array(), [0.138, 0.021, 0.329], 0x69706b);
    for side in [-1., 1.] {
        let foot = p + Vec3::Z * (side * 0.067);
        b.fixtures.post(foot.x, foot.z, 0.017, 0.1, 0.019, ALLOY);
        for dx in [-0.048, 0.048] {
            b.fixtures.block(
                [foot.x + dx, 0.024, foot.z + side * 0.061],
                [0.021, 0.009, 0.021],
                MILK,
            );
        }
        b.fixtures
            .rod(foot, foot + vec3(0., 0.042, side * 0.142), 0.017, MILK);
    }
    ring(&mut b.fixtures, p, Vec3::X, 0.054, 0.013, ALLOY);
}

pub(super) fn guide(b: &mut Block, x: f32, z: f32) {
    for (y, h, r, color) in [
        (-1.57, 0.98, 0.132, 0x30383b),
        (0.025, 0.185, 0.197, 0x889195),
        (0.881, 0.94, 0.14, GOLD),
        (0.979, 1.073, 0.145, MILK),
    ] {
        b.fixtures.post(x, z, y, h, r, color);
    }
    b.fixtures
        .block([x, 0.018, z], [0.438, 0.034, 0.493], STEEL);
    for dx in [-0.17, 0.17] {
        b.fixtures
            .block([x + dx, 0.046, z], [0.081, 0.067, 0.266], ALLOY);
    }
    for dz in [-0.173, 0.173] {
        for dx in [-0.174, 0.174] {
            b.fixtures
                .block([x + dx, 0.043, z + dz], [0.039, 0.021, 0.039], ALLOY);
        }
    }
    b.lights.post(x, z, 1.061, 1.084, 0.116, IVORY);
    b.fixtures.post(x, z, 1.081, 1.113, 0.141, ENAMEL);
}

pub(super) fn fender(b: &mut Block, x: f32, z: f32) {
    let p = vec3(x - 0.13, -0.243, z);
    b.fixtures.add(
        Sphere::new(1.).mesh().uv(10, 6),
        p,
        vec3(0.106, 0.256, 0.106),
        Quat::IDENTITY,
        MILK,
    );
    b.fixtures.post(p.x, z, -0.061, 0.027, 0.073, ENAMEL);
    b.fixtures.rod(
        p + Vec3::Y * 0.255,
        p + vec3(0.21, 0.26, 0.),
        0.009,
        0xc3af87,
    );
}

pub(super) fn lifesaver(b: &mut Block, p: Vec3) {
    let ring_pos = p + Vec3::Y * 0.966;
    b.fixtures.post(p.x, p.z, 0., 1.192, 0.042, ALLOY);
    b.fixtures
        .block([p.x, 0.024, p.z], [0.236, 0.048, 0.177], IRON);
    for side in [-1., 1.] {
        let center = ring_pos + Vec3::Z * 0.112 * side;
        ring(&mut b.fixtures, center, Vec3::Z, 0.269, 0.072, 0xe94c14);
        ring(&mut b.walls, center, Vec3::Z, 0.373, 0.008, 0xe4bf81);
        for i in 0..4 {
            let q = Quat::from_rotation_z((i as f32 + 0.5) * FRAC_PI_2);
            b.paint.add(
                Cuboid::default().into(),
                center + q * Vec3::Y * 0.282,
                vec3(0.084, 0.177, 0.148),
                q,
                MILK,
            );
        }
    }
}

/// A two-sided folded maple-leaf flag. The central field is coplanar
/// through the painted emblem. Only the two red panels curl at the edges.
fn ensign(b: &mut Block, p: Vec3) {
    let red = 0xc21926;
    b.fixtures.post(p.x, p.z, -0.012, 8.673, 0.062, ALLOY);
    b.fixtures.post(p.x, p.z, 0., 0.481, 0.119, ENAMEL);
    b.fixtures.post(p.x, p.z, 8.635, 8.719, 0.075, GOLD);
    b.fixtures.rod(
        p + vec3(0.118, 0.373, 0.),
        p + vec3(0.078, 8.519, 0.),
        0.009,
        MILK,
    );
    let at = |u: f32, v: f32| {
        let fold = if u < 0.25 {
            -0.107 * (u * 4. * PI).sin()
        } else if u > 0.75 {
            0.133 * ((u - 0.75) * 4. * PI).sin()
        } else {
            0.
        };
        p + vec3(
            -0.065 - 3.148 * u,
            7.688 + 0.785 * v - 0.214 * u + fold * 0.267,
            0.394 * u + fold,
        )
    };
    for facing in [-Vec3::Z, Vec3::Z] {
        for (start, width, tint) in [(0., 0.25, red), (0.25, 0.5, MILK), (0.75, 0.25, red)] {
            let panels = std::array::from_fn::<_, 6, _>(|k| {
                let u = start + width * k as f32 * 0.2;
                [at(u, -1.), at(u, 1.)]
            });
            skin(&mut b.walls, &panels, facing, tint);
        }
        let silhouette = [
            (0., -0.94),
            (0.046, -0.94),
            (0.034, -0.49),
            (0.509, -0.56),
            (0.448, -0.376),
            (0.939, 0.015),
            (0.792, 0.089),
            (0.876, 0.387),
            (0.583, 0.338),
            (0.529, 0.462),
            (0.302, 0.208),
            (0.401, 0.748),
            (0.204, 0.629),
            (0., 1.),
        ];
        for sign in [-1., 1.] {
            let points = silhouette.map(|(x, y)| {
                let a = at(0.5, 0.);
                let edge = at(0.5 + sign * x * 0.233, y * 0.855);
                let raised = facing * 0.01;
                [a.lerp(edge, 0.002) + raised, edge + raised]
            });
            skin(&mut b.paint, &points, facing, red);
        }
    }
}
