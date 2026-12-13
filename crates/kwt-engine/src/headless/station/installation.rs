//! Reconcile a host-approved equipment purchase or sale between two ticks.
//! Cars, meters, requests and the station clock stay in the same world.
use super::*;
use crate::{control::OutletControl, equipment::ChargerSetup};
use crate::{
    driver::Driver, equipment::InstalledPad, grid::TileContent, navigation::sync_grid_nav,
    technician::Technician,
};
use bevy::ecs::world::CommandQueue;
use bevy_northstar::prelude::CardinalGrid;
use std::collections::{BTreeMap, BTreeSet};

/// Restore the original ids before the index hooks see any cabinets.
/// After a sale they need not be consecutive or in map order.
#[derive(Resource)]
pub(super) struct UnitIds(pub BTreeMap<(i32, i32), String>);

pub(super) fn pads(grid: &SiteGrid) -> BTreeSet<(i32, i32)> {
    grid.iter_tiles()
        .filter_map(|(pad, tile)| {
            (tile.content == TileContent::ChargerPad && tile.charger_type.is_some()).then_some(pad)
        })
        .collect()
}

pub(super) fn same_lot(base: &SiteGrid, next: &SiteGrid) -> bool {
    (base.width, base.height, base.entry_pos, base.exit_pos)
        == (next.width, next.height, next.entry_pos, next.exit_pos)
        && base.iter_tiles().all(|((x, y), tile)| {
            next.get_tile(x, y).is_some_and(|other| {
                // The road network and authored parking spaces are immutable.
                !(tile.content.is_parking() || tile.content.is_public_road())
                    || tile.content == other.content
            })
        })
        && next.iter_tiles().all(|((x, y), _)| base.is_valid(x, y))
}

impl Station {
    /// The caller owns build rules and pricing. Refuse removal of a unit
    /// referenced by any visit, job or unresolved repair. The caller can
    /// first withdraw it and allow the current customer to finish.
    pub fn refit(&mut self, grid: SiteGrid) -> Result<(), &'static str> {
        self.refit_with(grid, None, &[])
    }

    /// Commit a refit with preconfigured cabinets. A managed station supplies
    /// its admission mode so the first command at this tick sees a live outlet.
    /// Unmanaged stations omit the control component.
    pub fn refit_with(
        &mut self,
        mut grid: SiteGrid,
        supervised: Option<bool>,
        cabinets: &[ChargerSetup],
    ) -> Result<(), &'static str> {
        let site = self.site();
        if !installation::same_lot(&site.grid, &grid) {
            return Err("invalid lot geometry");
        }
        let installation = site
            .installation
            .checked_add(1)
            .ok_or("too many equipment changes")?;
        let lot = SiteInstallation {
            site_id: site.id,
            root: site.root.ok_or("station has not started")?,
        };
        let mut remaining = pads(&grid);
        let mut ordered = Vec::new();
        let mut removed = Vec::new();
        for &(x, y) in &site.pads {
            if remaining.remove(&(x, y)) {
                if site.grid.get_tile(x, y).and_then(|t| t.charger_type)
                    != grid.get_tile(x, y).and_then(|t| t.charger_type)
                {
                    return Err("sell the old cabinet first");
                }
                ordered.push((x, y));
            } else {
                let id = self
                    .world()
                    .resource::<ChargerIndex>()
                    .get_by_position(site.id, x, y)
                    .ok_or("unknown cabinet")?;
                removed.push(id);
            }
        }
        // A kit may only target a new cabinet, once. Check this before
        // reserving entities, changing navigation or removing old equipment.
        let mut options = BTreeMap::new();
        for setup in cabinets {
            let (x, y) = setup.pad;
            if !remaining.contains(&setup.pad)
                || grid.get_tile(x, y).and_then(|tile| tile.charger_type) != Some(setup.model)
                || setup.finish > 2
                || options.insert(setup.pad, setup).is_some()
            {
                return Err("invalid cabinet setup");
            }
        }
        ordered.extend(remaining);
        let w = self.app.world_mut();
        for &id in &removed {
            let c = w.get::<Charger>(id).ok_or("missing cabinet")?;
            if c.is_charging
                || c.isolated
                || c.connectors.engaged.is_some()
                || c.connectors.service
                || c.current_fault.is_some()
                || w.resource::<TechnicianState>().is_charger_queued(id)
                || w.resource::<StationRepairs>()
                    .active_for_charger(id)
                    .is_some()
                || w.query::<&Driver>()
                    .iter(w)
                    .any(|d| d.assigned_charger == Some(id))
                // The work order settles only once the technician has left.
                || w.query::<&Technician>()
                    .iter(w)
                    .any(|t| t.target_charger == id)
            {
                return Err("cabinet still in use");
            }
        }
        // A saved or staged grid carries no trustworthy local entity ids.
        let previous = w.resource::<StationSite>();
        for bank in &mut grid.transformers {
            bank.entity = previous
                .grid
                .get_transformer_at(bank.pos.0, bank.pos.1)
                .filter(|p| p.kva == bank.kva)
                .and_then(|p| p.entity);
        }
        let failures = w.resource::<FaultRolls>().0.is_some();
        let mut units = w.query::<(Entity, &Charger, &BelongsToSite, Option<&InstalledPad>)>();
        let mut banks = w.query::<(Entity, &Transformer)>();
        let mut queue = CommandQueue::default();
        let mut commands = Commands::new(&mut queue, w);
        for (model, mut c) in lot.reconcile_chargers(&mut commands, &grid, units.iter(w), |_| false)
        {
            if !failures {
                c.connector_jam_chance = 0.;
            }
            if let Some(setup) = c.grid_position.and_then(|pad| options.get(&pad)) {
                c.fit_cable_kit(setup.finish, setup.swivel);
                c.video_ad_enabled = setup.video_ad_enabled;
            }
            let id = lot.spawn_charger(&mut commands, model, c);
            commands.entity(id).insert(Binding::default());
            if let Some(supervised) = supervised {
                commands.entity(id).insert(OutletControl {
                    supervised,
                    ..default()
                });
            }
        }
        lot.reconcile_transformers(&mut commands, &mut grid, banks.iter(w));
        let mut nav = w
            .get_mut::<CardinalGrid>(lot.root)
            .ok_or("station navigation unavailable")?;
        sync_grid_nav(&mut nav, &grid);
        // Northstar refuses every route until an edited grid is rebuilt.
        nav.build();
        queue.apply(w);
        for id in removed {
            self.periods.previous.remove(&id);
        }
        let mut site = w.resource_mut::<StationSite>();
        site.installation = installation;
        site.grid = grid;
        site.radio.retain(&ordered);
        site.pads = ordered;
        Ok(())
    }
}
