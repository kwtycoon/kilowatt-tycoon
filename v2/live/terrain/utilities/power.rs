//! The live lot, placement cursor and studio use these same assemblies.
//! Structural members and small markings join the existing material batches.
use super::*;

const GRAPHITE: u32 = 0x1b2d38;
const ALUMINIUM: u32 = 0xb5c4ce;
const COPPER: u32 = 0xcf793d;
const AMBER: u32 = 0xffba25;

pub(super) fn transformer_blocks(kva: f32) -> i32 {
    if kva >= 2500. {
        4
    } else if kva >= 1000. {
        3
    } else if kva >= 500. {
        2
    } else {
        1
    }
}

pub(in crate::live) fn transformer_size(kva: f32) -> (f32, f32) {
    let count = transformer_blocks(kva) as f32;
    (1.39 * count + 0.48, 1.91 + count * 0.26)
}

pub(in crate::live::terrain) fn transformer(b: &mut Block, x: f32, z: f32, kva: f32) {
    apron(b, x, z);
    let count = transformer_blocks(kva);
    let (width, top) = transformer_size(kva);
    let enamel = [0x689387, 0x427d72, 0x326274, 0x365371][count as usize - 1];
    let name = format!("{kva:.0} kVA");
    let half_run = 0.695 * (count - 1) as f32;
    b.fixtures
        .block([x, 0.241, z], [width + 0.20, 0.198, 3.45], GRAPHITE);
    b.fixtures.block(
        [x, (top + 0.313) * 0.5, z],
        [width, top - 0.31, 3.08],
        GRAPHITE,
    );
    // Folded top cap and contrasting gasket. The front and back carry
    // the actual rating even when the camera is looking at the far row.
    b.fixtures
        .block([x, top, z], [width + 0.24, 0.13, 3.39], 0x839598);
    b.fixtures
        .block([x, top - 0.103, z], [width + 0.16, 0.085, 3.34], AMBER);
    for s in [-1., 1.] {
        let v = z + s * 1.622;
        let y = top - 0.341;
        b.fixtures
            .block([x, y, v], [width + 0.01, 0.381, 0.103], GRAPHITE);
        label(
            &mut b.windows,
            &name,
            vec3(x, y, v + s * 0.064),
            vec2(1.57, 0.256),
            facing(s),
        );
        for side in [-1., 1.] {
            let u = x + side * (width * 0.5 - 0.094);
            b.fixtures.block(
                [u, top * 0.5, v - s * 0.054],
                [0.176, top - 0.414, 0.181],
                enamel,
            );
            b.fixtures
                .block([u, 0.402, v], [0.188, 0.162, 0.118], ALUMINIUM);
        }
        // Bank of steel cooling fins between two horizontal manifolds.
        let end = x + s * (width * 0.5 + 0.141);
        for y in [0.548, top - 0.344] {
            b.fixtures.block([end, y, z], [0.311, 0.142, 2.68], enamel);
        }
        for k in -8..=8 {
            b.fixtures.block(
                [end, top * 0.5 + 0.102, z + 0.148 * k as f32],
                [0.348, top - 0.86, 0.062],
                0x536d72,
            );
        }
    }

    for col in 0..count {
        let u = x - half_run + col as f32 * 1.39;
        for s in [-1., 1.] {
            let face = z + s * 1.567;
            let height = top - 0.92;
            b.fixtures.block(
                [u, 0.36 + height * 0.5, face],
                [1.34, height, 0.092],
                enamel,
            );
            b.fixtures.block(
                [u, 0.741, face + s * 0.052],
                [0.975, 0.482, 0.027],
                GRAPHITE,
            );
            for k in 0..6 {
                b.fixtures.block(
                    [u, 0.565 + 0.072 * k as f32, face + s * 0.083],
                    [0.935, 0.031, 0.057],
                    0x768e8e,
                );
            }
            for y in [0.61, top - 0.764] {
                b.fixtures.block(
                    [u - s * 0.621, y, face + s * 0.052],
                    [0.079, 0.17, 0.068],
                    ALUMINIUM,
                );
            }
            b.fixtures.block(
                [u + s * 0.538, 1.251, face + s * 0.079],
                [0.083, 0.299, 0.098],
                GRAPHITE,
            );
            let y = top - 0.902;
            let plate = face + s * 0.062;
            b.paint.block([u, y, plate], [0.425, 0.354, 0.031], AMBER);
            // Lightning emblem on the enamel access door.
            for (dx, dy, roll, length) in [
                (-0.023, 0.063, -0.56, 0.157),
                (0., 0., 1.57, 0.144),
                (0.023, -0.063, -0.56, 0.157),
            ] {
                panel(
                    &mut b.paint,
                    vec3(u + s * dx, y + dy, plate + s * 0.022),
                    vec3(0.045, length, 0.017),
                    Quat::from_rotation_z(roll * s),
                    GRAPHITE,
                );
            }
            if col == 0 {
                let gauge = u - s * 0.393;
                b.fixtures
                    .block([gauge, y, plate], [0.208, 0.292, 0.082], GRAPHITE);
                b.lights.block(
                    [gauge, y + 0.064, plate + s * 0.048],
                    [0.138, 0.072, 0.015],
                    IVORY,
                );
            }
        }
        for phase in -1..=1 {
            let v = z + phase as f32 * 0.92;
            b.fixtures
                .post(u, v, top + 0.051, top + 0.17, 0.247, GRAPHITE);
            b.fixtures
                .post(u, v, top + 0.161, top + 0.731, 0.088, 0x4d3938);
            for i in 0..4 {
                let y = top + 0.199 + i as f32 * 0.116;
                b.fixtures.post(u, v, y, y + 0.06, 0.173, 0x7e503b);
            }
            b.fixtures
                .post(u, v, top + 0.641, top + 0.808, 0.109, COPPER);
            b.fixtures
                .post(u, v, top + 0.804, top + 0.849, 0.069, ALUMINIUM);
        }
    }
    if count > 1 {
        for phase in -1..=1 {
            b.fixtures.block(
                [x, top + 0.733, z + phase as f32 * 0.92],
                [half_run * 2., 0.061, 0.124],
                COPPER,
            );
        }
    }
}

// An anodized frame, glass laminate, contrasting busbars and fine contact
// lines. Use single faces for the printed grid instead of boxes per cell.
pub(in crate::live::terrain) fn laminate(
    batch: &mut Batch,
    at: Vec3,
    size: Vec2,
    rotation: Quat,
    variation: usize,
) {
    let (w, d) = (size.x, size.y);
    let offset = |x, y, z| at + rotation * vec3(x, y, z);
    panel(batch, at, vec3(w, 0.061, d), rotation, ALUMINIUM);
    let face = rotation * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    let mut print = |x, y, z, width, depth, tint| {
        batch.add(
            Rectangle::new(width, depth).into(),
            offset(x, y, z),
            Vec3::ONE,
            face,
            tint,
        );
    };
    let cell = [0x153452, 0x1d4066, 0x102d51, 0x1b3858][variation % 4];
    print(0., 0.034, 0., w - 0.048, d - 0.045, cell);
    for i in 1..4 {
        print(
            w * (i as f32 / 4. - 0.5),
            0.04,
            0.,
            0.009,
            d - 0.046,
            0x6482a5,
        );
    }
    for i in 1..8 {
        let (width, color) = if i == 4 {
            (0.021, 0x9eafc3)
        } else {
            (0.01, 0x506e97)
        };
        print(
            0.,
            0.042,
            d * (i as f32 / 8. - 0.5),
            w - 0.048,
            width,
            color,
        );
    }
}

/// Two inclined tables with a service corridor. Only the parking canopy
/// has a continuous red fascia and full vehicle headroom.
pub(in crate::live::terrain) fn solar(b: &mut Block, x: f32, z: f32) {
    let tilt = Quat::from_rotation_x(18_f32.to_radians());
    for side in [-1., 1.] {
        let center = vec3(x, 1.83, z + side * 2.018);
        let at = |u, h, v| center + tilt * vec3(u, h, v);
        for i in 0..10 {
            for j in 0..2 {
                laminate(
                    &mut b.fixtures,
                    at((i as f32 - 4.5) * 1.143, 0., (j as f32 - 0.5) * 1.847),
                    vec2(1.122, 1.817),
                    tilt,
                    i + 2 * j,
                );
            }
        }
        for offset in [-1.512, -0.369, 0.369, 1.512] {
            panel(
                &mut b.fixtures,
                at(0., -0.089, offset),
                vec3(11.51, 0.112, 0.093),
                tilt,
                GRAPHITE,
            );
        }
        for u in [-4.805, 0., 4.805] {
            let foot = at(u, -0.193, 0.);
            b.stone
                .block([foot.x, 0.109, foot.z], [0.67, 0.257, 1.72], STONE);
            b.fixtures
                .block([foot.x, 0.283, foot.z], [0.405, 0.118, 0.45], GRAPHITE);
            b.fixtures
                .post(foot.x, foot.z, 0.298, foot.y, 0.104, ALUMINIUM);
            b.paint.post(foot.x, foot.z, 0.39, 0.529, 0.109, AMBER);
            panel(
                &mut b.fixtures,
                foot,
                vec3(0.154, 0.124, 3.603),
                tilt,
                ALUMINIUM,
            );
            for s in [-1., 1.] {
                b.fixtures.rod(
                    foot - Vec3::Y * 0.901,
                    at(u, -0.208, s * 1.406),
                    0.046,
                    STEEL,
                );
            }
        }
    }
    let u = x - 5.278;
    let v = z + 2.561;
    b.stone.block([u, 0.074, v], [1.16, 0.182, 0.894], STONE);
    b.fixtures
        .block([u, 0.72, v], [0.877, 1.171, 0.655], 0xe7e9df);
    b.fixtures
        .block([u, 1.312, v], [0.939, 0.082, 0.752], AMBER);
    b.fixtures
        .block([u, 0.915, v + 0.332], [0.766, 0.42, 0.049], GRAPHITE);
    label(
        &mut b.windows,
        "25 kW",
        vec3(u, 0.912, v + 0.369),
        vec2(0.619, 0.21),
        Quat::IDENTITY,
    );
    for i in 0..4 {
        b.fixtures.block(
            [u, 0.362 + i as f32 * 0.073, v + 0.335],
            [0.624, 0.036, 0.048],
            STEEL,
        );
    }
    for off in [-0.146, 0.146] {
        b.fixtures.rod(
            vec3(u + off, 1.327, v),
            vec3(u + off, 1.608, v - 0.28),
            0.039,
            GRAPHITE,
        );
    }
}
