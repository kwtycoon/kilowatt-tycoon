//! Integration with bevy_northstar for spatial pathfinding.
//!
//! This module provides a bridge between our `SiteGrid` (tile content and layout)
//! and bevy_northstar's `Grid` (pathfinding infrastructure).

use bevy::prelude::*;
use bevy_northstar::prelude::*;

use crate::resources::site_grid::{SiteGrid, TileContent};

/// Creates a new bevy_northstar CardinalGrid from a SiteGrid.
///
/// The CardinalGrid is used for efficient spatial pathfinding (HPA*).
/// Vehicles can only move in 4 cardinal directions (no diagonal movement).
pub fn create_northstar_grid(site_grid: &SiteGrid) -> CardinalGrid {
    // Northstar's hierarchy only builds complete chunks. With the authored
    // 30×21 maps, truncating the last chunk would strand the exit at x=28.
    // Pad the navigation grid only. The TMX, camera and world offsets retain
    // their original dimensions and no vehicle can use the padding.
    const CHUNK: u32 = 4;
    let size = |n: i32| (n as u32).next_multiple_of(CHUNK);
    let settings = GridSettingsBuilder::new_2d(size(site_grid.width), size(site_grid.height))
        .chunk_size(CHUNK)
        // Northstar plans around stationary blockers. Moving traffic
        // yields at merges in northstar_move_vehicles using the actual
        // footprint and between-cell distance instead of tile detours.
        .build();

    let mut grid = CardinalGrid::new(&settings);

    sync_grid_nav(&mut grid, site_grid);

    grid.build();
    grid
}

/// Syncs the navigation data from a SiteGrid to a CardinalGrid.
///
/// Call this after modifying the SiteGrid layout, then call `grid.build()`
/// to rebuild the HPA* hierarchy.
pub fn sync_grid_nav(grid: &mut CardinalGrid, site_grid: &SiteGrid) {
    for x in 0..grid.width() {
        for y in 0..grid.height() {
            let nav = navigation_cost(site_grid, x as i32, y as i32);
            grid.set_nav(UVec3::new(x, y, 0), nav);
        }
    }
}

/// Keep traffic on the entry lane and open aisles as long as possible.
/// A direct approach leaves the tail of a bus clear of adjacent stalls.
/// Narrow curbside bays without an open end remain accessible from the side.
fn navigation_cost(grid: &SiteGrid, x: i32, y: i32) -> Nav {
    let cell = grid.get_content(x, y);
    // Scooter Alley paints its entrance road with the same concrete
    // variants as the forecourt. Follow the authored access points.
    if y == grid.entry_pos.1 && y == grid.exit_pos.1 && cell.is_driveable() {
        return Nav::Passable(1);
    }
    if cell.is_public_road() {
        return if y == grid.entry_pos.1 || y == grid.exit_pos.1 {
            Nav::Passable(1)
        } else {
            Nav::Passable(2)
        };
    }
    if !cell.is_driveable() {
        return tile_content_to_nav(cell);
    }
    if [-1, 1]
        .into_iter()
        .any(|dx| grid.get_content(x + dx, y).is_parking())
    {
        return Nav::Passable(64);
    }
    if [-1, 1].into_iter().any(|dy| {
        (-1..=1).any(|dx| grid.get_content(x + dx, y + dy).charger_offset() == Some((0, dy)))
    }) {
        return Nav::Passable(7);
    }
    if y == grid.height - 1 || y == 0 {
        return Nav::Passable(2);
    }
    tile_content_to_nav(cell)
}

/// Converts a TileContent to a bevy_northstar Nav value.
fn tile_content_to_nav(content: TileContent) -> Nav {
    if content.is_public_road() {
        Nav::Passable(1)
    } else if content.is_driveable() {
        Nav::Passable(3)
    } else if content.is_parking() {
        Nav::Passable(160)
    } else {
        Nav::Impassable
    }
}

/// Tracks the SiteGrid revision for efficient CardinalGrid rebuilds.
///
/// This component is paired with a `CardinalGrid` on the same entity.
/// The rebuild system checks if `SiteGrid.revision` has changed and
/// only rebuilds the grid when necessary.
#[derive(Component)]
pub struct GridSyncRevision {
    /// The SiteGrid revision we last synced from
    pub last_synced: u64,
}

impl GridSyncRevision {
    /// Creates a new revision tracker.
    pub fn new(revision: u64) -> Self {
        Self {
            last_synced: revision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn test_create_northstar_grid() {
        let site_grid = SiteGrid::default();
        let grid = create_northstar_grid(&site_grid);

        // Check dimensions match
        assert_eq!(grid.width(), site_grid.width as u32);
        assert_eq!(grid.height(), site_grid.height as u32);

        // Entry and exit should be passable (they're road tiles)
        assert!(grid.is_passable(UVec3::new(
            site_grid.entry_pos.0 as u32,
            site_grid.entry_pos.1 as u32,
            0
        )));
        assert!(grid.is_passable(UVec3::new(
            site_grid.exit_pos.0 as u32,
            site_grid.exit_pos.1 as u32,
            0
        )));
    }

    #[test]
    fn test_tile_content_to_nav() {
        // Driveable tiles should be passable
        assert!(matches!(
            tile_content_to_nav(TileContent::Road),
            Nav::Passable(_)
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::Lot),
            Nav::Passable(_)
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::Entry),
            Nav::Passable(_)
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::Exit),
            Nav::Passable(_)
        ));

        // Parking bays should be passable (vehicles drive into them)
        assert!(matches!(
            tile_content_to_nav(TileContent::ParkingBayNorth),
            Nav::Passable(_)
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::ParkingBaySouth),
            Nav::Passable(_)
        ));

        // Non-driveable tiles should be impassable
        assert!(matches!(
            tile_content_to_nav(TileContent::Grass),
            Nav::Impassable
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::TransformerPad),
            Nav::Impassable
        ));
        assert!(matches!(
            tile_content_to_nav(TileContent::StoreWall),
            Nav::Impassable
        ));
    }
}
