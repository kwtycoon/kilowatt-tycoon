//! An open breaker is a persistent physical disconnect. Remote availability,
//! session pauses and power ceilings have independent owners and lifetimes.
use super::*;
use kwt_engine::{control::OutletControl, rf::LinkState};

/// One simulated second with no supply during a controller power cycle.
pub const RESTART_TICKS: u64 = HZ;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetMode {
    Immediate,
    Soft,
    OnIdle,
    EvseImmediate,
    EvseOnIdle,
}

impl ResetMode {
    pub fn evse_only(self) -> bool {
        matches!(self, Self::EvseImmediate | Self::EvseOnIdle)
    }

    fn on_idle(self) -> bool {
        matches!(self, Self::OnIdle | Self::EvseOnIdle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Restart {
    Waiting { mode: ResetMode },
    Cycling { mode: ResetMode, until: u64 },
}

impl Outlet {
    /// An EVSE reset takes the power path down while leaving its station
    /// controller reachable on the existing OCPP link.
    pub fn controller_powered(&self) -> bool {
        !self.isolated
            || matches!(self.restart, Some(Restart::Cycling {mode, ..}) if mode.evse_only())
    }

    pub fn valid_supply(&self, main_open: bool, now: u64) -> bool {
        let disconnected = main_open || self.breaker_open;
        let valid_restart = match self.restart {
            Some(Restart::Cycling { mode, until }) => {
                !disconnected
                    && mode != ResetMode::OnIdle
                    && until > now
                    && until - now <= RESTART_TICKS
            }
            Some(Restart::Waiting { mode }) => !disconnected && mode.on_idle(),
            None => true,
        };
        let cycling = matches!(self.restart, Some(Restart::Cycling { .. }));
        valid_restart
            && self.isolated == (disconnected || cycling)
            && (!self.isolated
                || self.disabled
                    && self.kw == 0.
                    && self.requested_kw == 0.
                    && !self.awaiting_admission)
    }
}

impl Station {
    /// Validate the entire closing operation before energizing any branch.
    /// An unchanged handle is a no-op, including retries at the same tick.
    pub(super) fn switch_breaker(
        &mut self,
        index: Option<usize>,
        open: bool,
    ) -> Result<CommandStatus, &'static str> {
        let obs = self.observations();
        let (charger, range) = if let Some(i) = index {
            let o = obs.outlets.get(i).ok_or("unknown outlet")?;
            if o.breaker_open == open {
                return Ok(CommandStatus::Applied);
            }
            (Some(o.charger_id), i..i + 1)
        } else {
            if obs.main_breaker_open == open {
                return Ok(CommandStatus::Applied);
            }
            (None, 0..obs.outlets.len())
        };
        let mut changes = Vec::new();
        for i in range {
            let o = &obs.outlets[i];
            let other_open = if index.is_some() {
                obs.main_breaker_open
            } else {
                o.breaker_open
            };
            let isolated = open || other_open;
            // A charger that is restarting loses its supply for real.
            let restarting = matches!(o.restart, Some(Restart::Cycling { .. }));
            if o.isolated == isolated && !(open && restarting) {
                continue;
            }
            let entity = self.entity(i)?;
            let unit = self
                .world()
                .get::<Charger>(entity)
                .ok_or("installation missing")?;
            if !isolated && unit.connectors.service {
                return Err("service hold");
            }
            changes.push((i, entity, isolated));
        }
        {
            let mut obs = self.world_mut().resource_mut::<Observations>();
            if let Some(i) = index {
                let outlet = &mut obs.outlets[i];
                outlet.breaker_open = open;
                if open {
                    outlet.restart = None;
                }
            } else {
                obs.main_breaker_open = open;
                if open {
                    for o in &mut obs.outlets {
                        o.restart = None;
                    }
                }
            }
        }
        self.emit(Transition::BreakerChanged { charger, open });
        for (i, entity, isolated) in changes {
            self.set_supply(i, entity, isolated, None);
        }
        Ok(CommandStatus::Applied)
    }

    pub(super) fn set_supply(
        &mut self,
        i: usize,
        id: Entity,
        isolated: bool,
        reset: Option<ResetMode>,
    ) {
        let outlet = &self.observations().outlets[i];
        let charger = outlet.charger_id;
        let contact = outlet.contact.as_ref().map(|c| c.attempt);
        let withdraw = outlet.withdrawing;
        self.emit(Transition::ChargerPowerChanged {
            charger,
            powered: !isolated,
            reset,
        });
        if isolated {
            // Revoke an admission even if power returns before the next step.
            // A seated cable still has to go through the normal release stroke.
            if let Some(attempt) = contact {
                if !self.observations().outlets[i].charging {
                    let _ = self.unlock(i, attempt);
                }
                self.resolve_admission(i, attempt, false);
            }
            self.world_mut()
                .get_mut::<OutletControl>(id)
                .unwrap()
                .permit = None;
            self.world_mut().get_mut::<Charger>(id).unwrap().isolate();
        } else {
            let mut unit = self.world_mut().get_mut::<Charger>(id).unwrap();
            unit.isolated = false;
            unit.is_disabled = withdraw;
        }
        self.sync_outlet(i, id);
    }

    pub(super) fn power_cycle(
        &mut self,
        i: usize,
        mode: ResetMode,
    ) -> Result<CommandStatus, &'static str> {
        let id = self.entity(i)?;
        let o = &self.observations().outlets[i];
        if o.isolated || o.restart.is_some() {
            return Err("charger unpowered or restarting");
        }
        let busy = o.charging || o.engaged.is_some();
        if mode.on_idle() && busy {
            let unit = self
                .world()
                .get::<Charger>(id)
                .ok_or("installation missing")?;
            if unit.link == LinkState::Offline {
                return Err("charger offline");
            }
            if unit.reserved_for_service()
                || unit.current_fault.is_some_and(|f| f.requires_technician())
                || unit.is_on_cooldown(unit.reboot_action())
            {
                return Err("reset unavailable");
            }
            self.world_mut().resource_mut::<Observations>().outlets[i].restart =
                Some(Restart::Waiting { mode });
            return Ok(CommandStatus::Pending);
        }
        if matches!(mode, ResetMode::OnIdle | ResetMode::Soft) && !busy {
            self.reset(i)?;
            return Ok(CommandStatus::Applied);
        }
        self.start_cycle(i, id, mode)?;
        Ok(CommandStatus::Applied)
    }

    fn start_cycle(&mut self, i: usize, id: Entity, mode: ResetMode) -> Result<(), &'static str> {
        let until = self
            .tick()
            .checked_add(RESTART_TICKS)
            .ok_or("clock exhausted")?;
        self.restart_controller(
            id,
            matches!(mode, ResetMode::Immediate | ResetMode::EvseImmediate),
        )?;
        self.world_mut().resource_mut::<Observations>().outlets[i].restart =
            Some(Restart::Cycling { mode, until });
        self.set_supply(i, id, true, Some(mode));
        Ok(())
    }

    pub(super) fn finish_restarts(&mut self) {
        for i in 0..self.observations().outlets.len() {
            let outlet = &self.observations().outlets[i];
            match outlet.restart {
                Some(Restart::Waiting { mode }) if !outlet.charging && outlet.engaged.is_none() => {
                    let charger = outlet.charger_id;
                    let id = self.entity(i).expect("installed charger");
                    // A new service hold takes precedence over a scheduled reset.
                    if mode.evse_only() {
                        let _ = self.start_cycle(i, id, mode);
                    } else if self.restart_controller(id, false).is_ok() {
                        self.world_mut().resource_mut::<Observations>().outlets[i].restart = None;
                        self.emit(Transition::ChargerReset { charger });
                        self.sync_outlet(i, id);
                    }
                }
                Some(Restart::Cycling { mode, until }) if until <= self.tick() => {
                    let id = self.entity(i).expect("installed charger");
                    // A technician can take the cabinet out of service during
                    // the cycle. Recheck the interlock before each closing.
                    if self
                        .world()
                        .get::<Charger>(id)
                        .expect("installed charger")
                        .connectors
                        .service
                    {
                        let until = self.tick().saturating_add(1);
                        self.world_mut().resource_mut::<Observations>().outlets[i].restart =
                            Some(Restart::Cycling { mode, until });
                        continue;
                    }
                    self.world_mut().resource_mut::<Observations>().outlets[i].restart = None;
                    self.set_supply(i, id, false, Some(mode));
                }
                _ => {}
            }
        }
    }
}
