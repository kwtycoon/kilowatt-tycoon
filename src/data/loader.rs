//! JSON data types and layout application
//!
//! This module contains data structures for game data loaded from JSON
//! and utilities for applying template layouts to grids.
//!
//! Note: JSON loading is now handled via Bevy's AssetServer (see json_assets.rs).
//! The types here are used by the asset loaders and for runtime data manipulation.

use bevy::prelude::*;

use crate::resources::ChargerData;

/// Loaded charger data (temporary storage before spawning)
#[derive(Resource, Debug, Clone, Default)]
pub struct LoadedChargers(pub Vec<ChargerData>);

/// Result of loading scenario data
#[derive(Resource, Debug, Clone, Default)]
pub struct ScenarioLoadResult {
    pub site_loaded: bool,
    pub chargers_loaded: usize,
    pub drivers_loaded: usize,
    pub errors: Vec<String>,
}

pub use kwt_engine::grid::layout::{
    InitialLayout, LockedTile, SiteTemplateData, SuggestedZone, apply_initial_layout,
};

/// A fallible helper function: safely get charger by ID
pub fn get_charger_by_id<'a>(
    chargers: impl Iterator<Item = &'a crate::components::charger::Charger>,
    id: &str,
) -> crate::errors::ChargeOpsResult<&'a crate::components::charger::Charger> {
    use crate::errors::ChargeOpsError;
    chargers
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| ChargeOpsError::entity_not_found("Charger", id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scenario_load_result_default() {
        let result = ScenarioLoadResult::default();
        assert!(!result.site_loaded);
        assert_eq!(result.chargers_loaded, 0);
        assert_eq!(result.drivers_loaded, 0);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_parse_tile_content() {
        use kwt_engine::grid::{TileContent, map::parse_tile_content};
        assert_eq!(parse_tile_content("Grass"), TileContent::Grass);
        assert_eq!(parse_tile_content("Road"), TileContent::Road);
        assert_eq!(parse_tile_content("Entry"), TileContent::Entry);
        assert_eq!(parse_tile_content("Unknown"), TileContent::Grass); // defaults to Grass
    }
}
