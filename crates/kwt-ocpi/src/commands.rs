//! Commands are acknowledged for processing first. The host arbitrates
//! writes. Pending physical events, not the initial receipt, close a job.
use super::*;
use tokens::token_from_body;

const TIMEOUT: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Grant {
    pub method: AuthMethod,
    pub token: CdrToken,
    pub reference: Option<String>,
}
impl Grant {
    pub(super) fn from_token(t: Token, method: AuthMethod, reference: Option<String>) -> Self {
        Self {
            method,
            reference,
            token: CdrToken {
                country_code: t.country_code,
                party_id: t.party_id,
                uid: t.uid,
                token_type: t.token_type,
                contract_id: t.contract_id,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Authorization {
    pub(super) attempt: AttemptId,
    pub(super) token: TokenIdentity,
    pub(super) cached_at: Option<String>,
    pub(super) bound: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub(super) enum Target {
    Start(AttemptId),
    Stop(SessionId),
    Unlock(AttemptId),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Callback {
    pub id: String,
    pub path: String,
    pub deadline: u64,
    pub target: Option<Target>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Effect {
    Command {
        callback: Callback,
        grant: Option<Grant>,
    },
    Authorization {
        attempt: AttemptId,
        grant: Option<Grant>,
    },
    Reserve {
        callback: Callback,
        booking: Box<Booking>,
    },
    Cancel {
        callback: Callback,
        external: String,
        serial: u64,
        operator_url: Option<String>,
    },
    Profile {
        session: String,
        request_id: Option<String>,
        next: Option<Schedule>,
        callback: Option<String>,
        deadline: u64,
    },
    Preference {
        session: String,
        request_id: Option<String>,
        goal: Option<Goal>,
        deadline: u64,
    },
}

impl Cpo {
    pub(super) fn processing(&self, id: &str) -> bool {
        self.pending.contains_key(id)
            || self.starts.values().any(|s| s.callback.id == id)
            || self.commands.contexts().any(|effect| match effect {
                Effect::Command { callback, .. }
                | Effect::Reserve { callback, .. }
                | Effect::Cancel { callback, .. } => callback.id == id,
                Effect::Profile { request_id, .. } | Effect::Preference { request_id, .. } => {
                    request_id.as_deref() == Some(id)
                }
                Effect::Authorization { .. } => false,
            })
    }

    pub(super) fn busy(&self, target: Target) -> bool {
        self.pending.values().any(|c| c.target == Some(target))
            || self.commands.contexts().any(|e| match e {
                Effect::Command { callback, .. } => callback.target == Some(target),
                Effect::Authorization { attempt, .. } => target == Target::Start(*attempt),
                _ => false,
            })
            || self.outbox.values().any(|d| {
                d.authorization
                    .as_ref()
                    .is_some_and(|a| target == Target::Start(a.attempt))
            })
    }

    pub(super) fn command_response(&self, result: CommandResponseType) -> Response {
        self.ok(json!(CommandResponse {
            result,
            timeout: TIMEOUT as i32,
            message: None
        }))
    }
    pub(super) fn command(&mut self, req: &Request, action: &str) -> Response {
        use CommandResponseType::*;
        let b = &req.body;
        let Some(url) = b["response_url"].as_str().filter(|s| valid_url(s)) else {
            return self.invalid();
        };
        let mut callback = Callback {
            id: req.request_id.clone(),
            path: url.into(),
            deadline: self.clock.tick.saturating_add(TIMEOUT * HZ),
            target: None,
        };
        let mut reject = Rejected;
        let Some(action) = CommandKind::from_name(action) else {
            return self.command_response(NotSupported);
        };
        let op = match action {
            CommandKind::ReserveNow => return self.reserve_now(b, callback),
            CommandKind::StartSession | CommandKind::UnlockConnector => {
                let Some(loc) = b["location_id"].as_str().filter(|s| wire::ci_string(s, 36)) else {
                    return self.invalid();
                };
                let Some(site) = self
                    .locations
                    .values()
                    .find(|l| l.id.eq_ignore_ascii_case(loc))
                else {
                    return self.response(
                        404,
                        status::UNKNOWN_LOCATION,
                        "Unknown location",
                        Value::Null,
                    );
                };
                let evse = b["evse_uid"].as_str().filter(|s| wire::ci_string(s, 36));
                let connector = b["connector_id"]
                    .as_str()
                    .filter(|s| wire::ci_string(s, 36));
                if b.get("evse_uid").is_some() && evse.is_none()
                    || b.get("connector_id").is_some() && connector.is_none()
                    || connector.is_some() && evse.is_none()
                    || action == CommandKind::UnlockConnector && connector.is_none()
                {
                    return self.invalid();
                }
                if action == CommandKind::StartSession {
                    let (Some(token), Ok(reference)) =
                        (token_from_body(&b["token"]), wire::reference(b))
                    else {
                        return self.invalid();
                    };
                    return self.start_request(loc, evse, connector, token, reference, callback);
                }
                let Some(contact) = site
                    .evses
                    .iter()
                    .find(|e| evse.is_some_and(|s| s.eq_ignore_ascii_case(&e.uid)))
                    .and_then(|e| self.ports.get(&e.uid))
                    .filter(|port| port.reachable())
                    .and_then(|port| port.contact.as_ref())
                    .filter(|c| {
                        connector.is_some_and(|s| s == c.attempt.connector.number.to_string())
                            && c.session.is_none()
                            && !self.busy(Target::Start(c.attempt))
                    })
                else {
                    return self.command_response(Rejected);
                };
                callback.target = Some(Target::Unlock(contact.attempt));
                Operation::Unlock {
                    attempt: contact.attempt,
                }
            }
            CommandKind::StopSession => {
                let Some(id) = b["session_id"].as_str().filter(|s| wire::ci_string(s, 36)) else {
                    return self.invalid();
                };
                let Some(record) = self
                    .peer_record(id)
                    .filter(|s| s.value.status == SessionStatus::Active)
                else {
                    return self.command_response(UnknownSession);
                };
                if !self.ports[&record.value.evse_uid].reachable() {
                    return self.command_response(Rejected);
                }
                let session = record.charge.as_ref().unwrap().key;
                callback.target = Some(Target::Stop(session));
                Operation::Stop { session }
            }
            CommandKind::CancelReservation => {
                let Some(id) = b["reservation_id"]
                    .as_str()
                    .filter(|s| wire::ci_string(s, 36))
                else {
                    return self.invalid();
                };
                if self.reservation_busy(id) {
                    return self.command_response(Rejected);
                }
                let Some(booking) = self
                    .booking(id)
                    .filter(|b| self.ports[&b.uid].reservation.as_ref() == Some(&b.hold))
                else {
                    self.callback(&callback.path, CommandResultType::UnknownReservation);
                    return self.command_response(Accepted);
                };
                if !self.ports[&booking.uid].reachable() {
                    return self.command_response(Rejected);
                }
                let operation = Operation::CancelReservation {
                    charger: self.ports[&booking.uid].equipment.id,
                    id: booking.hold.id.clone(),
                };
                self.commands.submit(
                    operation,
                    Effect::Cancel {
                        callback,
                        serial: booking.serial,
                        external: booking.external.clone(),
                        operator_url: None,
                    },
                );
                return self.command_response(Accepted);
            }
        };
        if callback.target.is_some_and(|t| self.busy(t)) {
            if matches!(callback.target, Some(Target::Stop(_))) {
                reject = UnknownSession;
            }
            return self.command_response(reject);
        }
        self.commands.submit(
            op,
            Effect::Command {
                callback,
                grant: None,
            },
        );
        self.command_response(Accepted)
    }

    pub(super) fn callback(&mut self, url: &str, result: CommandResultType) {
        self.queue(
            Method::Post,
            url.into(),
            json!(CommandResult {
                result,
                message: None
            }),
            None,
        );
    }
    pub(super) fn physical_result(&mut self, event: &Transition) {
        use CommandResultType::*;
        let (target, result) = match event {
            Transition::ChargingStarted { attempt, .. } => (Target::Start(*attempt), Accepted),
            Transition::ChargingStopped { reading, .. } => {
                (Target::Stop(reading.session), Accepted)
            }
            Transition::AuthorizationDecided {
                attempt,
                allow: false,
            } => (Target::Start(*attempt), Rejected),
            Transition::VehicleDisconnected(c) => {
                self.resolve(Target::Start(c.attempt), Failed);
                (Target::Unlock(c.attempt), Accepted)
            }
            _ => return,
        };
        self.resolve(target, result);
    }
    fn resolve(&mut self, target: Target, result: CommandResultType) {
        if let Some(id) = self
            .pending
            .iter()
            .find_map(|(id, c)| (c.target == Some(target)).then_some(id.clone()))
        {
            let cb = self.pending.remove(&id).unwrap();
            self.callback(&cb.path, result);
        }
    }
    pub(super) fn expire_commands(&mut self) {
        let now = self.clock.tick;
        if !self.starts.is_empty() {
            let expired: Vec<_> = self
                .starts
                .extract_if(.., |_, s| s.callback.deadline <= now)
                .map(|(_, start)| start.callback)
                .collect();
            for callback in expired {
                self.callback(&callback.path, CommandResultType::Timeout);
            }
        }
        let overdue = self.commands.expire(|effect| match effect {
            Effect::Command { callback, .. }
            | Effect::Reserve { callback, .. }
            | Effect::Cancel { callback, .. } => callback.deadline <= now,
            Effect::Profile { deadline, .. } | Effect::Preference { deadline, .. } => {
                *deadline <= now
            }
            Effect::Authorization { .. } => false,
        });
        for command in overdue {
            match command {
                Effect::Cancel {
                    callback,
                    serial,
                    operator_url,
                    ..
                } => self.cancel_result(serial, operator_url, callback, CommandResultType::Timeout),
                Effect::Command { callback, .. } | Effect::Reserve { callback, .. } => {
                    self.callback(&callback.path, CommandResultType::Timeout)
                }
                Effect::Profile {
                    callback: Some(path),
                    ..
                } => self.profile_callback(path, "REJECTED"),
                _ => {}
            }
        }
        let expired: Vec<_> = self
            .pending
            .values()
            .filter(|c| c.deadline <= self.clock.tick)
            .map(|c| c.id.clone())
            .collect();
        for id in expired {
            let cb = self.pending.remove(&id).unwrap();
            self.callback(&cb.path, CommandResultType::Timeout);
        }
    }
    fn granted(&mut self, attempt: AttemptId, grant: Option<Grant>) {
        if let Some(port) = self.ports.get_mut(&self.config.evse_uid(attempt.charger()))
            && port.contact.as_ref().is_some_and(|c| c.attempt == attempt)
        {
            port.grant = grant;
        }
    }
}

impl kwt_server::adapter::CommandReview for Cpo {
    fn queued_commands(&self) -> impl Iterator<Item = (u64, &Operation)> {
        self.commands.queued()
    }
    fn take_command(&mut self, id: u64) -> Option<CommandRequest> {
        self.commands.take_one(&self.clock.network_id, id)
    }
}

impl CommandSource for Cpo {
    fn take_commands(&mut self) -> Vec<CommandRequest> {
        self.commands.take(&self.clock.network_id)
    }
    fn command_result(&mut self, id: u64, result: CommandOutcome) -> Result<(), String> {
        let success = result.status != CommandStatus::Rejected;
        match self.commands.complete(id)? {
            Effect::Cancel {
                callback,
                serial,
                operator_url,
                ..
            } => {
                self.cancel_result(
                    serial,
                    operator_url,
                    callback,
                    if success {
                        CommandResultType::Accepted
                    } else {
                        CommandResultType::Rejected
                    },
                );
            }
            Effect::Reserve { callback, booking } => {
                if success {
                    self.commit_booking(*booking, result.tick);
                }
                self.callback(
                    &callback.path,
                    if success {
                        CommandResultType::Accepted
                    } else {
                        CommandResultType::Rejected
                    },
                );
            }
            Effect::Authorization { attempt, grant } => {
                if success {
                    self.granted(attempt, grant);
                }
            }
            Effect::Command { callback, grant } => {
                if !success {
                    self.callback(&callback.path, CommandResultType::Rejected);
                } else if let Some(target) = callback.target {
                    if let Target::Start(attempt) = target {
                        self.granted(attempt, grant);
                    }
                    self.pending.insert(callback.id.clone(), callback);
                } else {
                    self.callback(&callback.path, CommandResultType::Accepted);
                }
            }
            Effect::Profile {
                session,
                next,
                callback,
                ..
            } => self.profile_result(session, next, callback, success),
            Effect::Preference { session, goal, .. } => {
                if success
                    && let Some(port) = self.ports.get_mut(&self.sessions[&session].value.evse_uid)
                    && port.session_id.as_ref() == Some(&session)
                {
                    port.preference = goal;
                }
            }
        }
        Ok(())
    }
}
