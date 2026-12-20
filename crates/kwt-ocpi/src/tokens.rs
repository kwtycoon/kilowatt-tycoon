//! Token cache, per-visit bindings and eMSP authorization requests.
use super::*;
use commands::Target;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Binding {
    identity: TokenIdentity,
    visit: String,
}

fn key(country: &str, party: &str, uid: &str, kind: TokenType) -> String {
    format!("{country}-{party}-{kind:?}-{uid}").to_ascii_uppercase()
}
pub(super) fn token_key(t: &Token) -> String {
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
pub(super) fn valid_owner(country: &str, party: &str) -> bool {
    country.len() == 2
        && country.bytes().all(|b| b.is_ascii_alphabetic())
        && party.len() == 3
        && party.bytes().all(|b| b.is_ascii_alphanumeric())
}
fn valid_uid(uid: &str) -> bool {
    wire::ci_string(uid, 36) && !matches!(uid, "." | "..")
}
fn text(s: &str) -> bool {
    (1..=64).contains(&s.chars().count()) && !s.chars().any(char::is_control)
}
fn valid(t: &Token) -> bool {
    valid_owner(&t.country_code, &t.party_id)
        && valid_uid(&t.uid)
        && wire::ci_string(&t.contract_id, 36)
        && text(&t.issuer)
        && t.visual_number.as_deref().is_none_or(text)
        && t.group_id.as_deref().is_none_or(|s| wire::ci_string(s, 36))
        && t.language
            .as_deref()
            .is_none_or(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_alphabetic()))
        && t.energy_contract
            .as_ref()
            .is_none_or(|c| text(&c.supplier_name) && c.contract_id.as_deref().is_none_or(text))
        && wire::timestamp(&t.last_updated).is_some()
}

impl TokenIdentity {
    fn key(&self) -> String {
        key(
            &self.country_code,
            &self.party_id,
            &self.uid,
            self.token_type,
        )
    }
    fn valid(&self) -> bool {
        valid_owner(&self.country_code, &self.party_id)
            && valid_uid(&self.uid)
            && self
                .contract_id
                .as_deref()
                .is_none_or(|c| wire::ci_string(c, 36))
    }
    fn contract_matches(&self, id: &str) -> bool {
        self.contract_id
            .as_deref()
            .is_none_or(|c| c.eq_ignore_ascii_case(id))
    }
}

pub(super) fn token_from_body(body: &Value) -> Option<Token> {
    serde_json::from_value::<Token>(body.clone())
        .ok()
        .filter(valid)
}

impl Cpo {
    pub(super) fn check_tokens(&self) -> Result<(), String> {
        let permitted =
            |t: &TokenIdentity| t.valid() && self.config.permits(&t.country_code, &t.party_id);
        if self.tokens.iter().any(|(key, value)| {
            token_from_body(value).is_none_or(|t| {
                *key != token_key(&t) || !self.config.permits(&t.country_code, &t.party_id)
            })
        }) || self
            .offline_denied
            .iter()
            .any(|key| !self.tokens.contains_key(key))
            || self.bindings.iter().any(|(key, b)| {
                b.identity.key() != *key
                    || !permitted(&b.identity)
                    || b.visit.trim().is_empty()
                    || b.visit.len() > 128
            })
            || self.outbox.iter().any(|(&id, d)| {
                id == 0
                    || id > self.next
                    || d.msg.id != id
                    || d.authorization
                        .as_ref()
                        .is_some_and(|a| !permitted(&a.token))
            })
        {
            return Err("invalid saved OCPI token or delivery".into());
        }
        Ok(())
    }

    pub(super) fn token_request(
        &mut self,
        req: &Request,
        country: &str,
        party: &str,
        uid: &str,
    ) -> Response {
        if !valid_owner(country, party) || !valid_uid(uid) {
            return self.invalid();
        }
        if !self.config.permits(country, party) {
            return self.forbidden();
        }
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
            .and_then(wire::timestamp)
            .is_some_and(|old| wire::timestamp(&token.last_updated).is_some_and(|date| date < old))
        {
            return self.invalid();
        }
        if existing.is_none_or(|old| {
            wire::timestamp(&token.last_updated)
                > old["last_updated"].as_str().and_then(wire::timestamp)
        }) {
            self.offline_denied.remove(&key);
        }
        self.tokens.insert(key, body);
        self.ok(Value::Null)
    }

    /// Merge the data array from an authenticated Tokens Sender GET. Validate
    /// the entire page before changing anything. A delayed pull cannot revert a
    /// newer push, including a revocation that arrived during pagination.
    pub fn import_tokens(
        &mut self,
        country: &str,
        party: &str,
        page: &[Value],
    ) -> Result<usize, String> {
        if !valid_owner(country, party) || !self.config.permits(country, party) {
            return Err("invalid token owner".into());
        }
        let mut staged = BTreeMap::new();
        for body in page {
            let token = token_from_body(body)
                .filter(|t| {
                    t.country_code.eq_ignore_ascii_case(country)
                        && t.party_id.eq_ignore_ascii_case(party)
                })
                .ok_or("invalid token or wrong owner")?;
            let key = token_key(&token);
            if staged.insert(key, body).is_some() {
                return Err("duplicate token on page".into());
            }
        }
        let mut updated = 0;
        for (key, body) in staged {
            let date = |value: &Value| value["last_updated"].as_str().and_then(wire::timestamp);
            if self
                .tokens
                .get(&key)
                .is_none_or(|old| date(body) > date(old))
            {
                self.offline_denied.remove(&key);
                self.tokens.insert(key, body.clone());
                updated += 1;
            }
        }
        Ok(updated)
    }

    pub fn bind_token(&mut self, token: &TokenIdentity, visit: &str) -> Result<(), String> {
        if !token.valid()
            || !self.config.permits(&token.country_code, &token.party_id)
            || visit.trim().is_empty()
            || visit.len() > 128
        {
            return Err("invalid token or visit".into());
        }
        let previous = self.bindings.insert(
            token.key(),
            Binding {
                identity: token.clone(),
                visit: visit.into(),
            },
        );
        if let Some(previous) = previous {
            self.check_start_binding(&previous.visit);
        }
        Ok(())
    }
    pub fn unbind_token(&mut self, token: &TokenIdentity) {
        if let Some(previous) = self.bindings.remove(&token.key()) {
            self.check_start_binding(&previous.visit);
        }
    }
    pub(super) fn waiting(&self, attempt: AttemptId) -> Option<&Contact> {
        let port = self.ports.get(&self.config.evse_uid(attempt.charger()))?;
        port.contact
            .as_ref()
            .filter(|c| port.reachable() && port.awaiting && c.attempt == attempt)
    }
    pub(super) fn bound_visit(&self, token: &Token) -> Option<&str> {
        self.bindings
            .get(&token_key(token))
            .filter(|binding| binding.identity.contract_matches(&token.contract_id))
            .map(|binding| binding.visit.as_str())
    }
    pub(super) fn matches_visit(&self, token: &Token, visit: &str) -> bool {
        self.bindings.get(&token_key(token)).is_none_or(|binding| {
            binding.visit == visit && binding.identity.contract_matches(&token.contract_id)
        })
    }

    fn cached_token(&self, token: &Token) -> Option<Token> {
        self.tokens.get(&token_key(token)).and_then(token_from_body)
    }

    /// Route a physical presentation, including an uncached EMAID. Only
    /// authoritative peer records can supply a whitelist policy.
    pub fn authorize(
        &mut self,
        attempt: AttemptId,
        mut token: TokenIdentity,
    ) -> Result<(), String> {
        let c = self
            .waiting(attempt)
            .ok_or("contact is not awaiting admission, or its charger is offline")?;
        let key = token.key();
        if !token.valid()
            || !self.config.permits(&token.country_code, &token.party_id)
            || self
                .bindings
                .get(&key)
                .is_some_and(|binding| binding.visit != c.visit)
        {
            return Err("invalid token or wrong visit".into());
        }
        if let Some(expected) = self
            .bindings
            .get(&key)
            .and_then(|b| b.identity.contract_id.as_ref())
        {
            if !token.contract_matches(expected) {
                return Err("token contract mismatch".into());
            }
            token.contract_id = Some(expected.clone());
        }
        if self.busy(Target::Start(attempt)) || self.busy(Target::Unlock(attempt)) {
            return Err("authorization pending".into());
        }
        if let Some(booking) = self.bookings.get(&self.config.evse_uid(attempt.charger())) {
            let owner = &booking.grant.token;
            if !owner.uid.eq_ignore_ascii_case(&token.uid)
                || owner.token_type != token.token_type
                || !owner.country_code.eq_ignore_ascii_case(&token.country_code)
                || !owner.party_id.eq_ignore_ascii_case(&token.party_id)
                || !token.contract_matches(&owner.contract_id)
            {
                return Err("token does not match the reservation".into());
            }
            if matches!(token.token_type, TokenType::AppUser | TokenType::AdHocUser)
                || token.token_type == TokenType::Rfid
                    && self.clock.tick - booking.authorized < 900 * HZ
            {
                return self.admission(attempt, Some(booking.grant.clone()));
            }
            token.contract_id = Some(owner.contract_id.clone());
        }
        if let Some(stored) = self.tokens.get(&key).and_then(token_from_body) {
            if !token.contract_matches(&stored.contract_id) {
                return Err("token contract mismatch".into());
            }
            if stored.whitelist == WhitelistType::Always {
                let grant = (stored.valid && !self.offline_denied.contains(&key))
                    .then(|| Grant::from_token(stored, AuthMethod::Whitelist, None));
                return self.admission(attempt, grant);
            }
            token.contract_id = Some(stored.contract_id);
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
            Some(Authorization {
                attempt,
                token,
                cached_at: self
                    .tokens
                    .get(&key)
                    .and_then(|t| t["last_updated"].as_str())
                    .map(str::to_owned),
                bound: self.bindings.contains_key(&key),
            }),
        );
        Ok(())
    }
    pub(super) fn authorization_denied(
        &mut self,
        auth: Authorization,
        code: u16,
    ) -> Result<(), String> {
        let key = auth.token.key();
        if code == status::UNKNOWN_TOKEN
            && self
                .tokens
                .get(&key)
                .is_some_and(|t| t["last_updated"].as_str() == auth.cached_at.as_deref())
        {
            self.offline_denied.insert(key);
        }
        if self.waiting(auth.attempt).is_none() {
            return Ok(());
        }
        self.admission(auth.attempt, None)
    }

    pub(super) fn offline_result(&mut self, auth: Authorization) -> Result<(), String> {
        let Some(contact) = self.waiting(auth.attempt) else {
            return Ok(());
        };
        let key = auth.token.key();
        let grant = self
            .tokens
            .get(&key)
            .and_then(token_from_body)
            .filter(|t| {
                t.valid
                    && !self.offline_denied.contains(&key)
                    && (!auth.bound || self.bindings.contains_key(&key))
                    && auth.token.contract_matches(&t.contract_id)
                    && matches!(
                        t.whitelist,
                        WhitelistType::AllowedOffline
                            | WhitelistType::Allowed
                            | WhitelistType::Always
                    )
                    && self.matches_visit(t, &contact.visit)
            })
            .map(|t| Grant::from_token(t, AuthMethod::Whitelist, None));
        self.admission(auth.attempt, grant)
    }

    pub(super) fn authorization_result(
        &mut self,
        auth: Authorization,
        value: &Value,
    ) -> Result<(), String> {
        let Some(c) = self.waiting(auth.attempt) else {
            return Ok(());
        };
        let token = token_from_body(&value["token"])
            .filter(|t| {
                token_key(t) == auth.token.key() && auth.token.contract_matches(&t.contract_id)
            })
            .ok_or("authorization token mismatch")?;
        let allowed = match value["allowed"].as_str() {
            Some("ALLOWED") => true,
            Some("BLOCKED" | "EXPIRED" | "NO_CREDIT" | "NOT_ALLOWED") => false,
            _ => return Err("invalid authorization result".into()),
        };
        let reference = wire::reference(value).map_err(|_| "invalid authorization reference")?;
        let charger = auth.attempt.charger();
        let in_scope = value.get("location").is_none_or(|loc| {
            loc["location_id"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(&self.config.location_id(charger.location)))
                && loc.get("evse_uids").is_none_or(|ids| {
                    ids.as_array().is_some_and(|v| {
                        v.is_empty()
                            || v.iter().any(|id| {
                                id.as_str().is_some_and(|s| {
                                    s.eq_ignore_ascii_case(&self.config.evse_uid(charger))
                                })
                            })
                    })
                })
        });
        let key = auth.token.key();
        let matches = self.matches_visit(&token, &c.visit)
            && (!auth.bound || self.bindings.contains_key(&key));
        let mut current = true;
        if let Some(known) = self.cached_token(&token) {
            let updated = wire::timestamp(&token.last_updated);
            let previous = wire::timestamp(&known.last_updated);
            let same = known.contract_id.eq_ignore_ascii_case(&token.contract_id);
            current = same && (known.valid || updated > previous);
            // A global denial disables fallback until a fresh provision or
            // authorization. A refusal at one location is not a revocation.
            if same && updated >= previous {
                if !token.valid || matches!(value["allowed"].as_str(), Some("BLOCKED" | "EXPIRED"))
                {
                    self.offline_denied.insert(key.clone());
                } else if allowed && in_scope {
                    self.offline_denied.remove(&key);
                }
                // A real-time response can refresh a provisioned token but
                // cannot by itself enroll an uncached card or vehicle.
                if updated > previous {
                    self.tokens.insert(key, value["token"].clone());
                }
            }
        }
        let grant = (allowed && token.valid && in_scope && current && matches)
            .then(|| Grant::from_token(token, AuthMethod::AuthRequest, reference));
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
}
