//! Map the shared template archetype to a campaign location.
use crate::resources::SiteArchetype;
pub use kwt_engine::grid::map::{
    build_site_grid_from_map, extract_template_from_map, parse_tile_content, tile_id_to_content,
};

/// Parse a SiteArchetype from a string (from TMX property)
pub fn parse_archetype(s: &str) -> Option<SiteArchetype> {
    match s.to_lowercase().as_str() {
        "parking_lot" | "parkinglot" => Some(SiteArchetype::ParkingLot),
        "gas_station" | "gasstation" => Some(SiteArchetype::GasStation),
        "fleet_depot" | "fleetdepot" => Some(SiteArchetype::FleetDepot),
        "marina" => Some(SiteArchetype::Marina),
        "dirtworks" => Some(SiteArchetype::Dirtworks),
        "frostpeak" => Some(SiteArchetype::Frostpeak),
        "curbside" => Some(SiteArchetype::Curbside),
        "scooter_hub" | "scooterhub" | "scooter_alley" | "scooteralley" => {
            Some(SiteArchetype::ScooterHub)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_archetype() {
        assert_eq!(
            parse_archetype("parking_lot"),
            Some(SiteArchetype::ParkingLot)
        );
        assert_eq!(
            parse_archetype("gas_station"),
            Some(SiteArchetype::GasStation)
        );
        assert_eq!(
            parse_archetype("scooter_hub"),
            Some(SiteArchetype::ScooterHub)
        );
        assert_eq!(parse_archetype("unknown"), None);
    }
}
