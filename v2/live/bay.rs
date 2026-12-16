//! Common physical datums for a four-metre charging berth. The cabinet
//! looks down +Z from the origin. All dimensions and clearances are metres.
use bevy::prelude::*;

pub(super) const PITCH: f32 = kilowatt_tycoon::helpers::SiteProjection::TILE_METERS;
pub(super) use kilowatt_tycoon::helpers::parking::HALF_WIDTH;
pub(super) const DECK: f32 = 0.055;
pub(super) const SLAB: Vec2 = vec2(1.6225, 0.879);
pub(super) const POST: Vec2 = vec2(1.24, -0.076);
/// Outboard PV columns, measured from the cabinet in the same frame as the bollards.
pub(super) const PV_POST: Vec2 = vec2(1.657, -0.14);
pub(super) const PV_FOOT: f32 = 0.225;
pub(super) const STOP: f32 = 1.448;
pub(super) const HALF_SPAN: f32 = 1.148;
/// Outside half-depth and height at each break in the rubber extrusion.
/// The inset reflectors are flush. Anchors sit below the top tread.
pub(super) const RUBBER: [(f32, f32); 6] = [
    (0.121, 0.002),
    (0.121, 0.022),
    (0.109, 0.032),
    (0.069, 0.082),
    (0.057, 0.092),
    (0.044, 0.094),
];
pub(super) const CREST: f32 = RUBBER[RUBBER.len() - 1].1;

/// Highest solid surface below a shoe or a lead in the cabinet's frame.
pub(super) fn floor(at: Vec2) -> f32 {
    floor_under(at, 0.)
}

/// Highest solid under a square footprint. A round lead needs support
/// before its centre crosses the short, vertical end of a wheel stop.
pub(super) fn floor_under(at: Vec2, half: f32) -> f32 {
    if (at.abs() - Vec2::splat(half)).cmplt(SLAB).all() {
        return DECK;
    }
    let depth = ((at.y - (PITCH - STOP)).abs() - half).max(0.);
    if at.x.abs() < HALF_SPAN + half && depth < RUBBER[0].0 {
        for edge in RUBBER.windows(2).skip(1) {
            let [(d0, h0), (d1, h1)] = [edge[0], edge[1]];
            if depth >= d1 {
                return h0 + (h1 - h0) * ((d0 - depth) / (d0 - d1));
            }
        }
        return CREST;
    }
    0.
}

/// The tyre is circular in side elevation. Sweep that circle against each
/// sloped face, including a possible contact between two profile vertices.
/// A full radius would leave a visible gap at a low kerb.
pub(super) fn rolling_clearance(radius: f32) -> f32 {
    let reach = |h: f32| (h * (2. * radius - h)).max(0.).sqrt();
    let mut limit = 0_f32;
    for edge in RUBBER.windows(2) {
        let (d0, h0) = edge[0];
        let (d1, h1) = edge[1];
        let slope = (d0 - d1) / (h1 - h0);
        let h = (radius * (1. - slope / slope.hypot(1.))).clamp(h0, h1);
        limit = limit.max(d0 - slope * (h - h0) + reach(h));
    }
    limit
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Fit {
    pub kind: kilowatt_tycoon::components::VehicleType,
    pub front: Vec3,
    pub rear: Vec3,
    pub long: bool,
}

impl Fit {
    /// Positive moves toward the cabinet. Keep the walking gap behind the
    /// slab open on buses, whose front wheels sit well behind the bumper.
    pub fn pull_in(self, reversed: bool) -> f32 {
        use kilowatt_tycoon::components::VehicleType;
        if matches!(self.kind, VehicleType::CamperVan | VehicleType::Speedboat) {
            return 0.;
        }
        let hub = if reversed { self.rear } else { self.front };
        let gap = if self.long {
            0.090
        } else if hub.x == 0. {
            0.054
        } else {
            0.028
        };
        let movement = STOP - hub.z.abs() - rolling_clearance(hub.y) - gap;
        movement.min(if hub.x == 0. { 0.54 } else { 0.097 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_envelope_matches_the_moulded_ramp() {
        for radius in [0.228, 0.270, 0.296, 0.343, 0.427, 0.681] {
            let reach = rolling_clearance(radius);
            let mut nearest = f32::MAX;
            for i in 0..=2400 {
                let d = i as f32 * 0.00005;
                let h = floor(vec2(0., PITCH - STOP + d));
                nearest = nearest.min((reach - d).hypot(radius - h) - radius);
            }
            assert!(nearest.abs() < 0.0001, "wheel {radius} misses by {nearest}");
        }
        assert_eq!(floor(vec2(0., PITCH - STOP)), CREST);
        assert_eq!(floor(vec2(0., 1.)), 0.);
        let edge = vec2(HALF_SPAN + 0.005, PITCH - STOP);
        assert_eq!(floor(edge), 0.);
        assert_eq!(floor_under(edge, 0.015), CREST);
        assert_eq!(floor_under(edge + Vec2::X * 0.02, 0.015), 0.);
    }
}
