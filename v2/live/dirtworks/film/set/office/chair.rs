//! A sprung task chair, swivel bearing and five trailing twin casters.
//! The upholstery, base and individual wheels turn about different axes.
use super::*;

const RUBBER: u32 = 0x1c2022;
const NYLON: u32 = 0x29353a;
const CLOTH: u32 = 0x30545b;
const PIPING: u32 = 0xb1753a;
const TRIM: u32 = 0xc2c6bf;
const R: f32 = 0.041;

fn pad(f: &mut Batch, p: Vec3, dimensions: Vec3, q: Quat, power: f32, tint: u32) {
    // Superellipsoid with analytic normals. Wide faces remain flat
    // through the centre and round over near the stitched edging.
    let mut mesh = Sphere::new(1.).mesh().uv(28, 16);
    let unit = mesh
        .attribute(Mesh::ATTRIBUTE_POSITION)
        .unwrap()
        .as_float3()
        .unwrap();
    let curve = |v: Vec3, n: f32| v.signum() * v.abs().powf(n);
    let positions: Vec<_> = unit
        .iter()
        .map(|a| curve(Vec3::from(*a), power).to_array())
        .collect();
    let normals: Vec<_> = unit
        .iter()
        .map(|a| curve(Vec3::from(*a), 2. - power).normalize().to_array())
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    f.add(mesh, CLERK + p, dimensions * 0.5, q, tint);
}

fn spoke(i: u8) -> Vec3 {
    Quat::from_rotation_y(TAU * i as f32 / 5.) * Vec3::Z * 0.344
}

fn base() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    let p = CLERK;
    for i in 0..5 {
        let v = spoke(i);
        let a = p + Vec3::Y * 0.152;
        let mid = p + 0.472 * v + Vec3::Y * 0.137;
        let stem = p + v + Vec3::Y * 0.103;
        f.rod(a, mid, 0.031, NYLON);
        f.rod(mid, stem, 0.024, NYLON);
        f.rod(mid + Vec3::Y * 0.021, stem + Vec3::Y * 0.014, 0.009, TRIM);
        f.rod(a + Vec3::Y * 0.025, mid + Vec3::Y * 0.021, 0.011, TRIM);
        f.rod(stem - Vec3::Y * 0.023, stem + Vec3::Y * 0.016, 0.024, STEEL);
    }
    for (y, h, r, c) in [
        (0.089, 0.106, 0.057, NYLON),
        (0.178, 0.106, 0.041, STEEL),
        (0.218, 0.111, 0.031, RUBBER),
        (0.271, 0.109, 0.024, TRIM),
        (0.279, 0.012, 0.043, PIPING),
        (0.335, 0.018, 0.043, STEEL),
    ] {
        f.rod(p + Vec3::Y * y, p + Vec3::Y * (y + h), r, c);
    }
    for i in 0..6 {
        let y = 0.183 + i as f32 * 0.015;
        f.rod(
            p + Vec3::Y * y,
            p + Vec3::Y * (y + 0.013),
            0.044 - 0.002 * i as f32,
            INK,
        );
    }
    b
}

fn caster(i: u8, wheel: bool) -> Block {
    let p = CLERK + spoke(i) + Vec3::Y * R;
    let mut b = Block::default();
    let f = &mut b.fixtures;
    if !wheel {
        let axle = p - Vec3::Z * 0.017;
        f.rod(p + Vec3::Y * 0.046, axle, 0.011, STEEL);
        f.rod(axle - Vec3::X * 0.033, axle + Vec3::X * 0.033, 0.009, TIN);
        f.rod(p + Vec3::Y * 0.026, p + Vec3::Y * 0.055, 0.014, NYLON);
    } else {
        for s in SIDES {
            let pin = |x| p + Vec3::X * s * x;
            for (x, w, r, c) in [
                (0.009, 0.023, R, RUBBER),
                (0.031, 0.002, 0.032, STEEL),
                (0.032, 0.002, 0.026, INK),
                (0.033, 0.004, 0.009, TIN),
            ] {
                f.add(
                    Cylinder::new(r, w).mesh().resolution(18).build(),
                    pin(x + 0.5 * w),
                    Vec3::ONE,
                    Quat::from_rotation_z(FRAC_PI_2),
                    c,
                );
            }
            for j in 0..5 {
                let spoke = Quat::from_rotation_x(TAU * j as f32 / 5.) * Vec3::Z;
                f.rod(
                    pin(0.034) + spoke * 0.01,
                    pin(0.034) + spoke * 0.023,
                    0.0028,
                    0x768385,
                );
            }
        }
    }
    b
}

fn back(b: &mut Block) {
    let f = &mut b.fixtures;
    let profile = |u: f32, v: f32| {
        let w = 0.205 + 0.061 * (PI * v * 0.894).sin() - 0.019 * (v * TAU).sin();
        CLERK
            + vec3(
                u * w,
                0.536 + v * 0.616 + 0.018 * (1. - u * u),
                -0.251 - 0.094 * v + 0.036 * u * u + 0.035 * (v * TAU).sin(),
            )
    };
    // The lumbar frame and mesh bands follow the same curved surface.
    for s in SIDES {
        for j in 0..17 {
            let v = j as f32 / 17.;
            let a = profile(s, v);
            let z = profile(s, v + 1. / 17.);
            f.rod(a, z, 0.022, NYLON);
            f.rod(
                a + Vec3::X * 0.022 * s,
                z + Vec3::X * 0.022 * s,
                0.003,
                PIPING,
            );
        }
    }
    for j in 0..32 {
        let v = j as f32 / 31.;
        let w = if j == 0 || j == 31 { 0.024 } else { 0.0086 };
        for i in -3..3 {
            let u = i as f32 / 3.;
            plank(
                f,
                profile(u, v),
                profile(u + 1. / 3., v),
                w,
                w * 2.,
                if j % 5 == 0 { 0x223c42 } else { CLOTH },
            );
        }
    }
    for j in -7..=7 {
        for k in 0..8 {
            let u = j as f32 / 8.;
            let a = profile(u, k as f32 / 8.);
            let z = profile(u, (k + 1) as f32 / 8.);
            f.rod(a, z, 0.0026, 0x406569);
        }
    }
    for s in SIDES {
        let hub = CLERK + vec3(s * 0.028, 0.637, -0.315);
        let e = profile(s, 0.62) - Vec3::Z * 0.022;
        f.rod(hub, e, 0.017, STEEL);
        f.rod(e, e - Vec3::Z * 0.02, 0.022, TIN);
        f.rod(e - Vec3::Z * 0.02, e - Vec3::Z * 0.025, 0.009, INK);
        let p = CLERK + vec3(0.089 * s, 1.109, -0.345);
        f.rod(p, p + vec3(0., 0.131, -0.016), 0.008, TIN);
    }
    pad(
        f,
        vec3(0., 1.231, -0.36),
        vec3(0.347, 0.123, 0.081),
        Quat::from_rotation_x(0.096),
        0.56,
        NYLON,
    );
    pad(
        f,
        vec3(0., 1.226, -0.326),
        vec3(0.332, 0.112, 0.063),
        Quat::from_rotation_x(0.096),
        0.63,
        CLOTH,
    );
    pad(
        f,
        vec3(0., 0.717, -0.217),
        vec3(0.391, 0.146, 0.073),
        Quat::IDENTITY,
        0.79,
        NYLON,
    );
    f.rod(
        CLERK + vec3(0., 0.369, -0.13),
        CLERK + vec3(0., 0.392, -0.321),
        0.035,
        INK,
    );
    f.rod(
        CLERK + vec3(0., 0.392, -0.321),
        CLERK + vec3(0., 0.691, -0.314),
        0.034,
        NYLON,
    );
    decal(
        b,
        "DW",
        CLERK + vec3(0., 1.232, -0.405),
        vec2(0.082, 0.042),
        Quat::from_rotation_y(PI),
        IVORY,
    );
}

fn swivel() -> Block {
    let mut b = Block::default();
    let f = &mut b.fixtures;
    pad(
        f,
        vec3(0., 0.375, 0.),
        vec3(0.231, 0.066, 0.216),
        Quat::IDENTITY,
        0.51,
        STEEL,
    );
    pad(
        f,
        vec3(0., 0.415, 0.),
        vec3(0.547, 0.059, 0.537),
        Quat::IDENTITY,
        0.46,
        NYLON,
    );
    pad(
        f,
        vec3(0., 0.449, 0.),
        vec3(0.553, 0.055, 0.541),
        Quat::IDENTITY,
        0.43,
        PIPING,
    );
    pad(
        f,
        vec3(0., 0.465, 0.),
        vec3(0.551, 0.084, 0.541),
        Quat::IDENTITY,
        0.44,
        CLOTH,
    );
    for s in SIDES {
        let low = CLERK + vec3(0.298 * s, 0.397, 0.);
        f.rod(CLERK + vec3(0.171 * s, 0.414, 0.), low, 0.018, STEEL);
        f.rod(low, low + Vec3::Y * 0.151, 0.024, NYLON);
        f.rod(low + Vec3::Y * 0.128, low + Vec3::Y * 0.294, 0.014, TIN);
        f.rod(low + Vec3::Y * 0.222, low + Vec3::Y * 0.299, 0.021, STEEL);
        pad(
            f,
            vec3(0.298 * s, 0.714, 0.),
            vec3(0.084, 0.044, 0.337),
            Quat::IDENTITY,
            0.51,
            NYLON,
        );
        f.rod(
            low + Vec3::Y * 0.098,
            low + vec3(0.032 * s, 0.098, 0.),
            0.012,
            GOLD,
        );
    }
    let knob = CLERK + vec3(0.244, 0.336, 0.163);
    f.rod(CLERK + vec3(0., 0.356, 0.), knob, 0.009, TIN);
    f.rod(knob, knob + Vec3::Z * 0.088, 0.017, NYLON);
    back(&mut b);
    b
}

pub(super) fn add(out: &mut Vec<(Part, Block)>) {
    out.extend([(Part::Chair, swivel()), (Part::Star, base())]);
    for i in 0..5 {
        for wheel in [true, false] {
            out.push((Part::Caster(i, wheel), caster(i, wheel)));
        }
    }
}

pub(super) fn rolling(piece: Part, t: f32, deck: Vec3) -> Transform {
    let scoot = ramp(t, 20.217, 21.126);
    let push = runout(t, HIT + 0.339, 0.504);
    let path = 1. - (-0.403 * push).exp();
    let travel = 8.162 * path;
    let z = travel - 0.569 * scoot;
    // The fallen window panel makes a ramp from the deck to the apron.
    let front = ((z - 1.238) / 2.533).clamp(0., 1.);
    let hop = 0.046 * (PI * ramp(z, 3.711, 4.314)).sin();
    let shift = vec3(
        0.086 * scoot - 0.143 * ramp(travel, 0., 1.068) + 4.643 * path * path,
        0.,
        z,
    );
    let elevation = (CLERK.y + deck.y) * (1. - front) + hop;
    let p = (CLERK + deck + shift).with_y(elevation);
    let move_base = Transform::from_translation(p - CLERK);
    match piece {
        Part::Chair => {
            let spin = -0.643 * scoot - 2.34 * path - 2.17 * path.powi(4);
            let jolt = 0.057 * (PI * ramp(travel, 0., 1.398)).sin() + hop;
            move_base
                * around(
                    CLERK + Vec3::Y * 0.333,
                    Quat::from_euler(EulerRot::YXZ, spin, jolt, 0.032 * jolt),
                )
        }
        Part::Star => move_base,
        Part::Caster(i, wheel) => {
            let bearing = CLERK + spoke(i) + Vec3::Y * R;
            let heading = (9.286 * path / 8.162).atan() - 0.225 * (1. - ramp(travel, 0., 0.481));
            let pivot = move_base * around(bearing, Quat::from_rotation_y(heading));
            if !wheel {
                return pivot;
            }
            // Integrate length along the parabolic track.
            let u = path * 9.286 / 8.162;
            let distance =
                0.5 * 8.162 * 8.162 / 9.286 * (u * (1. + u * u).sqrt() + u.asinh()) - 0.569 * scoot;
            pivot
                * Transform::from_xyz(0., 0., -0.017)
                * around(bearing, Quat::from_rotation_x(distance / R))
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
#[test]
fn wheels_support_the_hub_and_follow_the_spindles() {
    for n in 600..900 {
        let t = n as f32 / 30.;
        let hub = Part::Star.local(t).transform_point(CLERK);
        assert!(hub.y >= -0.0001);
        for i in 0..5 {
            let axle = CLERK + spoke(i) + Vec3::Y * R;
            let wheel = Part::Caster(i, true).local(t).transform_point(axle);
            let pin = Part::Caster(i, false)
                .local(t)
                .transform_point(axle - Vec3::Z * 0.017);
            assert!(pin.distance(wheel) < 0.001);
            assert!((wheel.y - hub.y - R).abs() < 0.001);
        }
    }
}
