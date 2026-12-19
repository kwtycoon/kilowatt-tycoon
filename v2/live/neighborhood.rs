//! Framing landmarks from inside a site keeps panning, picking and Home
//! identical to a manually composed view. Every preset remains a live orbit.
use super::Orbit;
use bevy::prelude::*;
use kilowatt_tycoon::resources::{SiteArchetype, SiteState, TileContent};

pub(super) fn views(kind: SiteArchetype, fit: f32) -> [Orbit; 3] {
    let frame = |x, z, yaw, pitch, distance| Orbit {
        focus: vec3(x, 1.85, z),
        yaw,
        pitch,
        distance,
        fit,
    };
    use SiteArchetype::*;
    match kind {
        Curbside => canal(vec2(32., 28.), fit),
        ParkingLot => [
            frame(-1., -7., -0.45, 0.37, 66.),
            frame(8., -24., 0.59, 0.093, 22.),
            frame(-13., 17., 2.57, 0.245, 42.),
        ],
        GasStation => [
            frame(-1., -21., -0.39, 0.413, 77.),
            frame(-6.6, -26., 0.22, 0.19, 11.3),
            frame(3., 25., 2.81, 0.112, 26.),
        ],
        FleetDepot => [
            frame(1., -24., -0.34, 0.32, 82.),
            frame(3., -41., -0.185, 0.097, 29.),
            frame(-50., -9., 1.05, 0.22, 48.),
        ],
        ScooterHub => [
            frame(0., -20., 0.42, 0.219, 76.),
            frame(12., -41., 0.51, 0.098, 15.),
            frame(-47., 9., 1.32, 0.208, 34.),
        ],
        Frostpeak => [
            frame(0., -7., -0.094, 0.123, 68.),
            frame(-23., -35., 0.16, 0.078, 21.),
            frame(43., -16., -0.76, 0.094, 17.),
        ],
        Dirtworks => [
            frame(1., -16., -0.38, 0.315, 84.),
            frame(-8., -1., -0.62, 0.164, 19.),
            frame(27.7, -31.881, -0.355, 0.14, 19.852),
        ],
        Marina => [
            // Give the full width of the harbour to the six slips and
            // preserve a gap between the two arms of the breakwater.
            frame(-1., -12.4, -0.324, 0.372, 78.),
            frame(-6., -15.29, 0.872, 0.117, 12.8),
            // Reverse across the fairway towards the timber yacht club.
            frame(-32.6, -13.82, 2.403, 0.162, 48.),
        ],
    }
}

/// A closer lap through the live maintenance bay. Use ordinary orbit
/// distances so moving the mouse after the cut never snaps the camera.
pub(super) fn workshop(current: &Orbit) -> Orbit {
    let shot = |focus: Vec3, offset: Vec3| Orbit {
        focus,
        fit: current.fit,
        yaw: offset.x.atan2(offset.z),
        distance: offset.length(),
        pitch: offset.y.atan2(offset.xz().length()),
    };
    let views = [
        shot(vec3(24.71, 1.208, -28.92), vec3(-2.834, 0.854, 2.051)),
        shot(vec3(35.123, 1.189, -29.317), vec3(-1.655, 0.894, 3.139)),
        shot(vec3(25.491, 1.249, -28.878), vec3(2.979, 1.223, 1.722)),
        views(SiteArchetype::Dirtworks, current.fit)[2],
    ];
    let index = views
        .iter()
        .position(|s| s.focus.distance_squared(current.focus) < 0.25)
        .map_or(0, |i| (i + 1) % views.len());
    views[index]
}

// Keep the avenue view between the buildings. Follow the bank as more
// charging bays lengthen the street or add another block beside it.
fn canal(extent: Vec2, fit: f32) -> [Orbit; 3] {
    let frame = |focus, yaw, pitch, distance| Orbit {
        focus,
        yaw,
        pitch,
        distance,
        fit,
    };
    let (w, d) = (extent.x, extent.y);
    let left = 32. - w;
    [
        frame(vec3(left, 1.95, -7.), -0.115, 0.295, d + 36.),
        frame(vec3(w * 0.628 - 3., 1.85, -d - 31.), -0.96, 0.195, 29.),
        frame(vec3(left, 1.85, -d + 30.), 2.86, 0.185, 26.),
    ]
}

pub(super) fn visit(site: &SiteState, current: &Orbit, shift: bool) -> Orbit {
    if site.grid.count_content(TileContent::Sidewalk) != 0 {
        cycle(canal(Orbit::lot_extent(&site.grid), current.fit), current)
    } else if shift && site.archetype == SiteArchetype::Dirtworks {
        workshop(current)
    } else {
        next(site.archetype, current)
    }
}

pub(super) fn next(kind: SiteArchetype, current: &Orbit) -> Orbit {
    cycle(views(kind, current.fit), current)
}

fn cycle(shots: [Orbit; 3], current: &Orbit) -> Orbit {
    let index = shots
        .iter()
        .position(|s| s.focus.distance_squared(current.focus) < 0.25)
        .map_or(0, |i| (i + 1) % shots.len());
    shots[index]
}

#[cfg(test)]
#[test]
fn cycles_landmarks_then_restarts_after_panning_away() {
    for &kind in SiteArchetype::all_variants() {
        let mut current = Orbit::default();
        let views = views(kind, current.fit);
        for expected in views.into_iter().chain([views[0]]) {
            current = next(kind, &current);
            assert_eq!(expected.focus, current.focus);
            assert_eq!(expected.fit, current.fit);
        }
        current.focus.x += 2.;
        assert_eq!(next(kind, &current).focus, views[0].focus);
    }
}

#[cfg(test)]
#[test]
fn canal_views_follow_the_first_street_and_the_quay() {
    for extent in [
        vec2(32., 28.),
        vec2(32., 44.),
        vec2(48., 44.),
        vec2(80., 44.),
    ] {
        let shots = canal(extent, 90.);
        let [avenue, bank, reverse] = shots;
        for street in [avenue, reverse] {
            // The outer shop walls begin 12 metres from the lane centre.
            assert!((street.eye().x - (32. - extent.x)).abs() < 12.);
        }
        let near = -extent.y - 8.;
        assert!((near - 30. ..near).contains(&bank.focus.z));
        assert_eq!(cycle(shots, &reverse).focus, avenue.focus);
    }
}
