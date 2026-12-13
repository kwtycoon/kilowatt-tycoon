//! Adapt the fault lifecycle to the Bevy schedule. Keep maintenance,
//! discovery, driver departure and downtime in their original phases.
use super::{FaultConditions, Inspection, Monitoring, RestartOutcome, WearEvent};
use crate::{
    charger::Charger,
    dispatch::position,
    driver::{Driver, DriverState},
    lifecycle::{ChargerFaultEvent, DriverLeftEvent},
    site::{BelongsToSite, SiteId},
};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(SystemParam)]
pub struct ChargerOperations<'w, 's, O: Send + Sync + 'static> {
    units: Query<'w, 's, (Entity, &'static mut Charger<O>)>,
}

impl<O: Send + Sync + 'static> ChargerOperations<'_, '_, O> {
    pub fn enforce(&mut self, now: f32) {
        for (_, mut unit) in &mut self.units {
            unit.enforce_state(now);
        }
    }
    pub fn cooldown(&mut self, seconds: f32) {
        for (_, mut unit) in &mut self.units {
            unit.update_cooldowns(seconds);
        }
    }
    /// Advance restarts on the clock that started them, and report each
    /// one that ends.
    pub fn restarts(
        &mut self,
        seconds: f32,
        mut ended: impl FnMut(Entity, &mut Charger<O>, RestartOutcome),
    ) {
        for (id, mut unit) in &mut self.units {
            if let Some(outcome) = unit.advance_restart(seconds) {
                ended(id, &mut unit, outcome);
            }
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
        rng: Option<&mut dyn rand::RngCore>,
        conditions: impl Fn(SiteId) -> Option<FaultConditions<'a>>,
        mut on_event: impl FnMut(Entity, &Charger<O>, WearEvent),
    ) {
        let hours = seconds / 3600.;
        let Some(rng) = rng else {
            for (_, mut unit, owner) in &mut self.units {
                unit.advance_wear(hours, now, conditions(owner.site_id), None);
            }
            return;
        };
        // Assign successive draws to the same physical units across a
        // checkpoint. The ECS can visit restored cabinets in a new order.
        let ordered = self
            .units
            .iter_mut()
            .sort_by_key::<(&Charger<O>, &BelongsToSite), _>(|(unit, owner)| {
                (owner.site_id, position(&unit.id, unit.grid_position))
            });
        for (id, mut unit, owner) in ordered {
            let site = conditions(owner.site_id);
            if site
                .as_ref()
                .is_some_and(|s| s.pace == super::FaultPace::Quiet)
            {
                unit.next_connection_roll = None;
            } else if unit.next_connection_roll.is_none() {
                unit.next_connection_roll = Some(rand::Rng::random(rng));
            }
            if let Some(event) = unit.advance_wear(hours, now, site, Some(rng)) {
                on_event(id, &unit, event);
            }
        }
    }

    pub fn detect(
        &mut self,
        now: f32,
        policy: impl Fn(SiteId) -> Monitoring,
        mut after_inspection: impl FnMut(&mut Charger<O>),
        mut report: impl FnMut(SiteId, ChargerFaultEvent),
    ) {
        for (id, mut unit, owner) in &mut self.units {
            if unit.current_fault.is_some() {
                if let Some(event) =
                    unit.inspect_fault(id, now, policy(owner.site_id), Inspection::Tick)
                {
                    report(owner.site_id, event);
                }
                after_inspection(&mut unit);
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
            let Some(fault) = unit.current_fault else {
                continue;
            };
            if !fault.stops_charging() {
                continue;
            }
            for (id, mut driver) in &mut self.drivers {
                // An interrupted charge is billed before the driver leaves.
                if driver.state == DriverState::Charging && unit.connectors.interrupted {
                    continue;
                }
                if let Some(event) = driver.eject_on_fault(id, entity) {
                    left(event);
                }
            }
        }
    }
}
