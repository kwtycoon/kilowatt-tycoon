//! A remote start can precede the cable connection only for a known visit.
//! It does not hold a parking bay or authorize the next person to arrive.
use super::*;
use commands::Target;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct WaitingStart {
    pub callback: Callback,
    chargers: Vec<ChargerId>,
    connector: Option<String>,
    token: Token,
    reference: Option<String>,
}

impl Cpo {
    pub(super) fn check_starts(&self) -> Result<(), String> {
        for (visit, start) in &self.starts {
            let callback = &start.callback;
            if self.bound_visit(&start.token) != Some(visit)
                || start.chargers.is_empty()
                || start
                    .chargers
                    .iter()
                    .any(|c| !self.supervised.contains(&c.location.0))
                || callback.deadline <= self.clock.tick
                || callback.target.is_some()
                || !valid_url(&callback.path)
                || !self.recent.iter().any(|c| c.req.request_id == callback.id)
            {
                return Err("invalid saved remote start".into());
            }
        }
        Ok(())
    }

    fn accepts_start(&self, attempt: AttemptId, visit: &str, token: &Token) -> bool {
        self.waiting(attempt).is_some_and(|c| c.visit == visit)
            && self.matches_visit(token, visit)
            && self
                .bookings
                .get(&self.config.evse_uid(attempt.charger()))
                .is_none_or(|b| b.matches(token))
            && !self.busy(Target::Start(attempt))
            && !self.busy(Target::Unlock(attempt))
    }

    pub(super) fn start_request(
        &mut self,
        location: &str,
        evse: Option<&str>,
        connector: Option<&str>,
        token: Token,
        reference: Option<String>,
        callback: Callback,
    ) -> Response {
        use CommandResponseType::*;
        if !self.config.permits(&token.country_code, &token.party_id) {
            return self.command_response(Rejected);
        }
        let mut chargers = Vec::new();
        let mut ready = None;
        for (uid, port) in &self.ports {
            let charger = port.equipment.id;
            if !port.reachable()
                || !self.supervised.contains(&charger.location.0)
                || !self.locations[&charger.location.0]
                    .id
                    .eq_ignore_ascii_case(location)
                || evse.is_some_and(|id| !uid.eq_ignore_ascii_case(id))
                || connector.is_some_and(|s| {
                    !port
                        .equipment
                        .connectors
                        .iter()
                        .any(|(lead, _)| lead.number.to_string() == s)
                })
            {
                continue;
            }
            if let Some(contact) = &port.contact {
                if port.awaiting
                    && self.matches_visit(&token, &contact.visit)
                    && connector.is_none_or(|s| contact.attempt.connector.number.to_string() == s)
                {
                    // A site-only request without a binding can be ambiguous.
                    if ready.is_some()
                        || !self.accepts_start(contact.attempt, &contact.visit, &token)
                    {
                        return self.command_response(Rejected);
                    }
                    ready = Some((contact.attempt, contact.visit.clone()));
                }
            } else if port.status == ChargerStatus::Available
                || port.status == ChargerStatus::Reserved
                    && self.bookings.get(uid).is_some_and(|b| b.matches(&token))
            {
                chargers.push(charger);
            }
        }
        if let Some((attempt, visit)) = ready {
            self.submit_start(attempt, visit, token, reference, callback);
        } else {
            let Some(visit) = self.bound_visit(&token) else {
                return self.command_response(Rejected);
            };
            if chargers.is_empty()
                || self.starts.contains_key(visit)
                || self
                    .ports
                    .values()
                    .any(|p| p.contact.as_ref().is_some_and(|c| c.visit == visit))
            {
                return self.command_response(Rejected);
            }
            self.starts.insert(
                visit.into(),
                WaitingStart {
                    callback,
                    chargers,
                    connector: connector.map(str::to_owned),
                    token,
                    reference,
                },
            );
        }
        self.command_response(Accepted)
    }

    pub(super) fn check_start_binding(&mut self, visit: &str) {
        if self
            .starts
            .get(visit)
            .is_some_and(|s| self.bound_visit(&s.token) != Some(visit))
        {
            let start = self.starts.remove(visit).unwrap();
            self.callback(&start.callback.path, CommandResultType::Rejected);
        }
    }

    pub(super) fn start_on_connection(&mut self, attempt: AttemptId, visit: &str) {
        let Some(start) = self.starts.remove(visit) else {
            return;
        };
        if !start.chargers.contains(&attempt.charger())
            || start
                .connector
                .is_some_and(|s| s != attempt.connector.number.to_string())
            || self.bound_visit(&start.token) != Some(visit)
            || !self.accepts_start(attempt, visit, &start.token)
        {
            self.callback(&start.callback.path, CommandResultType::Rejected);
            return;
        }
        self.submit_start(
            attempt,
            visit.into(),
            start.token,
            start.reference,
            start.callback,
        );
    }

    fn submit_start(
        &mut self,
        attempt: AttemptId,
        visit: String,
        token: Token,
        reference: Option<String>,
        mut callback: Callback,
    ) {
        callback.target = Some(Target::Start(attempt));
        self.commands.submit(
            Operation::Start { attempt, visit },
            Effect::Command {
                callback,
                grant: Some(Grant::from_token(token, AuthMethod::Command, reference)),
            },
        );
    }
}
