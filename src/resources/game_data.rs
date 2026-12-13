//! Game data resources for loaded JSON assets
//!
//! These resources hold handles to loaded assets and provide
//! synchronous access to parsed data after loading completes.

use bevy::prelude::*;
use bevy_ecs_tiled::prelude::TiledMapAsset;
use std::collections::HashMap;

use crate::data::json_assets::{ChargersAsset, DriverScheduleAsset};
use crate::resources::SiteArchetype;
pub use kwt_company::resources::SiteTemplateCache;

/// Resource holding handles to all game data assets
#[derive(Resource, Default)]
pub struct GameDataAssets {
    /// Handle to the chargers configuration
    pub chargers: Handle<ChargersAsset>,
    /// Handle to the driver schedule
    pub driver_schedule: Handle<DriverScheduleAsset>,
    /// Handles to Tiled maps (TMX), keyed by archetype
    pub tiled_maps: HashMap<SiteArchetype, Handle<TiledMapAsset>>,
}

impl kwt_company::resources::SiteMaps<Assets<TiledMapAsset>> for GameDataAssets {
    fn grid_for(
        &self,
        assets: &Assets<TiledMapAsset>,
        kind: SiteArchetype,
    ) -> Option<super::SiteGrid> {
        let asset = assets.get(self.tiled_maps.get(&kind)?)?;
        kwt_engine::grid::map::site_from_map(&asset.map).map(|(_, grid)| grid)
    }
}
