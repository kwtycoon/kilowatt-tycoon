//! Only the playable lot is on the property's service. Streetlights, vehicles,
//! emergency crews and the rest of the district have independent supplies.
use super::*;

#[derive(Component)]
pub(in crate::live) struct SiteLighting;

#[derive(Component)]
pub(in crate::live) struct DarkFixture(Handle<StandardMaterial>);

/// Walk the static batches only on a trip or a rebuild during an outage.
/// Keep the original handles so shared assets outside the lot never change.
#[allow(clippy::too_many_arguments)]
pub(super) fn switch(
    mut commands: Commands,
    sites: Res<MultiSiteManager>,
    mut was_off: Local<bool>,
    roots: Query<(Entity, Ref<SiteLighting>)>,
    children: Query<&Children>,
    mut lights: Query<&mut Visibility, With<PointLight>>,
    surfaces: Query<&MeshMaterial3d<StandardMaterial>>,
    dark: Query<(Entity, &DarkFixture)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let off = sites.active_site().is_some_and(|s| !s.supply.energized());
    let changed = off != *was_off;
    *was_off = off;
    if changed && !off {
        for (entity, original) in &dark {
            commands
                .entity(entity)
                .insert(MeshMaterial3d(original.0.clone()))
                .remove::<DarkFixture>();
        }
    }
    for (root, marker) in &roots {
        if !changed && !(off && marker.is_added()) {
            continue;
        }
        for entity in children.iter_descendants(root) {
            if let Ok(mut visibility) = lights.get_mut(entity) {
                *visibility = if off {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
            }
            if off
                && let Ok(handle) = surfaces.get(entity)
                && let Some(lit) = materials.get(&handle.0)
                && lit.emissive != LinearRgba::BLACK
            {
                let mut unlit = lit.clone();
                unlit.emissive = LinearRgba::BLACK;
                unlit.base_color = unlit.base_color.mix(&Color::BLACK, 0.68);
                commands.entity(entity).insert((
                    DarkFixture(handle.0.clone()),
                    MeshMaterial3d(materials.add(unlit)),
                ));
            }
        }
    }
}

#[test]
fn rebuilding_during_an_outage_leaves_public_lights_and_shared_materials_alone() {
    use kilowatt_tycoon::resources::{SiteArchetype, SiteId, SiteState, SiteSupply};
    let mut app = App::new();
    let id = SiteId(1);
    let site = SiteState::new(
        id,
        SiteArchetype::ParkingLot,
        String::new(),
        800.,
        1.,
        1,
        (16, 16),
    );
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    sites.viewed_site_id = Some(id);
    let mut assets = Assets::<StandardMaterial>::default();
    let shared = assets.add(StandardMaterial {
        emissive: LinearRgba::WHITE,
        ..default()
    });
    app.insert_resource(sites)
        .insert_resource(assets)
        .add_systems(Update, switch);
    app.update();
    let world = app.world_mut();
    let street = world
        .spawn((PointLight::default(), MeshMaterial3d(shared.clone())))
        .id();
    let lot = world.spawn(SiteLighting).id();
    let lamp = world
        .spawn((
            ChildOf(lot),
            PointLight::default(),
            MeshMaterial3d(shared.clone()),
        ))
        .id();
    app.update();
    let check = |app: &App, id, off| {
        let world = app.world();
        assert_eq!(
            world.get::<Visibility>(id) == Some(&Visibility::Hidden),
            off
        );
        assert_eq!(
            world.get::<MeshMaterial3d<StandardMaterial>>(id).unwrap().0 != shared,
            off
        );
    };
    check(&app, street, false);
    check(&app, lamp, true);
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .supply = SiteSupply::AcOnly;
    app.update();
    check(&app, lamp, false);
    check(&app, street, false);
}
