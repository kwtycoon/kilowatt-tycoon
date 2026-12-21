//! Network-facing controls. A host authenticates the caller and decides
//! which sources may request an operation. Only the station can decide
//! whether it is physically possible at this boundary.
use super::*;

/// Session-specific limits occupy a separate namespace. They disappear
/// when energy delivery ends, even if the host has lost the connection.
pub(crate) const SESSION_PREFIX: &str = "session:";

pub fn session_constraint_key(source: &str) -> String {
    format!("{SESSION_PREFIX}{source}")
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    pub id: String,
    pub visit: String,
    /// Exclusive, in simulation ticks.
    pub until: u64,
}

/// Use these stable targets across steps, subscriptions and refits.
/// The old indexed Input remains available for synchronous local fixtures.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    Authorize {
        attempt: AttemptId,
        visit: String,
        allow: bool,
    },
    /// Start the named, already connected visit through normal admission.
    Start {
        attempt: AttemptId,
        visit: String,
    },
    Stop {
        session: SessionId,
    },
    /// Change only this session's operator pause. Resuming may still
    /// leave the meter at zero if another ceiling is in force.
    SetSuspended {
        session: SessionId,
        suspended: bool,
    },
    Limit {
        charger: ChargerId,
        kw: Option<f32>,
        until: Option<u64>,
    },
    /// A named policy can constrain a cabinet without overwriting the
    /// operator's ceiling or another independently managed constraint.
    Constraint {
        charger: ChargerId,
        source: String,
        kw: Option<f32>,
        until: Option<u64>,
    },
    /// A delayed write or clear may only affect this open sale.
    SessionConstraint {
        session: SessionId,
        source: String,
        kw: Option<f32>,
        until: Option<u64>,
    },
    Availability {
        charger: ChargerId,
        enabled: bool,
    },
    Breaker {
        charger: ChargerId,
        open: bool,
    },
    MainBreaker {
        location: LocationId,
        open: bool,
    },
    /// A controller restart is distinct from an operator holding a breaker open.
    PowerCycle {
        charger: ChargerId,
        mode: ResetMode,
    },
    /// The player's restart: a soft power cycle, or a hard one for a
    /// firmware fault.
    Reset {
        charger: ChargerId,
    },
    Unlock {
        attempt: AttemptId,
    },
    Reserve {
        charger: ChargerId,
        reservation: Reservation,
    },
    /// Atomically update a live hold at the same site. An old request
    /// cannot recreate a cancelled reservation or take a replacement pad.
    ReplaceReservation {
        charger: ChargerId,
        target: ChargerId,
        expected: Reservation,
        until: u64,
    },
    CancelReservation {
        charger: ChargerId,
        id: String,
    },
    /// Limit requested by the utility or an external grid program.
    Import {
        location: LocationId,
        kw: Option<f32>,
        until: Option<u64>,
    },
    /// Limit chosen in the game's power controls.
    OperatorImport {
        location: LocationId,
        kw: Option<f32>,
        until: Option<u64>,
    },
    SetTariff {
        location: LocationId,
        tariff: DynamicPricingConfig,
    },
}

impl Operation {
    /// Bind an existing station control to the objects in a confirmed
    /// observation. The server revalidates these identities on execution.
    pub fn bind(
        location: LocationId,
        outlets: &[Outlet],
        input: &Input,
    ) -> Result<Self, &'static str> {
        let at = |i: usize| {
            outlets
                .get(i)
                .filter(|o| o.charger_id.location == location)
                .ok_or("unknown outlet")
        };
        let contact = |i, number| {
            at(i)?
                .contact
                .as_ref()
                .filter(|c| c.attempt.number == number)
                .ok_or("stale or disconnected attempt")
        };
        Ok(match *input {
            Input::Limit { outlet, kw, until } => Self::Limit {
                charger: at(outlet)?.charger_id,
                kw,
                until,
            },
            Input::Breaker { outlet, open } => Self::Breaker {
                charger: at(outlet)?.charger_id,
                open,
            },
            Input::MainBreaker { open } => Self::MainBreaker { location, open },
            Input::Availability { outlet, enabled } => Self::Availability {
                charger: at(outlet)?.charger_id,
                enabled,
            },
            Input::Admission {
                outlet,
                ref visit,
                attempt,
                allow,
            } => {
                let physical = contact(outlet, attempt)?;
                if physical.visit != *visit {
                    return Err("stale occupant");
                }
                Self::Authorize {
                    attempt: physical.attempt,
                    visit: visit.clone(),
                    allow,
                }
            }
            Input::SetSuspended {
                outlet,
                attempt,
                suspended,
            } => Self::SetSuspended {
                session: contact(outlet, attempt)?
                    .session
                    .ok_or("no active session")?,
                suspended,
            },
            Input::Stop { outlet, attempt } => Self::Stop {
                session: contact(outlet, attempt)?
                    .session
                    .ok_or("no active session")?,
            },
            Input::Import { kw, until } => Self::OperatorImport {
                location,
                kw,
                until,
            },
            Input::Price { .. }
            | Input::PowerCycle { .. }
            | Input::ZoneChange { .. }
            | Input::Fault { .. }
            | Input::Jam { .. } => return Err("operation unavailable to players"),
        })
    }

    pub fn location(&self) -> LocationId {
        use Operation::*;
        match *self {
            Authorize { attempt, .. } | Start { attempt, .. } | Unlock { attempt } => {
                attempt.charger().location
            }
            Stop { session } | SetSuspended { session, .. } | SessionConstraint { session, .. } => {
                session.charger.location
            }
            Limit { charger, .. }
            | Constraint { charger, .. }
            | Availability { charger, .. }
            | Breaker { charger, .. }
            | PowerCycle { charger, .. }
            | Reset { charger }
            | Reserve { charger, .. }
            | ReplaceReservation { charger, .. }
            | CancelReservation { charger, .. } => charger.location,
            MainBreaker { location, .. }
            | Import { location, .. }
            | OperatorImport { location, .. }
            | SetTariff { location, .. } => location,
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    /// The requested setting or state change is committed.
    Applied,
    /// Accepted. Observe the physical outcome in the transition log.
    Pending,
    Rejected,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub tick: u64,
    pub event_cursor: u64,
    pub status: CommandStatus,
    pub reason: Option<String>,
    /// For an applied `arrive` command, the driver KWT will send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<DispatchedArrival>,
}

impl Command {
    /// Decode JSON just like the native pump. Converting through Value keeps
    /// decimal literals numeric when serde buffers internally tagged enums.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json).and_then(serde_json::from_value)
    }
}

impl Network {
    /// Execute one authorized command between completed steps. The host
    /// correlates the immediate outcome with its own external request.
    pub fn execute(&mut self, command: &Command) -> CommandOutcome {
        let result = self.apply_checked(command);
        self.command_outcome(command, result)
    }

    /// The outcome of `command`, with the resolved driver for an arrival.
    pub fn command_outcome(
        &self,
        command: &Command,
        result: Result<CommandStatus, &'static str>,
    ) -> CommandOutcome {
        let mut outcome = self.outcome(result);
        if let (Command::Arrive { arrival }, Ok(_)) = (command, result) {
            outcome.arrival = self.dispatched_arrival(arrival.location, &arrival.visit);
        }
        outcome
    }

    /// Used by game rules that also apply company-level checks.
    pub fn outcome(&self, result: Result<CommandStatus, &'static str>) -> CommandOutcome {
        CommandOutcome {
            tick: self.tick,
            event_cursor: self.event_cursor(),
            status: result.unwrap_or(CommandStatus::Rejected),
            reason: result.err().map(str::to_owned),
            arrival: None,
        }
    }

    pub fn apply(&mut self, command: &Command) -> Result<(), &'static str> {
        self.apply_checked(command).map(|_| ())
    }
}

impl Station {
    pub fn outlet_index(&self, charger: ChargerId) -> Result<usize, &'static str> {
        self.observations()
            .outlets
            .iter()
            .position(|o| o.charger_id == charger)
            .ok_or("unknown or retired charger")
    }

    fn connected(&self, attempt: AttemptId) -> Result<usize, &'static str> {
        let outlet = self.outlet_index(attempt.charger())?;
        if self.observations().outlets[outlet]
            .contact
            .as_ref()
            .map(|c| c.attempt)
            != Some(attempt)
        {
            return Err("stale or disconnected attempt");
        }
        Ok(outlet)
    }

    pub(super) fn operate(&mut self, operation: &Operation) -> Result<CommandStatus, &'static str> {
        use Operation::*;
        let input = match *operation {
            Authorize {
                attempt, ref visit, ..
            }
            | Start { attempt, ref visit } => {
                let outlet = self.connected(attempt)?;
                Input::Admission {
                    outlet,
                    visit: visit.clone(),
                    attempt: attempt.number,
                    allow: !matches!(operation, Authorize { allow: false, .. }),
                }
            }
            Stop { session } | SetSuspended { session, .. } => {
                let outlet = self.outlet_index(session.charger)?;
                let contact = self.observations().outlets[outlet]
                    .contact
                    .as_ref()
                    .filter(|c| c.session == Some(session))
                    .ok_or("stale session")?;
                let attempt = contact.attempt.number;
                if let SetSuspended { suspended, .. } = *operation {
                    Input::SetSuspended {
                        outlet,
                        attempt,
                        suspended,
                    }
                } else {
                    Input::Stop { outlet, attempt }
                }
            }
            Limit { charger, kw, until } => Input::Limit {
                outlet: self.outlet_index(charger)?,
                kw,
                until,
            },
            Constraint {
                charger,
                ref source,
                kw,
                until,
            } => {
                if source.is_empty()
                    || source == "operator"
                    || source.starts_with(SESSION_PREFIX)
                    || source.len() > 64
                {
                    return Err("invalid constraint source");
                }
                let index = self.outlet_index(charger)?;
                self.set_ceiling(index, source, kw, until)?;
                return Ok(CommandStatus::Applied);
            }
            SessionConstraint {
                session,
                ref source,
                kw,
                until,
            } => {
                if source.is_empty() || source.len() + SESSION_PREFIX.len() > 64 {
                    return Err("invalid session constraint source");
                }
                let index = self.outlet_index(session.charger)?;
                let outlet = &self.observations().outlets[index];
                if !outlet.charging
                    || outlet.contact.as_ref().and_then(|c| c.session) != Some(session)
                {
                    return Err("stale session");
                }
                self.set_ceiling(index, &session_constraint_key(source), kw, until)?;
                return Ok(CommandStatus::Applied);
            }
            Breaker { charger, open } => Input::Breaker {
                outlet: self.outlet_index(charger)?,
                open,
            },
            MainBreaker { open, .. } => Input::MainBreaker { open },
            PowerCycle { charger, mode } => Input::PowerCycle {
                outlet: self.outlet_index(charger)?,
                mode,
            },
            Availability { charger, enabled } => Input::Availability {
                outlet: self.outlet_index(charger)?,
                enabled,
            },
            Import { kw, until, .. } => Input::Import { kw, until },
            OperatorImport { kw, until, .. } => {
                return self.set_import(ImportSource::Operator, kw, until);
            }
            SetTariff { ref tariff, .. } => {
                self.set_tariff(tariff)?;
                return Ok(CommandStatus::Applied);
            }
            Reserve {
                charger,
                ref reservation,
            } => {
                let i = self.outlet_index(charger)?;
                self.reserve(i, reservation, None)?;
                return Ok(CommandStatus::Applied);
            }
            ReplaceReservation {
                charger,
                target,
                ref expected,
                until,
            } => {
                let from = self.outlet_index(charger)?;
                let to = self.outlet_index(target)?;
                let order = Reservation {
                    until,
                    ..expected.clone()
                };
                self.reserve(to, &order, Some((from, expected)))?;
                return Ok(CommandStatus::Applied);
            }
            CancelReservation { charger, ref id } => {
                let i = self.outlet_index(charger)?;
                self.cancel_reservation(i, id)?;
                return Ok(CommandStatus::Applied);
            }
            Reset { charger } => {
                let i = self.outlet_index(charger)?;
                return self.reset(i);
            }
            Unlock { attempt } => {
                let i = self.connected(attempt)?;
                self.unlock(i, attempt)?;
                return Ok(CommandStatus::Pending);
            }
        };
        self.apply_control(&input)
    }

    pub(super) fn set_tariff(&mut self, tariff: &DynamicPricingConfig) -> Result<(), &'static str> {
        let current = &self.site().pricing;
        if current == tariff {
            return Ok(());
        }
        let mut checked = tariff.clone();
        checked.clamp();
        if checked != *tariff
            || tariff.cost_plus.floor > tariff.cost_plus.ceiling
            || tariff.hacker_price_override.is_some()
            || current.hacker_price_override.is_some()
            || tariff.hacker_price_override_remaining_secs != 0.
        {
            return Err("invalid or overridden tariff");
        }
        self.engine.site_mut().pricing.clone_from(tariff);
        self.emit(Transition::TariffChanged(tariff.clone()));
        Ok(())
    }
}
