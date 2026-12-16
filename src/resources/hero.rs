//! Arrival-only assignment of the operator at a particular cabinet.
//! Walking, selection and visual presentation belong to the client.
use super::{RepairRequestId, SiteId, SiteState};
use crate::components::{Charger, FaultType};
use bevy::prelude::*;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HeroActivity {
    #[default]
    Idle,
    #[serde(alias = "Assisting")]
    Guarding,
    Waiting,
    Repairing,
    NeedsFunds,
    /// Walking the last step or seating the tester. Work has yet to start.
    Preparing,
}

#[derive(Resource, Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HeroAssignment {
    #[serde(skip)]
    target: Option<(SiteId, Entity)>,
    pub activity: HeroActivity,
    /// Work in seconds at normal speed, excluding time waiting for access.
    pub elapsed: f32,
    pub duration: f32,
    pub cost: f32,
    pub(crate) requested: bool,
    pub(crate) fault: Option<(FaultType, Option<f32>)>,
    pub(crate) request: Option<RepairRequestId>,
}

impl HeroAssignment {
    pub(crate) fn reattach(&mut self, site: SiteId, charger: Entity) {
        self.target = Some((site, charger));
    }

    pub fn target(&self) -> Option<(SiteId, Entity)> {
        self.target
    }

    pub fn guards(&self, site: SiteId, charger: Entity) -> bool {
        self.target == Some((site, charger))
    }

    pub fn assign(&mut self, site: SiteId, charger: Entity) {
        if !self.guards(site, charger) {
            *self = Self {
                target: Some((site, charger)),
                activity: HeroActivity::Guarding,
                ..default()
            };
        }
    }

    /// Request a single fix. Calling assign alone never authorizes a purchase.
    pub fn assign_repair(&mut self, site: SiteId, charger: Entity) {
        self.assign(site, charger);
        self.requested = true;
    }

    pub(crate) fn guard_only(&mut self) {
        *self = Self {
            target: self.target,
            activity: HeroActivity::Guarding,
            ..default()
        };
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn progress(&self) -> f32 {
        if self.duration > 0. {
            (self.elapsed / self.duration).clamp(0., 1.)
        } else {
            0.
        }
    }

    pub fn releasing_connector(&self) -> bool {
        self.activity == HeroActivity::Repairing
            && matches!(self.fault, Some((FaultType::StuckConnector, _)))
    }

    /// The same hardware parts prices used by the service team.
    pub fn repair_cost(charger: &Charger) -> Option<f32> {
        let fault = charger
            .current_fault
            .filter(FaultType::requires_technician)?;
        Some(fault.parts_price(charger.cable_replacement_cost()))
    }

    pub fn quote(site: &SiteState, charger: &Charger) -> Option<f32> {
        Some(
            Self::repair_cost(charger)?
                * site
                    .service_strategy
                    .warranty_tier
                    .parts_cost_multiplier(charger.current_fault?),
        )
    }
}
