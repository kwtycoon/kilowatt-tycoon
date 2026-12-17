//! Utility side of the lease boundary. The player's own site transformer
//! and per-bay switchboard remain on the buildable side of the fence.
use super::*;

const X: f32 = -72.;
const Z: f32 = -2.;

pub(super) fn build(yard: &mut Yard, b: &mut Block) {
    b.gravel
        .block([X, 0.07, Z], [21.87, 0.161, 29.73], 0xd8d6d4);
    let mut utility = Block::default();
    let u = &mut utility;
    let a = vec3(X - 10.52, 0., Z - 14.);
    let c = vec3(X + 10.52, 0., Z + 14.);
    let b0 = a.with_x(c.x);
    let d0 = c.with_x(a.x);
    for (p, q) in [
        (a, b0),
        (c, d0),
        (d0, a),
        (b0, b0.with_z(Z - 3.)),
        (c.with_z(Z + 3.), c),
    ] {
        fence(&mut u.fixtures, p, q);
        u.stone.block(
            p.midpoint(q).with_y(0.192).to_array(),
            ((p - q).abs() + vec3(0.244, 0.162, 0.244)).to_array(),
            0xa19d92,
        );
    }
    for s in SIDES {
        let v = vec3(c.x, 0., Z + 3. * s);
        fence(&mut u.fixtures, v, v - Vec3::Z * (s * 2.962));
        u.fixtures.post(c.x, v.z, 0.128, 3.296, 0.106, STEEL);
        u.fixtures.block(
            [c.x + 0.224, 1.829, Z + 1.52 * s],
            [0.049, 0.584, 1.533],
            YELLOW,
        );
        decal(
            u,
            "DANGER",
            vec3(c.x + 0.257, 1.825, Z + 1.52 * s),
            vec2(1.272, 0.374),
            Quat::from_rotation_y(FRAC_PI_2),
            INK,
        );
        transformer(u, Z + 7.65 * s);
        let z = Z + 8.58 * s;
        u.stone
            .block([X + 6.42, 0.283, z], [3.087, 0.39, 7.408], 0xb4aca2);
        for i in 0..5 {
            switch(u, X + 6.42, z + (i as f32 - 2.) * 1.262);
        }
        u.fixtures
            .block([X + 6.4, 3.312, z], [2.432, 0.219, 6.63], IRON);
        for i in -1..=1 {
            let at = vec3(X + 4.91, 2.87, z + i as f32 * 1.389);
            u.fixtures.block(at.to_array(), [1.063, 0.457, 0.64], TIN);
            let foot = at - Vec3::X * 0.346;
            u.fixtures.rod(foot, foot.with_y(0.149), 0.144, STEEL);
        }
    }
    // High arrival frame over the switchyard and sagging spans to the
    // double-pole line on the next bench.
    for z in [Z - 12.22, Z + 12.22] {
        let x = X - 7.894;
        for s in SIDES {
            let z = z + 3.52 * s;
            u.stone.block([x, 0.32, z], [1.158, 0.595, 1.158], STONE);
            for m in SIDES {
                u.fixtures
                    .block([x + 0.257 * m, 5.491, z], [0.143, 10.114, 0.206], TIN);
            }
            for j in 0..9 {
                let p = vec3(x, 0.731 + 1.087 * j as f32, z);
                let dx = 0.238 * if j % 2 == 0 { 1. } else { -1. };
                beam(
                    &mut u.fixtures,
                    p - Vec3::X * dx,
                    p + vec3(dx, 1.087, 0.),
                    0.081,
                    0.081,
                    IRON,
                );
            }
        }
        u.fixtures
            .block([x, 10.46, z], [0.825, 0.476, 8.494], 0x81878a);
        for phase in -1..=1 {
            let start = vec3(x, 10.207, z + phase as f32 * 2.982);
            bushing(&mut u.fixtures, start.with_y(9.), 1.204);
            let end = vec3(-96., 10.76, start.z);
            conductor(&mut u.fixtures, start.with_y(9.007), end, 1.143);
            conductor(
                &mut u.fixtures,
                start.with_y(9.007),
                vec3(
                    X - 1.868,
                    6.448,
                    z.signum() * 7.65 + Z + phase as f32 * 1.42,
                ),
                0.694,
            );
        }
        u.fixtures.post(-96., z, 0., 11.37, 0.217, WOOD);
        u.fixtures
            .block([-96., 10.581, z], [0.321, 0.368, 7.949], IRON);
    }
    let sign_x = c.x + 0.215;
    u.fixtures
        .block([sign_x, 2.594, 6.39], [0.183, 1.419, 6.982], INK);
    u.fixtures
        .block([sign_x + 0.111, 2.003, 6.39], [0.049, 0.174, 6.812], YELLOW);
    decal(
        u,
        "PIT SIX POWER",
        vec3(sign_x + 0.1, 2.696, 6.39),
        vec2(6.237, 0.782),
        Quat::from_rotation_y(FRAC_PI_2),
        IVORY,
    );
    let volume = Obstacle::new(vec3(X, 4., Z), 20.94, 8., 28.22);
    yard.parent
        .spawn((Transform::IDENTITY, Visibility::Inherited, volume))
        .with_children(|parent| {
            bake(utility, parent, yard.meshes, yard.materials, yard.server);
        });
}

fn switch(b: &mut Block, x: f32, z: f32) {
    b.fixtures
        .block([x, 1.877, z], [2.26, 2.847, 1.242], 0x4a5656);
    b.fixtures
        .block([x + 1.165, 1.857, z], [0.075, 2.602, 1.163], 0x768481);
    b.fixtures
        .block([x + 1.217, 1.985, z - 0.342], [0.065, 0.536, 0.088], INK);
    b.fixtures
        .block([x + 1.211, 2.747, z], [0.088, 0.38, 0.69], IRON);
    b.windows
        .block([x + 1.264, 2.746, z], [0.03, 0.166, 0.32], IVORY);
    for j in 0..4 {
        b.fixtures.block(
            [x + 1.217, 0.779 + 0.068 * j as f32, z],
            [0.067, 0.042, 0.754],
            INK,
        );
    }
}

fn conductor(f: &mut Batch, p: Vec3, q: Vec3, sag: f32) {
    let mut prev = p;
    for j in 1..=8 {
        let t = j as f32 / 8.;
        let at = p.lerp(q, t) - Vec3::Y * (4. * t * (1. - t) * sag);
        beam(f, prev, at, 0.045, 0.045, INK);
        prev = at;
    }
}

fn bushing(f: &mut Batch, p: Vec3, h: f32) {
    f.rod(p, p + Vec3::Y * h, 0.084, INK);
    for i in 1..=7 {
        let at = p + Vec3::Y * (i as f32 * h / 8.);
        f.rod(at - Vec3::Y * 0.039, at + Vec3::Y * 0.029, 0.171, 0x71412c);
    }
}

fn transformer(u: &mut Block, z: f32) {
    let x = X - 1.587;
    u.stone.block([x, 0.391, z], [7.123, 0.552, 8.08], 0xaaa49b);
    let f = &mut u.fixtures;
    f.block([x, 0.799, z], [5.36, 0.301, 6.484], STEEL);
    f.block([x, 2.65, z], [3.323, 3.428, 5.799], 0x68756f);
    f.block([x, 4.404, z], [3.732, 0.19, 6.334], 0x8d9990);
    for s in SIDES {
        let bank = x + 2.323 * s;
        for i in 0..21 {
            f.block(
                [bank, 2.495, z - 2.695 + i as f32 * 0.27],
                [0.944, 2.868, 0.126],
                0x687774,
            );
        }
        for y in [1.084, 3.84] {
            f.rod(
                vec3(bank, y, z - 2.92),
                vec3(bank, y, z + 2.92),
                0.106,
                0x9ba69d,
            );
            for t in SIDES {
                let e = vec3(bank, y, z + 2.75 * t);
                f.rod(e, e.with_x(x), 0.118, 0x768179);
            }
        }
        f.rod(
            vec3(x + 1.058 * s, 0.874, z + 2.958),
            vec3(x + 1.058 * s, 4.366, z + 2.958),
            0.103,
            IRON,
        );
    }
    for j in -1..=1 {
        let at = vec3(x - 0.274, 4.385, z + j as f32 * 1.42);
        bushing(f, at, 2.121);
        bushing(f, at + Vec3::X * 1.118, 1.27);
    }
    let p = vec3(x, 4.967, z + 3.335);
    f.rod(p - Vec3::X * 2.314, p + Vec3::X * 2.314, 0.536, 0x899386);
    for s in SIDES {
        let e = p + Vec3::X * 1.395 * s;
        f.rod(e - Vec3::X * 0.088, e + Vec3::X * 0.088, 0.554, IRON);
        f.rod(e, e.with_y(3.692), 0.104, IRON);
    }
}

// Welded wire panels at actual mesh spacing. Rectangular wire section
// keeps the draw and vertex cost below dozens of cylindrical pipes.
fn fence(f: &mut Batch, p: Vec3, q: Vec3) {
    let n = (q.distance(p) / 3.24).ceil() as usize;
    for i in 0..=n {
        let post = p.lerp(q, i as f32 / n as f32).with_y(1.53);
        f.block(post.to_array(), [0.106, 2.91, 0.106], STEEL);
        if i < n {
            let next = p.lerp(q, (i + 1) as f32 / n as f32);
            for j in 1..13 {
                let at = post.lerp(next, j as f32 / 13.).with_y(1.502);
                f.block(at.to_array(), [0.018, 2.431, 0.018], IRON);
            }
        }
    }
    for j in 0..=13 {
        let y = 0.286 + 0.205 * j as f32;
        let d = if j == 0 || j == 12 { 0.074 } else { 0.017 };
        beam(f, p.with_y(y), q.with_y(y), d, d, IRON);
    }
}
