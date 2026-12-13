//! One haul rope. Hangers trace the span and both half-turns, including
//! the change of direction. The cabin stays vertical on steep sections.
use super::*;
const STATIONS: usize = 6;
const R: f32 = 2.34;
const START: f32 = 49.;
const LENGTH: f32 = 156.;
const LEFT: f32 = 11.7;
pub(super) const CHAIRS: usize = 24;

pub(in crate::live::terrain::frostpeak) fn lift_x(_t: f32) -> f32 {
    LEFT
}

fn tower(i: usize) -> Vec3 {
    let t = i as f32 / (STATIONS - 1) as f32;
    let z = -START - LENGTH * t;
    let y = mountain::ground(LEFT, z);
    vec3(
        LEFT,
        y + if i == 0 || i + 1 == STATIONS {
            3.54
        } else {
            8.7
        },
        z,
    )
}

fn span(i: usize, t: f32) -> Vec3 {
    let mut p = tower(i).lerp(tower(i + 1), t);
    p.y -= 3.85 * t * (1. - t);
    p
}

fn cable(u: f32) -> Vec3 {
    let a = (u * (STATIONS - 1) as f32).clamp(0., (STATIONS - 1) as f32);
    let i = (a as usize).min(STATIONS - 2);
    span(i, a - i as f32)
}

const SPAN: f32 = LENGTH + PI * R;

fn along(i: usize, time: f32) -> f32 {
    (i as f32 * SPAN * 2. / CHAIRS as f32 + time * 4.64).rem_euclid(SPAN * 2.)
}

pub(super) fn ascending(i: usize, time: f32) -> bool {
    along(i, time) < LENGTH
}

// Both the chairlift and the village shuttle follow a continuous loop.
// Wrap the hanger around each bullwheel while the carriage faces forward.
pub(super) fn haul(d: f32, length: f32, radius: f32) -> (f32, Quat) {
    let end = length + PI * radius;
    let up = d < end;
    let k = if up { d } else { d - end };
    let u = k.min(length);
    let yaw = if up { 0. } else { PI } - ((k - length) / radius).max(0.);
    (if up { u } else { length - u }, Quat::from_rotation_y(yaw))
}

pub(super) fn chair(i: usize, time: f32) -> Transform {
    let d = along(i, time);
    let (u, rotation) = haul(d, LENGTH, R);
    let p = cable(u / LENGTH) + rotation * Vec3::NEG_X * R;
    Transform::from_translation(p)
        .with_rotation(rotation * Quat::from_rotation_x(0.019 * (d * 0.6).sin()))
}

pub(super) fn seat() -> Batch {
    let mut b = Batch::default();
    b.block([0., -2.61, 0.], [2.31, 0.176, 0.48], DARK);
    b.block([0., -2.23, 0.24], [2.28, 0.62, 0.133], CORAL);
    b.block([0., -2.13, 0.311], [2.23, 0.115, 0.016], IVORY);
    b.block([0., 0., 0.], [0.24, 0.097, 0.51], STEEL);
    b.rod(vec3(0., 0., 0.), vec3(0., -0.826, 0.25), 0.058, DARK);
    for s in [-1., 1.] {
        let edge = vec3(s * 1.143, -1.23, 0.25);
        b.rod(vec3(0., -0.826, 0.25), edge, 0.046, DARK);
        b.rod(edge, vec3(s * 1.143, -2.64, 0.25), 0.047, STEEL);
        b.rod(
            vec3(s * 1.143, -2.11, 0.25),
            vec3(s * 1.143, -2.23, -0.41),
            0.042,
            STEEL,
        );
    }
    b.rod(
        vec3(-1.14, -2.23, -0.41),
        vec3(1.14, -2.23, -0.41),
        0.037,
        DARK,
    );
    b
}

pub(super) fn build(b: &mut Block) {
    for i in 0..STATIONS {
        let p = tower(i);
        let ground = mountain::ground(p.x, p.z);
        let x = p.x;
        let z = p.z;
        b.stone
            .post(x, z, ground - 2., ground + 0.41, 0.592, 0x969ca3);
        b.fixtures
            .post(x, z, ground + 0.41, p.y - 0.42, 0.269, DARK);
        b.paint
            .post(x, z, ground + 0.37, ground + 1.98, 0.377, CORAL);
        b.paint
            .post(x, z, ground + 1.42, ground + 1.61, 0.38, IVORY);
        let terminal = i == 0 || i == STATIONS - 1;
        if terminal {
            b.fixtures
                .post(x, z, p.y - 0.51, p.y - 0.069, R - 0.22, STEEL);
            b.fixtures.post(x, z, p.y - 0.072, p.y + 0.089, R, 0x949493);
            b.walls.post(x, z, p.y + 0.145, p.y + 1.39, R + 0.89, BLUE);
            b.windows
                .post(x, z, p.y + 0.52, p.y + 1.027, R + 0.9, 0x174164);
            b.paint.post(x, z, p.y + 0.31, p.y + 0.47, R + 0.91, CORAL);
            b.walls.post(x, z, p.y + 1.39, p.y + 1.72, R + 0.94, SNOW);
            if i == 0 {
                b.walls
                    .block([x, p.y + 0.84, z + 3.08], [3.18, 0.938, 0.54], BLUE);
                decal(
                    b,
                    "SOMMET",
                    p + vec3(0., 0.85, 3.359),
                    vec2(2.79, 0.426),
                    Quat::IDENTITY,
                    SNOW,
                );
            }
        } else {
            b.fixtures
                .block([x, p.y - 0.47, z], [5.54, 0.248, 0.376], STEEL);
            for s in [-1., 1.] {
                b.fixtures.rod(
                    p - Vec3::Y * 2.04,
                    p + vec3(2.128 * s, -0.47, 0.),
                    0.085,
                    DARK,
                );
                b.fixtures
                    .block([x + R * s, p.y - 0.35, z], [0.164, 0.143, 1.75], STEEL);
                for j in -2..=2 {
                    let c = p + vec3(R * s, -0.175, j as f32 * 0.357);
                    b.fixtures
                        .rod(c - Vec3::X * 0.098, c + Vec3::X * 0.098, 0.151, DARK);
                }
            }
        }
        if i + 1 == STATIONS {
            break;
        }
        for side in [-R, R] {
            let v = Vec3::X * side;
            for j in 0..9 {
                b.fixtures.rod(
                    span(i, j as f32 / 9.) + v,
                    span(i, (j + 1) as f32 / 9.) + v,
                    0.034,
                    DARK,
                );
            }
        }
    }
    for i in 0..14 {
        let t = 0.044 + i as f32 * 0.069;
        let z = -mountain::BASE - mountain::RUN * t;
        for side in [-1., 1.] {
            let x = mountain::center(t) + side * 10.7;
            let y = mountain::ground(x, z);
            let color = if i % 2 == 0 { CORAL } else { BLUE };
            for dx in [0., side * 1.15] {
                b.fixtures.post(x + dx, z, y - 0.42, y + 1.77, 0.034, color);
            }
            b.paint.block(
                [x + 0.577 * side, y + 1.224, z],
                [1.12, 0.629, 0.042],
                color,
            );
            b.paint
                .block([x + 0.577 * side, y + 1.037, z], [1.13, 0.089, 0.054], SNOW);
        }
    }
}

#[test]
fn chairs_turn_without_teleporting() {
    assert!(ascending(0, 1.) && !ascending(0, 40.));
    assert!(ascending(CHAIRS / 2, 40.) && !ascending(CHAIRS / 2, 1.));
    for i in 0..CHAIRS {
        for n in 0..85 {
            let t = n as f32 / 24.;
            let a = chair(i, t);
            let b = chair(i, t + 1. / 24.);
            assert!(a.translation.distance(b.translation) < 0.32);
            assert!(a.rotation.dot(b.rotation).abs() > 0.992);
        }
    }
}
