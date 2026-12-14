//! One asset key and placement tile for each installed product. Charger
//! cabinets already have their own model table in equipment.
use super::BuildTool;
use kilowatt_tycoon::resources::{
    PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER, ServiceStrategy,
    TileContent,
};

pub(in crate::live) struct Listing {
    pub name: String,
    pub benefit: String,
    pub specification: String,
    pub image: String,
}

impl Listing {
    pub(super) fn thumbnail(&self) -> String {
        if self.image.starts_with("kw://v2/art/addons/") {
            self.image.replace(".png", "-thumb.png")
        } else {
            self.image.clone()
        }
    }
}

fn addon(tool: BuildTool) -> Option<(&'static str, Option<TileContent>)> {
    use BuildTool::*;
    use TileContent as Tile;
    let (key, tile) = match tool {
        AmenityWifiRestrooms => ("wifi-restrooms", Tile::AmenityWifiRestrooms),
        AmenityLoungeSnacks => ("lounge", Tile::AmenityLoungeSnacks),
        AmenityRestaurant => ("restaurant", Tile::AmenityRestaurant),
        AmenityDriverRestLounge => ("driver-rest", Tile::AmenityDriverRestLounge),
        RfBooster => ("rf-booster", Tile::BoosterPad),
        SecuritySystem => ("security", Tile::SecurityPad),
        BatteryStorage => ("battery", Tile::BatteryPad),
        SolarCanopy => ("solar", Tile::SolarPad),
        PhotovoltaicCanopy => return Some(("pv-canopy", None)),
        _ if tool.is_transformer() => ("transformer", Tile::TransformerPad),
        _ => return None,
    };
    Some((key, Some(tile)))
}

pub(in crate::live) fn addon_slug(tool: BuildTool) -> Option<&'static str> {
    addon(tool).map(|(key, _)| key)
}

pub(in crate::live) fn addon_tile(tool: BuildTool) -> Option<TileContent> {
    addon(tool)?.1
}

pub(super) fn title(tool: BuildTool) -> String {
    use BuildTool::*;
    match tool {
        ChargerL2 => "Level 2  ·  11.5 kW".into(),
        AmenityWifiRestrooms => "Wi-Fi & restrooms".into(),
        AmenityLoungeSnacks => "Lounge & snacks".into(),
        AmenityDriverRestLounge => "Driver rest".into(),
        PhotovoltaicCanopy => format!("PV canopy {PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER} kW"),
        SecuritySystem => "Security system".into(),
        RfBooster => "RF booster".into(),
        Sell => "Sell equipment".into(),
        _ => tool
            .display_name()
            .replace("kW", " kW")
            .replace("kVA", " kVA")
            .replace("+Ads", "+ Ads"),
    }
}

/// Show each building's marginal effect. Multiple buildings compound
/// patience multipliers while adding their hourly operating costs.
fn amenity(index: usize) -> String {
    let mut recipe = ServiceStrategy::default();
    recipe.amenity_counts[index] = 1;
    let reduction = 100. * (1. - recipe.patience_multiplier());
    let cost = recipe.amenity_cost_per_hour();
    format!("Patience loss −{reduction:.0}%  ·  ${cost:.0}/hr")
}

pub(in crate::live) fn listing(tool: BuildTool) -> Option<Listing> {
    use BuildTool::*;
    let name = title(tool);
    if let Some((model, help)) = crate::live::equipment::catalog(tool) {
        let leads = if crate::live::charger::dual(model) {
            "2 DC leads"
        } else if tool.is_dcfc() {
            "1 DC lead"
        } else {
            "1 AC lead"
        };
        return Some(Listing {
            name,
            benefit: help.into(),
            specification: format!("1 space  ·  {leads}"),
            image: format!("kw://v2/art/charger/unit-{model}.png"),
        });
    }
    let slug = addon_slug(tool)?;
    let (w, h) = tool.footprint_size().dimensions();
    let footprint = |label: &str| format!("{label}  ·  {w}×{h}");
    let benefit = match tool {
        AmenityWifiRestrooms => amenity(0),
        AmenityLoungeSnacks => amenity(1),
        AmenityRestaurant => amenity(2),
        AmenityDriverRestLounge => amenity(3),
        RfBooster => footprint("Fewer signal faults"),
        SecuritySystem => footprint("Deters cable theft"),
        BatteryStorage => footprint("Stores off-peak power"),
        SolarCanopy => footprint("Generates solar power"),
        PhotovoltaicCanopy => {
            let reduction = 100. * (1. - PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER);
            format!("Per bay  ·  {reduction:.0}% fewer faults")
        }
        _ if tool.is_transformer() => footprint("Powers DC chargers"),
        _ => return None,
    };
    let specification = match tool {
        RfBooster => "Reduces connector jams".into(),
        SecuritySystem => "Protects the whole station".into(),
        BatteryStorage => "Can cut peak demand".into(),
        SolarCanopy => "Output varies with weather".into(),
        PhotovoltaicCanopy => "Fits an uncovered charger".into(),
        _ if tool.is_transformer() => "Subject to the utility limit".into(),
        _ => format!("Requires {w} × {h} free tiles"),
    };
    Some(Listing {
        name,
        benefit,
        specification,
        image: format!("kw://v2/art/addons/{slug}.png"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_placeable_has_one_photo_and_a_benefit() {
        for &tool in BuildTool::all_placeables() {
            let entry = listing(tool).unwrap();
            assert!(!entry.name.is_empty() && !entry.benefit.is_empty());
            assert!(!entry.specification.is_empty());
            for image in [entry.thumbnail(), entry.image] {
                let relative = image.strip_prefix("kw://").unwrap();
                assert!(
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join(relative)
                        .is_file(),
                    "{tool:?}"
                );
            }
            assert_eq!(
                addon_tile(tool).is_some(),
                !tool.is_charger() && tool != BuildTool::PhotovoltaicCanopy
            );
            if let Some(tile) = addon_tile(tool) {
                assert_eq!(tile.structure_size(), tool.structure_size());
            }
        }
        assert!(listing(BuildTool::Sell).is_none());
        assert!(listing(BuildTool::Select).is_none());
    }
}
