//! One fleet manager for the company. Daily windows use the reporting
//! clock. Arrival, queueing and settlement still belong to the chosen site.
use super::*;
use crate::operations::Booking;
use std::collections::BTreeMap;

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Agreements {
    pub active: Vec<kwt_engine::fleet::ActiveFleetContract<String>>,
    terms: BTreeMap<String, (u32, f32)>,
}

impl Network {
    /// Accepted terms and their assigned station, including terminated agreements.
    /// This is a read-only view of the same contracts that drive the fleet.
    pub fn fleet_contracts(
        &self,
    ) -> impl Iterator<Item = (u32, &kwt_engine::fleet::ActiveFleetContract<String>)> {
        self.agreements.active.iter().filter_map(|c| {
            self.agreements
                .terms
                .get(&c.def.id)
                .map(|&(site, _)| (site, c))
        })
    }

    pub(super) fn subscribe(
        &mut self,
        def: &FleetContractDef,
        kwh: f32,
    ) -> Result<(), &'static str> {
        if self.draining
            || def.id.is_empty()
            || def.id.len() > 36
            || def.id.contains('/')
            || def.vehicle_types != [VehicleType::Sedan]
            || !(0.01..=crate::service::fleet_car().battery_kwh).contains(&kwh)
            || !(0.1..=2.).contains(&def.contracted_price_per_kwh)
            || ![
                def.daily_payment,
                def.penalty_per_miss,
                def.termination_fine,
            ]
            .iter()
            .all(|p| (0.0..=1_000_000.).contains(p))
            || def.max_breaches_before_termination == 0
            || !(1..=96).contains(&def.vehicles_per_day)
            || def.time_windows.iter().any(|w| {
                w.start_hour >= 24
                    || w.end_hour > 24
                    || w.start_hour == w.end_hour
                    || !(1..=96).contains(&w.vehicle_count)
            })
            || def
                .time_windows
                .iter()
                .map(|w| u64::from(w.vehicle_count))
                .sum::<u64>()
                != u64::from(def.vehicles_per_day)
        {
            return Err("invalid passenger contract");
        }
        let site = self
            .sites
            .iter()
            .find(|(_, s)| {
                def.site_archetype
                    == if s.config.layout.parking_lot() {
                        "ParkingLot"
                    } else {
                        "GasStation"
                    }
            })
            .map(|(&id, _)| id)
            .ok_or("no site with required archetype")?;
        if self.agreements.terms.contains_key(&def.id) {
            return Err("duplicate contract");
        }
        self.agreements.terms.insert(def.id.clone(), (site, kwh));
        let period = self.utc_ticks() / DAY;
        self.agreements
            .active
            .push(kwt_engine::fleet::ActiveFleetContract::new(
                def.clone(),
                period as u32 + 1,
            ));
        Ok(())
    }

    /// Settle after the last visits in this interval and before a host
    /// closes its ledger or takes a midnight checkpoint.
    pub(super) fn close_contract_day(&mut self, day: u64) {
        for c in &mut self.agreements.active {
            for (kind, amount) in [
                ("retainer", c.retainer_earned()),
                ("penalty", -c.penalties_today()),
            ] {
                if amount != 0. {
                    self.accounts
                        .post(
                            format!("contract/{}/{day}/{kind}", c.def.id),
                            (amount * 100.).round() as i64,
                        )
                        .unwrap();
                }
            }
            c.reset_daily();
        }
    }

    pub(super) fn contracts(&mut self) {
        if self.draining || !self.tick.is_multiple_of(HZ) {
            return;
        }
        let now = self.utc_ticks();
        let day = now / DAY;
        let active = &mut self.agreements.active;
        let seconds = (now % DAY / HZ) as f32;
        for c in active.iter_mut().filter(|c| !c.terminated) {
            let (site, kwh) = self.agreements.terms[&c.def.id];
            for (i, window) in c.def.time_windows.iter().enumerate() {
                let due = window.vehicles_due(seconds);
                while c.window_spawned[i] < due {
                    c.window_spawned[i] += 1;
                    c.vehicles_spawned_today += 1;
                    let id = format!("daily/{}/{day}/{i}/{}", c.def.id, c.window_spawned[i]);
                    self.fleet.entry(id.clone()).or_insert(Booking {
                        id,
                        site,
                        kwh,
                        due: self.tick,
                        price: c.def.contracted_price_per_kwh,
                        contract: Some(c.def.id.clone()),
                        dispatched: false,
                        completed: None,
                    });
                }
            }
        }
    }
}

impl Agreements {
    pub(super) fn finish(&mut self, b: &mut Booking, served: bool) {
        if b.completed.is_some() {
            return;
        }
        b.completed = Some(served);
        if let Some(id) = &b.contract
            && let Some(c) = self.active.iter_mut().find(|c| &c.def.id == id)
        {
            if served {
                c.record_charged();
            } else {
                c.record_breach();
            }
        }
    }
}
