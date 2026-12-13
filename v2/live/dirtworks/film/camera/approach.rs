//! A continuous aerial pass from the stockpiles to the presenter.
//! The camera rig carries on with its slow pull-back after the drone
//! settles. Path offsets are relative to that moving rig.
use super::*;

const STEP: f32 = 0.477;
const TRACK: [(Vec3, Vec3); 12] = [
    // World displacement in m. Gimbal pan, depression and extra vertical FOV in rad.
    (vec3(-36.3, 43.8, 86.17), vec3(0.15, 0.252, 0.312)),
    (vec3(-36.825, 42.64, 84.83), vec3(0.141, 0.256, 0.312)),
    (vec3(-37.96, 40.65, 80.73), vec3(0.134, 0.267, 0.311)),
    (vec3(-30.5, 33.91, 65.1), vec3(0.197, 0.299, 0.251)),
    (vec3(-19.7, 23.06, 45.32), vec3(0.244, 0.339, 0.187)),
    (vec3(-9.31, 13.86, 26.84), vec3(0.21, 0.353, 0.13)),
    (vec3(-2.96, 5.98, 12.21), vec3(0.116, 0.295, 0.078)),
    (vec3(-0.36, 1.43, 3.69), vec3(0.049, 0.141, 0.038)),
    (vec3(0.01, 0.136, 0.50), vec3(0.006, 0.018, 0.005)),
    (Vec3::ZERO, Vec3::ZERO),
    (Vec3::ZERO, Vec3::ZERO),
    (Vec3::ZERO, Vec3::ZERO),
];

// Uniform cubic B-spline. Position, speed and acceleration agree on
// both sides of each knot. Three coincident marks bring it to rest.
fn sample(t: f32) -> (Vec3, Vec3) {
    let s = t.max(0.) / STEP;
    let i = s as usize;
    if i >= TRACK.len() - 3 {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    let u = s.fract();
    let v = 1. - u;
    let weights = [
        v.powi(3),
        4. - 6. * u * u + 3. * u.powi(3),
        4. - 6. * v * v + 3. * v.powi(3),
        u.powi(3),
    ];
    let mut travel = Vec3::ZERO;
    let mut angles = Vec3::ZERO;
    for (j, weight) in weights.into_iter().enumerate() {
        let (offset, gimbal) = TRACK[i + j];
        travel += offset * (weight / 6.);
        angles += gimbal * (weight / 6.);
    }
    (travel, angles)
}

pub(super) fn shot(t: f32, eye: Vec3, aim: Vec3, face: Vec3, aperture: f32) -> Lens {
    let (travel, angles) = sample(t);
    if travel == Vec3::ZERO {
        return Lens::new(eye, aim, face, aperture);
    }
    let axis = (aim - eye).normalize();
    let yaw = axis.x.atan2(-axis.z) + angles.x;
    let down = (-axis.y).asin() + angles.y;
    let forward = Quat::from_euler(EulerRot::YXZ, -yaw, -down, 0.) * Vec3::NEG_Z;
    let origin = eye + travel;
    let focus = face.lerp(vec3(-5.8, 2., -11.), 1. - ramp(t, 0.98, 2.978));
    Lens::new(
        origin,
        origin + forward,
        focus,
        aperture + 4.2 * (1. - ramp(t, 1.46, 3.21)),
    )
}

pub(super) fn zoom(t: f32) -> f32 {
    sample(t).1.z
}
