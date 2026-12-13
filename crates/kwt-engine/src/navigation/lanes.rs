use super::*;
use crate::{
    driver::{Driver, MovementPhase, VehicleMovement},
    site::{BelongsToSite, SiteId},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RoadLayout {
    ParkingLot,
    GasStation,
    FleetDepot,
    ScooterHub,
    Marina,
    Dirtworks,
    Standard,
}

/// A moving truck is a leader to follow, not a wall. Keep parked vehicles
/// blocking and let the shared motion step maintain a rolling gap in transit.
/// At a two-sided depot prefer entering the rear apron from the entry end of
/// the lot and returning via the exit end. The opposite gate remains usable.
#[derive(bevy::ecs::system::SystemParam)]
pub struct LanePreferences<'w, 's> {
    commands: Commands<'w, 's>,
    grid: Query<'w, 's, &'static CardinalGrid>,
    vehicles: Query<
        'w,
        's,
        (
            Entity,
            &'static Driver,
            &'static BelongsToSite,
            &'static VehicleMovement,
            &'static AgentPos,
        ),
        Changed<Pathfind>,
    >,
}
impl LanePreferences<'_, '_> {
    pub fn apply<'a>(self, site: impl Fn(SiteId) -> Option<(&'a SiteGrid, RoadLayout)>) {
        let Self {
            mut commands,
            grid,
            vehicles,
        } = self;
        let Ok(grid) = grid.single() else { return };
        for (e, driver, owner, motion, pos) in &vehicles {
            commands.entity(e).try_remove::<Blocking>();
            let Some((lot, layout)) = site(owner.site_id) else {
                continue;
            };
            let mut mask = NavMask::new();
            let inbound = motion.phase == MovementPhase::Arriving;
            // A queue space needs the same access rules as a charging bay.
            // Patience and day-end release the space before requesting an exit.
            let destination = if inbound {
                driver.assigned_bay.or(driver.waiting_tile)
            } else {
                Some((pos.0.x as i32, pos.0.y as i32))
            };
            if let Some((x, y)) = destination {
                let barrier = NavMaskLayer::new();
                let discourage = |x: i32, y: i32| {
                    if lot.get_content(x, y).is_driveable() {
                        barrier
                            .insert_mask(
                                grid,
                                UVec3::new(x as u32, y as u32, 0),
                                NavCellMask::ModifyCost(192),
                            )
                            .expect("fresh navigation layer");
                    }
                };
                // A customer called forward from a waiting space (or moving
                // to another charger) should circulate inside the site. A*
                // otherwise shortcuts via the cheap public road, travelling
                // against the flow of arrivals on its way to an earlier bay.
                let circulating = inbound && pos.0.y as i32 != lot.entry_pos.1;
                if circulating {
                    for lane in 0..lot.width {
                        discourage(lane, lot.entry_pos.1);
                    }
                    // Move along a parallel aisle before turning into the
                    // stall. Crossing through a line of pull-offs can pin a
                    // customer between two others called forward at once.
                    let road = lot.entry_pos.1;
                    let from = pos.0.x as i32;
                    let far_side = lot.get_content(x, y).charger_offset() == Some((0, -1));
                    let aisle = match layout {
                        RoadLayout::FleetDepot => Some(if far_side || x < from {
                            road + 1
                        } else {
                            road + 2
                        }),
                        RoadLayout::ScooterHub => Some(if x < from { road + 1 } else { road + 3 }),
                        RoadLayout::ParkingLot => Some(if x < from { road - 4 } else { road - 5 }),
                        _ => None,
                    };
                    if let Some(aisle) = aisle {
                        let approach = match layout {
                            RoadLayout::FleetDepot if far_side => lot.entry_pos.0,
                            RoadLayout::ParkingLot if y < aisle => x - 1,
                            _ => x,
                        };
                        for lane in from.min(approach) + 1..from.max(approach) {
                            for row in road.min(aisle).min(pos.0.y as i32).min(y)
                                ..=road.max(aisle).max(pos.0.y as i32).max(y)
                            {
                                if row != aisle {
                                    discourage(lane, row);
                                }
                            }
                        }
                    }
                }
                if layout == RoadLayout::Dirtworks
                    && lot.get_content(x, y) == TileContent::QuarryBay
                {
                    // Give a three-cell chassis a full straight run on both sides
                    // of the island. Return east along the upper haul road and
                    // turn down the outside of the last lane to rejoin the exit.
                    let gate = lot.exit_pos.0;
                    for lane in 0..lot.width {
                        if lane == x || (!inbound && lane == gate) {
                            continue;
                        }
                        for row in y - 3..=y + 4 {
                            discourage(lane, row);
                        }
                    }
                    discourage(x, if inbound { y + 1 } else { y - 1 });
                } else if layout == RoadLayout::Marina {
                    // The fairway has one navigable spine. A slip is a dead end
                    // on purpose: back clear of the fingers before turning.
                    // The shoreside RV rows are pull-through. Stay on the bay
                    // axis until clear of the two-tile vehicle, then turn right.
                    if lot.get_content(x, y) == TileContent::CamperBay {
                        let approach = if inbound { -1 } else { 1 };
                        for dx in [-1, 1] {
                            for dy in 1..=2 {
                                discourage(x + dx, y + dy * approach);
                            }
                        }
                        discourage(x, y - approach);
                        if !inbound {
                            for lane in 0..lot.width {
                                if lane != x && lane != lot.exit_pos.0 {
                                    discourage(lane, y + 2);
                                }
                            }
                        }
                    }
                } else if layout == RoadLayout::FleetDepot {
                    if let Some((_, dy)) = lot.get_content(x, y).charger_offset()
                        && (y - lot.entry_pos.1) * dy < 0
                    {
                        let gate = if inbound {
                            lot.entry_pos.0
                        } else {
                            lot.exit_pos.0
                        };
                        for lane in 0..lot.width {
                            if (lane - gate).abs() > 2 {
                                discourage(lane, y + dy);
                            }
                        }
                    }
                } else if layout == RoadLayout::GasStation {
                    // The two curbside chargers at Express face the same
                    // narrow approach. Arrive along the waiting strip, leave
                    // past the shop. A queueing car can pull off at any point.
                    if let Some((curb, stop)) = lot.waiting_spaces.first().copied() {
                        for lane in 0..lot.width {
                            if (inbound && lane != curb + 1) || (!inbound && lane <= curb + 2) {
                                discourage(lane, stop - 1);
                                discourage(lane, lot.entry_pos.1 - 1);
                            }
                        }
                        // Do not drive through the waiting spaces to get
                        // to another one. Pull in from the adjacent lane.
                        for &(sx, sy) in &lot.waiting_spaces {
                            if (sx, sy) != (x, y) {
                                discourage(sx, sy);
                            }
                        }
                    }
                } else {
                    // Enter from the road's upstream side and leave downstream.
                    // Keep a soft preference so obstacles can still be bypassed.
                    let divider = x
                        + (lot.exit_pos.0 - lot.entry_pos.0).signum()
                            * if inbound { 1 } else { -1 };
                    if !circulating {
                        for row in 0..lot.height {
                            discourage(divider, row);
                        }
                    }
                    // The forecourt in Scooter Alley has a continuous apron.
                    // Use different gaps between the road and the front row
                    // to approach and leave. Otherwise even the *same bay*
                    // sends its incoming and outgoing riders head to head.
                    if layout == RoadLayout::ScooterHub && !circulating && y > lot.entry_pos.1 + 1 {
                        for lane in 0..lot.width {
                            if (lane % 2 == 0) != inbound {
                                discourage(lane, lot.entry_pos.1 + 1);
                            }
                        }
                    }
                }
                mask.add_layer(barrier).expect("fresh navigation mask");
                mask.flatten().expect("independent navigation mask");
            }
            commands.entity(e).try_insert(AgentMask(mask));
        }
    }
}
