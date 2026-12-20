//! Drive ocpi-kit's independent eMSP over HTTPS. Only management operations
//! and observations use stdin/stdout. All OCPI traffic goes through the router.
use axum_server::tls_rustls::RustlsConfig;
use ocpi_kit::client::{ClientConfig, OcpiClient, Registration};
use ocpi_kit::server::{
    CallbackUrls, ChargingProfilesSender, CommandsSender, Handled, OcpiRouter, RequestContext,
};
use ocpi_kit::testkit::{MockPeer, test_msp, test_token};
use ocpi_kit::transport::{OcpiRequest, PageQuery, Patch};
use ocpi_kit::types::{Url, Validate, Violations};
use ocpi_kit::v2_3_0::charging_profiles::{
    ActiveChargingProfile, ActiveChargingProfileResult, ChargingProfileResult, ClearProfileResult,
};
use ocpi_kit::v2_3_0::commands::{Command, CommandResult};
use ocpi_kit::v2_3_0::credentials::Credentials;
use ocpi_kit::v2_3_0::tokens::Token;
use ocpi_kit::{ModuleId, VersionNumber};
use serde_json::{Value, json};
use std::{
    io,
    sync::{Arc, Mutex},
};

// ocpi-kit intentionally accepts some malformed peers during decoding.
// Run its independent OCPI constraints on the records we actually received.
fn checked<T: Validate>(value: T) -> Result<T, Violations> {
    value.validate()?;
    Ok(value)
}

#[derive(Clone, Default)]
struct Results {
    callbacks: Arc<Mutex<Vec<Value>>>,
    updates: Arc<Mutex<Vec<Value>>>,
}
impl Results {
    fn record(&self, id: String, body: Value) -> Handled<()> {
        self.callbacks
            .lock()
            .unwrap()
            .push(json!({"id":id,"body":body}));
        Ok(())
    }
}

impl CommandsSender for Results {
    async fn command_result(&self, id: String, r: CommandResult, _: RequestContext) -> Handled<()> {
        self.record(id, json!(checked(r)?))
    }
}
impl ChargingProfilesSender for Results {
    async fn active_charging_profile_result(
        &self,
        id: String,
        r: ActiveChargingProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(checked(r)?))
    }
    async fn charging_profile_result(
        &self,
        id: String,
        r: ChargingProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(checked(r)?))
    }
    async fn clear_profile_result(
        &self,
        id: String,
        r: ClearProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(checked(r)?))
    }
    async fn put_active_charging_profile(
        &self,
        id: String,
        r: ActiveChargingProfile,
        _: RequestContext,
    ) -> Handled<()> {
        r.validate()?;
        self.updates.lock().unwrap().push(json!({"id":id,"body":r}));
        Ok(())
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let base = Url::new(format!("https://{}", listener.local_addr()?))?;
    let msp = MockPeer::msp(base.clone());
    let results = Results::default();
    let router = OcpiRouter::new(VersionNumber::V2_3_0, base.clone(), msp.token_store())
        .credentials(msp.clone())
        .locations_receiver(msp.clone())
        .tariffs_receiver(msp.clone())
        .sessions_receiver(msp.clone())
        .cdrs_receiver(msp.clone())
        .tokens_sender(msp.clone())
        .commands_sender(results.clone())
        .charging_profiles_sender(results.clone())
        .build();
    let tls = RustlsConfig::from_pem_file("cert.pem", "key.pem").await?;
    tokio::spawn(axum_server::from_tcp_rustls(listener, tls)?.serve(router.into_make_service()));
    let urls = CallbackUrls::new(base.clone());
    let put = urls.charging_profile_result("set");
    let get = urls.active_charging_profile_result("read");
    let delete = urls.clear_profile_result("clear");
    let commands = [
        ("hold", "RESERVE_NOW"),
        ("extend", "RESERVE_NOW"),
        ("cancel", "CANCEL_RESERVATION"),
        ("missing", "CANCEL_RESERVATION"),
        ("start", "START_SESSION"),
        ("unlock", "UNLOCK_CONNECTOR"),
        ("stop", "STOP_SESSION"),
    ];
    let mut callbacks = vec![put.clone(), get.clone(), delete.clone()];
    callbacks.extend(
        commands
            .iter()
            .map(|(id, name)| urls.command_result(name, id)),
    );
    println!("{}", json!({"base":base,"callbacks":callbacks}));
    // Allow this test's loopback address and ephemeral trust root only.
    let config = ClientConfig::for_testing();
    let ca = reqwest::Certificate::from_pem(&std::fs::read("ca.pem")?)?;
    let http = config
        .http_builder()
        .no_proxy()
        .tls_certs_only([ca])
        .build()?;
    let client = OcpiClient::from_http(http, config);
    let mut input = io::stdin().lines();
    let port: u16 = serde_json::from_str(&input.next().unwrap()?)?;
    let versions = Url::new(format!("https://127.0.0.1:{port}/ocpi/versions"))?;
    let selected = Registration::new(versions.clone(), test_token("a"))
        .discover(client.transport())
        .await?
        .select_best(client.transport())
        .await?;
    assert_eq!(selected.version(), &VersionNumber::V2_3_0);
    let details = json!(selected.details());
    let mut peer = selected
        .register(client.transport(), &msp.credentials())
        .await?;
    println!("{details}");
    for line in input {
        let op: Value = serde_json::from_str(&line?)?;
        let id = op["session"].as_str().unwrap_or_default();
        let cpo = client.peer(&peer, test_msp());
        let page = PageQuery::new().with_limit(1);
        let reply = match op["op"].as_str().unwrap() {
            "credentials" => {
                let request = OcpiRequest::new(
                    reqwest::Method::GET,
                    peer.credentials_url().unwrap().clone(),
                    ModuleId::Credentials,
                );
                let credentials: Credentials = client
                    .transport()
                    .send(&request, peer.token(), peer.quirks())
                    .await?;
                json!(checked(credentials)?.roles)
            }
            "rotate" => {
                peer = Registration::new(versions.clone(), peer.token().clone())
                    .discover(client.transport())
                    .await?
                    .select_best(client.transport())
                    .await?
                    .update(client.transport(), peer.token(), &msp.credentials())
                    .await?;
                json!(peer.token() == &test_token("rotated"))
            }
            "unregister" => {
                let request = OcpiRequest::new(
                    reqwest::Method::DELETE,
                    peer.credentials_url().unwrap().clone(),
                    ModuleId::Credentials,
                );
                let (reply, _) = client
                    .transport()
                    .send_with_headers::<Value>(&request, peer.token(), peer.quirks())
                    .await?;
                json!(reply.is_success() && reply.data.is_none())
            }
            "inventory" => {
                let location = op["location"].as_str().unwrap();
                let evse = op["evse"].as_str().unwrap();
                let lead = op["connector"].as_str().unwrap();
                json!({
                    "location":checked(cpo.locations().location(location).await?)?,
                    "evse":checked(cpo.locations().evse(location,evse).await?)?,
                    "connector":checked(cpo.locations().connector(location,evse,lead).await?)?,
                })
            }
            "locations" => json!(checked(cpo.locations().list(page)?.collect_all().await?)?),
            "tariffs" => json!(checked(cpo.tariffs().list(page)?.collect_all().await?)?),
            "sessions" => json!(checked(cpo.sessions().list(page)?.collect_all().await?)?),
            "cdrs" => json!(checked(cpo.cdrs().list(page)?.collect_all().await?)?),
            "token" | "patch" | "store" => {
                let token: Token = serde_json::from_value(op.get("token").cloned().unwrap_or_else(|| json!({
                    "country_code":"DE","party_id":"ABC","uid":"TEST","type":"RFID",
                    "contract_id":"DE-ABC-000000001","issuer":"Test","valid":true,"whitelist":"ALLOWED",
                    "last_updated":"2027-04-01T12:00:00Z"
                })))?;
                let receiver = cpo.tokens_receiver();
                if op["op"] == "store" {
                    json!(msp.tokens.put(token))
                } else {
                    let uid = token.uid.as_str();
                    let kind = Some(token.token_type.clone());
                    if op["op"] == "patch" {
                        let patch = Patch::<Token>::from_value(op["body"].clone());
                        receiver
                            .patch(&test_msp(), uid, kind.clone(), &patch)
                            .await?;
                    } else {
                        receiver.put_token(&test_msp(), &token).await?;
                    }
                    json!(checked(receiver.token(&test_msp(), uid, kind).await?)?)
                }
            }
            "set" => {
                let schedule = op.get("schedule").cloned().unwrap_or_else(|| json!({
                    "duration":180,"charging_rate_unit":"W","charging_profile_period":[{"start_period":0,"limit":3500}]
                }));
                let profile = serde_json::from_value(
                    json!({"response_url":put, "charging_profile":schedule}),
                )?;
                json!(checked(
                    cpo.charging_profiles()
                        .set_charging_profile(id, &profile)
                        .await?
                )?)
            }
            "read" => json!(checked(
                cpo.charging_profiles()
                    .active_charging_profile(id, 60, &get)
                    .await?
            )?),
            "clear" => json!(checked(
                cpo.charging_profiles()
                    .clear_charging_profile(id, &delete)
                    .await?
            )?),
            "preferences" => {
                let preferences = serde_json::from_value(op["body"].clone())?;
                json!(
                    cpo.sessions()
                        .set_charging_preferences(id, &preferences)
                        .await?
                )
            }
            operation if commands.iter().any(|(key, _)| *key == operation) => {
                let (_, name) = commands.iter().find(|(key, _)| *key == operation).unwrap();
                let mut body = op
                    .get("body")
                    .cloned()
                    .unwrap_or_else(|| json!({"session_id":id}));
                body["response_url"] = json!(urls.command_result(name, operation));
                let command = match *name {
                    "START_SESSION" => Command::StartSession(serde_json::from_value(body)?),
                    "STOP_SESSION" => Command::StopSession(serde_json::from_value(body)?),
                    "RESERVE_NOW" => Command::ReserveNow(serde_json::from_value(body)?),
                    "CANCEL_RESERVATION" => {
                        Command::CancelReservation(serde_json::from_value(body)?)
                    }
                    "UNLOCK_CONNECTOR" => Command::UnlockConnector(serde_json::from_value(body)?),
                    _ => unreachable!(),
                };
                json!(checked(cpo.commands().send(&command).await?)?)
            }
            "stored" => {
                json!({"sessions":checked(msp.sessions.all())?,"cdrs":checked(msp.cdrs.all())?,
                "locations":checked(msp.locations.all())?,"tariffs":checked(msp.tariffs.all())?,
                "results":*results.callbacks.lock().unwrap(), "updates":*results.updates.lock().unwrap()})
            }
            _ => panic!("unknown test operation"),
        };
        println!("{reply}");
    }
    Ok(())
}
