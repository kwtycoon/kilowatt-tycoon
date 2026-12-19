//! The three-dimensional stall stripes are also construction targets. Keep their
//! dimensions and hit tests together so the pointer cannot spill into a lane.
#[cfg(feature = "graphics")]
use crate::resources::TILE_SIZE;
use crate::resources::{SiteArchetype, SiteGrid, TileContent::*};
#[cfg(feature = "graphics")]
use bevy::prelude::*;

#[cfg(feature = "graphics")]
use super::SiteProjection;

pub const HALF_WIDTH: f32 = 1.756;
pub const HEAD: f32 = 2.84;
pub const MOUTH: f32 = 2.67;

/// Distances in metres from a parking-bay centre towards and away from the pad.
/// Extend freight shoulders only across consecutive, unoccupied private apron.
pub fn stall_extent(grid: &SiteGrid, i: i32, j: i32, kind: SiteArchetype) -> (f32, f32) {
    match grid.get_content(i, j) {
        // Bow to the quay, stern floating beyond the leading tile.
        BoatSlip => return (1.94, 5.88),
        // Measure along the lane, not out from the side-mounted cabinet.
        CamperBay => return (3.42, 5.72),
        SledBay => return (2.15, 2.15),
        QuarryBay => return (4.75, 10.80),
        _ => {}
    }
    let Some((_, dy)) = grid.get_content(i, j).charger_offset() else {
        return (1.92, 1.92);
    };
    let toward = grid.get_content(i, j + dy);
    let away = grid.get_content(i, j - dy);
    let head = if matches!(toward, ChargerPad | WheelStop | Lot) {
        HEAD
    } else {
        1.91
    };
    let mouth = if kind == SiteArchetype::FleetDepot && away == Lot {
        if grid.get_content(i, j - 2 * dy) == Lot {
            7.84
        } else {
            5.89
        }
    } else if grid.is_valid(i, j - dy)
        && (matches!(away, Grass | Empty) || (away.is_driveable() && !away.is_public_road()))
    {
        MOUTH
    } else {
        1.91
    };
    (head, mouth)
}

/// A public street, the gap between two spaces and the aisle beyond the stripes
/// all miss. Test just this column and the two cells either side of the ray.
/// A pad shared by two opposing stalls can only be offered to the stall that
/// construction would actually choose. Never redirect to a neighbouring unit.
#[cfg(feature = "graphics")]
pub(crate) fn pad_at(grid: &SiteGrid, kind: SiteArchetype, point: Vec2) -> Option<(i32, i32)> {
    let (x, y) = SiteGrid::world_to_grid(point);
    if !grid.is_valid(x, y) {
        return None;
    }
    if grid.charger_bay_for_pad(x, y).is_some() {
        return Some((x, y));
    }
    let scale = SiteProjection::TILE_METERS / TILE_SIZE;
    let center = SiteGrid::grid_to_world(x, y);
    if (point.x - center.x).abs() * scale > HALF_WIDTH {
        return None;
    }
    [0, -1, 1, -2, 2].into_iter().find_map(|delta| {
        let j = y + delta;
        let (dx, dy) = grid.get_content(x, j).charger_offset()?;
        let along = (point.y - SiteGrid::grid_to_world(x, j).y)
            * scale
            * if dx != 0 { 1. } else { dy as f32 };
        let (head, mouth) = stall_extent(grid, x, j, kind);
        ((-mouth..=head).contains(&along)
            && grid.charger_bay_for_pad(x + dx, j + dy) == Some((x, j)))
        .then_some((x + dx, j + dy))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::ChargerPadType;

    #[test]
    fn aiming_at_paint_reaches_the_pad_without_claiming_the_aisle() {
        let kind = SiteArchetype::FleetDepot;
        for (content, dy) in [(ParkingBaySouth, 1), (ParkingBayNorth, -1)] {
            let mut grid = SiteGrid::new(8, 12);
            grid.set_tile_content(3, 5, content);
            let pad = (3, 5 + dy);
            grid.set_tile_content(pad.0, pad.1, ChargerPad);
            for k in 1..=3 {
                grid.set_tile_content(3, 5 - k * dy, Lot);
            }
            let at = |x: f32, towards: f32| {
                SiteGrid::grid_to_world(3, 5)
                    + vec2(x, towards * dy as f32) * (TILE_SIZE / SiteProjection::TILE_METERS)
            };
            for distance in [-7.81, -3., -1.97, 0., 1.19, 4.] {
                assert_eq!(pad_at(&grid, kind, at(1.75, distance)), Some(pad));
            }
            assert_eq!(pad_at(&grid, kind, at(1.77, 0.)), None);
            assert_eq!(pad_at(&grid, kind, at(0., -7.89)), None);
            assert_eq!(pad_at(&grid, SiteArchetype::ParkingLot, at(0., -3.)), None);
            grid.set_tile_content(3, 5 - 2 * dy, TransformerPad);
            assert_eq!(pad_at(&grid, kind, at(0., -6.)), None);
            assert_eq!(pad_at(&grid, kind, at(0., -5.85)), Some(pad));
            grid.place_charger(3, 5, ChargerPadType::L2).unwrap();
            assert_eq!(pad_at(&grid, kind, at(0., 0.)), None);
        }
    }
}
