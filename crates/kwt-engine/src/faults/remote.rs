//! Remote commands operate on the equipment. Hosts own authorization,
//! messages, repair rewards and the contract's recovery multiplier.
use crate::{
    charger::{Charger, FaultType, RemoteAction},
    rf::LinkState,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RemoteResult {
    /// The command never arrived.
    Offline,
    ServiceHold,
    Trapped,
    CoolingDown,
    Failed {
        rate: f32,
    },
    NeedsTechnician(FaultType),
    Cleared,
    Healthy,
    NoJam,
    Disabled,
    Enabled,
}

impl<O> Charger<O> {
    pub fn remote_action(&mut self, action: RemoteAction, roll: f32) -> RemoteResult {
        use RemoteResult::*;
        // Whoever repaired the cabinet switches it back on by hand.
        if self.link == LinkState::Offline && action != RemoteAction::Enable {
            return Offline;
        }
        if self.isolated || self.connectors.service {
            return ServiceHold;
        }
        if self.connectors.jammed && action == RemoteAction::ReleaseConnector {
            return Trapped;
        }
        if self.is_on_cooldown(action) {
            return CoolingDown;
        }
        let rate = self.effective_action_success(action);
        let succeeded = roll < rate;
        self.start_cooldown(action);
        match action {
            RemoteAction::SoftReboot | RemoteAction::HardReboot => match self.current_fault {
                None => Healthy,
                Some(fault) if fault.requires_technician() => NeedsTechnician(fault),
                Some(_) => {
                    self.current_fault = None;
                    self.fault_discovered = false;
                    self.reboot_attempts = 0;
                    Cleared
                }
            },
            _ if !succeeded => Failed { rate },
            RemoteAction::ReleaseConnector => NoJam,
            RemoteAction::Disable => {
                self.is_disabled = true;
                self.is_charging = false;
                self.current_power_kw = 0.;
                Disabled
            }
            RemoteAction::Enable => {
                self.is_disabled = false;
                Enabled
            }
        }
    }

    /// Finish a successful operator reboot with the host's elapsed time.
    pub fn finish_reboot(&mut self, now: f32, recovery: f32) {
        let downtime = now - self.fault_occurred_at.take().unwrap_or(now);
        self.recover_reliability_fast_fix(downtime, recovery);
        self.fault_detected_at = None;
        self.fault_is_detected = true;
    }
}
