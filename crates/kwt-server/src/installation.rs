//! Keep indexed commands and the physical outlet registers in step when
//! the host commits a sale or purchase through the game's build rules.
use super::*;
use kwt_engine::grid::SiteGrid;

impl Network {
    pub fn refit(&mut self, site: u32, grid: SiteGrid) -> Result<(), &'static str> {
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
        s.engine.refit(grid)?;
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
        let mut created = Vec::new();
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
                self.journal.push(
                    self.tick,
                    state.id,
                    Transition::ChargerInstalled(o.equipment()),
                );
                o.ledger_key = Some(format!("new-{}-{index}", state.installation));
                outlets.push(o);
                created.push(index);
            }
        }
        s.next_charger = next;
        let supervised = s.config.supervised;
        let mut obs = s.world_mut().resource_mut::<Observations>();
        obs.outlets = outlets;
        obs.active.values_mut().for_each(remap);
        // Historical observations retain the identities and indices at emission.
        // A second command in the same batch can target a fresh unit,
        // before the next PreUpdate has had a chance to configure it.
        for index in created {
            let id = s.entity(index)?;
            s.world_mut()
                .entity_mut(id)
                .insert(kwt_engine::control::OutletControl {
                    supervised,
                    ..default()
                });
        }
        Ok(())
    }
}
