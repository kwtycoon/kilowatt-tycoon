//! Camper wayfinding uses the same enamel, ivory and brass as the quay.
//! The lanes stay open at both ends. Positive Z is the entrance apron.
use super::*;

const SEAFOAM: u32 = 0x53c8ac;

fn stripe(batch: &mut Batch, a: Vec3, z: Vec3, width: f32, tint: u32) {
    let d = z - a;
    batch.add(
        Rectangle::new(d.length(), width).into(),
        a.midpoint(z),
        Vec3::ONE,
        Quat::from_rotation_y(-d.z.atan2(d.x)) * Quat::from_rotation_x(-FRAC_PI_2),
        tint,
    );
}

/// An open stencil in the shape of a camper. The cab, roof vent, windows
/// and wheel centres use the dark asphalt underneath as their background.
fn pictogram(b: &mut Block, p: Vec3) {
    let mut stroke = |points: &[(f32, f32)], thickness: f32, tint: u32| {
        for pair in points.windows(2) {
            let at = |(x, z)| p + vec3(x, 0., z);
            let a = at(pair[0]);
            let c = at(pair[1]);
            let overlap = (c - a).normalize() * 0.016;
            stripe(&mut b.paint, a - overlap, c + overlap, thickness, tint);
        }
    };
    stroke(
        &[
            (-0.965, 0.423),
            (-1.175, 0.423),
            (-1.175, -0.594),
            (-1.084, -0.7),
            (0.496, -0.7),
            (0.792, -0.24),
            (1.076, -0.159),
            (1.174, 0.061),
            (1.174, 0.421),
            (0.948, 0.421),
        ],
        0.106,
        MILK,
    );
    stroke(&[(-0.511, 0.421), (0.482, 0.421)], 0.107, MILK);
    stroke(
        &[(0.302, -0.699), (0.302, -0.204), (0.796, -0.204)],
        0.087,
        MILK,
    );
    stroke(&[(-0.852, -0.811), (-0.319, -0.811)], 0.101, MILK);
    stroke(&[(-0.952, -0.338), (-0.492, -0.338)], 0.153, MILK);
    stroke(
        &[
            (0.016, -0.447),
            (-0.267, -0.061),
            (-0.007, -0.061),
            (-0.217, 0.218),
        ],
        0.094,
        SEAFOAM,
    );
    for x in [-0.74, 0.713] {
        b.paint.add(
            Annulus::new(0.123, 0.232).into(),
            p + vec3(x, 0.002, 0.466),
            Vec3::ONE,
            Quat::from_rotation_x(-FRAC_PI_2),
            MILK,
        );
    }
}

pub(super) fn camper(b: &mut Block, p: Vec3, i: i32) {
    let at = |x, z| p + vec3(x, 0.009, z);
    for side in [-1., 1.] {
        let edge = 1.76 * side;
        stripe(&mut b.paint, at(edge, -2.306), at(edge, 5.264), 0.122, MILK);
        // Two direction ticks near the approach and an open mouth at
        // the far end make the pull-through readable around a parked van.
        for z in [3.16, 3.69] {
            stripe(
                &mut b.paint,
                at(side * 1.315, z),
                at(side * 1.636, z - 0.288),
                0.116,
                SEAFOAM,
            );
        }
        stripe(
            &mut b.paint,
            at(side * 1.76, 5.24),
            at(side * 1.287, 5.24),
            0.171,
            SEAFOAM,
        );
        stripe(
            &mut b.paint,
            at(side * 1.754, -2.286),
            at(side * 1.454, -2.585),
            0.134,
            SEAFOAM,
        );
        stripe(
            &mut b.paint,
            at(side * 0.709, -3.406),
            at(0., -4.182),
            0.232,
            MILK,
        );
        stripe(
            &mut b.paint,
            at(side * 1.566, -1.693),
            at(side * 1.566, 1.206),
            0.059,
            SEAFOAM,
        );
    }
    stripe(&mut b.paint, at(0., -2.172), at(0., -4.096), 0.229, MILK);
    pictogram(b, at(0., 1.08));
    label(
        b,
        &format!("RV {:02}", (i - 6) / 3 + 1),
        at(0., 4.927),
        vec2(2.221, 0.594),
        Quat::from_rotation_x(-FRAC_PI_2),
        MILK,
    );
}

/// A low rain garden divides neighbouring bays. All stone, plants and
/// edging fit inside one planter cell, clear of either turning apron.
pub(super) fn divider(b: &mut Block, p: Vec3, i: i32) {
    let mut rng = StdRng::seed_from_u64(10987 + i as u64);
    let pt = |x, y, z| p + vec3(x, y, z);
    b.stone.block(
        pt(0., 0.067, 0.).to_array(),
        [2.773, 0.153, 3.243],
        0xa19483,
    );
    b.mulch.block(
        pt(0., 0.159, 0.).to_array(),
        [2.488, 0.047, 2.957],
        0xb6b0a2,
    );
    for s in [-1., 1.] {
        for k in -1..=1 {
            b.stone.block(
                pt(s * 1.311, 0.157, k as f32 * 1.078).to_array(),
                [0.166, 0.103, 1.064],
                0xd1c5b2,
            );
            b.stone.block(
                pt(k as f32 * 0.814, 0.157, s * 1.542).to_array(),
                [0.802, 0.103, 0.151],
                0xd1c5b2,
            );
        }
        for edge in [-1., 1.] {
            b.paint.block(
                pt(edge * 1.302, 0.162, s * 1.624).to_array(),
                [0.152, 0.079, 0.013],
                GOLD,
            );
        }
    }
    for k in -1..=1 {
        let at = pt(0.214 * k as f32, 0.184, 0.837 * k as f32);
        let h = rng.random_range(0.447..0.766);
        shrubs(b, &mut rng, at, 0.471, h);
    }
    for k in 0..12 {
        let side = if k % 2 == 0 { 1. } else { -1. };
        let base = pt(
            side * rng.random_range(0.696..0.967),
            0.181,
            (k / 2) as f32 * 0.422 - 1.054 + rng.random_range(-0.073..0.073),
        );
        if k % 4 == 1 {
            let stone = frustum(0.221, 0.154, 0.212, 7);
            b.walls.add(
                stone,
                base,
                vec3(0.791, 1., 1.21),
                Quat::from_rotation_y(1.286 * k as f32),
                0x978779,
            );
            continue;
        }
        let h = rng.random_range(0.283..0.467);
        for n in 0..19 {
            let yaw = n as f32 * 2.399 + k as f32;
            let pitch = 0.438 + 0.054 * n as f32;
            let dir = radial(yaw);
            let width = dir.cross(Vec3::Y) * 0.016;
            let span = dir * pitch.cos() * h * 0.76;
            let reach = Vec3::Y * pitch.sin() * h;
            b.foliage.ribbon(
                &[
                    (base, width * 0.39),
                    (base + span * 0.315 + reach * 0.916, width),
                    (base + span + reach, width * 0.016),
                ],
                [0x46532d, 0x67803b, 0x85a146, 0xaaba69][n % 4],
            );
        }
        if k % 3 == 0 || k % 3 == 1 {
            for j in 0..4 {
                let bloom =
                    base + radial(1.749 * j as f32) * 0.133 + Vec3::Y * (h + 0.09 * j as f32);
                b.fixtures.rod(base, bloom, 0.006, 0x526238);
                for petal in 0..7 {
                    b.foliage.blade(
                        bloom,
                        TAU * petal as f32 / 7.,
                        0.276,
                        0.091,
                        0.024,
                        0xf3af2c,
                    );
                }
                b.walls
                    .post(bloom.x, bloom.z, bloom.y, bloom.y + 0.025, 0.025, 0x663b20);
            }
        }
    }
}
