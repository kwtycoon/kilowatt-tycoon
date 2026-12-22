//! The protocol crates own their state machines, clocks and queues. The
//! host owns each transport and decides each proposed operation by ID.
use super::reply;
use kwt_company::Company;
use kwt_ocpi::{Cpo, types::TokenIdentity};
use kwt_ocpp::{Admission, Frame, Station, Version};
use kwt_openadr::Ven;
use kwt_server::{
    AttemptId, ChargerId, CommandOutcome, CommandStatus, Network, adapter::CommandReview,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type Response = Result<Vec<u8>, String>;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Attach {
    Ocpp {
        charger: ChargerId,
        version: Version,
    },
    Ocpi(kwt_ocpi::Config),
    OpenAdr(kwt_openadr::Config),
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Saved {
    Ocpp(String),
    Ocpi(String),
    OpenAdr(String),
}

pub enum Adapter {
    Ocpp(Box<Station>),
    Ocpi(Box<Cpo>),
    OpenAdr(Box<Ven>),
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Commands,
    Decide { id: u64, allowed: bool },
    Ocpp(Ocpp),
    Ocpi(Ocpi),
    OpenAdr(OpenAdr),
}

impl Adapter {
    pub fn attach(network: &Network, config: Attach) -> Result<Self, String> {
        let epoch = network.epoch();
        Ok(match config {
            Attach::Ocpp { charger, version } => {
                Self::Ocpp(Box::new(Station::new(network, charger, version, epoch)?))
            }
            Attach::Ocpi(config) => Self::Ocpi(Box::new(Cpo::new(network, config, epoch)?)),
            Attach::OpenAdr(config) => Self::OpenAdr(Box::new(Ven::new(network, config, epoch)?)),
        })
    }

    pub fn insert(self, adapters: &mut Vec<Self>) -> Result<usize, String> {
        if adapters.iter().any(|other| match (&self, other) {
            (Self::Ocpp(a), Self::Ocpp(b)) => a.charger() == b.charger(),
            (Self::Ocpi(_), Self::Ocpi(_)) | (Self::OpenAdr(_), Self::OpenAdr(_)) => true,
            _ => false,
        }) {
            return Err("adapter already attached".into());
        }
        let index = adapters.len();
        adapters.push(self);
        Ok(index)
    }

    pub fn identity(&self) -> Value {
        match self {
            Self::Ocpp(station) => {
                json!({"ocpp": {"charger":station.charger(), "version":station.version()}})
            }
            Self::Ocpi(_) => json!("ocpi"),
            Self::OpenAdr(_) => json!("open_adr"),
        }
    }

    pub fn sync(&mut self, network: &Network) -> Result<(), String> {
        match self {
            Self::Ocpp(s) => s.sync(network),
            Self::Ocpi(c) => c.sync(network),
            Self::OpenAdr(v) => v.sync(network),
        }
    }

    pub fn checkpoint(&self, network: &Network) -> Result<Saved, String> {
        match self {
            Self::Ocpp(s) => s.checkpoint(network).map(Saved::Ocpp),
            Self::Ocpi(c) => c.checkpoint(network).map(Saved::Ocpi),
            Self::OpenAdr(v) => v.checkpoint(network).map(Saved::OpenAdr),
        }
    }

    pub fn restore(network: &Network, saved: Saved) -> Result<Self, String> {
        Ok(match saved {
            Saved::Ocpp(data) => Self::Ocpp(Box::new(Station::restore(network, &data)?)),
            Saved::Ocpi(data) => Self::Ocpi(Box::new(Cpo::restore(network, &data)?)),
            Saved::OpenAdr(data) => Self::OpenAdr(Box::new(Ven::restore(network, &data)?)),
        })
    }

    pub fn handle(&mut self, company: &mut Company, action: Action) -> Response {
        match (self, action) {
            (Self::Ocpp(s), Action::Ocpp(call)) => call.run(s),
            (Self::Ocpi(c), Action::Ocpi(call)) => call.run(c),
            (Self::OpenAdr(v), Action::OpenAdr(call)) => call.run(v, company.network()),
            (Self::Ocpp(s), call) => review(s.as_mut(), company, call),
            (Self::Ocpi(c), call) => review(c.as_mut(), company, call),
            (Self::OpenAdr(v), call) => review(v.as_mut(), company, call),
        }
    }
}

// Inspection leaves the request in the adapter checkpoint. Claim, execute
// and correlate it in one reactor call. The host cannot edit the operation.
fn review(adapter: &mut impl CommandReview, company: &mut Company, action: Action) -> Response {
    match action {
        Action::Commands => reply(
            adapter
                .queued_commands()
                .map(|(id, operation)| json!({ "id": id, "operation": operation }))
                .collect::<Vec<_>>(),
        ),
        Action::Decide { id, allowed } => {
            let request = adapter
                .take_command(id)
                .ok_or("unknown or expired command")?;
            let outcome = if allowed {
                company.execute(&request.command)
            } else {
                CommandOutcome {
                    tick: company.clock().tick,
                    event_cursor: company.network().event_cursor(),
                    status: CommandStatus::Rejected,
                    reason: Some("denied by host".into()),
                    arrival: None,
                }
            };
            adapter.command_result(id, outcome.clone())?;
            reply(outcome)
        }
        _ => Err("wrong protocol for adapter".into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ocpp {
    Powered,
    Reachable,
    OfflineReason,
    Retired,
    Connected,
    Disconnected,
    Admission(Admission),
    BindToken { token: String, visit: String },
    UnbindToken(String),
    Receive(String),
    Outbound,
    InFlight,
    Send { action: String, payload: Value },
    HostRequests,
    HostResults,
    PendingHostRequests,
    HostReply { id: String, payload: Value },
    HostUnavailable(String),
}

fn frames(messages: Vec<Frame>) -> Response {
    reply(messages.iter().map(Frame::encode).collect::<Vec<_>>())
}

impl Ocpp {
    fn run(self, station: &mut Station) -> Response {
        match self {
            Self::Powered => return reply(station.powered()),
            Self::Reachable => return reply(station.reachable()),
            Self::OfflineReason => return reply(station.offline_reason()),
            Self::Retired => return reply(station.is_retired()),
            Self::Connected => station.connected(),
            Self::Disconnected => station.disconnected(),
            Self::Admission(mode) => station.set_admission(mode),
            Self::BindToken { token, visit } => station.bind_token(&token, &visit)?,
            Self::UnbindToken(token) => station.unbind_token(&token),
            Self::Receive(message) => station.receive(&message)?,
            Self::Outbound => return frames(station.take_outbound()),
            Self::InFlight => return reply(station.in_flight().map(Frame::encode)),
            Self::Send { action, payload } => return reply(station.send(action, payload)?),
            Self::HostRequests => return frames(station.take_host_requests()),
            Self::HostResults => return frames(station.take_host_results()),
            Self::PendingHostRequests => return reply(station.pending_host_requests()),
            Self::HostReply { id, payload } => station.host_reply(&id, payload)?,
            Self::HostUnavailable(id) => station.host_unavailable(&id)?,
        }
        reply(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Ocpi {
    Request(kwt_ocpi::Request),
    Credentials {
        request: kwt_ocpi::Request,
        registered: bool,
        local_token: String,
    },
    Meter(String),
    ImportTokens {
        country: String,
        party: String,
        page: Vec<Value>,
    },
    BindToken {
        token: TokenIdentity,
        visit: String,
    },
    UnbindToken(TokenIdentity),
    Authorize {
        attempt: AttemptId,
        token: TokenIdentity,
    },
    Outbound,
    InFlight,
    Response {
        id: u64,
        body: Value,
    },
    AuthorizationOffline(u64),
    Retry(u64),
}

impl Ocpi {
    fn run(self, cpo: &mut Cpo) -> Response {
        match self {
            Self::Request(request) => return reply(cpo.handle_request(&request)),
            Self::Credentials {
                request,
                registered,
                local_token,
            } => return reply(cpo.credentials(&request, registered, &local_token)),
            Self::Meter(id) => return reply(cpo.meter(&id)),
            Self::ImportTokens {
                country,
                party,
                page,
            } => return reply(cpo.import_tokens(&country, &party, &page)?),
            Self::BindToken { token, visit } => cpo.bind_token(&token, &visit)?,
            Self::UnbindToken(token) => cpo.unbind_token(&token),
            Self::Authorize { attempt, token } => cpo.authorize(attempt, token)?,
            Self::Outbound => return reply(cpo.take_outbound()),
            Self::InFlight => return reply(cpo.in_flight().collect::<Vec<_>>()),
            Self::Response { id, body } => cpo.receive_response(id, &body)?,
            Self::AuthorizationOffline(id) => cpo.authorization_offline(id)?,
            Self::Retry(id) => cpo.retry(id)?,
        }
        reply(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OpenAdr {
    VenId,
    EventsQuery(usize),
    ReceiveEvents(Vec<Value>),
    Outbound,
    Response { id: u64, body: Value },
    Retry(u64),
    MissedReports,
}

impl OpenAdr {
    fn run(self, ven: &mut Ven, network: &Network) -> Response {
        match self {
            Self::VenId => return reply(ven.ven_id()),
            Self::EventsQuery(skip) => return reply(ven.events_query(skip)),
            Self::ReceiveEvents(events) => {
                ven.receive_events(&events)?;
                ven.sync(network)?;
            }
            Self::Outbound => return reply(ven.take_outbound()),
            Self::Response { id, body } => ven.receive_response(id, &body)?,
            Self::Retry(id) => ven.retry(id)?,
            Self::MissedReports => return reply(ven.missed_reports()),
        }
        reply(())
    }
}
