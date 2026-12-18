//! A fire changes the housing independently of construction and site revisions.
//! Replacement on the same pad gets a new simulation entity, even at the same rating.
use super::*;
use kilowatt_tycoon::{components::Transformer, resources::StructureSize};

#[derive(Component, PartialEq)]
pub(in crate::live) struct Housing {
    pub unit: Entity,
    pub destroyed: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn sync(
    mut commands: Commands,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    banks: Query<(Entity, &Transformer)>,
    existing: Query<(Entity, &Housing)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
) {
    let active = sites.active_site().filter(|_| scene.active);
    for (entity, housing) in &existing {
        if !banks.get(housing.unit).is_ok_and(|(_, t)| {
            active.is_some_and(|s| s.id == t.site_id) && housing.destroyed == t.destroyed
        }) {
            commands.entity(entity).despawn();
        }
    }
    let Some(site) = active else { return };
    for (unit, t) in &banks {
        let housing = Housing {
            unit,
            destroyed: t.destroyed,
        };
        if t.site_id != site.id || existing.iter().any(|(_, h)| *h == housing) {
            continue;
        }
        let (x, y) = t.grid_pos;
        let p = scene
            .map(site.world_offset() + SiteGrid::multi_tile_center(x, y, StructureSize::TwoByTwo));
        let mut block = Block::default();
        if t.destroyed {
            utilities::wreck(&mut block, p.x, p.z, t.rating_kva);
        } else {
            utilities::transformer(&mut block, p.x, p.z, t.rating_kva);
        }
        commands
            .spawn((
                housing,
                crate::live::lighting::SiteLighting,
                Transform::default(),
                Visibility::Inherited,
                Obstacle::from_block(&block),
            ))
            .with_children(|root| bake(block, root, &mut meshes, &mut materials, &server));
    }
}
