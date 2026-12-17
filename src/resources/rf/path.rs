//! Outdoor paths across the station's amenity roofs. See spec/RF.md for
//! the limits of this two-edge approximation to ITU-R P.526.
use super::WAVELENGTH_M;
use crate::helpers::amenity::ROOF_HEIGHT_M;
use bevy::prelude::*;

// Clip the horizontal segment to the footprint. Indoor sources already
// include their own enclosure in their assumed 1 m emission level.
fn crossing(a: Vec2, b: Vec2, roof: Rect) -> Option<(f32, f32)> {
    let (mut enter, mut exit) = (0_f32, 1_f32);
    for i in 0..2 {
        let delta = b[i] - a[i];
        if delta.abs() < 1e-5 {
            if a[i] <= roof.min[i] || a[i] >= roof.max[i] {
                return None;
            }
            continue;
        }
        let lo = (roof.min[i] - a[i]) / delta;
        let hi = (roof.max[i] - a[i]) / delta;
        enter = enter.max(lo.min(hi));
        exit = exit.min(lo.max(hi));
    }
    (enter > 0. && enter < exit && exit < 1.).then_some((enter, exit))
}

// Signed clearance above the direct ray, in Fresnel units (eq. 26).
// Keep the same 1 m near-field limit as the free-space calculation.
fn clearance(start: f32, end: f32, t: f32, distance: f32) -> f32 {
    let h = ROOF_HEIGHT_M - (start + (end - start) * t);
    let a = (distance * t).max(1.);
    let b = (distance * (1. - t)).max(1.);
    h * ((2. / WAVELENGTH_M) * (a.recip() + b.recip())).sqrt()
}

fn edge_loss(v: f32) -> f32 {
    if v <= -0.78 {
        return 0.;
    }
    let x = v - 0.1;
    6.9 + 20. * ((1. + x * x).sqrt() + x).log10()
}

pub(super) fn loss_db(a: Vec3, b: Vec3, roofs: &[Rect]) -> f32 {
    // Evaluate the dominant edge against the direct ray, then the second
    // edge against the subpath to the dominant one. Use the strongest
    // obstruction across buildings to avoid adding overlapping shadows.
    let mut worst = 0_f32;
    for &roof in roofs {
        let Some((near, far)) = crossing(a.xz(), b.xz(), roof) else {
            continue;
        };
        let distance = a.xz().distance(b.xz());
        let first = clearance(a.y, b.y, near, distance);
        let last = clearance(a.y, b.y, far, distance);
        let secondary = if first > last {
            clearance(
                b.y,
                ROOF_HEIGHT_M,
                (1. - far) / (1. - near),
                distance * (1. - near),
            )
        } else {
            clearance(a.y, ROOF_HEIGHT_M, near / far, distance * far)
        };
        worst = worst.max(edge_loss(first.max(last)) + edge_loss(secondary));
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffraction_respects_clearance_reciprocity_and_roof_geometry() {
        assert_eq!(edge_loss(-1.), 0.);
        assert!((edge_loss(0.) - 6.033).abs() < 0.01);
        assert!((edge_loss(1.) - 13.926).abs() < 0.01);
        let a = vec3(-20., 5., 0.);
        let b = vec3(20., 1.3, 0.);
        let roof = Rect::new(-5., -4., 5., 4.);
        let loss = loss_db(a, b, &[roof]);
        assert!((loss - 21.295).abs() < 0.01);
        assert!((loss - loss_db(b, a, &[roof])).abs() < 0.001);
        assert_eq!(loss_db(a, b, &[roof, roof]), loss);
        assert_eq!(loss_db(a + Vec3::Z * 5., b + Vec3::Z * 5., &[roof]), 0.);
        assert_eq!(loss_db(a + Vec3::Y * 6., b + Vec3::Y * 6., &[roof]), 0.);
        assert_eq!(loss_db(Vec3::ZERO, b, &[roof]), 0.);
    }
}
