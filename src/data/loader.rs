//! Site templates and lookups over loaded game data.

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
    #[test]
    fn test_parse_tile_content() {
        use kwt_engine::grid::{TileContent, map::parse_tile_content};
        assert_eq!(parse_tile_content("Grass"), TileContent::Grass);
        assert_eq!(parse_tile_content("Road"), TileContent::Road);
        assert_eq!(parse_tile_content("Entry"), TileContent::Entry);
        assert_eq!(parse_tile_content("Unknown"), TileContent::Grass); // defaults to Grass
    }
}
