//! The loop wraps around its own forest. A turnout links the running trail
//! to the entry on the west and a short spur collects the eastbound exit.
use super::*;

const CX: f32 = 72.;
const CZ: f32 = -31.;
const RX: f32 = 22.;
const RZ: f32 = 35.;
pub(super) const PERIOD: f32 = 12.;
const LAUNCH: f32 = 0.051;
const AIRTIME: f32 = 0.83;
const HEIGHT: f32 = 1.51;

pub(super) fn clearance(x: f32, z: f32) -> f32 {
    let ellipse = ((vec2((x - CX) / RX, (z - CZ) / RZ).length() - 1.).abs()) * RX;
    let access = (z + 31.)
        .abs()
        .max(x.abs() - 51.)
        .min((x + 52.).abs().max((z + 18.5).abs() - 13.));
    ellipse
        .min(access)
        .min((z + 6.).abs().max((x + 48.).abs() - 4.))
}

fn center(t: f32) -> Vec2 {
    let (s, c) = (t * TAU).sin_cos();
    vec2(CX - RX * c, CZ + RZ * s)
}

fn cross(t: f32) -> Vec2 {
    let (s, c) = (t * TAU).sin_cos();
    vec2(-RZ * c, RX * s).normalize()
}

const SECTIONS: usize = 440;
const GRAVITY_HALF: f32 = 4.905;

fn in_flight(dt: f32) -> f32 {
    HEIGHT + GRAVITY_HALF * dt * (AIRTIME - dt)
}

fn rise(t: f32) -> f32 {
    let d = (t - LAUNCH).rem_euclid(1.) * PERIOD;
    // The takeoff and landing must meet the airborne arc with matching
    // slopes. A flat lip made the skis tunnel through on the way down.
    let transition = 2. * HEIGHT / (GRAVITY_HALF * AIRTIME);
    let table = if d < AIRTIME {
        let u = d / AIRTIME;
        let gap = 2.12 * (4. * u * (1. - u)).powi(2);
        in_flight(d) - gap
    } else {
        let away = (d - AIRTIME).min(PERIOD - d);
        HEIGHT * (1. - away / transition).max(0.).powi(2)
    };
    let wave = 0.45 * (1. - (t * TAU * 5.).cos()) * ramp(0.31, 0.47, t) * ramp(0.89, 0.71, t);
    table + wave
}

fn height(t: f32, side: f32) -> f32 {
    let bend = (t * TAU).sin().abs().powi(4);
    rise(t) + (side + 3.2).max(0.) * 0.175 * bend
}

fn coord(t: f32, side: f32, h: f32) -> Vec3 {
    let p = center(t) + cross(t) * side;
    vec3(p.x, h, p.y)
}

fn point(t: f32, side: f32) -> Vec3 {
    coord(t, side, 0.036 + height(t, side))
}

/// Footprint height on the rendered strip. Project to the nearest
/// cross-section, retaining the same longitudinal sampling as the mesh.
fn surface(t: f32, spot: Vec3) -> f32 {
    let mut step = t;
    for _ in 0..2 {
        let (s, c) = (step * TAU).sin_cos();
        let tang = vec2(RX * s, RZ * c);
        step += tang.dot(spot.xz() - center(step)) / (TAU * tang.length_squared());
    }
    let lane = (spot.xz() - center(step)).dot(cross(step));
    let a = (step * SECTIONS as f32).floor();
    let h = |i: f32| height((i / SECTIONS as f32).rem_euclid(1.), lane);
    0.036 + h(a).lerp(h(a + 1.), step * SECTIONS as f32 - a)
}

fn seat(t: f32, side: f32) -> Vec3 {
    let mut p = point(t.rem_euclid(1.), side);
    let dt = (t.rem_euclid(1.) - LAUNCH) * PERIOD;
    if (0.0..AIRTIME).contains(&dt) {
        // Ballistic passage between lips at equal elevation.
        p.y += in_flight(dt) - rise(t);
    }
    p
}

/// Bar angle is set by local curvature. Integrate the length of the
/// offset ellipse so tread pitch stays constant around the two ends.
pub(super) fn steering(u: f32, lane: f32) -> (f32, f32, f32) {
    let a = u.rem_euclid(1.) * TAU;
    let speed = |theta: f32| {
        let (s, c) = theta.sin_cos();
        (RX * s).hypot(RZ * c)
    };
    let radius = speed(a).powi(3) / (RX * RZ) + lane;
    let step = TAU / 64.;
    let rate = |angle| {
        let v = speed(angle);
        v + lane * RX * RZ / (v * v)
    };
    let length = |end: f32| {
        let count = (end / step).floor() as usize;
        let mut sum = 0.;
        for i in 0..count {
            sum += rate((i as f32 + 0.5) * step) * step;
        }
        let start = count as f32 * step;
        sum + rate((start + end) * 0.5) * (end - start)
    };
    let dt = (u.rem_euclid(1.) - LAUNCH) * PERIOD;
    let turn = (1.56 / radius).atan() * (1. - 0.62 * ramp(0., 0.25, dt) * ramp(AIRTIME, 0.55, dt));
    let lift = 0.103 * ramp(-0.42, -0.04, dt) * ramp(AIRTIME, 0.47, dt)
        + 0.038
            * ramp(AIRTIME + 0.034, AIRTIME + 0.231, dt)
            * ramp(AIRTIME + 0.63, AIRTIME + 0.242, dt);
    (turn, u.floor() * length(TAU) + length(a), lift)
}

/// Powder samples reach back over the past second. Use the continuous
/// centreline for these, reserving the footprint solve for the live sled.
pub(super) fn line(t: f32, side: f32) -> (Transform, f32) {
    let u = t.rem_euclid(1.);
    let spot = seat(u, side);
    let tangent = seat(u + 0.004, side) - seat(u - 0.004, side);
    let tilt = (u * TAU).sin().abs().powi(4) * 0.166;
    let airborne = (u - LAUNCH) * PERIOD;
    let launch = (0.0..AIRTIME).contains(&airborne);
    let mut pose = Transform::from_translation(spot).looking_to(tangent, Vec3::Y);
    pose.rotate_local_z(tilt);
    (pose, if launch { 0. } else { 1. + tilt * 3. })
}

pub(super) fn ride(t: f32, side: f32) -> (Transform, f32) {
    let u = t.rem_euclid(1.);
    let (mut pose, force) = line(t, side);
    // The contact patches straddle a crest before the chassis centre
    // reaches it. Allow suspension travel at both ski runners and the belt.
    let mut support = 0_f32;
    for (x, z) in [
        (0.507, -1.17),
        (0.507, -0.62),
        (0.209, 1.207),
        (0.19, 0.215),
    ] {
        for dx in [x, -x] {
            let p = pose.transform_point(vec3(dx, 0., z));
            support = support.max(surface(u, p) - p.y);
        }
    }
    pose.translation.y += support;
    (pose, force)
}

pub(super) fn build(b: &mut Block, snow: &mut Surface) {
    let shades = [
        0x96afc5, 0xffffff, 0xd9e8ef, 0xafc6da, 0xb9d1e2, 0xeff7fb, 0xb6ccdb, 0xb6cede, 0xcbd9e4,
        0xf7fcff, 0x8ca7be,
    ];
    let widths = [
        -5.1, -3.85, -3.41, -1.79, -1.50, -0.17, 1.11, 1.48, 2.228, 3.66, 5.5,
    ];
    let edge = |t: f32, j: usize| {
        let mut p = point(t, widths[j]);
        let bank = if j == 9 { 1.04 } else { 0.59 };
        if j == 0 || j == 10 {
            p.y = -0.06;
        }
        if j == 1 || j == 9 {
            p.y += bank * ramp(0.121, 0.184, t.min(1. - t)) * (1. + 0.122 * (t * 331.).sin());
        }
        p
    };
    for i in 0..SECTIONS {
        let a = i as f32 / SECTIONS as f32;
        let z = (i + 1) as f32 / SECTIONS as f32;
        for j in 0..widths.len() - 1 {
            let c = linear(shades[j]);
            let d = linear(shades[j + 1]);
            snow.quad(
                [edge(a, j), edge(a, j + 1), edge(z, j + 1), edge(z, j)],
                [c, d, d, c],
            );
        }
        // Leave the flight and runout clear on the outer lip.
        if i % 12 == 0 && (60..=416).contains(&i) {
            let p = edge(a, 9);
            let c = if i % 24 == 0 { CORAL } else { BLUE };
            b.fixtures
                .rod(p - Vec3::Y * 0.2, p + Vec3::Y * 1.65, 0.032, c);
            b.paint
                .rod(p + Vec3::Y * 1.29, p + Vec3::Y * 1.48, 0.035, IVORY);
            if i % 36 == 0 {
                let q = point(a + 0.004, 3.75);
                beam(
                    &mut b.paint,
                    p + Vec3::Y * 1.12,
                    q.with_y(p.y + 1.12),
                    0.046,
                    0.88,
                    c,
                );
            }
        }
    }
    for (x, z, u, v, w) in [
        (-48., -31., 48., -31., 5.3),
        (-52., -30., -52., -6., 5.7),
        (-52., -6., -43., -6., 4.6),
        (42., -22., 51., -22., 4.3),
    ] {
        let a = vec3(x, -0.04, z);
        let e = vec3(u, -0.04, v);
        let offset = Vec3::Y.cross((e - a).normalize());
        beam(&mut b.walls, a, e, w, 0.08, 0xc7dbe9);
        for dx in [-0.52, 0., 0.52] {
            let vec = offset * dx + Vec3::Y * 0.034;
            beam(
                &mut b.walls,
                a + vec,
                e + vec,
                if dx == 0. { 0.387 } else { 0.095 },
                0.014,
                0xb4c9df,
            );
        }
    }
    for x in [-39., -19., 1., 21., 41.] {
        for z in [-34., -28.] {
            if x == 1.0 {
                continue;
            }
            bank(snow, vec3(x - 7., 0., z), vec3(x + 7., 0., z), 0.96, 0.4);
        }
    }
}

#[test]
fn track_loops_and_the_sled_leaves_the_snow() {
    let start = ride(0., 0.).0;
    assert!(start.translation.distance(ride(1., 0.).0.translation) < 0.0001);
    let mut airborne = false;
    for i in 0..720 {
        let t = i as f32 / 720.;
        let (pose, grip) = ride(t, 0.);
        assert!(
            pose.translation
                .distance(ride(t + 1. / 720., 0.).0.translation)
                < 0.39
        );
        if grip == 0. && pose.translation.y > point(t, 0.).y + 0.7 {
            airborne = true;
        }
    }
    assert!(airborne);
}

#[test]
fn skis_and_cleats_clear_the_landing_in_both_lanes() {
    for lane in [1.14, -1.14, 0.62, -0.78] {
        let mut last = steering(-1. / 1440., lane).1;
        for i in 0..1440 {
            let t = i as f32 / 1440.;
            let (pose, grip) = ride(t, lane);
            let (angle, distance, lift) = steering(t, lane);
            assert!((0.071..0.177).contains(&(distance - last)));
            last = distance;
            assert!(angle.abs() < 0.14 && (0.0..=0.11).contains(&lift));
            let mut closest = 100_f32;
            for sign in [-1., 1.] {
                for j in 0..7 {
                    let u = j as f32 / 6.;
                    for (x, z) in [(0.507, -1.17 + 0.55 * u), (0.19, 0.216 + 0.992 * u)] {
                        let p = pose.transform_point(vec3(x * sign, 0., z));
                        closest = closest.min(p.y - surface(t, p));
                    }
                }
            }
            assert!(closest >= -0.017, "sink {closest} m at {t} on lane {lane}");
            assert!(
                grip == 0. || closest < 0.022,
                "floats {closest} m at {t} in lane {lane}"
            );
        }
    }
}
