//! One asset key and placement tile for each installed product. Charger
//! cabinets already have their own model table in equipment.
use super::BuildTool;
pub(in crate::live) use build_catalog::tile as addon_tile;
pub(super) use build_catalog::title;
use kilowatt_tycoon::ui::build_catalog;

pub(in crate::live) struct Listing {
    pub name: String,
    pub benefit: String,
    pub specification: String,
    pub image: String,
    pub thumbnail: String,
}

pub(in crate::live) fn listing(tool: BuildTool) -> Option<Listing> {
    use BuildTool::*;
    let name = title(tool);
    if let Some((model, help)) = crate::live::equipment::catalog(tool) {
        let installed = tool.charger_model()?.lead_set();
        let leads = if tool == ChargerMCS1000 {
            "1 cooled MCS lead"
        } else if tool == ChargerDCFC50 {
            "2 CCS1 leads"
        } else if installed.b.is_some() {
            "2 leads · CCS1 / NACS"
        } else if tool == ChargerDCFC100 {
            "1 lead · CCS1 or NACS"
        } else if tool.is_dcfc() {
            "1 CCS1 lead"
        } else {
            "1 lead · J1772 or NACS"
        };
        let image = format!("kw://v2/art/charger/unit-{model}.png");
        return Some(Listing {
            name,
            benefit: help.into(),
            specification: format!("1 space  ·  {leads}"),
            thumbnail: image.clone(),
            image,
        });
    }
    let slug = build_catalog::key(tool)?;
    let (w, h) = tool.footprint_size().dimensions();
    let footprint = |label: &str| format!("{label}  ·  {w}×{h}");
    let specification = match tool {
        RfBooster => footprint("Free ground or pavement"),
        SecuritySystem => footprint("Open ground"),
        BatteryStorage => "Stores energy for peak hours".into(),
        SolarCanopy => "Output varies with weather".into(),
        PhotovoltaicCanopy => "Fits an uncovered charger".into(),
        _ if tool.is_transformer() => "Subject to the utility limit".into(),
        _ => format!("Requires {w} × {h} free tiles"),
    };
    Some(Listing {
        name,
        benefit: build_catalog::benefit(tool)?,
        specification,
        thumbnail: build_catalog::thumbnail(slug),
        image: format!("kw://v2/art/addons/{slug}.png"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_placeable_has_one_photo_and_a_benefit() {
        let mut photos = std::collections::HashSet::new();
        for &tool in BuildTool::all_placeables() {
            let entry = listing(tool).unwrap();
            assert!(!entry.name.is_empty() && !entry.benefit.is_empty());
            assert!(!entry.specification.is_empty());
            assert!(
                photos.insert(entry.image.clone()),
                "duplicate catalog image for {tool:?}"
            );
            for image in [entry.thumbnail, entry.image] {
                let relative = match image.strip_prefix("kw://") {
                    Some(path) => Path::new(path).to_owned(),
                    None => Path::new("assets").join(image),
                };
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
