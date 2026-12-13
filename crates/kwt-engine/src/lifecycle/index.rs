//! Charger component lifecycle hooks. Charger IDs and grid positions are local
//! to a site, even when several properties are loaded into the same ECS world.

use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;
use std::collections::HashMap;

use crate::{
    charger::Charger,
    site::{BelongsToSite, SiteId},
};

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

type Keys = (SiteId, String, Option<super::Tile>);

/// A charger without a site cannot safely be resolved by either local key.
fn keys<O: Send + Sync + 'static>(world: &DeferredWorld, entity: Entity) -> Option<Keys> {
    let site = world.get::<BelongsToSite>(entity)?.site_id;
    let charger = world.get::<Charger<O>>(entity)?;
    Some((site, charger.id.clone(), charger.grid_position))
}

pub fn on_charger_added<O: Send + Sync + 'static>(
    mut world: DeferredWorld,
    HookContext { entity, .. }: HookContext,
) {
    if let Some((site, id, position)) = keys::<O>(&world, entity)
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

pub fn on_charger_removed<O: Send + Sync + 'static>(
    mut world: DeferredWorld,
    HookContext { entity, .. }: HookContext,
) {
    if let Some((site, id, position)) = keys::<O>(&world, entity)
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

/// Register before any charger is inserted, including restored installations.
pub fn install_index<O: Send + Sync + 'static>(app: &mut App) {
    app.init_resource::<ChargerIndex>();
    app.world_mut()
        .register_component_hooks::<Charger<O>>()
        .on_add(on_charger_added::<O>)
        .on_remove(on_charger_removed::<O>);
}
