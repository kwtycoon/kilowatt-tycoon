//! Drive ocpi-kit's independent eMSP over HTTPS. Only management operations
//! and observations use stdin/stdout. All OCPI traffic goes through the router.
use axum_server::tls_rustls::RustlsConfig;
use ocpi_kit::VersionNumber;
use ocpi_kit::client::{ClientConfig, OcpiClient, Registration};
use ocpi_kit::server::{
    CallbackUrls, ChargingProfilesSender, CommandsSender, Handled, OcpiRouter, RequestContext,
};
use ocpi_kit::testkit::{MockPeer, test_msp, test_token};
use ocpi_kit::transport::PageQuery;
use ocpi_kit::types::Url;
use ocpi_kit::v2_3_0::charging_profiles::{
    ActiveChargingProfile, ActiveChargingProfileResult, ChargingProfileResult, ClearProfileResult,
};
use ocpi_kit::v2_3_0::commands::{Command, CommandResult, StopSession};
use ocpi_kit::v2_3_0::tokens::Token;
use serde_json::{Value, json};
use std::{
    io,
    sync::{Arc, Mutex},
};

#[derive(Clone, Default)]
struct Results(Arc<Mutex<Vec<Value>>>);
impl Results {
    fn record(&self, id: String, body: Value) -> Handled<()> {
        self.0.lock().unwrap().push(json!({"id":id,"body":body}));
        Ok(())
    }
}

impl CommandsSender for Results {
    async fn command_result(&self, id: String, r: CommandResult, _: RequestContext) -> Handled<()> {
        self.record(id, json!(r))
    }
}
impl ChargingProfilesSender for Results {
    async fn active_charging_profile_result(
        &self,
        id: String,
        r: ActiveChargingProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(r))
    }
    async fn charging_profile_result(
        &self,
        id: String,
        r: ChargingProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(r))
    }
    async fn clear_profile_result(
        &self,
        id: String,
        r: ClearProfileResult,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(r))
    }
    async fn put_active_charging_profile(
        &self,
        id: String,
        r: ActiveChargingProfile,
        _: RequestContext,
    ) -> Handled<()> {
        self.record(id, json!(r))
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
    let stop = urls.command_result("STOP_SESSION", "stop");
    println!("{}", json!({"base":base,"callbacks":[put,get,delete,stop]}));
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
    let selected = Registration::new(versions, test_token("a"))
        .discover(client.transport())
        .await?
        .select_best(client.transport())
        .await?;
    assert_eq!(selected.version(), &VersionNumber::V2_3_0);
    let details = json!(selected.details());
    let peer = selected
        .register(client.transport(), &msp.credentials())
        .await?;
    let cpo = client.peer(&peer, test_msp());
    println!("{details}");
    for line in input {
        let op: Value = serde_json::from_str(&line?)?;
        let id = op["session"].as_str().unwrap_or_default();
        let page = PageQuery::new().with_limit(1);
        let reply = match op["op"].as_str().unwrap() {
            "locations" => json!(cpo.locations().list(page)?.collect_all().await?),
            "tariffs" => json!(cpo.tariffs().list(page)?.collect_all().await?),
            "sessions" => json!(cpo.sessions().list(page)?.collect_all().await?),
            "cdrs" => json!(cpo.cdrs().list(page)?.collect_all().await?),
            "token" => {
                let token: Token = serde_json::from_value(json!({
                    "country_code":"DE","party_id":"ABC","uid":"TEST","type":"RFID",
                    "contract_id":"DE-ABC-000000001","issuer":"Test","valid":true,"whitelist":"ALLOWED",
                    "last_updated":"2027-04-01T12:00:00Z"
                }))?;
                let receiver = cpo.tokens_receiver();
                receiver.put_token(&test_msp(), &token).await?;
                json!(
                    receiver
                        .token(&test_msp(), "TEST", Some(token.token_type))
                        .await?
                )
            }
            "set" => {
                let profile = serde_json::from_value(
                    json!({"response_url":put, "charging_profile":{
                        "duration":180,"charging_rate_unit":"W","charging_profile_period":[{"start_period":0,"limit":3500}]
                    }}),
                )?;
                json!(
                    cpo.charging_profiles()
                        .set_charging_profile(id, &profile)
                        .await?
                )
            }
            "read" => json!(
                cpo.charging_profiles()
                    .active_charging_profile(id, 60, &get)
                    .await?
            ),
            "clear" => json!(
                cpo.charging_profiles()
                    .clear_charging_profile(id, &delete)
                    .await?
            ),
            "stop" => {
                let request = StopSession::builder()
                    .response_url(stop.clone())
                    .session_id(id)
                    .build();
                json!(cpo.commands().send(&Command::StopSession(request)).await?)
            }
            "stored" => json!({"sessions":msp.sessions.all(),"cdrs":msp.cdrs.all(),
                "locations":msp.locations.all(),"tariffs":msp.tariffs.all(),"results":*results.0.lock().unwrap()}),
            _ => panic!("unknown test operation"),
        };
        println!("{reply}");
    }
    Ok(())
}
