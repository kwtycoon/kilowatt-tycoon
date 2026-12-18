//! Driver visits from entry to settlement and departure.
//!
//! Before connecting, drivers can see the advertised power and connector
//! standard. Hidden faults, equipment health and internal power allocations
//! are unavailable. At the site they can see free bays and reported outages.
//! After connecting they can observe their own delivered power.
//!
//! With Northstar enabled, the host runs `Entrance` once per admission
//! phase and supplies local grids and queues via `VisitSites` to `Visits`.
mod departure;
pub use departure::*;
mod events;
mod index;
mod queue;
mod schedule;
#[cfg(feature = "northstar")]
mod selection;
pub use events::*;
pub use index::*;
pub use queue::*;
pub use schedule::*;
#[cfg(feature = "northstar")]
mod spawn;
#[cfg(feature = "northstar")]
pub use spawn::*;
#[cfg(feature = "northstar")]
mod visits;
#[cfg(feature = "northstar")]
pub use visits::*;

use crate::{
    charger::Charger,
    driver::{Driver, DriverState, MovementPhase, VehiclePort},
    grid::{ChargerPadType, SiteGrid},
    site::{BelongsToSite, SiteId},
};
use bevy::prelude::*;

pub type Tile = (i32, i32);

impl SiteGrid {
    /// Check both the approach (road, trail or berth) and the inlet.
    pub fn accepts_visit(&self, bay: Tile, pad: ChargerPadType, port: VehiclePort) -> bool {
        self.get_content(bay.0, bay.1).accepts_vehicle(port.kind) && pad.accepts_port(port)
    }
}

/// Local links on one property. Pad coordinates and advertised IDs can repeat across sites.
#[derive(Clone, Copy)]
pub struct Parking<'a> {
    pub id: SiteId,
    pub grid: &'a SiteGrid,
}
impl Parking<'_> {
    pub fn charger_at_bay(&self, index: &ChargerIndex, bay: Tile) -> Option<Entity> {
        let (x, y) = self.grid.get_tile(bay.0, bay.1)?.linked_charger_pad?;
        index.get_by_position(self.id, x, y)
    }
    pub fn compatible(&self, bays: &[(i32, i32, ChargerPadType)], port: VehiclePort) -> Vec<Tile> {
        bays.iter()
            .filter(|(x, y, pad)| self.grid.accepts_visit((*x, *y), *pad, port))
            .map(|&(x, y, _)| (x, y))
            .collect()
    }
    /// A work order, open breaker or known outage takes the stall out of
    /// circulation for new arrivals. A driver already heading there retains the
    /// reservation. Hidden faults can still be discovered at the charger.
    pub fn reserve_service_bays<O: Send + Sync + 'static>(
        &self,
        chargers: &Query<(Entity, &Charger<O>, &BelongsToSite), Without<Driver>>,
        occupied: &mut Vec<(i32, i32)>,
    ) {
        occupied.extend(chargers.iter().filter_map(|(_, c, b)| {
            if b.site_id != self.id {
                return None;
            }
            let reported = c.current_fault.is_some() && (c.fault_is_detected || c.fault_discovered);
            if c.reserved_for_service() || c.is_disabled || c.rack_offline() || reported {
                self.linked_bay(c)
            } else {
                None
            }
        }));
    }

    pub fn linked_bay<O>(&self, c: &Charger<O>) -> Option<(i32, i32)> {
        let (x, y) = c.grid_position?;
        let tile = self.grid.get_tile(x, y)?;
        tile.linked_parking_bay
            .or_else(|| tile.content.is_parking().then_some((x, y)))
    }
}
/// Fill the nearest equally rated spaces from the far end. A convoy
/// following the same route can peel off in sequence without stacking up
/// behind a rider braking at the first slot. The final booking takes the
/// shortest approach. Only reserve the one bay being assigned now.
pub fn convoy_bay(
    entry: (i32, i32),
    remaining: u32,
    candidates: impl Iterator<Item = (i32, i32, f32)>,
) -> Option<(i32, i32)> {
    let mut bays: Vec<_> = candidates.collect();
    let distance = |x: i32, y: i32| entry.0.abs_diff(x) + entry.1.abs_diff(y);
    bays.sort_unstable_by(|&(x, y, a), &(u, v, b)| {
        b.total_cmp(&a)
            .then_with(|| (distance(x, y), y, x).cmp(&(distance(u, v), v, u)))
    });
    let rating = bays.first()?.2;
    bays.into_iter()
        .take(remaining as usize)
        .take_while(|&(_, _, kw)| kw == rating)
        .last()
        .map(|(x, y, _)| (x, y))
}
