//! Keep indexed commands and the physical outlet registers in step when
//! the host commits a sale or purchase through the game's build rules.
use super::*;
use kwt_engine::grid::SiteGrid;

impl Network {
    pub fn refit(&mut self, site: u32, grid: SiteGrid) -> Result<(), &'static str> {
        self.refit_with(site, grid, &[])
    }

    /// Publish the new installation, its cable kits and the corresponding
    /// outlet registers as one change. A rejected edit emits no events.
    pub fn refit_with(
        &mut self,
        site: u32,
        grid: SiteGrid,
        cabinets: &[ChargerSetup],
    ) -> Result<(), &'static str> {
        let s = self.sites.get_mut(&site).ok_or("unknown site")?;
        let old = s.site().pads.clone();
        let mut next = s.next_charger;
        if s.observations().outlets.iter().any(|o| {
            o.reservation.is_some()
                && grid
                    .get_tile(o.pad.0, o.pad.1)
                    .and_then(|tile| tile.charger_type)
                    .is_none()
        }) {
            return Err("cabinet reserved");
        }
        let new_units = grid
            .iter_tiles()
            .filter(|(pad, tile)| {
                tile.content == kwt_engine::grid::TileContent::ChargerPad
                    && tile.charger_type.is_some()
                    && !old.contains(pad)
            })
            .count();
        next.checked_add(new_units as u64)
            .ok_or("charger serial exhausted")?;
        s.engine
            .refit_with(grid, Some(s.config.supervised), cabinets)?;
        // All fallible checks are complete before the first journal entry.
        let state = s.site();
        let indices: Vec<_> = old
            .iter()
            .map(|pad| state.pads.iter().position(|p| p == pad))
            .collect();
        for (i, new_index) in indices.iter().enumerate() {
            if new_index.is_none() {
                self.journal.push(
                    self.tick,
                    state.id,
                    Transition::ChargerRemoved {
                        charger: s.observations().outlets[i].charger_id,
                    },
                );
            }
        }
        let remap = |visit: &mut Visit| {
            visit.outlet = visit.outlet.and_then(|i| indices.get(i).copied().flatten());
        };
        for order in self.calendar.orders.values_mut().filter(|o| o.site == site) {
            if let Some(index) = indices.get(order.outlet).copied().flatten() {
                order.outlet = index;
            }
        }
        let mut outlets = Vec::with_capacity(state.pads.len());
        let mut unpowered = Vec::new();
        for (index, &pad) in state.pads.iter().enumerate() {
            if let Some(i) = old.iter().position(|p| *p == pad) {
                let mut o = s.observations().outlets[i].clone();
                if i != index {
                    o.ledger_key.get_or_insert_with(|| i.to_string());
                }
                outlets.push(o);
            } else {
                let id = ChargerId {
                    location: state.id,
                    serial: next,
                };
                next += 1;
                let mut o = Outlet::installed(id, &state.grid, pad);
                if s.observations().main_breaker_open {
                    unpowered.push(index);
                }
                if let Some(setup) = cabinets.iter().find(|setup| setup.pad == pad) {
                    o.finish = setup.finish;
                }
                self.journal.push(
                    self.tick,
                    state.id,
                    Transition::ChargerInstalled(o.equipment()),
                );
                o.ledger_key = Some(format!("new-{}-{index}", state.installation));
                outlets.push(o);
            }
        }
        s.next_charger = next;
        let mut obs = s.world_mut().resource_mut::<Observations>();
        obs.outlets = outlets;
        obs.active.values_mut().for_each(remap);
        for i in unpowered {
            s.set_supply(i, s.entity(i).expect("newly installed charger"), true, None);
        }
        self.journal.collect(s);
        // Historical observations retain the identities and indices at emission.
        Ok(())
    }
}
