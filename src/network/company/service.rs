//! Station automation uses the same shared calendar as a manual call.
//! Quotes belong to physical repair requests and survive travel and retries.
use super::*;
use kwt_engine::{
    charger::FaultType,
    faults::Inspection,
    headless::{LabourPercent, StationRepairs},
    technician::RepairRequestId,
};
use kwt_server::operations::Status;

impl Company {
    pub(super) fn quote_repair(&mut self, site: u32, incident: u64) {
        let Some(station) = self.network.sites.get_mut(&site) else {
            return;
        };
        let hero = &self.campaign.heroes[&site];
        let Some((outlet, unit)) = station
            .observations()
            .outlets
            .iter()
            .enumerate()
            .find(|(i, _)| station.incident(*i) == Some(incident))
        else {
            return;
        };
        let previous = hero
            .serviced
            .contains(&unit.charger_id.serial)
            .then_some(hero.kind);
        let watching = station
            .entity(outlet)
            .is_ok_and(|entity| hero.assignment.guards(SiteId(site), entity));
        let quote = TechnicianRate::for_service(previous, Some(hero.kind), watching);
        let mut registry = station.world_mut().resource_mut::<StationRepairs>();
        if let Some(request) = registry.get_mut(RepairRequestId(incident)) {
            request
                .field_rate
                .get_or_insert(LabourPercent((quote.multiplier() * 100.).round() as u16));
        }
    }

    /// Inspect the existing installation as soon as a monitoring contract
    /// starts. The regular fault system handles future discoveries.
    pub(super) fn inspect_upgrade(&mut self, site: u32) {
        let station = self.network.sites.get_mut(&site).unwrap();
        let now = station.tick() as f32 / HZ as f32;
        let policy = station.site().monitoring;
        let mut changed = Vec::new();
        for index in 0..station.observations().outlets.len() {
            let outlet = &station.observations().outlets[index];
            if outlet.active_fault.is_none() {
                continue;
            }
            let charger = outlet.charger_id;
            let Ok(entity) = station.entity(index) else {
                continue;
            };
            if let Some(mut c) = station.world_mut().get_mut::<Charger>(entity) {
                c.inspect_fault(entity, now, policy, Inspection::Upgrade);
                changed.push(charger);
            }
        }
        for charger in changed {
            // Each id came from the same checked installation above.
            let _ = self.network.refresh_charger(charger);
        }
    }

    pub(super) fn automatic_service(&mut self) {
        let mut needed = Vec::new();
        for (&id, station) in &self.network.sites {
            if !station.site().policy.repair.auto_dispatch {
                continue;
            }
            for (index, unit) in station.observations().outlets.iter().enumerate() {
                let Some(fault) = unit.active_fault.filter(|_| unit.fault_reported) else {
                    continue;
                };
                let Some(incident) = station.incident(index) else {
                    continue;
                };
                if fault == FaultType::StuckConnector
                    && station
                        .entity(index)
                        .is_ok_and(|e| self.campaign.heroes[&id].assignment.guards(SiteId(id), e))
                {
                    continue;
                }
                // Respect manual dispatch, cancellation, and host scheduling.
                if self.network.calendar.orders.values().any(|job| {
                    job.site == id && job.incident == incident && job.status != Status::NeedsRetry
                }) {
                    continue;
                }
                needed.push((unit.charger_id, incident));
            }
        }
        for (charger, incident) in needed {
            if self.network.dispatch_repair(charger, incident, 1).is_ok() {
                self.quote_repair(charger.location.0, incident);
                self.campaign.game.record_dispatch();
            }
        }
    }
}
