//! Outdoor paths across buildings, cabinets and parked vehicles. See
//! spec/RF.md for the limits of this approximation to ITU-R P.526.
use super::WAVELENGTH_M;
use crate::{driver::VehicleType, grid::geometry::SiteProjection};
use bevy::prelude::*;
use std::f32::consts::PI;

/// Reflections still reach a receiver behind a truck. Measured losses
/// there rarely pass 20 dB.
const MAX_LOSS_DB: f32 = 20.;

/// A flat-topped box standing on the lot, in metres.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Obstacle {
    pub min: Vec2,
    pub max: Vec2,
    pub height: f32,
}

impl Obstacle {
    pub fn centered(at: Vec2, size: Vec2, height: f32) -> Self {
        Self {
            min: at - size / 2.,
            max: at + size / 2.,
            height,
        }
    }

    /// A vehicle fills the cell around `at` and trails back from it.
    /// Scooters, sleds and boats sit below the radios.
    pub fn parked(kind: VehicleType, at: Vec2, ahead: Vec2) -> Option<Self> {
        use VehicleType::*;
        let (length, width, height) = match kind {
            Scooter | Motorcycle | Snowmobile | Speedboat => return None,
            Compact | Sedan | Crossover => (4., 1.9, 1.5),
            Suv | Pickup => (4., 2., 1.8),
            Tractor => (4., 2.2, 2.6),
            CamperVan => (6., 2.2, 2.6),
            Bus | Firetruck => (7.7, 2.6, 3.2),
            Semi => (9.3, 2.6, 4.),
            HaulTruck | WheelLoader | Excavator | Bulldozer => (9., 3.5, 3.5),
        };
        let nose = at + ahead * SiteProjection::TILE_METERS / 2.;
        let tail = nose - ahead * length;
        let side = ahead.perp() * width / 2.;
        let Rect { min, max } = Rect::from_corners(nose + side, tail - side);
        Some(Self { min, max, height })
    }
}

// Clip the horizontal segment to the footprint. Indoor sources already
// include their own enclosure in their assumed 1 m emission level.
fn crossing(a: Vec2, b: Vec2, box_: &Obstacle) -> Option<(f32, f32)> {
    let (mut enter, mut exit) = (0_f32, 1_f32);
    for i in 0..2 {
        let delta = b[i] - a[i];
        if delta.abs() < 1e-5 {
            if a[i] <= box_.min[i] || a[i] >= box_.max[i] {
                return None;
            }
            continue;
        }
        let lo = (box_.min[i] - a[i]) / delta;
        let hi = (box_.max[i] - a[i]) / delta;
        enter = enter.max(lo.min(hi));
        exit = exit.min(lo.max(hi));
    }
    (enter > 0. && enter < exit && exit < 1.).then_some((enter, exit))
}

// Signed clearance above the ray between two heights, in Fresnel units
// (eq. 26). Keep the same 1 m near-field limit as the free-space calculation.
fn clearance(top: f32, [start, end]: [f32; 2], t: f32, distance: f32) -> f32 {
    let h = top - (start + (end - start) * t);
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

pub(super) fn loss_db(a: Vec3, b: Vec3, obstacles: &[Obstacle]) -> f32 {
    // Evaluate the dominant edge against the direct ray. A second edge only
    // counts if it also rises above that ray. Use the strongest obstruction
    // to avoid adding overlapping shadows.
    let distance = a.xz().distance(b.xz());
    let mut worst = 0_f32;
    for o in obstacles {
        let Some((near, far)) = crossing(a.xz(), b.xz(), o) else {
            continue;
        };
        let top = o.height;
        let first = clearance(top, [a.y, b.y], near, distance);
        let last = clearance(top, [a.y, b.y], far, distance);
        let (p, q) = (first.max(last), first.min(last));
        let mut loss = edge_loss(p);
        if q > 0. {
            // See the second edge from the dominant one. Two edges close
            // together screen little more than one (eq. 41).
            let second = if first > last {
                let rest = 1. - near;
                clearance(top, [b.y, top], (1. - far) / rest, distance * rest)
            } else {
                clearance(top, [a.y, top], near / far, distance * far)
            };
            let angle = ((far - near) / (near * (1. - far))).sqrt().atan();
            let shared = (12. - 20. * (2. / (1. - angle / PI)).log10()) * (q / p).powf(2. * p);
            loss += edge_loss(second) - shared;
        }
        worst = worst.max(loss);
    }
    worst.min(MAX_LOSS_DB)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container(height: f32) -> Obstacle {
        Obstacle::centered(Vec2::ZERO, vec2(10., 8.), height)
    }

    #[test]
    fn diffraction_respects_clearance_reciprocity_and_geometry() {
        assert_eq!(edge_loss(-1.), 0.);
        assert!((edge_loss(0.) - 6.033).abs() < 0.01);
        assert!((edge_loss(1.) - 13.926).abs() < 0.01);
        let a = vec3(-20., 5., 0.);
        let b = vec3(20., 1.3, 0.);
        let o = container(2.9);
        let loss = loss_db(a, b, &[o]);
        assert!((loss - 8.436).abs() < 0.01, "{loss}");
        assert!((loss - loss_db(b, a, &[o])).abs() < 0.001);
        assert_eq!(loss_db(a, b, &[o, o]), loss);
        assert_eq!(loss_db(a + Vec3::Z * 5., b + Vec3::Z * 5., &[o]), 0.);
        assert_eq!(loss_db(a + Vec3::Y * 6., b + Vec3::Y * 6., &[o]), 0.);
        assert_eq!(loss_db(Vec3::ZERO, b, &[o]), 0.);
        // Taller boxes cost more, up to the cap.
        let taller = [2.9, 3.2, 3.5, 4.255, 9.].map(|h| loss_db(a, b, &[container(h)]));
        assert!(taller.is_sorted(), "{taller:?}");
        assert_eq!(taller[4], MAX_LOSS_DB);
    }

    // The exact integral over both edges gives 19.60 dB here. Adding the two
    // losses without their shared part would give 20.22 dB.
    #[test]
    fn close_edges_share_part_of_their_loss() {
        let container = Obstacle::centered(vec2(49., 0.), vec2(6., 4.), 2.9);
        let loss = loss_db(vec3(0., 5., 0.), vec3(60., 1.3, 0.), &[container]);
        assert!((loss - 19.796).abs() < 0.01, "{loss}");
    }

    // The other edge of these roofs lies below the direct ray. Counting it
    // too would give 7.7, 9.9 and 1.7 dB. The exact integral gives 5.9, 4.4
    // and −0.8 dB.
    #[test]
    fn a_roof_the_ray_clears_on_one_side_screens_with_one_edge() {
        for (near, far, reference) in [(43.05, 44.95, 5.32), (43.9, 44., 4.11), (35.05, 36.95, 0.)]
        {
            let car = Obstacle {
                min: vec2(near, -2.),
                max: vec2(far, 2.),
                height: 1.5,
            };
            let loss = loss_db(vec3(0., 5., 0.), vec3(48., 1.3, 0.), &[car]);
            assert!((loss - reference).abs() < 0.01, "{loss} vs {reference}");
        }
    }

    #[test]
    fn a_parked_vehicle_trails_back_from_its_leading_cell() {
        use VehicleType::*;
        let outline = |kind, ahead| {
            let o = Obstacle::parked(kind, vec2(10., 20.), ahead).unwrap();
            (o.min, o.max)
        };
        assert_eq!(outline(Suv, Vec2::X), (vec2(8., 19.), vec2(12., 21.)));
        assert_eq!(outline(Suv, Vec2::NEG_X), outline(Suv, Vec2::X));
        let bus = outline(Bus, Vec2::X);
        assert!(bus.0.distance(vec2(4.3, 18.7)) < 1e-5 && bus.1.distance(vec2(12., 21.3)) < 1e-5);
        let semi = outline(Semi, Vec2::Y);
        assert!(semi.0.distance(vec2(8.7, 12.7)) < 1e-5 && semi.1.distance(vec2(11.3, 22.)) < 1e-5);
        assert!(Obstacle::parked(Scooter, Vec2::ZERO, Vec2::X).is_none());
    }
}
