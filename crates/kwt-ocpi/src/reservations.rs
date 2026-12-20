//! The eMSP's reservation reference is scoped to this partner. The physical
//! hold and the public OCPI session have separately allocated identities.
use super::*;
use tokens::token_from_body;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Booking {
    pub serial: u64,
    pub external: String,
    pub uid: String,
    pub hold: Reservation,
    pub grant: Grant,
    pub started: u64,
    pub authorized: u64,
    request: String,
    response_url: String,
}

impl Booking {
    pub fn matches(&self, token: &Token) -> bool {
        let owner = &self.grant.token;
        owner.token_type == token.token_type
            && owner.uid.eq_ignore_ascii_case(&token.uid)
            && owner.country_code.eq_ignore_ascii_case(&token.country_code)
            && owner.party_id.eq_ignore_ascii_case(&token.party_id)
            && owner.contract_id.eq_ignore_ascii_case(&token.contract_id)
    }
}

impl Cpo {
    pub(super) fn reservation_busy(&self, id: &str) -> bool {
        self.commands.contexts().any(|e| match e {
            Effect::Reserve { booking, .. } => booking.external.eq_ignore_ascii_case(id),
            Effect::Cancel { external, .. } => external.eq_ignore_ascii_case(id),
            _ => false,
        })
    }

    pub(super) fn booking(&self, external: &str) -> Option<&Booking> {
        self.bookings
            .values()
            .find(|b| b.external.eq_ignore_ascii_case(external))
    }

    pub(super) fn reserve_now(&mut self, body: &Value, callback: Callback) -> Response {
        use CommandResponseType::*;
        let (Some(external), Some(location), Some(token), Some(expiry), Ok(reference)) = (
            body["reservation_id"]
                .as_str()
                .filter(|s| wire::ci_string(s, 36)),
            body["location_id"]
                .as_str()
                .filter(|s| wire::ci_string(s, 36)),
            token_from_body(&body["token"]),
            body["expiry_date"].as_str().and_then(wire::timestamp),
            wire::reference(body),
        ) else {
            return self.invalid();
        };
        if !self.config.permits(&token.country_code, &token.party_id) {
            return self.command_response(Rejected);
        }
        let evse = body["evse_uid"].as_str().filter(|s| wire::ci_string(s, 36));
        if body.get("evse_uid").is_some() && evse.is_none() || body.get("connector_id").is_some() {
            return self.invalid();
        }
        let Some(site) = self
            .locations
            .values()
            .find(|l| l.id.eq_ignore_ascii_case(location))
        else {
            return self.response(
                404,
                status::UNKNOWN_LOCATION,
                "Unknown location",
                Value::Null,
            );
        };
        let Some(visit) = self.bound_visit(&token) else {
            return self.command_response(Rejected);
        };
        let until = self.clock.tick_at(expiry);
        if until <= self.clock.tick
            || self.reservation_busy(external)
            || self
                .commands
                .contexts()
                .any(|e| matches!(e, Effect::Reserve {booking,..} if booking.hold.visit == *visit))
        {
            return self.command_response(Rejected);
        }

        let previous = self.booking(external);
        if let Some(old) = previous
            && (!old.matches(&token)
                || old.hold.visit != *visit
                || !self.ports[&old.uid].reachable()
                || self.ports[&old.uid].reservation.as_ref() != Some(&old.hold)
                || !site.evses.iter().any(|e| e.uid == old.uid))
        {
            return self.command_response(Rejected);
        }
        let selected = evse.or_else(|| previous.map(|b| b.uid.as_str()));
        let Some((uid, port)) =
            site.evses
                .iter()
                .filter(|e| selected.is_none_or(|s| s.eq_ignore_ascii_case(&e.uid)))
                .filter_map(|e| self.ports.get(&e.uid).map(|p| (&e.uid, p)))
                .find(|(uid, p)| {
                    p.reachable()
                        && (p.status == ChargerStatus::Available
                            || previous.is_some_and(|b| b.uid == **uid))
                        && !self.commands.contexts().any(
                            |e| matches!(e,Effect::Reserve{booking,..} if booking.uid == **uid),
                        )
                })
        else {
            return self.command_response(Rejected);
        };

        let serial = previous.map_or(self.next_booking, |b| b.serial);
        let hold = Reservation {
            id: format!("ocpi:{}", self.config.reservation_id(serial)),
            visit: visit.to_owned(),
            until,
        };
        let operation = match previous {
            Some(b) => Operation::ReplaceReservation {
                charger: self.ports[&b.uid].equipment.id,
                target: port.equipment.id,
                expected: b.hold.clone(),
                until,
            },
            None => Operation::Reserve {
                charger: port.equipment.id,
                reservation: hold.clone(),
            },
        };
        let reference = reference.or_else(|| previous.and_then(|b| b.grant.reference.clone()));
        let booking = Box::new(Booking {
            serial,
            uid: uid.clone(),
            external: external.to_ascii_uppercase(),
            hold,
            grant: Grant::from_token(token, AuthMethod::Command, reference),
            started: previous.map_or(self.clock.tick, |b| b.started),
            authorized: self.clock.tick,
            request: callback.id.clone(),
            response_url: callback.path.clone(),
        });
        if previous.is_none() {
            self.next_booking += 1;
        }
        self.commands
            .submit(operation, Effect::Reserve { callback, booking });
        self.command_response(Accepted)
    }

    /// A checkpoint may observe the station's journal between execution and
    /// delivery of the host result. Replaying that same decision is harmless.
    pub(super) fn observe_booking(&mut self, uid: &str, hold: &Reservation) {
        let pending = self.commands.contexts().find_map(|effect| match effect {
            Effect::Reserve { booking, .. } if booking.uid == uid && &booking.hold == hold => {
                Some(booking.as_ref().clone())
            }
            _ => None,
        });
        if let Some(booking) = pending {
            self.commit_booking(booking, self.clock.tick);
        }
    }

    pub(super) fn commit_booking(&mut self, mut booking: Booking, tick: u64) {
        let id = self.config.reservation_id(booking.serial);
        let existing = self.session(&id);
        if existing.is_some_and(|s| s.status != SessionStatus::Reservation)
            || self
                .bookings
                .get(&booking.uid)
                .is_some_and(|b| b.request == booking.request)
        {
            return;
        }
        let Some(port) = self.ports.get(&booking.uid) else {
            return;
        };
        if existing.is_none() {
            booking.started = tick;
        }
        let site = &self.locations[&port.equipment.id.location.0];
        let now = self
            .clock
            .at(tick)
            .to_rfc3339_opts(SecondsFormat::Millis, true);
        let value = Session {
            country_code: site.country_code.clone(),
            party_id: site.party_id.clone(),
            id: id.clone(),
            start_date_time: existing.map_or_else(|| now.clone(), |s| s.start_date_time.clone()),
            end_date_time: None,
            kwh: 0.,
            cdr_token: booking.grant.token.clone(),
            auth_method: AuthMethod::Command,
            authorization_reference: booking.grant.reference.clone(),
            location_id: site.id.clone(),
            evse_uid: booking.uid.clone(),
            connector_id: "#NA".into(),
            currency: self.config.currency.clone(),
            charging_periods: Vec::new(),
            total_cost: None,
            status: SessionStatus::Reservation,
            last_updated: now,
        };
        self.bookings.retain(|_, b| b.serial != booking.serial);
        self.sessions.insert(
            id.clone(),
            Record {
                value,
                roaming: true,
                reservation: Some(booking.serial),
                charge: None,
            },
        );
        self.push(
            Method::Put,
            module::SESSIONS,
            &id,
            json!(self.sessions[&id].value),
        );
        self.bookings.insert(booking.uid.clone(), booking);
    }

    pub(super) fn reservation_cancelled(&mut self, uid: &str) {
        let booking = &self.bookings[uid];
        // A group can checkpoint after the physical cancellation but before
        // returning the host outcome. Only notify the original URL if it turns
        // out that the eMSP's cancellation lost a race with the operator.
        let waiting = self
            .commands
            .contexts_mut()
            .find_map(|effect| match effect {
                Effect::Cancel {
                    serial,
                    operator_url,
                    ..
                } if *serial == booking.serial => Some(operator_url),
                _ => None,
            });
        let path = booking.response_url.clone();
        if let Some(url) = waiting {
            *url = Some(path);
        } else {
            self.callback(&path, CommandResultType::CanceledReservation);
        }
    }

    pub(super) fn cancel_result(
        &mut self,
        serial: u64,
        operator_url: Option<String>,
        callback: Callback,
        result: CommandResultType,
    ) {
        if matches!(result, CommandResultType::Accepted) {
            // The host result can also arrive before the journal event.
            if let Some(uid) = self
                .bookings
                .values()
                .find(|b| b.serial == serial)
                .map(|b| b.uid.clone())
            {
                self.close_unused(&uid);
            }
        } else if let Some(url) = operator_url {
            self.callback(&url, CommandResultType::CanceledReservation);
        }
        self.callback(&callback.path, result);
    }

    pub(super) fn close_unused(&mut self, uid: &str) {
        let Some(b) = self.bookings.remove(uid) else {
            return;
        };
        let id = self.config.reservation_id(b.serial);
        let now = self.time();
        let session = &mut self.sessions[&id].value;
        session.last_updated = now.clone();
        session.end_date_time = Some(now);
        session.status = SessionStatus::Completed;
        // The game charges no reservation fee. No energy transaction occurred.
        session.total_cost = Some(Price {
            before_taxes: 0.,
            taxes: None,
        });
        let body = json!(session);
        self.push(Method::Put, module::SESSIONS, &id, body);
    }
}
