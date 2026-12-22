//! Host-side application of validated inputs between completed intervals.
use super::*;

use kwt_engine::control::{OutletControl, VisitHolds};

/// Player controls use the current outlet index. Attempt numbers are
/// local to a physical charger. Use Operation across refits and hosts.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "PlayerInput"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
    #[cfg_attr(feature = "schema", schemars(skip))]
    ZoneChange {
        seconds: i32,
    },
    #[cfg_attr(feature = "schema", schemars(skip))]
    Price {
        price: f32,
    },
    Import {
        kw: Option<f32>,
        until: Option<u64>,
    },
    Limit {
        outlet: usize,
        kw: Option<f32>,
        until: Option<u64>,
    },
    /// Physical disconnect. Opening it cuts power even during delivery.
    Breaker {
        outlet: usize,
        open: bool,
    },
    MainBreaker {
        open: bool,
    },
    #[cfg_attr(feature = "schema", schemars(skip))]
    PowerCycle {
        outlet: usize,
        mode: ResetMode,
    },
    Availability {
        outlet: usize,
        enabled: bool,
    },
    Admission {
        outlet: usize,
        visit: String,
        attempt: u64,
        allow: bool,
    },
    Stop {
        outlet: usize,
        attempt: u64,
    },
    SetSuspended {
        outlet: usize,
        attempt: u64,
        suspended: bool,
    },
    #[cfg_attr(feature = "schema", schemars(skip))]
    Fault {
        outlet: usize,
    },
    #[cfg_attr(feature = "schema", schemars(skip))]
    Jam {
        outlet: usize,
    },
}

pub(super) fn configure(
    mut commands: Commands,
    chargers: Query<Entity, (Added<Charger>, Without<OutletControl>)>,
    mode: Res<Mode>,
) {
    for id in &chargers {
        commands.entity(id).insert(OutletControl {
            supervised: mode.0,
            ..default()
        });
    }
}

#[derive(Resource)]
pub(super) struct Mode(pub bool);

pub(super) fn refresh(
    mut obs: ResMut<Observations>,
    mut units: Query<(&mut Charger, &mut Binding, &mut OutletControl)>,
) {
    let now = obs.tick;
    for (mut c, mut binding, mut control) in &mut units {
        if let Some(outlet) = obs
            .outlets
            .iter_mut()
            .find(|o| Some(o.pad) == c.grid_position)
            && outlet
                .constraints
                .values()
                .any(|limit| limit.until.is_some_and(|end| now >= end))
        {
            outlet.expire_constraints(now);
            (control.ceiling_kw, binding.expires) = outlet.effective_limit();
        }
        if c.connectors.engaged.is_none() {
            control.permit = None;
            if control.withdraw {
                c.is_disabled = true;
            }
        }
    }
}

impl Outlet {
    /// What everyone but `source` allows, including the operator's pause.
    pub fn limits_except(&self, source: &str) -> impl Iterator<Item = PowerConstraint> + Clone {
        let pause = self.paused_session.map(|_| PowerConstraint {
            kw: 0.,
            until: None,
        });
        let others = self.constraints.iter().filter(move |(s, _)| *s != source);
        pause.into_iter().chain(others.map(|(_, &limit)| limit))
    }
    pub(super) fn effective_limit(&self) -> (Option<f32>, Option<u64>) {
        if self.paused_session.is_some() {
            return (Some(0.), None);
        }
        self.constraints
            .values()
            .min_by(|a, b| a.kw.total_cmp(&b.kw))
            .map_or((None, None), |c| (Some(c.kw), c.until))
    }
    fn expire_constraints(&mut self, now: u64) {
        self.constraints
            .retain(|_, c| c.until.is_none_or(|until| until > now));
    }
}

impl Station {
    // Evaluate before exposing the completed tick to the host. A reply at
    // the deadline is stale, even if the cable hasn't been pulled yet.
    pub(super) fn expire_admissions(&mut self, ticks: u32) {
        let now = self.tick();
        for index in 0..self.observations().outlets.len() {
            let outlet = &self.observations().outlets[index];
            if !outlet.awaiting_admission {
                continue;
            }
            let Some(contact) = &outlet.contact else {
                continue;
            };
            if now - contact.connected_tick < u64::from(ticks) {
                continue;
            }
            let attempt = contact.attempt;
            let deny = Input::Admission {
                outlet: index,
                visit: contact.visit.clone(),
                attempt: attempt.number,
                allow: false,
            };
            if self.apply(&deny).is_err() {
                // A simultaneous fault may already have dismissed the driver.
                self.resolve_admission(index, attempt, false);
            }
        }
    }

    /// Close an outstanding admission in both the outlet and its journal.
    /// An unlock may also follow an earlier decision in this same tick.
    pub(super) fn resolve_admission(&mut self, outlet: usize, attempt: AttemptId, allow: bool) {
        let pending =
            &mut self.world_mut().resource_mut::<Observations>().outlets[outlet].awaiting_admission;
        if std::mem::take(pending) {
            self.emit(Transition::AuthorizationDecided { attempt, allow });
        }
    }

    pub(super) fn set_ceiling(
        &mut self,
        outlet: usize,
        source: &str,
        kw: Option<f32>,
        until: Option<u64>,
    ) -> Result<(), &'static str> {
        let id = self.entity(outlet)?;
        let tick = self.tick();
        if kw.is_some_and(|k| !k.is_finite() || k < 0.) || until.is_some_and(|end| end <= tick) {
            return Err("invalid or expired limit");
        }
        let w = self.world_mut();
        let (effective, expires) = {
            let mut obs = w.resource_mut::<Observations>();
            let o = &mut obs.outlets[outlet];
            o.expire_constraints(tick);
            if let Some(kw) = kw {
                if o.constraints.len() >= 32 && !o.constraints.contains_key(source) {
                    return Err("too many independent constraints");
                }
                o.constraints
                    .insert(source.to_string(), PowerConstraint { kw, until });
            } else {
                o.constraints.remove(source);
            }
            o.effective_limit()
        };
        w.get_mut::<OutletControl>(id).unwrap().ceiling_kw = effective;
        w.get_mut::<Binding>(id).unwrap().expires = expires;
        self.sync_outlet(outlet, id);
        Ok(())
    }
    pub fn entity(&self, outlet: usize) -> Result<Entity, &'static str> {
        let (x, y) = self
            .observations()
            .outlets
            .get(outlet)
            .ok_or("unknown outlet")?
            .pad;
        self.engine
            .world()
            .resource::<ChargerIndex>()
            .get_by_position(self.site().id, x, y)
            .ok_or("installation missing")
    }

    pub fn apply(&mut self, input: &Input) -> Result<(), &'static str> {
        self.apply_control(input).map(|_| ())
    }

    pub fn import_limits(&self) -> ImportLimit {
        self.world()
            .get_resource::<ImportLimit>()
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn set_import(
        &mut self,
        source: ImportSource,
        kw: Option<f32>,
        until: Option<u64>,
    ) -> Result<CommandStatus, &'static str> {
        if kw.is_some_and(|v| !v.is_finite() || v < 0.)
            || until.is_some_and(|end| end <= self.tick())
        {
            return Err("invalid import constraint");
        }
        let mut limits = self.import_limits();
        let setting = limits.constraint_mut(source);
        let next = kw.map(|kw| PowerConstraint { kw, until });
        if *setting != next {
            *setting = next;
            self.engine.world_mut().insert_resource(limits);
            self.emit(Transition::ImportLimitChanged {
                source,
                kw,
                until: kw.and(until),
            });
        }
        Ok(CommandStatus::Applied)
    }

    pub(super) fn apply_control(&mut self, input: &Input) -> Result<CommandStatus, &'static str> {
        use CommandStatus::{Applied, Pending};
        use Input::*;
        let mut outcome = Applied;
        let tick = self.tick();
        let outlet = match *input {
            ZoneChange { seconds } => {
                let new_offset = self
                    .config
                    .offset_seconds()
                    .checked_add(seconds)
                    .filter(|v| (-86_400..86_400).contains(v))
                    .ok_or("invalid UTC offset change")?;
                self.config.start = self.engine.change_offset(seconds)?;
                self.config.utc_offset_seconds = Some(new_offset);
                return Ok(Applied);
            }
            Price { price } => {
                if !(0.1..=2.).contains(&price) {
                    return Err("invalid price");
                }
                let mut tariff = self.site().pricing.clone();
                tariff.flat.price_kwh = price;
                self.set_tariff(&tariff)?;
                return Ok(Applied);
            }
            Import { kw, until } => return self.set_import(ImportSource::Utility, kw, until),
            Limit { outlet, kw, until } => {
                self.set_ceiling(outlet, "operator", kw, until)?;
                return Ok(Applied);
            }
            Breaker { outlet, open } => return self.switch_breaker(Some(outlet), open),
            MainBreaker { open } => return self.switch_breaker(None, open),
            PowerCycle { outlet, mode } => return self.power_cycle(outlet, mode),
            Availability { outlet, .. }
            | Admission { outlet, .. }
            | Stop { outlet, .. }
            | SetSuspended { outlet, .. }
            | Fault { outlet }
            | Jam { outlet } => outlet,
        };
        let id = self.entity(outlet)?;
        let w = self.engine.world_mut();
        let c = w.get::<Charger>(id).ok_or("installation missing")?;
        match *input {
            ZoneChange { .. }
            | Price { .. }
            | Import { .. }
            | Limit { .. }
            | Breaker { .. }
            | MainBreaker { .. }
            | PowerCycle { .. } => unreachable!(),
            Availability { enabled, .. } => {
                if enabled && (c.isolated || c.connectors.service) {
                    return Err("service hold");
                }
                if !enabled
                    && w.resource::<Observations>().outlets[outlet]
                        .reservation
                        .is_some()
                {
                    return Err("cabinet reserved");
                }
                let idle = !c.is_charging && c.connectors.engaged.is_none();
                if !enabled && !idle {
                    outcome = Pending;
                }
                w.get_mut::<OutletControl>(id).unwrap().withdraw = !enabled;
                if enabled || idle {
                    w.get_mut::<Charger>(id).unwrap().is_disabled = !enabled;
                }
            }
            Admission {
                ref visit,
                attempt,
                allow,
                ..
            } => {
                let head = c.connectors.engaged.ok_or("no contact")?;
                let control = w.get::<OutletControl>(id).unwrap();
                let observed = &w.resource::<Observations>().outlets[outlet];
                let physical = observed.contact.as_ref().ok_or("no contact")?.attempt;
                if !control.supervised
                    || !observed.awaiting_admission
                    || control.permit.is_some()
                    || c.is_charging
                    || w.get::<Binding>(id).unwrap().attempt != attempt
                    || (allow && (control.withdraw || !c.can_book_token()))
                {
                    return Err("stale or blocked start");
                }
                let entity = w
                    .query::<(Entity, &Driver, &ConnectorOperation)>()
                    .iter(w)
                    .find(|(_, d, op)| {
                        d.id == *visit
                            && !matches!(
                                d.state,
                                DriverState::LeftAngry
                                    | DriverState::Leaving
                                    | DriverState::Complete
                            )
                            && d.assigned_charger == Some(id)
                            && op.charger == id
                            && op.phase == PlugPhase::Seated
                    })
                    .map(|(e, _, _)| e)
                    .ok_or("stale occupant")?;
                let attempt = physical;
                if allow {
                    w.get_mut::<OutletControl>(id).unwrap().permit = Some((entity, head));
                } else {
                    w.resource_scope(|w, mut site: Mut<StationSite>| {
                        let queue = &mut site.queue;
                        w.get_mut::<Driver>(entity).unwrap().dismiss(entity, queue);
                    });
                }
                self.resolve_admission(outlet, attempt, allow);
                outcome = Pending;
            }
            SetSuspended {
                attempt, suspended, ..
            } => {
                if !c.is_charging || c.connectors.interrupted {
                    return Err("no active charge");
                }
                let (effective, expires) = {
                    let mut obs = w.resource_mut::<Observations>();
                    let o = &mut obs.outlets[outlet];
                    let session = o
                        .contact
                        .as_ref()
                        .filter(|c| c.attempt.number == attempt)
                        .and_then(|c| c.session)
                        .ok_or("stale session")?;
                    if o.paused_session.is_some() == suspended {
                        return Err("session pause already in requested state");
                    }
                    o.paused_session = suspended.then_some(session);
                    o.expire_constraints(tick);
                    o.effective_limit()
                };
                w.get_mut::<OutletControl>(id).unwrap().ceiling_kw = effective;
                w.get_mut::<Binding>(id).unwrap().expires = expires;
            }
            Stop { attempt, .. } => {
                if !c.is_charging
                    || c.connectors.interrupted
                    || w.get::<Binding>(id).unwrap().attempt != attempt
                {
                    return Err("stale stop");
                }
                w.get_mut::<Charger>(id).unwrap().connectors.interrupted = true;
                w.resource_mut::<Observations>().outlets[outlet].remote_stop = true;
                outcome = Pending;
            }
            Jam { .. } => {
                if !c.is_charging {
                    return Err("no active charge");
                }
                w.get_mut::<Charger>(id).unwrap().connectors.jammed = true;
            }
            Fault { .. } => {
                if c.current_fault.is_some() || c.connectors.jammed || c.is_charging {
                    return Err("requires healthy idle station");
                }
                w.get_mut::<Charger>(id)
                    .unwrap()
                    .inject_fault(FaultType::GroundFault, tick as f32 / HZ as f32);
            }
        }
        self.sync_outlet(outlet, id);
        Ok(outcome)
    }
}

/// Rebuild world-local entity references at the start of every step. The
/// checkpoint stores durable reservations on the outlet, never ECS handles.
pub(super) fn reservations(
    mut holds: ResMut<VisitHolds>,
    mut obs: ResMut<Observations>,
    mut pending: ResMut<PendingEvents>,
    index: Res<ChargerIndex>,
) {
    holds.0.clear();
    let now = obs.tick;
    for outlet in &mut obs.outlets {
        if let Some(reservation) = &outlet.reservation {
            if now >= reservation.until {
                outlet.end_reservation(ReservationEnd::Expired, &mut pending.0);
            } else if let Some(id) =
                index.get_by_position(outlet.charger_id.location, outlet.pad.0, outlet.pad.1)
            {
                holds.0.insert(id, reservation.visit.clone());
            }
        }
    }
}
