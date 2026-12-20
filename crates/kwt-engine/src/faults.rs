//! Charger operating state, mechanical failures and fault discovery.
//! The host chooses the clock, incident sources and monitoring contract.
use crate::{
    charger::{Charger, FaultType},
    lifecycle::ChargerFaultEvent,
    rf::LinkState,
};
use bevy::prelude::*;
use rand::Rng;

mod remote;
pub use remote::RemoteResult;
mod station;
pub use station::*;
mod wear;
pub use wear::*;

pub const STAFF_DETECTION_DELAY_SECS: f32 = 60.;

#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Copy)]
pub struct Monitoring {
    pub delay_secs: Option<f32>,
    pub staff: bool,
    /// Recovery multiplier when remote software repair is included.
    pub remote_recovery: Option<f32>,
}

#[derive(Clone, Copy)]
pub enum Inspection {
    Tick,
    /// An upgraded contract inspects existing faults immediately.
    Upgrade,
}

impl<O> Charger<O> {
    /// A charger may be physically unavailable before its fault is visible.
    pub fn inject_fault(&mut self, fault: FaultType, now: f32) {
        self.current_fault = Some(fault);
        self.fault_occurred_at = Some(now);
        self.fault_detected_at = None;
        self.fault_is_detected = false;
        self.fault_discovered = false;
        self.reboot_attempts = 0;
        self.degrade_reliability_fault(&fault);
        self.stop_session();
    }

    pub fn report_fault(&mut self, now: f32) {
        self.fault_is_detected = true;
        self.fault_discovered = true;
        self.fault_detected_at = Some(now);
    }

    /// Run before dispatch. An idle or unavailable cabinet cannot retain a
    /// power request. The physical controller owns any attached lead.
    pub fn enforce_state(&mut self, now: f32) {
        if self.connectors.instant && (!self.is_charging || !self.can_deliver_power()) {
            self.release_connector(now);
        }
        if !self.can_deliver_power() {
            self.is_charging = false;
        }
        if !self.is_charging {
            self.current_power_kw = 0.;
            self.requested_power_kw = 0.;
            self.allocated_power_kw = 0.;
        }
    }

    /// Mechanical release happens after the outlet meter closes.
    pub fn release_connector(&mut self, now: f32) {
        if self.connectors.jammed {
            return;
        }
        let Some(i) = self.connectors.engaged.take() else {
            return;
        };
        self.connectors.instant = false;
        if self.connectors.heads[i].wear() >= 1.
            && self.current_fault.is_none()
            && !self.is_charging
        {
            self.inject_fault(FaultType::CableDamage, now);
            self.connectors.damaged_head = Some(i);
        }
    }

    /// A forced jam can be armed during a charge. Only raise the incident
    /// when the driver attempts to release the lead.
    pub fn report_stuck_connector(&mut self, now: f32) {
        if self.connectors.jammed && self.current_fault.is_none() {
            self.inject_fault(FaultType::StuckConnector, now);
            self.report_fault(now);
        }
    }

    /// A latch sticks from heat and wear. The site's radio has no say in it.
    pub fn check_connector_jam(&mut self, now: f32, rng: &mut (impl Rng + ?Sized)) -> bool {
        let chance = self.effective_jam_chance();
        if chance > 0. && rng.random::<f32>() < chance {
            if self.connectors.engaged.is_some() && !self.connectors.instant {
                self.connectors.jammed = true;
                self.report_stuck_connector(now);
            } else {
                // Instant handoffs have no physical rescue operation.
                self.inject_fault(FaultType::CableDamage, now);
            }
            return true;
        }
        false
    }

    /// Detection and repair have different clocks. An early driver report
    /// suppresses a duplicate notification but preserves the remote repair delay.
    pub fn inspect_fault(
        &mut self,
        entity: Entity,
        now: f32,
        policy: Monitoring,
        inspection: Inspection,
    ) -> Option<ChargerFaultEvent> {
        let fault_type = self.current_fault?;
        // An offline charger cannot call for help or take a remote repair.
        // Only people on the lot can still notice the fault.
        let policy = match self.link {
            LinkState::Offline => Monitoring {
                staff: policy.staff,
                ..default()
            },
            _ => policy,
        };
        let elapsed = self.fault_occurred_at.map(|at| now - at);
        let due = match inspection {
            Inspection::Tick => elapsed.is_none_or(|seconds| {
                policy
                    .delay_secs
                    .or_else(|| policy.staff.then_some(STAFF_DETECTION_DELAY_SECS))
                    .is_some_and(|delay| seconds >= delay)
            }),
            Inspection::Upgrade => self.fault_is_detected || policy.delay_secs.is_some(),
        };
        if !due {
            return None;
        }

        let new = !self.fault_is_detected;
        if new {
            self.report_fault(now);
        }
        let recovery = policy
            .remote_recovery
            .filter(|_| !fault_type.requires_technician());
        if let Some(multiplier) = recovery {
            self.current_fault = None;
            self.reboot_attempts = 0;
            self.recover_reliability_fast_fix(elapsed.unwrap_or_default(), multiplier);
            self.fault_occurred_at = None;
            self.fault_detected_at = None;
            self.fault_is_detected = false;
            self.fault_discovered = false;
        }

        // Legacy saves without an occurrence timestamp are reconciled silently.
        (new && (elapsed.is_some() || matches!(inspection, Inspection::Upgrade))).then(|| {
            ChargerFaultEvent {
                charger_entity: entity,
                charger_id: self.id.clone(),
                fault_type,
                auto_remediated: recovery.is_some(),
            }
        })
    }
}
