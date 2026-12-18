//! Adapt the fault lifecycle to the Bevy schedule. Keep maintenance,
//! discovery, driver departure and downtime in their original phases.
use super::{FaultConditions, Inspection, Monitoring};
use crate::{
    charger::{Charger, FaultType},
    driver::Driver,
    lifecycle::{ChargerFaultEvent, DriverLeftEvent},
    site::{BelongsToSite, SiteId},
};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(SystemParam)]
pub struct ChargerOperations<'w, 's, O: Send + Sync + 'static> {
    units: Query<'w, 's, &'static mut Charger<O>>,
}

impl<O: Send + Sync + 'static> ChargerOperations<'_, '_, O> {
    pub fn enforce(&mut self, now: f32) {
        for mut unit in &mut self.units {
            unit.enforce_state(now);
        }
    }
    pub fn cooldown(&mut self, seconds: f32) {
        for mut unit in &mut self.units {
            unit.update_cooldowns(seconds);
        }
    }
}

#[derive(SystemParam)]
pub struct StationFaults<'w, 's, O: Send + Sync + 'static> {
    units: Query<'w, 's, (Entity, &'static mut Charger<O>, &'static BelongsToSite)>,
}

impl<O: Send + Sync + 'static> StationFaults<'_, '_, O> {
    pub fn wear<'a>(
        &mut self,
        seconds: f32,
        now: f32,
        mut rng: Option<&mut dyn rand::RngCore>,
        conditions: impl Fn(SiteId) -> Option<FaultConditions<'a>>,
        mut on_fault: impl FnMut(SiteId, &Charger<O>, FaultType),
    ) {
        let hours = seconds / 3600.;
        for (_, mut unit, owner) in &mut self.units {
            let source = rng.as_mut().map(|r| &mut **r as &mut dyn rand::RngCore);
            if let Some(fault) = unit.advance_wear(hours, now, conditions(owner.site_id), source) {
                on_fault(owner.site_id, &unit, fault);
            }
        }
    }

    pub fn detect(
        &mut self,
        now: f32,
        policy: impl Fn(SiteId) -> Monitoring,
        mut report: impl FnMut(SiteId, ChargerFaultEvent),
    ) {
        for (id, mut unit, owner) in &mut self.units {
            if unit.current_fault.is_some()
                && let Some(event) =
                    unit.inspect_fault(id, now, policy(owner.site_id), Inspection::Tick)
            {
                report(owner.site_id, event);
            }
        }
    }

    pub fn downtime(&mut self, seconds: f32) {
        let hours = seconds / 3600.;
        for (_, mut unit, _) in &mut self.units {
            if unit.current_fault.is_some() {
                unit.degrade_reliability_downtime(hours);
            }
        }
    }
}

#[derive(SystemParam)]
pub struct FaultDepartures<'w, 's, O: Send + Sync + 'static> {
    units: Query<'w, 's, (Entity, &'static Charger<O>), Changed<Charger<O>>>,
    drivers: Query<'w, 's, (Entity, &'static mut Driver)>,
}
impl<O: Send + Sync + 'static> FaultDepartures<'_, '_, O> {
    pub fn eject(&mut self, mut left: impl FnMut(DriverLeftEvent)) {
        for (entity, unit) in &self.units {
            if unit.current_fault.is_none() {
                continue;
            }
            for (id, mut driver) in &mut self.drivers {
                if let Some(event) = driver.eject_on_fault(id, entity) {
                    left(event);
                }
            }
        }
    }
}
