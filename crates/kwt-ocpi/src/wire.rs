//! OCPI 2.3.0 module envelopes. Here paths are logical paths relative
//! to the advertised base. The caller supplies authenticated context.
use super::*;
use percent_encoding::percent_decode_str;

/// OCPI DateTime is UTC. A missing designator also means UTC.
pub(super) fn timestamp(s: &str) -> Option<DateTime<Utc>> {
    let local = s.strip_suffix('Z').unwrap_or(s);
    if s.len() > 25 || local.len() < 19 || local.as_bytes().get(10) != Some(&b'T') {
        return None;
    }
    chrono::NaiveDateTime::parse_from_str(local, "%Y-%m-%dT%H:%M:%S%.f")
        .ok()
        .map(|d| d.and_utc())
}

fn optional_time<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<DateTime<Utc>>, D::Error> {
    Option::<String>::deserialize(d)?
        .map(|s| {
            timestamp(&s).ok_or_else(|| serde::de::Error::custom("invalid OCPI UTC timestamp"))
        })
        .transpose()
}

pub(super) fn ci_string(value: &str, maximum: usize) -> bool {
    !value.trim().is_empty()
        && value.len() <= maximum
        && value.bytes().all(|b| (b' '..=b'~').contains(&b))
}

pub(super) fn reference(body: &Value) -> Result<Option<String>, ()> {
    body.get("authorization_reference")
        .map(|v| {
            v.as_str()
                .filter(|s| ci_string(s, 36))
                .map(str::to_owned)
                .ok_or(())
        })
        .transpose()
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiMethod"))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    #[default]
    Get,
    Put,
    Patch,
    Post,
    Delete,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiQuery"))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Query {
    pub offset: usize,
    pub limit: Option<usize>,
    #[serde(deserialize_with = "optional_time")]
    pub date_from: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "optional_time")]
    pub date_to: Option<DateTime<Utc>>,
    #[serde(rename = "type")]
    pub token_type: Option<TokenType>,
    pub duration: Option<u32>,
    pub response_url: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiRequest"))]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub method: Method,
    pub path: String,
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub query: Query,
    #[serde(default)]
    pub body: Value,
}
impl Request {
    pub fn get(path: &str) -> Self {
        Self {
            path: path.into(),
            ..Self::default()
        }
    }
    /// Construct a CPO command path from its wire action.
    pub fn command(action: CommandKind, id: &str, body: Value) -> Self {
        Self::post(
            &format!("{}/{}", module::COMMANDS, action.as_str()),
            id,
            body,
        )
    }

    pub fn post(path: &str, id: &str, body: Value) -> Self {
        Self {
            path: path.into(),
            request_id: id.into(),
            method: Method::Post,
            body,
            ..Self::default()
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiResponse"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    pub headers: BTreeMap<String, String>,
    pub body: ResponseBody,
}

/// Common envelope across all modules. Only the data payload is module-specific.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiResponseBody"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseBody {
    pub status_code: u16,
    pub status_message: String,
    pub timestamp: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiOutbound"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outbound {
    pub id: u64,
    pub method: Method,
    /// Logical module path or the peer's opaque response_url. Hosts
    /// must resolve and allow-list callback destinations before sending.
    pub path: String,
    pub body: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Delivery {
    pub msg: Outbound,
    pub issued: bool,
    pub authorization: Option<Authorization>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Cached {
    pub req: Request,
    pub response: Response,
}

const PAGE: usize = 100;
/// Published OCPI module names. Add resource IDs only when constructing a path.
pub mod module {
    pub const CREDENTIALS: &str = "credentials";
    pub const LOCATIONS: &str = "locations";
    pub const TARIFFS: &str = "tariffs";
    pub const SESSIONS: &str = "sessions";
    pub const CDRS: &str = "cdrs";
    pub const TOKENS: &str = "tokens";
    pub const COMMANDS: &str = "commands";
    pub const CHARGING_PROFILES: &str = "chargingprofiles";
}

/// OCPI body status codes. The HTTP transport status is separate.
pub mod status {
    pub const SUCCESS: u16 = 1000;
    pub const CLIENT_ERROR: u16 = 2000;
    pub const INVALID_PARAMETERS: u16 = 2001;
    pub const UNKNOWN_LOCATION: u16 = 2003;
    pub const UNKNOWN_TOKEN: u16 = 2004;
    pub const SERVER_ERROR: u16 = 3000;
}

/// Supported remote operations under the commands module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    StartSession,
    StopSession,
    ReserveNow,
    CancelReservation,
    UnlockConnector,
}

impl CommandKind {
    pub const ALL: [Self; 5] = [
        Self::StartSession,
        Self::StopSession,
        Self::ReserveNow,
        Self::CancelReservation,
        Self::UnlockConnector,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StartSession => "START_SESSION",
            Self::StopSession => "STOP_SESSION",
            Self::ReserveNow => "RESERVE_NOW",
            Self::CancelReservation => "CANCEL_RESERVATION",
            Self::UnlockConnector => "UNLOCK_CONNECTOR",
        }
    }

    pub fn from_name(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

fn relative_path(path: &str) -> &str {
    let path = path.trim_matches('/');
    path.strip_prefix(VERSION)
        .and_then(|suffix| suffix.strip_prefix('/'))
        .unwrap_or(path)
}

/// Published OCPI module identifiers and their CPO roles.
pub const ENDPOINTS: &[(&str, &str)] = &[
    (module::CREDENTIALS, "RECEIVER"),
    (module::LOCATIONS, "SENDER"),
    (module::TARIFFS, "SENDER"),
    (module::SESSIONS, "SENDER"),
    (module::CDRS, "SENDER"),
    (module::TOKENS, "RECEIVER"),
    (module::COMMANDS, "RECEIVER"),
    (module::CHARGING_PROFILES, "RECEIVER"),
];

impl Cpo {
    pub(super) fn response(&self, status: u16, code: u16, message: &str, data: Value) -> Response {
        Response {
            status,
            body: ResponseBody {
                status_code: code,
                status_message: message.to_owned(),
                timestamp: self.time(),
                data,
            },
            headers: BTreeMap::new(),
        }
    }
    pub(super) fn ok(&self, data: Value) -> Response {
        self.response(200, status::SUCCESS, "Success", data)
    }
    pub(super) fn invalid(&self) -> Response {
        self.response(
            400,
            status::INVALID_PARAMETERS,
            "Invalid or missing parameters",
            Value::Null,
        )
    }
    pub(super) fn missing(&self) -> Response {
        self.response(404, status::CLIENT_ERROR, "Object not found", Value::Null)
    }
    pub(super) fn forbidden(&self) -> Response {
        self.response(
            403,
            status::CLIENT_ERROR,
            "Wrong roaming party",
            Value::Null,
        )
    }
    pub(super) fn unsupported(&self) -> Response {
        self.response(
            405,
            status::CLIENT_ERROR,
            "Method not supported",
            Value::Null,
        )
    }
    fn details(&self) -> Value {
        let endpoints:Vec<_>=ENDPOINTS.iter().map(|(name,role)|json!({
            "identifier":name,"role":role,"url":format!("{}/{VERSION}/{name}",self.config.base_url)
        })).collect();
        json!({"version":VERSION,"endpoints":endpoints})
    }

    /// The host owns the registration record and exchange of secrets.
    /// Return only the current local credential. Nothing is cached here.
    pub fn credentials(&self, request: &Request, registered: bool, local_token: &str) -> Response {
        use Method::*;
        if relative_path(&request.path) != module::CREDENTIALS {
            return self.missing();
        }
        match request.method {
            Post if registered => {
                return self.response(405, status::CLIENT_ERROR, "Already registered", Value::Null);
            }
            Get | Put | Delete if !registered => {
                return self.response(405, status::CLIENT_ERROR, "Not registered", Value::Null);
            }
            Delete => return self.ok(Value::Null),
            Patch => return self.unsupported(),
            Post | Put => {
                let b = &request.body;
                let Some(roles) = b["roles"].as_array().filter(|v| valid_roles(v)) else {
                    return self.invalid();
                };
                if !b["token"].as_str().is_some_and(valid_credential)
                    || !b["url"].as_str().is_some_and(valid_url)
                    || b.get("hub_party_id").is_some_and(|v| {
                        !v.as_str().is_some_and(|id| {
                            id.is_ascii()
                                && id.len() == 5
                                && tokens::valid_owner(&id[..2], &id[2..])
                        })
                    })
                {
                    return self.invalid();
                }
                if self.config.emsp.is_some()
                    && !roles.iter().any(|r| {
                        r["role"] == "EMSP"
                            && self.config.permits(
                                r["country_code"].as_str().unwrap(),
                                r["party_id"].as_str().unwrap(),
                            )
                    })
                {
                    return self.forbidden();
                }
            }
            Get => {}
        }
        if !valid_credential(local_token) {
            return self.response(
                500,
                status::SERVER_ERROR,
                "Local credential unavailable",
                Value::Null,
            );
        }
        self.ok(json!({"token":local_token,"url":format!("{}/versions",self.config.base_url),
            "roles":[{"role":"CPO","country_code":self.config.country_code,"party_id":self.config.party_id,
                "business_details":{"name":self.config.name}}]}))
    }

    pub fn handle_request(&mut self, req: &Request) -> Response {
        let path = req.path.trim_matches('/');
        if req.method == Method::Get {
            if path == "versions" {
                return self.ok(
                    json!([{"version":VERSION,"url":format!("{}/{VERSION}",self.config.base_url)}]),
                );
            }
            if path == VERSION {
                return self.ok(self.details());
            }
        }
        let path = relative_path(path);
        let parts: Vec<_> = path.split('/').collect();
        match parts.as_slice() {
            [module::CREDENTIALS] => self.response(
                400,
                status::INVALID_PARAMETERS,
                "Use host-mediated credential exchange",
                Value::Null,
            ),
            [module::TOKENS, country, party, uid] => {
                // Decode once, after separating path segments. A UID may include '?' or '/'.
                if uid.match_indices('%').any(|(i, _)| {
                    !uid.as_bytes()
                        .get(i + 1..i + 3)
                        .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
                }) {
                    return self.invalid();
                }
                let Ok(uid) = percent_decode_str(uid).decode_utf8() else {
                    return self.invalid();
                };
                self.token_request(req, country, party, &uid)
            }
            [module::COMMANDS, action] if req.method == Method::Post => {
                self.once(req, |state| state.command(req, action))
            }
            [module::CHARGING_PROFILES, session]
                if matches!(req.method, Method::Put | Method::Get | Method::Delete) =>
            {
                self.once(req, |state| state.profile_request(req, session))
            }
            [module::CHARGING_PROFILES, _] => self.unsupported(),
            [module::SESSIONS, session, "charging_preferences"] if req.method == Method::Put => {
                self.once(req, |state| state.preferences_request(session, req))
            }
            [module::SESSIONS, _, "charging_preferences"] => self.unsupported(),
            [
                module::LOCATIONS | module::SESSIONS | module::TARIFFS | module::CDRS,
                ..,
            ] if req.method != Method::Get => self.unsupported(),
            [module @ (module::LOCATIONS | module::SESSIONS | module::TARIFFS | module::CDRS)] => {
                self.page(module, &req.query)
            }
            [module::LOCATIONS, location, rest @ ..] => self.get_location(location, rest),
            [module::TARIFFS, id] => self.get(self.tariffs.get(&id.to_ascii_uppercase())),
            [module::SESSIONS, id] => self.get(self.peer_record(id).map(|r| &r.value)),
            [module::CDRS, id] => self.get(self.peer_record(id).and_then(|_| self.cdr(id))),
            [module::COMMANDS, ..] => self.unsupported(),
            _ => self.missing(),
        }
    }

    fn get<T: Serialize>(&self, object: Option<&T>) -> Response {
        object.map_or_else(|| self.missing(), |v| self.ok(json!(v)))
    }
    fn get_location(&self, id: &str, rest: &[&str]) -> Response {
        let Some(location) = self
            .locations
            .values()
            .find(|l| l.id.eq_ignore_ascii_case(id))
        else {
            return self.response(
                404,
                status::UNKNOWN_LOCATION,
                "Unknown location",
                Value::Null,
            );
        };
        let Some((uid, tail)) = rest.split_first() else {
            return self.ok(json!(location));
        };
        let Some(evse) = location
            .evses
            .iter()
            .find(|e| e.uid.eq_ignore_ascii_case(uid))
        else {
            return self.missing();
        };
        match tail {
            [] => self.ok(json!(evse)),
            [id] => self.get(
                evse.connectors
                    .iter()
                    .find(|c| c.id.eq_ignore_ascii_case(id)),
            ),
            _ => self.missing(),
        }
    }
    fn page(&self, module: &str, q: &Query) -> Response {
        if q.limit == Some(0) || q.date_from.zip(q.date_to).is_some_and(|(a, b)| a > b) {
            return self.invalid();
        }
        let limit = q.limit.unwrap_or(PAGE).min(PAGE);
        let mut count = 0;
        let mut page = Vec::new();
        let mut add = |updated: &str, value: &dyn Fn() -> Value| {
            let Ok(time) = updated.parse::<DateTime<Utc>>() else {
                return;
            };
            if q.date_from.is_some_and(|t| time < t) || q.date_to.is_some_and(|t| time >= t) {
                return;
            }
            if count >= q.offset && page.len() < limit {
                page.push(value());
            }
            count += 1;
        };
        match module {
            module::LOCATIONS => {
                for v in self.locations.values() {
                    add(&v.last_updated, &|| json!(v));
                }
            }
            module::TARIFFS => {
                for v in self.tariffs.values() {
                    add(&v.last_updated, &|| json!(v));
                }
            }
            module::SESSIONS => {
                for s in self.sessions.values().filter(|s| self.config.visible(s)) {
                    add(&s.value.last_updated, &|| json!(s.value));
                }
            }
            module::CDRS => {
                for v in self
                    .cdrs
                    .values()
                    .filter(|v| self.peer_record(&v.id).is_some())
                {
                    add(&v.last_updated, &|| json!(v));
                }
            }
            _ => unreachable!(),
        }
        let mut result = self.ok(Value::Array(page));
        result
            .headers
            .insert("X-Total-Count".into(), count.to_string());
        result.headers.insert("X-Limit".into(), limit.to_string());
        let next = q.offset.saturating_add(limit);
        if next < count {
            let mut link = format!(
                "{}/{VERSION}/{module}?offset={next}&limit={limit}",
                self.config.base_url
            );
            for (key, date) in [("date_from", q.date_from), ("date_to", q.date_to)] {
                if let Some(d) = date {
                    link.push_str(&format!(
                        "&{key}={}",
                        d.to_rfc3339_opts(SecondsFormat::AutoSi, true)
                    ));
                }
            }
            result
                .headers
                .insert("Link".into(), format!("<{link}>; rel=\"next\""));
        }
        result
    }

    fn once(&mut self, req: &Request, apply: impl FnOnce(&mut Self) -> Response) -> Response {
        if req.request_id.trim().is_empty() || req.request_id.len() > 128 {
            return self.invalid();
        }
        if let Some(c) = self
            .recent
            .iter()
            .find(|c| c.req.request_id == req.request_id)
        {
            return if &c.req == req {
                c.response.clone()
            } else {
                self.response(
                    409,
                    status::INVALID_PARAMETERS,
                    "Request ID reused",
                    Value::Null,
                )
            };
        }
        let response = apply(self);
        // A flood of unrelated calls cannot evict an outstanding request.
        while self.recent.len() >= 512 {
            let Some(index) = self
                .recent
                .iter()
                .position(|c| !self.processing(&c.req.request_id))
            else {
                break;
            };
            self.recent.remove(index);
        }
        self.recent.push_back(Cached {
            req: req.clone(),
            response: response.clone(),
        });
        response
    }

    pub(super) fn queue(
        &mut self,
        method: Method,
        path: String,
        body: Value,
        authorization: Option<Authorization>,
    ) -> u64 {
        self.next += 1;
        let id = self.next;
        self.outbox.insert(
            id,
            Delivery {
                msg: Outbound {
                    id,
                    method,
                    path,
                    body,
                },
                issued: false,
                authorization,
            },
        );
        id
    }
    pub(super) fn push(&mut self, method: Method, module: &str, suffix: &str, body: Value) {
        if !self.config.push
            || matches!(module, module::SESSIONS | module::CDRS)
                && self.peer_record(suffix).is_none()
        {
            return;
        }
        let path = if method == Method::Post {
            module.into()
        } else {
            format!(
                "{module}/{}/{}/{suffix}",
                self.config.country_code, self.config.party_id
            )
        };
        self.queue(method, path, body, None);
    }
    pub fn take_outbound(&mut self) -> Vec<Outbound> {
        self.outbox
            .values_mut()
            .filter(|item| !item.issued)
            .map(|item| {
                item.issued = true;
                item.msg.clone()
            })
            .collect()
    }
    pub fn in_flight(&self) -> impl Iterator<Item = &Outbound> {
        self.outbox
            .values()
            .filter_map(|d| d.issued.then_some(&d.msg))
    }
    /// Explicit re-delivery keeps the same correlation ID. The host must
    /// reconcile ambiguous POST outcomes before deciding to retry.
    pub fn retry(&mut self, id: u64) -> Result<(), String> {
        let d = self
            .outbox
            .get_mut(&id)
            .filter(|d| d.issued)
            .ok_or("unknown delivery")?;
        d.issued = false;
        Ok(())
    }
    pub fn receive_response(&mut self, id: u64, response: &Value) -> Result<(), String> {
        let d = self
            .outbox
            .get(&id)
            .filter(|d| d.issued)
            .ok_or("unknown delivery")?;
        let code = response["status_code"]
            .as_u64()
            .and_then(|v| u16::try_from(v).ok());
        match (code, d.authorization.clone()) {
            (Some(status::SUCCESS), Some(auth)) => {
                self.authorization_result(auth, &response["data"])?
            }
            (Some(code @ (status::UNKNOWN_TOKEN | status::UNKNOWN_LOCATION)), Some(auth)) => {
                self.authorization_denied(auth, code)?;
            }
            (Some(status::SUCCESS), None) => {}
            _ => return Err("peer did not acknowledge delivery".into()),
        }
        self.outbox.remove(&id);
        Ok(())
    }

    /// The host has exhausted its real-time delivery attempts. Only an
    /// explicitly cached, valid token with offline permission can admit a visit.
    pub fn authorization_offline(&mut self, id: u64) -> Result<(), String> {
        let auth = self
            .outbox
            .get(&id)
            .filter(|d| d.issued)
            .and_then(|d| d.authorization.clone())
            .ok_or("unknown authorization")?;
        self.offline_result(auth)?;
        self.outbox.remove(&id);
        Ok(())
    }
}

fn valid_roles(roles: &[Value]) -> bool {
    let mut seen = BTreeSet::new();
    !roles.is_empty()
        && roles.iter().all(|value| {
            let (Some(role), Some(country), Some(party), Some(name)) = (
                value["role"].as_str(),
                value["country_code"].as_str(),
                value["party_id"].as_str(),
                value["business_details"]["name"].as_str(),
            ) else {
                return false;
            };
            matches!(role, "CPO" | "EMSP" | "NAP" | "NSP" | "OTHER" | "SCSP")
                && tokens::valid_owner(country, party)
                && !name.trim().is_empty()
                && name.chars().count() <= 100
                && !name.chars().any(char::is_control)
                && seen.insert((
                    role,
                    country.to_ascii_uppercase(),
                    party.to_ascii_uppercase(),
                ))
        })
}
fn valid_credential(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_graphic())
}
pub(super) fn valid_url(s: &str) -> bool {
    s.strip_prefix("https://").is_some_and(|tail| {
        tail.split(['/', '?'])
            .next()
            .is_some_and(|host| !host.is_empty() && !host.contains('@'))
    }) && !s.contains(['#', '\\'])
        && s.len() <= 255
        && !s.chars().any(|c| c.is_control() || c.is_whitespace())
}
