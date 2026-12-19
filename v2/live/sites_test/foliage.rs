//! Three live cuts during the paused campaign. Compose after the usual
//! playable-area clamp so we can look up into the crowns over the sidewalk.
//! The real orbit still drives focus distance, shadows and obstruction tests.
use super::{Campaign, Orbit};
use crate::live::{lighting, sync_camera, terrain};
use bevy::{camera::visibility::VisibilityRange, prelude::*};
use kilowatt_tycoon::resources::{MultiSiteManager, SiteArchetype};

const HOLD: usize = 4;
pub(super) const FRAMES: usize = HOLD * 3;

pub(super) fn take(frame: usize) -> Option<(usize, bool)> {
    let tick = frame.checked_sub(172)?;
    (tick < FRAMES).then_some((tick / HOLD, tick % HOLD == HOLD - 1))
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        compose
            .after(sync_camera)
            .before(terrain::draw)
            .before(lighting::update),
    );
}

fn composition(kind: SiteArchetype, index: usize, height: f32, fit: f32) -> Orbit {
    use SiteArchetype::*;
    let frame = |focus: Vec3, offset: Vec3| Orbit {
        focus,
        yaw: offset.x.atan2(offset.z),
        pitch: offset.y.atan2(offset.xz().length()),
        distance: offset.length(),
        fit,
    };
    if index == 2 {
        // Forecourt flower drift, south-bank junipers, coral yucca and
        // broad tropical understory. Keep the eye above the kerb.
        return match kind {
            // The bed sits behind the 2.28 m reverse-in recess, at 13.1 m.
            Curbside => frame(vec3(-9.63, 0.55, 2.), vec3(2.4, 0.65, 1.2)),
            ParkingLot => frame(vec3(-5.78, 0.31, 13.1), vec3(1.03, 0.544, -1.88)),
            GasStation => frame(vec3(-11., 0.56, 28.26), vec3(-1.57, 0.63, -2.87)),
            FleetDepot => frame(vec3(9., 0.863, -44.1), vec3(-1.35, 0.67, 3.19)),
            ScooterHub => frame(vec3(16.43, 0.86, -44.1), vec3(-3.72, 0.38, 2.69)),
            Frostpeak => frame(vec3(42., 0.8, -26.), vec3(4., 0.8, 3.)),
            Dirtworks => frame(vec3(-74.12, 0.38, 19.76), vec3(2.15, 0.74, 2.46)),
            Marina => frame(vec3(-66.89, 0.94, -5.28), vec3(2.88, 0.29, -3.62)),
        };
    }
    let tree = root(kind, index);
    if index == 0 {
        // Backlit street profile. Fit the whole tree from the planter
        // to the terminal shoots, with a little space above the silhouette.
        let focus = tree.with_y(height * 0.495 + 0.24);
        let side = match kind {
            Curbside => vec3(0.71, 0., 0.94),
            ParkingLot => vec3(0.324, 0., 1.),
            GasStation => vec3(0.41, 0., 1.),
            FleetDepot => vec3(-1., 0., 0.357),
            ScooterHub => vec3(-0.342, 0., 1.),
            Frostpeak | Dirtworks => vec3(0.34, 0., 1.),
            Marina => vec3(1.81, 0., -1.),
        };
        let offset = side.normalize() * (height * 1.91).max(13.4);
        return frame(focus, offset.with_y(1.62 - focus.y));
    }
    // Reverse angle into sunlit foliage. Keep enough distance from the
    // paired wood/foliage origin for Bevy to finish the tree fade.
    let (crown, offset) = match kind {
        Curbside => (0.81, vec3(-5.7, -0.92, 3.7)),
        ParkingLot => (0.813, vec3(-5.46, -0.89, -5.24)),
        GasStation => (0.819, vec3(5.35, -0.772, -5.14)),
        FleetDepot => (0.795, vec3(-6.46, -1.42, -3.87)),
        ScooterHub => (0.781, vec3(5.61, -1.32, -5.114)),
        Frostpeak | Dirtworks => (0.82, vec3(-3.11, -0.93, 6.35)),
        Marina => (0.823, vec3(-5.632, -0.64, -5.421)),
    };
    frame(tree.with_y(height * crown + 0.28), offset)
}

// Actual planters in streets::layout. The far Phoenix sidewalk always
// has a tall fan palm here. The northern Vietnamese row carries coconuts.
fn root(kind: SiteArchetype, index: usize) -> Vec3 {
    match kind {
        SiteArchetype::Curbside => vec3(if index == 0 { -10. } else { 10. }, 0., 2.),
        SiteArchetype::ParkingLot => vec3(if index == 0 { 5. } else { 13. }, 0., -28.1),
        SiteArchetype::GasStation => vec3(if index == 0 { -11. } else { 5. }, 0.337, -28.1),
        SiteArchetype::FleetDepot => vec3(76., 0., -24.),
        SiteArchetype::ScooterHub => vec3(9., 0., -44.1),
        SiteArchetype::Frostpeak => vec3(if index == 0 { -38. } else { 42. }, 0., -26.),
        SiteArchetype::Dirtworks => vec3(-74.21, 0., 19.1),
        SiteArchetype::Marina => vec3(if index == 0 { -51.134 } else { 51.134 }, 0.295, -5.516),
    }
}

fn compose(
    test: Res<Campaign>,
    sites: Res<MultiSiteManager>,
    mut camera: Single<(&mut Transform, &mut Orbit), With<Camera3d>>,
    trees: Query<(&GlobalTransform, Option<&VisibilityRange>), With<Mesh3d>>,
) {
    let Some((index, _)) = take(test.inspecting) else {
        return;
    };
    let kind = sites.active_site().unwrap().archetype;
    let (transform, orbit) = &mut *camera;
    let lens = if index == 2 {
        composition(kind, index, 0., orbit.fit)
    } else {
        let base = root(kind, index);
        let (tree, range) = trees
            .iter()
            .find(|(t, range)| {
                (range.is_some() || kind == SiteArchetype::Frostpeak)
                    && t.translation().xz().distance(base.xz()) < 0.035
            })
            .unwrap_or_else(|| panic!("Missing {kind:?} street tree at {base:?}"));
        if kind == SiteArchetype::Frostpeak {
            // Each fir has a single mesh at its own planted scale.
            let h = tree.to_scale_rotation_translation().0.y;
            assert!(h > 4.);
            let lens = composition(kind, index, h, orbit.fit);
            **orbit = lens;
            **transform = Transform::from_translation(lens.eye()).looking_at(lens.focus, Vec3::Y);
            return;
        }
        let range = range.expect("Missing street tree range");
        let center = tree.translation();
        let h = (center.y - base.y) / 0.57;
        let lens = composition(kind, index, h, orbit.fit);
        let range_to_tree = center.distance(lens.eye());
        assert!((range.start_margin.end..range.end_margin.start).contains(&range_to_tree));
        lens
    };
    **orbit = lens;
    **transform = Transform::from_translation(lens.eye()).looking_at(lens.focus, Vec3::Y);
}
