//! Charger component lifecycle hooks. Charger IDs and grid positions are local
//! to a site, even when several properties are loaded into the same ECS world.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use std::collections::HashMap;

use crate::components::{BelongsToSite, charger::Charger};
use crate::resources::SiteId;

#[derive(Default, Debug)]
struct SiteChargers {
    by_id: HashMap<String, Entity>,
    by_position: HashMap<(i32, i32), Entity>,
}

/// Updated automatically for chargers spawned with a [`BelongsToSite`] tag.
#[derive(Resource, Default, Debug)]
pub struct ChargerIndex {
    sites: HashMap<SiteId, SiteChargers>,
}

impl ChargerIndex {
    /// Resolve an advertised charger ID within the owning property.
    pub fn get_by_id(&self, site: SiteId, id: &str) -> Option<Entity> {
        self.sites.get(&site)?.by_id.get(id).copied()
    }

    /// Resolve a pad in a site's local tile coordinates.
    pub fn get_by_position(&self, site: SiteId, x: i32, y: i32) -> Option<Entity> {
        self.sites.get(&site)?.by_position.get(&(x, y)).copied()
    }

    /// Get all registered chargers across all sites.
    pub fn all_entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.sites.values().flat_map(|s| s.by_id.values().copied())
    }

    /// Get the number of registered chargers across all sites.
    pub fn count(&self) -> usize {
        self.sites.values().map(|s| s.by_id.len()).sum()
    }

    pub fn contains_id(&self, site: SiteId, id: &str) -> bool {
        self.get_by_id(site, id).is_some()
    }

    pub fn contains_position(&self, site: SiteId, x: i32, y: i32) -> bool {
        self.get_by_position(site, x, y).is_some()
    }
}

/// A charger without a site cannot safely be resolved by either local key.
fn keys(world: &DeferredWorld, entity: Entity) -> Option<(SiteId, String, Option<(i32, i32)>)> {
    let site = world.get::<BelongsToSite>(entity)?.site_id;
    let charger = world.get::<Charger>(entity)?;
    Some((site, charger.id.clone(), charger.grid_position))
}

pub fn on_charger_added(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some((site, id, position)) = keys(&world, entity)
        && let Some(mut index) = world.get_resource_mut::<ChargerIndex>()
    {
        let local = index.sites.entry(site).or_default();
        if !id.is_empty() {
            local.by_id.insert(id, entity);
        }
        if let Some(pos) = position {
            local.by_position.insert(pos, entity);
        }
    }
}

pub fn on_charger_removed(mut world: DeferredWorld, HookContext { entity, .. }: HookContext) {
    if let Some((site, id, position)) = keys(&world, entity)
        && let Some(mut index) = world.get_resource_mut::<ChargerIndex>()
        && let Some(local) = index.sites.get_mut(&site)
    {
        // Deferred commands can add a replacement before removing the old unit.
        // Never erase a key that already points to the new entity.
        if local.by_id.get(&id) == Some(&entity) {
            local.by_id.remove(&id);
        }
        if let Some(pos) = position
            && local.by_position.get(&pos) == Some(&entity)
        {
            local.by_position.remove(&pos);
        }
        if local.by_id.is_empty() && local.by_position.is_empty() {
            index.sites.remove(&site);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::HooksPlugin;

    fn add_charger(app: &mut App, site: SiteId) -> Entity {
        app.world_mut()
            .spawn((
                Charger {
                    id: "chg_01".into(),
                    grid_position: Some((5, 10)),
                    ..default()
                },
                BelongsToSite::new(site),
            ))
            .id()
    }

    #[test]
    fn identical_charger_keys_are_scoped_to_their_owner() {
        let mut app = App::new();
        app.add_plugins(HooksPlugin);
        let a = SiteId(1);
        let b = SiteId(2);
        let first = add_charger(&mut app, a);
        let second = add_charger(&mut app, b);

        let index = app.world().resource::<ChargerIndex>();
        assert_eq!(index.count(), 2);
        assert_eq!(index.get_by_id(a, "chg_01"), Some(first));
        assert_eq!(index.get_by_position(a, 5, 10), Some(first));
        assert_eq!(index.get_by_id(b, "chg_01"), Some(second));
        assert_eq!(index.get_by_position(b, 5, 10), Some(second));

        app.world_mut().despawn(first);
        let index = app.world().resource::<ChargerIndex>();
        assert!(!index.contains_id(a, "chg_01"));
        assert!(!index.contains_position(a, 5, 10));
        assert_eq!(index.get_by_id(b, "chg_01"), Some(second));
        assert_eq!(index.get_by_position(b, 5, 10), Some(second));
        assert_eq!(index.all_entities().collect::<Vec<_>>(), [second]);
    }

    #[test]
    fn removing_an_old_entity_preserves_replacement_keys() {
        let mut app = App::new();
        app.add_plugins(HooksPlugin);
        let site = SiteId(3);
        let old = add_charger(&mut app, site);
        let replacement = add_charger(&mut app, site);
        app.world_mut().entity_mut(old).remove::<Charger>();
        let index = app.world().resource::<ChargerIndex>();
        assert_eq!(index.get_by_id(site, "chg_01"), Some(replacement));
        assert_eq!(index.get_by_position(site, 5, 10), Some(replacement));
        app.world_mut().despawn(replacement);
        assert_eq!(app.world().resource::<ChargerIndex>().count(), 0);
    }
}
