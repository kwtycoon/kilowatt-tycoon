//! Keep the Wasm bindings thin. Only the host chooses which command to
//! submit, and which peer may see each frame.
use super::*;
use kwt_ocpp::{Admission, CommandSource, Frame, Station, Version};

fn origin(
    company: &GameCompany,
    epoch: Option<String>,
) -> Result<chrono::DateTime<chrono::Utc>, String> {
    match epoch {
        Some(s) => s.parse().map_err(|_| "invalid epoch".into()),
        None => Ok(company.0.network().epoch()),
    }
}

fn encode(value: &impl serde::Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}
fn decode<T: serde::de::DeserializeOwned>(s: &str) -> Result<T, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}

macro_rules! adapter {
    ($name:ident, $ty:ty) => {
        #[wasm_bindgen]
        pub struct $name($ty);

        #[wasm_bindgen]
        impl $name {
            /// Read the authoritative transitions through the current tick.
            pub fn sync(&mut self, company: &GameCompany) -> Result<(), String> {
                self.0.sync(company.0.network())
            }
            /// JSON list of requests. Authorize each before calling operate.
            pub fn take_commands(&mut self) -> Result<String, String> {
                encode(&self.0.take_commands())
            }
            /// Correlate an authoritative result or an explicit host denial.
            pub fn command_result(&mut self, id: u64, result: &str) -> Result<(), String> {
                self.0.command_result(id, decode(result)?)
            }
            pub fn pending_commands(&self) -> Result<String, String> {
                encode(&self.0.pending_commands().collect::<Vec<_>>())
            }
            /// The simulation and adapter must share the tick and event cursor.
            pub fn checkpoint(&self, company: &GameCompany) -> Result<String, String> {
                self.0.checkpoint(company.0.network())
            }
            pub fn restore(company: &GameCompany, saved: &str) -> Result<Self, String> {
                <$ty>::restore(company.0.network(), saved).map(Self)
            }
        }
    };
}

adapter!(OcppStation, Station);

#[wasm_bindgen]
impl OcppStation {
    /// Pass a JSON ChargerId, ocpp1.6 or ocpp2.0.1, and optionally assert the company epoch.
    #[wasm_bindgen(constructor)]
    pub fn new(
        company: &GameCompany,
        charger: &str,
        version: &str,
        epoch: Option<String>,
    ) -> Result<Self, String> {
        let version = Version::from_subprotocol(version).ok_or("unsupported OCPP version")?;
        Station::new(
            company.0.network(),
            decode(charger)?,
            version,
            origin(company, epoch)?,
        )
        .map(Self)
    }
    /// Bind sessions and replies to the persisted network and physical endpoint.
    pub fn identity(&self) -> Result<String, String> {
        encode(&serde_json::json!({
            "network_id": self.0.network_id(),
            "charger": {
                "location": self.0.charger().location,
                "serial": self.0.charger().serial.to_string()
            },
            "protocol": self.0.version(),
        }))
    }
    /// Whether the station controller has supply. Transport remains host-owned.
    pub fn powered(&self) -> bool {
        self.0.powered()
    }
    /// Whether the charger has the power and radio link to use a connection.
    /// Close its socket when this turns false. Open a new one when it returns.
    pub fn reachable(&self) -> bool {
        self.0.reachable()
    }
    /// Why reachable() is false, as an OfflineReason from the contract.
    /// Undefined while it is true.
    #[wasm_bindgen(unchecked_return_type = "import('./contract.mjs').OfflineReason | undefined")]
    pub fn offline_reason(&self) -> Option<String> {
        let reason = self.0.offline_reason()?;
        serde_json::to_value(reason)
            .ok()?
            .as_str()
            .map(String::from)
    }
    pub fn connected(&mut self) {
        self.0.connected();
    }
    pub fn disconnected(&mut self) {
        self.0.disconnected();
    }
    pub fn external_admission(&mut self, enabled: bool) {
        self.0.set_admission(if enabled {
            Admission::External
        } else {
            Admission::Central
        });
    }
    pub fn bind_token(&mut self, token: &str, visit: &str) -> Result<(), String> {
        self.0.bind_token(token, visit)
    }
    pub fn unbind_token(&mut self, token: &str) {
        self.0.unbind_token(token);
    }
    pub fn is_retired(&self) -> bool {
        self.0.is_retired()
    }
    pub fn receive(&mut self, message: &str) -> Result<(), String> {
        self.0.receive(message)
    }
    pub fn take_outbound(&mut self) -> Vec<String> {
        self.0.take_outbound().iter().map(Frame::encode).collect()
    }
    pub fn in_flight(&self) -> Option<String> {
        self.0.in_flight().map(Frame::encode)
    }
    pub fn send(&mut self, action: &str, payload: &str) -> Result<String, String> {
        self.0.send(action, decode(payload)?)
    }
    pub fn take_host_requests(&mut self) -> Vec<String> {
        self.0
            .take_host_requests()
            .iter()
            .map(Frame::encode)
            .collect()
    }
    pub fn pending_host_requests(&self) -> Result<String, String> {
        encode(self.0.pending_host_requests())
    }
    pub fn take_host_results(&mut self) -> Vec<String> {
        self.0
            .take_host_results()
            .iter()
            .map(Frame::encode)
            .collect()
    }
    pub fn host_reply(&mut self, id: &str, payload: &str) -> Result<(), String> {
        self.0.host_reply(id, decode(payload)?)
    }
    pub fn host_unavailable(&mut self, id: &str) -> Result<(), String> {
        self.0.host_unavailable(id)
    }
}

use kwt_ocpi::Cpo;
adapter!(OcpiCpo, Cpo);

#[wasm_bindgen]
impl OcpiCpo {
    /// One CPO per network. Pass OCPI metadata as JSON. Uses the company clock.
    #[wasm_bindgen(constructor)]
    pub fn new(company: &GameCompany, config: &str, epoch: Option<String>) -> Result<Self, String> {
        Cpo::new(
            company.0.network(),
            decode(config)?,
            origin(company, epoch)?,
        )
        .map(Self)
    }
    /// The CPO may represent several separately provisioned networks.
    pub fn identity(&self) -> Result<String, String> {
        let config = self.0.config();
        encode(&serde_json::json!({
            "network_id": self.0.network_id(),
            "network_code": config.network_code,
            "country_code": config.country_code,
            "party_id": config.party_id,
            "protocol": kwt_ocpi::VERSION,
        }))
    }
    pub fn handle_request(&mut self, request: &str) -> Result<String, String> {
        encode(&self.0.handle_request(&decode(request)?))
    }
    pub fn credentials(
        &self,
        request: &str,
        registered: bool,
        local_token: &str,
    ) -> Result<String, String> {
        encode(
            &self
                .0
                .credentials(&decode(request)?, registered, local_token),
        )
    }
    pub fn meter(&self, session_id: &str) -> Result<String, String> {
        encode(&self.0.meter(session_id))
    }
    pub fn import_tokens(
        &mut self,
        country: &str,
        party: &str,
        page: &str,
    ) -> Result<usize, String> {
        self.0
            .import_tokens(country, party, &decode::<Vec<serde_json::Value>>(page)?)
    }
    pub fn bind_token(&mut self, token: &str, visit: &str) -> Result<(), String> {
        self.0.bind_token(&decode(token)?, visit)
    }
    pub fn unbind_token(&mut self, token: &str) -> Result<(), String> {
        self.0.unbind_token(&decode(token)?);
        Ok(())
    }
    pub fn authorize(&mut self, attempt: &str, token: &str) -> Result<(), String> {
        self.0.authorize(decode(attempt)?, decode(token)?)
    }
    pub fn take_outbound(&mut self) -> Result<String, String> {
        encode(&self.0.take_outbound())
    }
    pub fn in_flight(&self) -> Result<String, String> {
        encode(&self.0.in_flight().collect::<Vec<_>>())
    }
    pub fn receive_response(&mut self, id: u64, body: &str) -> Result<(), String> {
        self.0.receive_response(id, &decode(body)?)
    }
    pub fn authorization_offline(&mut self, id: u64) -> Result<(), String> {
        self.0.authorization_offline(id)
    }
    pub fn retry(&mut self, id: u64) -> Result<(), String> {
        self.0.retry(id)
    }
}

use kwt_openadr::Ven;
adapter!(OpenAdrVen, Ven);

#[wasm_bindgen]
impl OpenAdrVen {
    /// One VEN per network. Pass its program, name and resources as JSON.
    #[wasm_bindgen(constructor)]
    pub fn new(company: &GameCompany, config: &str, epoch: Option<String>) -> Result<Self, String> {
        Ven::new(
            company.0.network(),
            decode(config)?,
            origin(company, epoch)?,
        )
        .map(Self)
    }
    pub fn identity(&self) -> Result<String, String> {
        encode(&serde_json::json!({
            "network_id": self.0.network_id(),
            "program_id": self.0.config().program_id,
            "ven_id": self.0.ven_id(),
            "protocol": kwt_openadr::VERSION,
        }))
    }
    /// JSON list of name and value pairs for one page of GET /events.
    pub fn events_query(&self, skip: usize) -> Result<String, String> {
        encode(&self.0.events_query(skip))
    }
    /// Pass the events of all pages at once. A missing event is cancelled.
    pub fn receive_events(&mut self, events: &str) -> Result<(), String> {
        self.0
            .receive_events(&decode::<Vec<serde_json::Value>>(events)?)
    }
    /// JSON list of bodies to POST to the VTN.
    pub fn take_outbound(&mut self) -> Result<String, String> {
        encode(&self.0.take_outbound())
    }
    pub fn receive_response(&mut self, id: u64, object: &str) -> Result<(), String> {
        self.0.receive_response(id, &decode(object)?)
    }
    pub fn retry(&mut self, id: u64) -> Result<(), String> {
        self.0.retry(id)
    }
    pub fn missed_reports(&self) -> u64 {
        self.0.missed_reports()
    }
}

/// Metadata from this specific linked guest, including every embedded plan.
#[wasm_bindgen]
pub fn release_manifest() -> Result<String, String> {
    use kwt_engine::headless::StationCheckpoint;
    use serde_json::json;
    let mut info = Company::compatibility()?;
    info["format"] = json!(1);
    info["company"] = json!(env!("CARGO_PKG_VERSION"));
    info["protocols"] =
        json!({"ocpp": Version::ALL, "ocpi": kwt_ocpi::VERSION, "openadr": kwt_openadr::VERSION});
    info["checkpoints"] = json!({
        "company": Company::CHECKPOINT_VERSION,
        "players": kwt_company::player::PlayerSessions::CHECKPOINT_VERSION,
        "network": kwt_server::Network::CHECKPOINT_VERSION,
        "station": StationCheckpoint::VERSION,
        "ocpp": Station::CHECKPOINT_VERSION,
        "ocpi": kwt_ocpi::CHECKPOINT_VERSION,
        "openadr": kwt_openadr::CHECKPOINT_VERSION
    });
    encode(&info)
}

/// Every fault kind: what it stops, how it clears and how OCPP reports
/// it. Needs no company.
#[wasm_bindgen]
pub fn fault_catalog() -> Result<String, String> {
    encode(&kwt_ocpp::faults::catalog())
}
