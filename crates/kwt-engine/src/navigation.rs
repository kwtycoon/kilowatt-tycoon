//! Integration with bevy_northstar for spatial pathfinding.
//!
//! This module provides a bridge between our `SiteGrid` (tile content and layout)
//! and bevy_northstar's `Grid` (pathfinding infrastructure).

mod lanes;
use bevy::prelude::*;
use bevy_northstar::prelude::*;
pub use lanes::*;

use crate::grid::{SiteGrid, TileContent};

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
