//! Remote commands operate on the equipment. Hosts own authorization,
//! messages, repair rewards and the contract's recovery multiplier.
use crate::{
    charger::{Charger, FaultType, RemoteAction},
    rf::LinkState,
};

/// Seconds a restart lasts on the clock people watch in solo play: real
/// seconds at Normal speed, halved at Fast and frozen while paused.
pub const VISIBLE_RESTART_SECS: f32 = 2.;

/// A monitoring contract gets at most one attempt of each useful kind.
/// Firmware goes straight to a hard restart. Further attempts need a person.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Recovery {
    #[default]
    Unscheduled,
    Pending(RemoteAction),
    Exhausted,
}

/// A restart under way. Whether it works is settled when the command
/// arrives, and shown when it ends.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Restart {
    pub action: RemoteAction,
    pub remaining_secs: f32,
    pub total_secs: f32,
    pub clears: bool,
    pub automatic: bool,
}

impl Restart {
    /// From 0 when it starts to 1 when it ends.
    pub fn progress(&self) -> f32 {
        if self.total_secs > 0. {
            (1. - self.remaining_secs / self.total_secs).clamp(0., 1.)
        } else {
            1.
        }
    }
}

/// How a restart ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RestartOutcome {
    /// The software fault is gone.
    Cleared(FaultType),
    /// There was nothing to clear.
    Healthy,
    /// The charger came back with the fault still there.
    Failed(FaultType),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RemoteResult {
    /// A timed restart began. [`Charger::advance_restart`] reports the end.
    Restarting,
    /// Only a soft or hard reboot can start a timed restart.
    InvalidRestart,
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
    /// Wait for the customer to finish, even if a terminal failed mid-charge.
    /// A blocked attempt consumes neither a roll nor the retry allowance.
    pub fn automatic_restart(&self) -> Option<RemoteAction> {
        let Recovery::Pending(action) = self.recovery else {
            return None;
        };
        (action.is_restart()
            && self.current_fault.is_some_and(|f| !f.requires_technician())
            && self.link != LinkState::Offline
            && !self.is_disabled
            && !self.isolated
            && !self.reserved_for_service()
            && !self.is_charging
            && self.connectors.engaged.is_none()
            && !self.is_restarting()
            && !self.is_on_cooldown(action))
        .then_some(action)
    }

    /// Called only once the host has accepted and started the power cycle.
    pub fn mark_automatic_restart(&mut self) {
        let restart = self.restart.as_mut().expect("restart in progress");
        restart.automatic = true;
        self.recovery = match restart.action {
            RemoteAction::SoftReboot => Recovery::Pending(RemoteAction::HardReboot),
            _ => Recovery::Exhausted,
        };
    }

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
        if self.is_on_cooldown(action) || self.restart.is_some() {
            return CoolingDown;
        }
        let rate = self.effective_action_success(action);
        let succeeded = rate == 1. || roll < rate;
        self.start_cooldown(action);
        match action {
            RemoteAction::SoftReboot | RemoteAction::HardReboot => match self.current_fault {
                None => Healthy,
                Some(fault) if fault.requires_technician() => NeedsTechnician(fault),
                Some(fault) if !succeeded || !fault.cleared_by(action) => Failed { rate },
                Some(_) => {
                    self.clear_software_fault();
                    Cleared
                }
            },
            _ if !succeeded => Failed { rate },
            RemoteAction::ReleaseConnector => NoJam,
            // The car on the charger finishes first. It switches off once
            // the lead is back.
            RemoteAction::Disable if self.is_charging || self.connectors.engaged.is_some() => {
                self.disabling = true;
                Disabled
            }
            RemoteAction::Disable => {
                self.is_disabled = true;
                Disabled
            }
            RemoteAction::Enable => {
                self.is_disabled = false;
                self.disabling = false;
                Enabled
            }
        }
    }

    /// Start a remote restart that lasts `seconds` on the host's clock. The
    /// charger stops any charge, which is billed, and takes no car until
    /// [`Self::advance_restart`] ends it. A failed restart still uses the
    /// cooldown.
    pub fn begin_restart(&mut self, action: RemoteAction, seconds: f32, roll: f32) -> RemoteResult {
        self.begin_restart_with(action, seconds, || roll)
    }

    /// Like [`Self::begin_restart`], but draw from the host's fault stream
    /// only after accepting the restart. A refusal must not shift later faults.
    pub fn begin_restart_with(
        &mut self,
        action: RemoteAction,
        seconds: f32,
        roll: impl FnOnce() -> f32,
    ) -> RemoteResult {
        use RemoteResult::*;
        if !action.is_restart() {
            return InvalidRestart;
        }
        if self.link == LinkState::Offline {
            return Offline;
        }
        if self.isolated || self.connectors.service {
            return ServiceHold;
        }
        if self.is_on_cooldown(action) || self.restart.is_some() {
            return CoolingDown;
        }
        if let Some(fault) = self.current_fault.filter(FaultType::requires_technician) {
            self.start_cooldown(action);
            return NeedsTechnician(fault);
        }
        let clears = roll() < self.effective_action_success(action);
        self.start_cooldown(action);
        self.self_test = None;
        self.connectors.interrupted |= self.is_charging;
        self.stop_session();
        self.restart = Some(Restart {
            action,
            remaining_secs: seconds.max(0.),
            total_secs: seconds.max(0.),
            clears,
            automatic: false,
        });
        Restarting
    }

    /// Count down a restart on the same clock that started it. Returns how
    /// it ended once, on the step it finishes.
    pub fn advance_restart(&mut self, seconds: f32) -> Option<RestartOutcome> {
        let restart = self.restart.as_mut()?;
        restart.remaining_secs -= seconds;
        if restart.remaining_secs > 0. {
            return None;
        }
        let (clears, action, automatic) = (restart.clears, restart.action, restart.automatic);
        self.restart = None;
        Some(match self.current_fault {
            None => RestartOutcome::Healthy,
            Some(fault) if clears && fault.cleared_by(action) => {
                self.clear_software_fault();
                self.automatic_fix = automatic;
                RestartOutcome::Cleared(fault)
            }
            Some(fault) => RestartOutcome::Failed(fault),
        })
    }

    pub fn is_restarting(&self) -> bool {
        self.restart.is_some()
    }

    /// Someone at the cabinet power-cycles it. This always clears a software
    /// fault and needs no network. It does not bring the network back.
    pub fn restart_on_site(&mut self, now: f32, recovery: f32) -> Option<FaultType> {
        let fault = self.current_fault.filter(|f| !f.requires_technician())?;
        self.restart = None;
        self.clear_software_fault();
        self.finish_reboot(now, recovery);
        Some(fault)
    }

    pub(crate) fn clear_software_fault(&mut self) {
        self.failed_vehicle = None;
        self.current_fault = None;
        self.fault_discovered = false;
        self.recovery = Recovery::Unscheduled;
        self.self_test = None;
    }

    /// Finish a successful operator reboot with the host's elapsed time.
    pub fn finish_reboot(&mut self, now: f32, recovery: f32) {
        let downtime = now - self.fault_occurred_at.take().unwrap_or(now);
        self.recover_reliability_fast_fix(downtime, recovery);
        self.fault_detected_at = None;
        self.fault_is_detected = true;
    }
}
