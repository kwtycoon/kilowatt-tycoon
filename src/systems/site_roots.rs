//! Site root entity management
//!
//! This module handles spawning and managing site root entities, which act as
//! parents for all entities belonging to a site. This enables automatic transform
//! propagation without manual world_offset calculations.

use bevy::prelude::*;
use bevy_northstar::prelude::*;

use crate::components::SiteRoot;
use crate::resources::MultiSiteManager;
use crate::resources::northstar_grid::{GridSyncRevision, create_northstar_grid, sync_grid_nav};
use crate::resources::site_grid::{GRID_OFFSET_X, GRID_OFFSET_Y, TILE_SIZE};

/// Attach each owned site to its root. A stored entity ID is a hint, not
/// proof that the entity survived a load or a despawn. Leave change detection
/// untouched on the common path where every root is present.
pub fn spawn_missing_site_roots(
    mut commands: Commands,
    mut multi_site: ResMut<MultiSiteManager>,
    roots: Query<(Entity, &SiteRoot)>,
) {
    let missing: Vec<_> = multi_site
        .owned_sites
        .iter()
        .filter_map(|(&id, site)| {
            let valid = site
                .root_entity
                .and_then(|e| roots.get(e).ok())
                .is_some_and(|(_, root)| root.site_id == id);
            (!valid).then_some(id)
        })
        .collect();
    for id in missing {
        let visible = multi_site.viewed_site_id == Some(id);
        let site = multi_site.owned_sites.get_mut(&id).unwrap();
        let root = roots
            .iter()
            .find(|(_, root)| root.site_id == id)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| {
                let installation = kwt_engine::equipment::SiteInstallation::spawn(
                    &mut commands,
                    id,
                    site.world_offset(),
                );
                commands.entity(installation.root).insert(if visible {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                });
                installation.root
            });
        if site.root_entity.is_some() {
            // Invalidate revision-based equipment and tile projections when
            // their previous parent disappeared.
            site.grid.mark_changed();
        }
        site.root_entity = Some(root);
    }
}

/// Northstar needs a single grid, on the viewed site's actual root. Derive
/// ownership from the world so a delayed root or a missing component is
/// repaired on the next pass even if the viewed site hasn't changed.
pub fn sync_site_pathfinding(
    mut commands: Commands,
    multi_site: Res<MultiSiteManager>,
    roots: Query<&SiteRoot>,
    mut grids: Query<(Entity, &mut CardinalGrid, Option<&mut GridSyncRevision>)>,
    children: Query<&Children>,
    debug_grids: Query<Entity, With<DebugGrid>>,
) {
    let target = multi_site.active_site().and_then(|site| {
        let root = site.root_entity?;
        (roots.get(root).ok()?.site_id == site.id).then_some((root, site))
    });
    let mut needs_grid = true;
    for (entity, mut grid, revision) in &mut grids {
        let Some((_, site)) = target.filter(|(root, _)| *root == entity) else {
            commands
                .entity(entity)
                .remove::<(CardinalGrid, GridSyncRevision)>();
            continue;
        };
        if let Some(mut revision) = revision {
            if revision.last_synced != site.grid.revision {
                sync_grid_nav(&mut grid, &site.grid);
                grid.build();
                revision.last_synced = site.grid.revision;
            }
            needs_grid = false;
        }
    }
    if needs_grid && let Some((root, site)) = target {
        commands.entity(root).insert((
            create_northstar_grid(&site.grid),
            GridSyncRevision::new(site.grid.revision),
        ));
        attach_debug_grid_checked(&mut commands, root, site, &children, &debug_grids);
    }
}

fn attach_debug_grid(
    commands: &mut Commands,
    root_entity: Entity,
    site_state: &crate::resources::SiteState,
) {
    let offset = site_state.world_offset()
        + Vec2::new(
            GRID_OFFSET_X + TILE_SIZE * 0.5,
            GRID_OFFSET_Y + TILE_SIZE * 0.5,
        );

    commands.entity(root_entity).with_children(|parent| {
        parent.spawn((
            DebugGridBuilder::new(TILE_SIZE as u32, TILE_SIZE as u32)
                .enable_cells()
                .enable_entrances()
                .build(),
            DebugOffset(offset.extend(0.0)),
        ));
    });
}

fn attach_debug_grid_checked(
    commands: &mut Commands,
    root_entity: Entity,
    site_state: &crate::resources::SiteState,
    children: &Query<&Children>,
    debug_grids: &Query<Entity, With<DebugGrid>>,
) {
    if let Ok(children) = children.get(root_entity)
        && children.iter().any(|child| debug_grids.get(child).is_ok())
    {
        return;
    }

    attach_debug_grid(commands, root_entity, site_state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{SiteArchetype, SiteId};
    use crate::systems::northstar_movement::queue_test::load_site;

    fn lots() -> App {
        let mut sites = MultiSiteManager::default();
        for (id, kind) in [
            (SiteId(1), SiteArchetype::Marina),
            (SiteId(2), SiteArchetype::ScooterHub),
        ] {
            let mut site = load_site(kind);
            site.id = id;
            sites.owned_sites.insert(id, site);
        }
        sites.switch_to_site(SiteId(1)).unwrap();
        let mut app = App::new();
        app.insert_resource(sites);
        app
    }

    fn active(world: &mut World) -> Entity {
        let entity = world
            .query_filtered::<Entity, With<CardinalGrid>>()
            .single(world)
            .unwrap();
        let site = world.resource::<MultiSiteManager>().active_site().unwrap();
        assert_eq!(site.root_entity, Some(entity));
        assert_eq!(world.get::<SiteRoot>(entity).unwrap().site_id, site.id);
        assert_eq!(
            world.get::<GridSyncRevision>(entity).unwrap().last_synced,
            site.grid.revision
        );
        entity
    }

    #[test]
    fn switching_reuses_roots_and_only_refreshes_changed_navigation() {
        let mut app = lots();
        app.add_systems(
            Update,
            (spawn_missing_site_roots, sync_site_pathfinding).chain(),
        );
        app.update();
        let first = active(app.world_mut());
        let changed = |app: &App| {
            app.world()
                .entity(first)
                .get_ref::<CardinalGrid>()
                .unwrap()
                .last_changed()
        };
        let initial = changed(&app);
        app.update();
        assert_eq!(changed(&app), initial);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .grid
            .mark_changed();
        app.update();
        assert_ne!(changed(&app), initial);
        active(app.world_mut());
        for id in [2, 1, 2, 1] {
            app.world_mut()
                .resource_mut::<MultiSiteManager>()
                .switch_to_site(SiteId(id))
                .unwrap();
            app.update();
            assert_eq!(active(app.world_mut()) == first, id == 1);
        }
        let world = app.world_mut();
        assert_eq!(world.query::<&SiteRoot>().iter(world).count(), 2);
        assert_eq!(world.query::<&DebugGrid>().iter(world).count(), 2);
        world.resource_mut::<MultiSiteManager>().viewed_site_id = None;
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&CardinalGrid>().iter(world).count(), 0);
    }

    #[test]
    fn late_or_lost_grid_recovers_without_switching_sites() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = lots();
        app.add_systems(Update, sync_site_pathfinding);
        app.update(); // No roots yet.
        app.world_mut()
            .run_system_once(spawn_missing_site_roots)
            .unwrap();
        app.update();
        let first = active(app.world_mut());
        app.world_mut().entity_mut(first).remove::<CardinalGrid>();
        app.update();
        assert_eq!(active(app.world_mut()), first);
        app.world_mut()
            .entity_mut(first)
            .remove::<GridSyncRevision>();
        app.update();
        assert_eq!(active(app.world_mut()), first);

        let world = app.world_mut();
        let extra = create_northstar_grid(
            &world
                .resource::<MultiSiteManager>()
                .active_site()
                .unwrap()
                .grid,
        );
        world.spawn(extra);
        app.update();
        assert_eq!(active(app.world_mut()), first);
        app.world_mut().despawn(first);
        app.world_mut()
            .run_system_once(spawn_missing_site_roots)
            .unwrap();
        app.update();
        assert_ne!(active(app.world_mut()), first);
    }
}
