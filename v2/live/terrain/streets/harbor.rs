//! Mill River. Keep the working boats, ladders and navigation beacon
//! tucked against the far quay, outside the bridge approaches.
use super::*;

const WHITE: u32 = 0xf1e8ce;
const RED: u32 = 0xa24031;
const BEAM: u32 = 0x685142;
const IRON: u32 = 0x26373c;

fn marker(b: &mut Block, x: f32, z: f32) {
    // A squat timber crib with battered outer piles and a service ladder.
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let a = vec3(x + s * 1.253, 0.231, z + t * 1.253);
            b.walls.post(a.x, a.z, -1.993, 0.69, 0.154, BEAM);
            b.fixtures.post(a.x, a.z, 0.66, 0.773, 0.156, IRON);
            b.fixtures.post(a.x, a.z, -0.617, -0.448, 0.16, IRON);
            for d in [Vec3::X * s, Vec3::Z * t] {
                beam_between(&mut b.walls, a - d * 2.51, a - Vec3::Y * 1.361, 0.162, BEAM);
            }
        }
        b.walls
            .block([x, 0.132, z + 1.27 * s], [2.87, 0.223, 0.166], BEAM);
        b.walls
            .block([x + 1.27 * s, 0.132, z], [0.166, 0.223, 2.87], BEAM);
    }
    b.walls
        .block([x, 0.351, z], [2.996, 0.241, 2.996], 0x876f55);
    for k in 0..9 {
        b.fixtures.block(
            [x, -0.979 + k as f32 * 0.261, z + 1.581],
            [0.629, 0.063, 0.059],
            IRON,
        );
    }
    for s in [-1., 1.] {
        b.fixtures
            .post(x + s * 0.3, z + 1.583, -1.195, 1.391, 0.037, IRON);
        b.fixtures.rod(
            vec3(x + s * 0.3, 1.391, z + 1.583),
            vec3(x + s * 0.3, 0.399, z + 1.113),
            0.037,
            IRON,
        );
    }
    // White octagonal daymark with an oxide belt and a glazed lantern.
    for (a, h, r, c) in [
        (0.462, 0.719, 1.087, IRON),
        (0.719, 1.413, 0.99, WHITE),
        (1.413, 2.368, 0.99, RED),
        (2.368, 2.973, 0.99, WHITE),
        (2.973, crate::live::mm(3142), 1.105, IRON),
        (crate::live::mm(3142), 3.268, 1.411, IRON),
        (3.268, 3.629, 0.691, RED),
        (3.629, 4.53, 0.608, IRON),
        (4.53, 4.649, 0.851, IRON),
    ] {
        b.walls.add(
            Cylinder::new(r, h - a).mesh().resolution(8).build(),
            vec3(x, (a + h) * 0.5, z),
            Vec3::ONE,
            Quat::IDENTITY,
            c,
        );
    }
    for i in 0..8 {
        let t = i as f32 * std::f32::consts::FRAC_PI_4;
        let u = vec3(t.cos(), 0., t.sin());
        let v = vec3(-t.sin(), 0., t.cos());
        let p = vec3(x, 0., z) + u * 1.326;
        b.fixtures.post(p.x, p.z, 3.261, 4.023, 0.022, IRON);
        let q = vec3(x, 0., z) + (u + v) * 0.9376;
        for y in [3.624, 4.023] {
            beam_between(
                &mut b.fixtures,
                p + Vec3::Y * y,
                q + Vec3::Y * y,
                0.043,
                IRON,
            );
        }
        let center = vec3(x, 4.103, z) + (u * 0.563 + v * 0.233);
        b.lights.add(
            Rectangle::new(0.36, 0.724).into(),
            center,
            Vec3::ONE,
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 - t - std::f32::consts::FRAC_PI_8),
            0xffcc92,
        );
    }
    b.fixtures.add(
        Cone::new(0.971, 0.531).mesh().resolution(8).build(),
        vec3(x, 4.907, z),
        Vec3::ONE,
        Quat::IDENTITY,
        RED,
    );
    b.fixtures.post(x, z, 5.088, 5.47, 0.08, IRON);
    b.lights.post(x, z, 5.458, 5.53, 0.067, IVORY);
    b.fixtures
        .block([x, 1.58, z + 0.919], [0.787, 1.663, 0.201], IRON);
    b.walls
        .block([x, 1.58, z + 1.026], [0.626, 1.486, 0.021], BEAM);
    b.fixtures
        .block([x, 2.044, z + 1.062], [0.484, 0.264, 0.061], IRON);
}

fn trap(b: &mut Block, p: Vec3, paint: u32) {
    // Hoops, laths, ballast bars and one round entrance at the end.
    for i in 0..=6 {
        let a = i as f32 * std::f32::consts::PI / 6.;
        b.walls.block(
            (p + vec3(0., 0.106 + a.sin() * 0.323, a.cos() * 0.328)).to_array(),
            [1.182, 0.043, 0.046],
            0xb18555,
        );
    }
    for s in [-1., 1.] {
        let end = p + Vec3::X * 0.548 * s;
        b.fixtures.block(
            (end + Vec3::Y * 0.069).to_array(),
            [0.099, 0.115, 0.698],
            paint,
        );
        b.fixtures.add(
            Torus::new(0.311, 0.35)
                .mesh()
                .angle_range(0.0..=std::f32::consts::PI)
                .major_resolution(10)
                .minor_resolution(4)
                .build(),
            end + Vec3::Y * 0.111,
            Vec3::ONE,
            Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)
                * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            paint,
        );
        b.walls.block(
            (p + vec3(0., 0.041, 0.317 * s)).to_array(),
            [1.113, 0.083, 0.051],
            BEAM,
        );
    }
}

fn launch(b: &mut Block, x: f32, shore: f32) {
    let z = shore + 6.10;
    // A rigged dory with its mainsail furled along the boom.
    let stem = vec3(x - 1.206, -0.741, z);
    let top = stem.with_y(4.212);
    b.walls.rod(stem, top, 0.038, WOOD);
    for t in [-1., 1.] {
        let foot = vec3(x - 0.051, -0.624, z + t * 0.757);
        beam_between(&mut b.fixtures, foot, top - Vec3::Y * 0.803, 0.017, STEEL);
    }
    beam_between(
        &mut b.fixtures,
        vec3(x - 2.517, -0.342, z),
        top,
        0.019,
        STEEL,
    );
    beam_between(
        &mut b.fixtures,
        vec3(x + 2.029, -0.556, z),
        top,
        0.017,
        STEEL,
    );
    b.fixtures
        .rod(stem.with_y(0.133), vec3(x + 1.914, 0.133, z), 0.05, WOOD);
    b.walls.rod(
        stem.with_y(0.253),
        vec3(x + 1.895, 0.253, z),
        0.115,
        0xbcb493,
    );
    for i in 0..4 {
        let q = vec3(x - 1.009 + i as f32 * 0.821, 0.213, z);
        b.fixtures
            .rod(q - Vec3::X * 0.03, q + Vec3::X * 0.03, 0.165, NAVY);
    }
    for i in 0..4 {
        let step = i as f32;
        b.walls.block(
            (top + vec3(
                0.114 + step * 0.182,
                -0.194 + step * 0.029,
                0.032 * step.sin(),
            ))
            .to_array(),
            [0.192, 0.368 - step * 0.089, 0.037],
            if i == 1 { WHITE } else { RED },
        );
    }
}

pub(super) fn wharf(b: &mut Block, x: f32, shore: f32, work: bool) {
    if work {
        marker(b, x + 9.073, shore + 4.609);
        for offset in [-2.536, -1.186, 1.382, 2.732] {
            trap(b, vec3(x + offset, -0.535, shore + 4.421), IRON);
        }
        let cleat = vec3(x - 2.548, -0.462, shore + 4.406);
        for i in 0..3 {
            b.walls.add(
                Torus::new(0.163, 0.198)
                    .mesh()
                    .major_resolution(12)
                    .minor_resolution(4)
                    .build(),
                cleat + Vec3::Y * (0.417 + i as f32 * 0.03),
                Vec3::ONE,
                Quat::IDENTITY,
                0xda9946,
            );
        }
        for i in 0..4 {
            let pos = vec3(x - 4.434 + i as f32 * 0.451, 0.47, shore - 1.154);
            b.walls.add(
                Sphere::new(1.).mesh().ico(1).unwrap(),
                pos,
                vec3(0.191, 0.326, 0.191),
                Quat::IDENTITY,
                if i % 2 == 0 { 0xde7729 } else { 0xa64325 },
            );
            b.fixtures.post(pos.x, pos.z, 0.423, 0.561, 0.191, WHITE);
            b.walls.post(pos.x, pos.z, 0.691, 1.01, 0.031, BEAM);
        }
    } else {
        launch(b, x, shore);
    }
    let color = if work { NAVY } else { RED };
    let height = if work { 3.592 } else { 3.264 };
    for s in [-1., 1.] {
        // Hanging pennants run above the terrace, never into the river.
        let post = vec3(x + 4.5 * s, height, shore - 1.125);
        b.fixtures
            .post(post.x, post.z, 0.12, post.y + 0.07, 0.053, IRON);
        let at = |k: i32| {
            post + vec3(
                -s * 0.964 * k as f32,
                -0.361 * ((k as f32) * std::f32::consts::FRAC_PI_4).sin(),
                0.,
            )
        };
        for k in 0..4 {
            let start = at(k);
            let end = at(k + 1);
            beam_between(&mut b.fixtures, start, end, 0.022, IRON);
            for j in 0..2 {
                let foot = start.lerp(end, 0.246 + j as f32 * 0.51);
                b.walls.add(
                    Cone::new(0.206, 0.487).mesh().resolution(3).build(),
                    foot - Vec3::Y * 0.218,
                    vec3(1., 1., 0.093),
                    Quat::from_rotation_z(std::f32::consts::PI),
                    if (j + k) % 2 == 0 { WHITE } else { color },
                );
            }
        }
        b.fixtures.post(
            x + s * 0.644,
            shore - 1.125,
            0.129,
            height + 0.043,
            0.046,
            IRON,
        );
    }
}

// Some of the houses on the high street between the bridges and the
// wooded bank are visible through gaps around the pier heads.
fn cottage(b: &mut Block, x: f32, z: f32, paint: u32, shutters: u32) {
    let eave = 4.968;
    let center = vec3(x, eave, z - 2.52);
    let pitch = std::f32::consts::FRAC_PI_4;
    b.walls
        .block([x, eave * 0.5, center.z], [7.22, eave, 5.04], paint);
    // The gable and both slopes share the same 45 degree pitch.
    b.walls.add(
        Cuboid::default().into(),
        center,
        vec3(7.219, 3.557, 3.557),
        Quat::from_rotation_x(pitch),
        paint,
    );
    b.stone
        .block([x, 0.218, center.z], [7.312, 0.436, 5.151], 0x74726b);
    for s in [-1., 1.] {
        let slope = Quat::from_rotation_x(s * pitch);
        let mid = center + vec3(0., 2.542, 0.) + slope * Vec3::Z * s * 1.946;
        b.fixtures.add(
            Cuboid::default().into(),
            mid,
            vec3(7.89, 0.197, 3.986),
            slope,
            0x3f4850,
        );
        b.walls.block(
            [x, 4.731, center.z + s * 2.756],
            [7.88, 0.216, 0.181],
            WHITE,
        );
        b.walls
            .block([x + s * 3.604, 2.528, z], [0.174, 4.637, 0.185], WHITE);
        b.walls.block(
            [x + s * 1.348, 1.493, z + 0.733],
            [0.146, 2.736, 0.152],
            WHITE,
        );
        for y in [1.521, 3.72] {
            let u = x + s * 2.233;
            b.walls
                .block([u, y, z + 0.054], [1.151, 1.503, 0.133], WHITE);
            let pane = if shutters == RED && s < 0. || y > 3. && s > 0. {
                &mut b.windows
            } else {
                &mut b.fixtures
            };
            pane.block([u, y, z + 0.124], [0.936, 1.297, 0.078], 0x3e5363);
            b.walls
                .block([u, y, z + 0.167], [1.072, 0.068, 0.062], WHITE);
            for side in [-1., 1.] {
                b.walls.block(
                    [u + side * 0.743, y, z + 0.074],
                    [0.341, 1.48, 0.162],
                    shutters,
                );
            }
        }
        // Small gable lights in the end walls.
        let u = x + s * 3.613;
        b.walls
            .block([u, eave + 0.863, center.z], [0.095, 1.209, 0.967], WHITE);
        b.fixtures.block(
            [u + s * 0.063, eave + 0.863, center.z],
            [0.066, 0.993, 0.752],
            0x425261,
        );
    }
    b.walls
        .block([x, 1.47, z + 0.063], [1.471, 2.312, 0.155], WHITE);
    b.walls
        .block([x, 1.409, z + 0.141], [1.221, 2.041, 0.088], shutters);
    b.stone
        .block([x, 0.199, z + 0.546], [2.994, 0.397, 1.15], 0x9b9486);
    b.fixtures.add(
        Cuboid::default().into(),
        vec3(x, 2.824, z + 0.445),
        vec3(3.223, 0.17, 1.144),
        Quat::from_rotation_x(0.206),
        0x414d57,
    );
    let flue = x - x.signum() * 2.493;
    b.brick.block(
        [flue, 6.931, center.z + 0.584],
        [0.72, 2.443, 0.688],
        0x864231,
    );
    b.stone.block(
        [flue, 8.133, center.z + 0.584],
        [0.921, 0.173, 0.881],
        0xb4a893,
    );
}

// Cast metal viewing scope, on the railing side of the promenade.
fn viewer(b: &mut Block, x: f32, z: f32) {
    const ALLOY: u32 = 0x999d9c;
    const BRASS: u32 = 0xbc8850;
    let head = vec3(x, 1.569, z);
    let axis = vec3(-0.17 * x.signum(), 0.062, 1.).normalize();
    let across = Vec3::Y.cross(axis).normalize();
    b.fixtures.post(x, z, 0.13, 0.224, 0.329, IRON);
    b.fixtures.post(x, z, 0.222, 0.278, 0.231, ALLOY);
    b.fixtures.post(x, z, 0.264, 1.268, 0.094, IRON);
    b.fixtures.post(x, z, 1.203, 1.29, 0.128, BRASS);
    b.fixtures.post(x, z, 1.274, 1.345, 0.184, ALLOY);
    b.fixtures
        .rod(head - axis * 0.133, head + axis * 0.102, 0.174, ALLOY);
    for side in [-1., 1.] {
        let pivot = head + across * side * 0.178;
        b.fixtures.rod(pivot - Vec3::Y * 0.261, pivot, 0.042, IRON);
        b.fixtures
            .rod(pivot, pivot + across * side * 0.048, 0.073, BRASS);
        let lens = head + across * side * 0.079;
        for (a, h, r, tint) in [
            (-0.224, -0.131, 0.081, IRON),
            (-0.226, -0.222, 0.069, 0x365068),
            (0.061, 0.163, 0.056, BRASS),
            (0.161, 0.189, 0.064, IRON),
        ] {
            b.fixtures.rod(lens + axis * a, lens + axis * h, r, tint);
        }
    }
}

pub(super) fn high_street(b: &mut Block, w: f32, near: f32, far: f32) {
    for s in [-1., 1.] {
        let paint = if s < 0. { 0xbf9c6d } else { 0x748a8c };
        let x = s * (w - 3.639);
        cottage(b, x, far - 19.66, paint, 0x2c4748);
        b.stone
            .block([x, 0.033, far - 17.563], [1.494, 0.097, 2.422], 0x9a9486);
        let x = s * (w + 19.409);
        cottage(
            b,
            x,
            far - 10.307,
            0xc6bcab,
            if s < 0. { RED } else { IRON },
        );
        b.stone.block(
            [x - s * 2.132, 0.033, far - 8.765],
            [5.821, 0.094, 1.33],
            0x9a9486,
        );
        viewer(b, s * 14.16, near + 1.164);
    }
}
