//! Charger operating state, mechanical failures and fault discovery.
//! The host chooses the clock, incident sources and monitoring contract.
use crate::{
    charger::{Charger, FaultType},
    lifecycle::ChargerFaultEvent,
    rf::LinkState,
};
use bevy::prelude::*;
use rand::Rng;

mod connection;
pub use connection::{ConnectionResult, Handshake};
mod rates;
pub use rates::{FaultPace, FaultRates};
mod remote;
pub use remote::{Recovery, RemoteResult, Restart, RestartOutcome, VISIBLE_RESTART_SECS};
mod spec;
pub use spec::{Cover, FaultSpec, Fix, Part};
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
        self.recovery = Recovery::default();
        self.automatic_fix = false;
        self.self_test = None;
        self.degrade_reliability_fault(&fault);
        if fault.stops_charging() {
            // Charging settles the energy delivered so far, as for a breaker.
            self.connectors.interrupted |= self.is_charging;
            self.stop_session();
        }
    }

    pub fn report_fault(&mut self, now: f32) {
        self.fault_is_detected = true;
        self.fault_discovered = true;
        self.fault_detected_at = Some(now);
    }

    /// Run before dispatch. An idle or unavailable cabinet cannot retain a
    /// power request. The physical controller owns any attached lead.
    pub fn enforce_state(&mut self, now: f32) {
        // With every power module off the charge is over. Bill what the
        // car has so far rather than keep it waiting.
        if self.is_charging && self.rack_offline() {
            self.connectors.interrupted = true;
        }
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
        if self.disabling && !self.is_charging && self.connectors.engaged.is_none() {
            self.disabling = false;
            self.is_disabled = true;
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
        if self.connectors.jammed && self.connectors.retry.is_none() && self.current_fault.is_none()
        {
            self.inject_fault(FaultType::StuckConnector, now);
            self.report_fault(now);
        }
    }

    /// A latch sticks from heat and wear. The site's radio has no say in it.
    pub fn check_connector_jam(&mut self, now: f32, rng: &mut (impl Rng + ?Sized)) -> bool {
        if self.current_fault.is_some()
            || self.connectors.engaged.is_none()
            || self.connectors.instant
        {
            return false;
        }
        let chance = self.effective_jam_chance();
        if chance <= 0. || self.connectors.jammed {
            return false;
        }
        // A second pull frees half of reluctant latches. The configured
        // chance is the remaining probability of needing on-site help.
        let roll = rng.random::<f32>();
        if roll >= 2. * chance {
            return false;
        }
        self.stop_session();
        self.connectors.jammed = true;
        if self.connector_jam_chance >= 1. {
            // A directed rescue scenario starts after the failed retry.
            self.report_stuck_connector(now);
        } else {
            self.connectors.retry = Some(crate::charger::ReleaseRetry {
                remaining: crate::handling::RETRY,
                clears: roll >= chance,
            });
        }
        true
    }

    /// Advance on the physical handling clock, only once the driver is at
    /// the latch. True announces a new incident requiring assistance.
    pub fn retry_release(&mut self, seconds: f32, now: f32) -> bool {
        let Some(retry) = self.connectors.retry.as_mut() else {
            return false;
        };
        retry.remaining -= seconds;
        if retry.remaining > 0. {
            return false;
        }
        self.connectors.jammed = !retry.clears;
        self.connectors.retry = None;
        self.report_stuck_connector(now);
        self.connectors.jammed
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
        if self.self_test.is_some() {
            return None;
        }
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
        // The host owns the restart clock and the physical power circuit.
        // Detection can schedule a repair, but never completes it.
        if policy.remote_recovery.is_some()
            && !fault_type.requires_technician()
            && self.recovery == Recovery::Unscheduled
        {
            self.recovery = Recovery::Pending(self.reboot_action());
        }

        // Legacy saves without an occurrence timestamp are reconciled silently.
        (new && (elapsed.is_some() || matches!(inspection, Inspection::Upgrade))).then(|| {
            ChargerFaultEvent {
                charger_entity: entity,
                charger_id: self.id.clone(),
                fault_type,
                auto_remediated: false,
            }
        })
    }
}
