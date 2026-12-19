pub use kwt_engine::navigation::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::TileContent;
    use bevy::prelude::*;
    use bevy_northstar::prelude::*;

    #[test]
    fn every_authored_bay_has_an_entry_and_exit_route_without_leaving_the_map() {
        use crate::data::tiled_loader::{build_site_grid_from_map, extract_template_from_map};
        use bevy_ecs_tiled::prelude::tiled;

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/maps");
        let cell = |(x, y): (i32, i32)| UVec3::new(x as u32, y as u32, 0);
        for (file, count) in [
            ("01_first_street.tmx", 8),
            ("02_quick_charge_express.tmx", 2),
            ("03_central_fleet_plaza.tmx", 24),
            ("04_scooter_alley.tmx", 36),
            ("05_breakwater_marina.tmx", 12),
            ("06_dirtworks_depot.tmx", 6),
            ("07_frostpeak_resort.tmx", 10),
            ("08_canal_street.tmx", 4),
        ] {
            let map = tiled::Loader::new().load_tmx_map(root.join(file)).unwrap();
            let layout = extract_template_from_map(&map)
                .unwrap()
                .initial_layout
                .unwrap();
            let entry = layout.entry_pos.unwrap();
            let exit = layout.exit_pos.unwrap();
            let site = build_site_grid_from_map(&map, entry, exit);
            let grid = create_northstar_grid(&site);
            let bays = site.get_parking_bays();
            assert_eq!(bays.len(), count, "{file}");
            for bay in bays {
                use crate::components::VehicleType;
                let vehicle = match site.get_content(bay.0, bay.1) {
                    TileContent::BoatSlip => VehicleType::Speedboat,
                    TileContent::CamperBay => VehicleType::CamperVan,
                    TileContent::SledBay => VehicleType::Snowmobile,
                    TileContent::QuarryBay => VehicleType::HaulTruck,
                    _ => VehicleType::Sedan,
                };
                for (start, end) in [
                    (site.vehicle_entry(vehicle), bay),
                    (bay, site.vehicle_exit(vehicle)),
                ] {
                    let route = grid
                        .pathfind(&mut PathfindArgs::new(cell(start), cell(end)))
                        .unwrap_or_else(|| panic!("{file}: no path {start:?} -> {end:?}"));
                    assert_eq!(route.path().last(), Some(&cell(end)));
                    let path = grid
                        .pathfind(&mut PathfindArgs::new(cell(start), cell(end)).astar())
                        .unwrap();
                    assert_eq!(path.path().last(), Some(&cell(end)));
                    for step in path.path() {
                        if *step != cell(end) {
                            assert!(
                                !site.get_content(step.x as i32, step.y as i32).is_parking(),
                                "{file} crossed another stall at {step:?}, {start:?} -> {end:?}"
                            );
                        }
                    }
                    if file == "03_central_fleet_plaza.tmx" {
                        // The last two cells ahead of the cab must already
                        // be straight so the rear axle clears adjacent bays.
                        let (dx, dy) = site.get_content(bay.0, bay.1).charger_offset().unwrap();
                        for n in [1, 2] {
                            let expected = cell((bay.0 - n * dx, bay.1 - n * dy));
                            let i = if end == bay {
                                path.path().len() - 1 - n as usize
                            } else {
                                n as usize - 1
                            };
                            assert_eq!(
                                path.path()[i],
                                expected,
                                "lateral truck route {start:?} -> {end:?}"
                            );
                        }
                    }
                    assert!(
                        route
                            .path()
                            .iter()
                            .all(|p| p.x < map.width && p.y < map.height)
                    );
                }
            }
            for x in 0..grid.width() {
                for y in 0..grid.height() {
                    if x >= map.width || y >= map.height {
                        assert!(!grid.is_passable(UVec3::new(x, y, 0)));
                    }
                }
            }
        }
    }
}
