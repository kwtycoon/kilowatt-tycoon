//! Local utility periods close independently of an open customer's receipt.
use super::*;
use std::collections::BTreeMap;

/// Per-visit energy already attributed to earlier periods. When the customer
/// eventually pays, move just that portion from open to settled in each one.
#[derive(Default)]
pub(super) struct Carry(BTreeMap<String, Vec<(usize, f64)>>);

impl Station {
    pub(super) fn midnight(&mut self) {
        let world = self.app.world_mut();
        let mut sites = world.resource_mut::<MultiSiteManager>();
        let site = sites.active_site_mut().unwrap();
        self.periods.push(std::mem::take(&mut site.utility_meter));
        site.grid_events.reset_daily();
        let period = self.periods.len() - 1;
        for d in world.query::<&Driver>().iter(world) {
            if d.charge_received_kwh > 0.
                && !matches!(
                    d.state,
                    DriverState::Complete | DriverState::Leaving | DriverState::LeftAngry
                )
            {
                let carry = self.carry.0.entry(d.evcc_id.clone()).or_default();
                let old: f64 = carry.iter().map(|(_, k)| k).sum();
                carry.push((period, f64::from(d.charge_received_kwh) - old));
            }
        }
        self.rebase_starts(-86400.);
    }

    pub(super) fn rebase_starts(&mut self, change: f32) {
        let world = self.app.world_mut();
        for mut c in world.query::<&mut Charger>().iter_mut(world) {
            if let Some(start) = &mut c.session_start_game_time {
                *start += change;
            }
        }
    }
    pub(super) fn reconcile(&mut self) {
        if self.carry.0.is_empty() {
            return;
        }
        let w = self.app.world_mut();
        let mut settled = 0.;
        for c in w.query::<&Charger>().iter(w) {
            let Some(r) = &c.receipt else {
                continue;
            };
            if let Some(rows) = self.carry.0.remove(&r.evcc_id) {
                for (index, kwh) in rows {
                    let e = &mut self.periods[index].energy;
                    e.open = (e.open - kwh).max(0.);
                    e.settled += kwh;
                    settled += kwh;
                }
            }
        }
        let mut sites = w.resource_mut::<MultiSiteManager>();
        let e = &mut sites.active_site_mut().unwrap().utility_meter.energy;
        e.settled -= settled;
        e.open = e.unsettled_kwh().min(e.open);
    }
}
