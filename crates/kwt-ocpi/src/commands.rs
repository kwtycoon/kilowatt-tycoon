//! Commands are acknowledged for processing first. The host arbitrates
//! writes. Pending physical events, not the initial receipt, close a job.
use super::*;

const TIMEOUT: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Grant {
    pub method: AuthMethod,
    pub token: CdrToken,
    pub reference: Option<String>,
}
impl Grant {
    fn from_token(t: Token, method: AuthMethod, reference: Option<String>) -> Self {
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
    attempt: AttemptId,
    token: Token,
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
    Profile {
        session: String,
        kw: Option<f32>,
        next: Option<Schedule>,
        callback: Option<String>,
    },
}

fn key(country: &str, party: &str, uid: &str, kind: TokenType) -> String {
    format!("{country}-{party}-{kind:?}-{uid}").to_ascii_uppercase()
}
fn token_key(t: &Token) -> String {
    key(&t.country_code, &t.party_id, &t.uid, t.token_type)
}
// A token identifier occupies one URL segment. Reserved bytes must not
// introduce a query, path traversal or a fragment in a host request.
fn token_segment(uid: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in uid.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'~' | b'.') {
            out.push(char::from(b));
        } else {
            write!(&mut out, "%{b:02X}").unwrap();
        }
    }
    out
}
fn valid(t: &Token) -> bool {
    t.country_code.len() == 2
        && t.country_code.bytes().all(|b| b.is_ascii_alphabetic())
        && t.party_id.len() == 3
        && t.party_id.bytes().all(|b| b.is_ascii_alphanumeric())
        && (1..=36).contains(&t.uid.len())
        && !matches!(t.uid.as_str(), "." | "..")
        && t.uid.bytes().all(|c| c.is_ascii_graphic() && c != b'/')
        && (1..=36).contains(&t.contract_id.len())
        && (1..=64).contains(&t.issuer.len())
        && t.last_updated.parse::<DateTime<Utc>>().is_ok()
}
fn token_from_body(body: &Value) -> Option<Token> {
    serde_json::from_value::<Token>(body.clone())
        .ok()
        .filter(valid)
}

impl Cpo {
    pub(super) fn token_request(
        &mut self,
        req: &Request,
        country: &str,
        party: &str,
        uid: &str,
    ) -> Response {
        let kind = req.query.token_type.unwrap_or(TokenType::Rfid);
        let key = key(country, party, uid, kind);
        let existing = self.tokens.get(&key);
        let unknown = || self.response(404, status::UNKNOWN_TOKEN, "Unknown token", Value::Null);
        let body = match req.method {
            Method::Get => return existing.map_or_else(unknown, |value| self.ok(value.clone())),
            Method::Put => req.body.clone(),
            Method::Patch => {
                let Some(mut value) = existing.cloned() else {
                    return unknown();
                };
                let Some(update) = req
                    .body
                    .as_object()
                    .filter(|v| v.contains_key("last_updated"))
                else {
                    return self.invalid();
                };
                for (k, v) in update {
                    value[k] = v.clone();
                }
                value
            }
            _ => return self.unsupported(),
        };
        let Some(token) = token_from_body(&body).filter(|t| token_key(t) == key) else {
            return self.invalid();
        };
        if existing
            .and_then(|e| e["last_updated"].as_str())
            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
            .is_some_and(|old| {
                token
                    .last_updated
                    .parse::<DateTime<Utc>>()
                    .is_ok_and(|date| date < old)
            })
        {
            return self.invalid();
        }
        self.tokens.insert(key, body);
        self.ok(Value::Null)
    }

    pub fn bind_token(&mut self, token: &Token, visit: &str) -> Result<(), String> {
        if !valid(token) || visit.trim().is_empty() || visit.len() > 128 {
            return Err("invalid token or visit".into());
        }
        self.bindings.insert(token_key(token), visit.into());
        Ok(())
    }
    pub fn unbind_token(&mut self, token: &Token) {
        self.bindings.remove(&token_key(token));
    }
    fn waiting(&self, attempt: AttemptId) -> Option<&Contact> {
        let port = self.ports.get(&self.config.evse_uid(attempt.charger()))?;
        port.contact
            .as_ref()
            .filter(|c| port.awaiting && c.attempt == attempt)
    }
    fn usable(&self, t: &Token, visit: &str) -> bool {
        let key = token_key(t);
        t.valid
            && self.bindings.get(&key).is_none_or(|v| v == visit)
            && self
                .tokens
                .get(&key)
                .is_none_or(|v| v["valid"] == true && v["contract_id"] == t.contract_id)
    }

    /// Decide locally only for a whitelisted token, otherwise hand the
    /// authorization request to the eMSP through the host.
    pub fn authorize(&mut self, attempt: AttemptId, token: Token) -> Result<(), String> {
        let c = self
            .waiting(attempt)
            .ok_or("contact is not awaiting admission")?;
        if !valid(&token) || !self.usable(&token, &c.visit) {
            return Err("invalid or blocked token".into());
        }
        if self.busy(Target::Start(attempt)) {
            return Err("authorization pending".into());
        }
        let stored = self
            .tokens
            .get(&token_key(&token))
            .and_then(token_from_body);
        let token = stored.unwrap_or(token);
        if token.whitelist == WhitelistType::Always && self.tokens.contains_key(&token_key(&token))
        {
            let grant = Grant::from_token(token, AuthMethod::Whitelist, None);
            return self.admission(attempt, Some(grant));
        }
        let path = format!(
            "{}/{}/authorize?type={}",
            module::TOKENS,
            token_segment(&token.uid),
            json!(token.token_type).as_str().unwrap()
        );
        let body = json!({
            "location_id": self.config.location_id(attempt.charger().location),
            "evse_uids": [self.config.evse_uid(attempt.charger())]
        });
        self.queue(
            Method::Post,
            path,
            body,
            Some(Authorization { attempt, token }),
        );
        Ok(())
    }
    pub(super) fn authorization_result(
        &mut self,
        auth: Authorization,
        value: &Value,
    ) -> Result<(), String> {
        let token = token_from_body(&value["token"])
            .filter(|t| token_key(t) == token_key(&auth.token))
            .ok_or("authorization token mismatch")?;
        let Some(c) = self.waiting(auth.attempt) else {
            return Ok(());
        };
        let allow =
            matches!(value["allowed"].as_str(), Some("ALLOWED")) && self.usable(&token, &c.visit);
        let grant = allow.then(|| {
            Grant::from_token(
                token,
                AuthMethod::AuthRequest,
                value["authorization_reference"].as_str().map(String::from),
            )
        });
        self.admission(auth.attempt, grant)
    }
    fn admission(&mut self, attempt: AttemptId, grant: Option<Grant>) -> Result<(), String> {
        let visit = self
            .waiting(attempt)
            .ok_or("contact expired")?
            .visit
            .clone();
        self.commands.submit(
            Operation::Authorize {
                attempt,
                visit,
                allow: grant.is_some(),
            },
            Effect::Authorization { attempt, grant },
        );
        Ok(())
    }
    fn busy(&self, target: Target) -> bool {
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

    fn command_response(&self, result: CommandResponseType) -> Response {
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
        let mut grant = None;
        let mut reject = Rejected;
        let Some(action) = CommandKind::from_name(action) else {
            return self.command_response(NotSupported);
        };
        let op = match action {
            CommandKind::StartSession | CommandKind::ReserveNow | CommandKind::UnlockConnector => {
                let Some(loc) = b["location_id"].as_str() else {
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
                let evse = b["evse_uid"].as_str();
                let connector = b["connector_id"].as_str();
                if connector.is_some() && evse.is_none() {
                    return self.invalid();
                }
                if action == CommandKind::UnlockConnector && (connector.is_none() || evse.is_none())
                {
                    return self.invalid();
                }
                let port = site
                    .evses
                    .iter()
                    .filter(|e| evse.is_none_or(|id| id.eq_ignore_ascii_case(&e.uid)))
                    .filter_map(|e| self.ports.get(&e.uid))
                    .find(|port| {
                        if action == CommandKind::ReserveNow {
                            port.status == ChargerStatus::Available
                        } else {
                            port.contact.as_ref().is_some_and(|c| {
                                connector
                                    .is_none_or(|s| s == c.attempt.connector.number.to_string())
                                    && (action == CommandKind::UnlockConnector || port.awaiting)
                            })
                        }
                    });
                let Some(port) = port else {
                    return self.command_response(Rejected);
                };
                let charger = port.equipment.id;
                if action == CommandKind::UnlockConnector {
                    let attempt = port.contact.as_ref().unwrap().attempt;
                    callback.target = Some(Target::Unlock(attempt));
                    Operation::Unlock { attempt }
                } else {
                    let Some(token) = token_from_body(&b["token"]) else {
                        return self.invalid();
                    };
                    let reference = b["authorization_reference"].as_str().map(String::from);
                    if reference.as_ref().is_some_and(|r| r.len() > 36) {
                        return self.invalid();
                    }
                    if action == CommandKind::ReserveNow {
                        let Some(id) = b["reservation_id"]
                            .as_str()
                            .filter(|s| !s.is_empty() && s.len() <= 36)
                        else {
                            return self.invalid();
                        };
                        let Ok(end) =
                            serde_json::from_value::<DateTime<Utc>>(b["expiry_date"].clone())
                        else {
                            return self.invalid();
                        };
                        let Some(visit) = self.bindings.get(&token_key(&token)) else {
                            return self.command_response(Rejected);
                        };
                        if !self.usable(&token, visit) || end <= self.clock.now() {
                            return self.command_response(Rejected);
                        }
                        let id = format!("ocpi:{}", id.to_ascii_uppercase());
                        if self
                            .ports
                            .values()
                            .any(|p| p.reservation.as_ref().is_some_and(|r| r.id == id))
                        {
                            return self.command_response(Rejected);
                        }
                        Operation::Reserve {
                            charger,
                            reservation: Reservation {
                                id,
                                visit: visit.clone(),
                                until: self.clock.tick_at(end),
                            },
                        }
                    } else {
                        let c = port.contact.as_ref().unwrap();
                        if !self.usable(&token, &c.visit) {
                            return self.command_response(Rejected);
                        }
                        grant = Some(Grant::from_token(token, AuthMethod::Command, reference));
                        callback.target = Some(Target::Start(c.attempt));
                        Operation::Start {
                            attempt: c.attempt,
                            visit: c.visit.clone(),
                        }
                    }
                }
            }
            CommandKind::StopSession => {
                let Some(id) = b["session_id"].as_str() else {
                    return self.invalid();
                };
                let Some(record) = self
                    .sessions
                    .get(&id.to_ascii_uppercase())
                    .filter(|s| s.value.status == SessionStatus::Active)
                else {
                    return self.command_response(UnknownSession);
                };
                let session = record.key;
                callback.target = Some(Target::Stop(session));
                Operation::Stop { session }
            }
            CommandKind::CancelReservation => {
                let Some(id) = b["reservation_id"].as_str() else {
                    return self.invalid();
                };
                let id = format!("ocpi:{}", id.to_ascii_uppercase());
                let Some(port) = self
                    .ports
                    .values()
                    .find(|p| p.reservation.as_ref().is_some_and(|r| r.id == id))
                else {
                    self.callback(&callback.path, CommandResultType::UnknownReservation);
                    return self.command_response(Accepted);
                };
                Operation::CancelReservation {
                    charger: port.equipment.id,
                    id,
                }
            }
        };
        if callback.target.is_some_and(|t| self.busy(t)) {
            if matches!(callback.target, Some(Target::Stop(_))) {
                reject = UnknownSession;
            }
            return self.command_response(reject);
        }
        self.commands
            .submit(op, Effect::Command { callback, grant });
        self.command_response(Accepted)
    }

    fn callback(&mut self, url: &str, result: CommandResultType) {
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
        let overdue = self.commands.expire(
            |effect| matches!(effect, Effect::Command{callback,..} if callback.deadline<=now),
        );
        for command in overdue {
            if let Effect::Command { callback, .. } = command {
                self.callback(&callback.path, CommandResultType::Timeout);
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

impl CommandSource for Cpo {
    fn take_commands(&mut self) -> Vec<CommandRequest> {
        self.commands.take(&self.clock.network_id)
    }
    fn command_result(&mut self, id: u64, result: CommandOutcome) -> Result<(), String> {
        let success = result.status != CommandStatus::Rejected;
        match self.commands.complete(id)? {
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
                kw,
                next,
                callback,
            } => self.profile_result(session, kw, next, callback, success),
        }
        Ok(())
    }
}
