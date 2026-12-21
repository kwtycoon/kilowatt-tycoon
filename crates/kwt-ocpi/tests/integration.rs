use kwt_engine::{grid::AmenityType, headless::StationSite};
use kwt_ocpi::{
    CommandSource, Cpo, Method, Query, Request, evse_uid,
    types::{SessionStatus, TokenIdentity, TokenType},
};
use kwt_server::{Command, Config, HZ, Input, Layout, Network, Operation};
use serde_json::{Value, json};

const EPOCH: &str = "2026-01-01T00:00:00Z";
const CALLBACK: &str = "https://partner.invalid/result";
#[path = "integration/emsp.rs"]
mod emsp;

fn token() -> Value {
    json!({"country_code":"US","party_id":"ABC","uid":"TAG","type":"RFID","contract_id":"US-ABC-01",
        "issuer":"Example","valid":true,"whitelist":"ALLOWED","last_updated":EPOCH})
}

struct Test {
    n: Network,
    c: Cpo,
}
impl Test {
    fn new(traffic: bool) -> Self {
        Self::with_party(traffic, Default::default(), Default::default())
    }
    fn with_party(traffic: bool, network: kwt_server::NetworkId, config: kwt_ocpi::Config) -> Self {
        let mut n = Network::with_id(
            network,
            vec![
                Config {
                    supervised: true,
                    arrivals_until: u64::from(traffic),
                    ..Config::accelerated(1, Layout::Express)
                },
                Config {
                    arrivals_until: 0,
                    ..Config::accelerated(2, Layout::FirstStreet)
                },
            ],
        )
        .unwrap();
        n.step();
        let c = Cpo::new(&n, config, EPOCH.parse().unwrap()).unwrap();
        Self { n, c }
    }
    fn restore(&mut self) {
        let saved = self.c.checkpoint(&self.n).unwrap();
        self.n = Network::restore(&self.n.checkpoint().unwrap()).unwrap();
        self.c = Cpo::restore(&self.n, &saved).unwrap();
        assert_eq!(self.c.checkpoint(&self.n).unwrap(), saved);
    }
    fn drain(&mut self) -> Vec<kwt_ocpi::Outbound> {
        let messages = self.c.take_outbound();
        for m in &messages {
            self.c
                .receive_response(m.id, &json!({"status_code":1000}))
                .unwrap();
        }
        messages
    }
    fn sync(&mut self) {
        self.c.sync(&self.n).unwrap();
        self.c.dispatch(|request| self.n.execute(request)).unwrap();
        self.c.sync(&self.n).unwrap();
    }
    fn until(&mut self, f: impl Fn(&Self) -> bool) {
        for _ in 0..HZ * 1800 {
            if f(self) {
                return;
            }
            self.n.step();
            self.sync();
        }
        panic!("condition not met")
    }
    fn data(&mut self, path: &str) -> Value {
        let r = self.c.handle_request(&Request::get(path));
        assert_eq!(r.body.status_code, 1000, "{r:?}");
        r.body.data
    }
    fn command(&mut self, id: &str, action: &str, body: Value) -> Value {
        let req = Request::post(&format!("commands/{action}"), id, body);
        let r = self.c.handle_request(&req);
        assert_eq!(r.body.status_code, 1000, "{r:?}");
        r.body.data["result"].clone()
    }
    fn outlet(&self) -> &kwt_server::Outlet {
        &self.n.sites[&1].observations().outlets[0]
    }
    fn status(&mut self) -> Value {
        self.data("locations/loc-site-1")["evses"][0]["status"].clone()
    }
    /// A hundred busy lounges drown out the signal of every charger.
    fn radio(&mut self, clear: bool) {
        let site = self.n.sites.get_mut(&1).unwrap();
        let mut site = site.world_mut().resource_mut::<StationSite>();
        site.grid.amenities.clear();
        if !clear {
            let lounge = (0, 5, AmenityType::LoungeSnacks);
            site.grid.amenities.extend([lounge; 100]);
        }
        self.n.step();
        self.sync();
        assert_eq!(self.outlet().offline, !clear);
    }
    fn start(&mut self) {
        self.until(|s| s.outlet().awaiting_admission);
        let location = self.c.location(self.outlet().charger_id.location).unwrap();
        let b = json!({"response_url":CALLBACK,"token":token(),"location_id":location.id,
            "evse_uid":location.evses[0].uid,"authorization_reference":"external"});
        assert_eq!(self.command("one", "START_SESSION", b.clone()), "ACCEPTED");
        assert_eq!(self.command("one", "START_SESSION", b), "ACCEPTED");
        self.sync();
        self.until(|s| s.outlet().wh > 0.);
        let session = self.c.sessions().next().unwrap();
        assert_eq!(session.cdr_token.uid, "TAG");
        assert_eq!(session.authorization_reference.as_deref(), Some("external"));
        let callbacks: Vec<_> = self
            .drain()
            .into_iter()
            .filter(|m| m.path == CALLBACK)
            .collect();
        assert_eq!(callbacks.len(), 1);
        assert_eq!(callbacks[0].body["result"], "ACCEPTED");
    }
}

#[test]
fn documented_endpoints_match_cpo_discovery() {
    use std::collections::BTreeSet;
    let mut t = Test::new(false);
    let details = t.data("2.3.0");
    let endpoints = details["endpoints"].as_array().unwrap();
    let actual: BTreeSet<_> = endpoints
        .iter()
        .map(|e| {
            (
                e["identifier"].as_str().unwrap(),
                e["role"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(endpoints.len(), actual.len());
    let mut documented = BTreeSet::new();
    let mut operations = BTreeSet::new();
    let (_, table) = include_str!("../../../spec/PROTOCOL_SUPPORT.md")
        .split_once("| Module | Role |")
        .unwrap();
    for line in table.lines().skip(2).take_while(|s| s.starts_with('|')) {
        let row: Vec<_> = line.split('|').map(str::trim).collect();
        assert_eq!(row.len(), 9, "{line}");
        assert!(
            matches!(row[4], "Simulated" | "Host" | "Unsupported"),
            "{line}"
        );
        assert!(row[1..8].iter().all(|cell| !cell.is_empty()), "{line}");
        assert!(operations.insert((row[1], row[3])), "duplicate {line}");
        documented.insert((row[1], row[2]));
    }
    assert_eq!(documented, actual);
    for action in [
        "START_SESSION",
        "STOP_SESSION",
        "UNLOCK_CONNECTOR",
        "RESERVE_NOW",
        "CANCEL_RESERVATION",
    ] {
        assert!(
            operations.contains(&("commands", &*format!("In POST {action}"))),
            "missing {action}"
        );
    }
}

#[test]
fn an_offline_charger_is_unknown_and_hears_no_commands() {
    let config = kwt_ocpi::Config {
        push_every_seconds: 1,
        ..Default::default()
    };
    let mut t = Test::with_party(true, Default::default(), config);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    assert_eq!(t.status(), "CHARGING");
    t.drain();
    t.radio(false);
    assert_eq!(t.status(), "UNKNOWN");
    let sent = t.drain();
    assert!(
        sent.iter()
            .any(|m| m.method == Method::Patch && m.body["status"] == "UNKNOWN")
    );
    t.restore();
    assert_eq!(t.status(), "UNKNOWN");

    // It keeps charging. The operator hears nothing for three push intervals.
    let before = t.outlet().wh;
    for _ in 0..3 * HZ {
        t.n.step();
        t.sync();
    }
    assert!(t.outlet().charging && t.outlet().wh > before);
    assert!(t.drain().is_empty());

    let location = t.c.location(t.outlet().charger_id.location).unwrap();
    let (site, uid) = (location.id.clone(), location.evses[0].uid.clone());
    let base = json!({"response_url":CALLBACK,"token":token(),"location_id":site,"evse_uid":uid,
        "connector_id":"1","session_id":id,"reservation_id":"one",
        "expiry_date":"2026-01-01T01:00:00Z"});
    let tag: TokenIdentity = serde_json::from_value(token()).unwrap();
    t.c.bind_token(&tag, "customer").unwrap();
    for action in ["START_SESSION", "STOP_SESSION", "UNLOCK_CONNECTOR"] {
        assert_eq!(t.command(action, action, base.clone()), "REJECTED");
    }
    let mut reserve = base;
    reserve.as_object_mut().unwrap().remove("connector_id");
    assert_eq!(t.command("hold", "RESERVE_NOW", reserve), "REJECTED");
    let mut profile = Request::get(&format!("chargingprofiles/{id}"));
    profile.request_id = "profile".into();
    profile.query.duration = Some(60);
    profile.query.response_url = Some(CALLBACK.into());
    let reply = t.c.handle_request(&profile);
    assert_eq!(reply.body.data["result"], "REJECTED");
    let preferences = Request {
        method: Method::Put,
        request_id: "fast".into(),
        body: json!({"profile_type":"FAST"}),
        ..Request::get(&format!("sessions/{id}/charging_preferences"))
    };
    assert_eq!(t.c.handle_request(&preferences).body.data, "NOT_POSSIBLE");
    assert!(t.c.take_commands().is_empty());

    t.radio(true);
    let now = t.outlet().status;
    assert_eq!(t.status(), json!(kwt_ocpi::types::EvseStatus::from(now)));
    let stop = json!({"session_id":id,"response_url":CALLBACK});
    assert_eq!(t.command("after", "STOP_SESSION", stop), "ACCEPTED");
    t.sync();
    t.until(|t| t.c.cdrs().count() == 1);
}

#[test]
fn a_session_shows_the_cars_battery_and_its_bill_does_not() {
    let mut t = Test::new(false);
    // Half full, and here for 80% of a 74 kWh pack.
    let car = json!({
        "id": "visit", "vehicle": "crossover", "vehicle_name": "Hyundai Ioniq 5",
        "inlet": "Ccs1", "target_charger": "chg_01", "arrival_time": 0., "patience": "high",
        "arrival_soc": 0.5, "charge_needed_kwh": 22.2,
    });
    let world = t.n.sites.get_mut(&1).unwrap().world_mut();
    let mut site = world.resource_mut::<StationSite>();
    site.arrivals
        .drivers
        .push(serde_json::from_value(car).unwrap());
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    assert_eq!(t.outlet().soc_percent, Some(50));
    t.until(|t| t.outlet().soc_percent == Some(60));
    t.restore();
    let battery = |t: &Test| {
        let periods = &t.c.session(&id).unwrap().charging_periods;
        let last = &periods.last().unwrap().dimensions[2];
        assert_eq!(json!(last.dimension_type), "STATE_OF_CHARGE");
        last.volume
    };
    assert_eq!(battery(&t), f64::from(t.outlet().soc_percent.unwrap()));
    t.until(|t| t.c.cdr(&id).is_some());
    assert_eq!(battery(&t), 80.);
    let mut billed = t.c.cdr(&id).unwrap().charging_periods.iter();
    assert!(billed.all(|p| p.dimensions.len() == 1));
    t.restore();
}

#[test]
fn an_evse_restart_keeps_the_controller_and_the_checkpoint() {
    let mut t = Test::new(false);
    let charger = t.outlet().charger_id;
    let network_id = t.n.id().clone();
    let mode = kwt_server::ResetMode::EvseImmediate;
    let operation = Operation::PowerCycle { charger, mode };
    t.n.apply(&Command::Operate {
        network_id,
        operation,
    })
    .unwrap();
    t.sync();
    let outlet = t.outlet();
    assert!(outlet.isolated && outlet.controller_powered());
    t.restore();
}

#[test]
fn a_charger_without_power_hears_no_commands() {
    let mut t = Test::new(false);
    let charger = t.outlet().charger_id;
    let tag: TokenIdentity = serde_json::from_value(token()).unwrap();
    t.c.bind_token(&tag, "customer").unwrap();
    let body = json!({"response_url":CALLBACK,"token":token(),"location_id":"LOC-site-1",
        "evse_uid":evse_uid(charger),"reservation_id":"one","expiry_date":"2026-01-01T01:00:00Z"});
    assert_eq!(t.command("hold", "RESERVE_NOW", body.clone()), "ACCEPTED");
    t.sync();
    let network_id = t.n.id().clone();
    t.n.apply(&Command::Operate {
        network_id,
        operation: Operation::Breaker {
            charger,
            open: true,
        },
    })
    .unwrap();
    t.sync();
    assert_eq!(t.status(), "INOPERATIVE");
    t.restore();
    let cancel = json!({"reservation_id":"one","response_url":CALLBACK});
    assert_eq!(t.command("cut", "CANCEL_RESERVATION", cancel), "REJECTED");
    assert!(t.c.take_commands().is_empty());
}

#[test]
fn unlock_follows_the_fitted_connector_through_restore() {
    let mut t = Test::new(true);
    t.until(|t| t.outlet().awaiting_admission);
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    let mut body = json!({"response_url": CALLBACK, "location_id":"LOC-site-1",
        "evse_uid": evse_uid(t.outlet().charger_id), "connector_id":"99"});
    assert_eq!(
        t.command("wrong", "UNLOCK_CONNECTOR", body.clone()),
        "REJECTED"
    );
    assert!(t.c.take_commands().is_empty());
    body["connector_id"] = json!(attempt.connector.number.to_string());
    assert_eq!(
        t.command("unlock", "UNLOCK_CONNECTOR", body.clone()),
        "ACCEPTED"
    );
    t.sync();
    t.restore();
    assert_eq!(t.command("unlock", "UNLOCK_CONNECTOR", body), "ACCEPTED");
    assert!(t.c.take_commands().is_empty());
    t.until(|t| t.outlet().contact.is_none());
    let replies: Vec<_> = t
        .drain()
        .into_iter()
        .filter(|m| m.path == CALLBACK)
        .collect();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].body["result"], "ACCEPTED");
    assert_eq!(t.c.cdrs().count(), 0);
    assert_eq!(t.outlet().wh, 0.);
}

#[test]
fn discovery_credentials_pagination_filters_and_untrusted_paths() {
    let mut t = Test::new(false);
    assert_eq!(t.data("versions")[0]["version"], "2.3.0");
    assert_eq!(t.data("2.3.0")["endpoints"].as_array().unwrap().len(), 8);
    let mut page = Request::get("/2.3.0/locations");
    page.query = Query {
        limit: Some(1),
        date_from: Some(EPOCH.parse().unwrap()),
        ..Query::default()
    };
    let response = t.c.handle_request(&page);
    assert_eq!(response.headers["X-Total-Count"], "2");
    assert!(response.headers["Link"].contains("offset=1&limit=1&date_from="));
    let a = &response.body.data[0];
    assert_eq!(a["publish"], false);
    let head = &a["evses"][0]["connectors"][0];
    let path = format!(
        "locations/{}/{}/1",
        a["id"].as_str().unwrap(),
        a["evses"][0]["uid"].as_str().unwrap()
    );
    assert_eq!(&t.data(&path), head);
    assert_eq!(
        t.data(&format!(
            "tariffs/{}",
            head["tariff_ids"][0].as_str().unwrap()
        ))["tax_included"],
        "NO"
    );
    page.query.date_to = Some(a["last_updated"].as_str().unwrap().parse().unwrap());
    assert_eq!(t.c.handle_request(&page).headers["X-Total-Count"], "0");
    assert_eq!(
        t.c.handle_request(&Request::get("locations/nope"))
            .body
            .status_code,
        2003
    );
    let registration = Request::post(
        "credentials",
        "1",
        json!({"token":"peer-secret","url":"https://peer.invalid/versions",
        "roles":[{"country_code":"US","party_id":"TST","role":"EMSP","business_details":{"name":"Test"}}]}),
    );
    assert_eq!(
        t.c.credentials(&registration, false, "local-secret")
            .body
            .data["token"],
        "local-secret"
    );
    assert_eq!(
        t.c.credentials(&registration, true, "local-secret").status,
        405
    );
    let saved = t.c.checkpoint(&t.n).unwrap();
    assert!(!saved.contains("secret"));
    assert_eq!(
        t.c.handle_request(&Request::post(
            "commands/STOP_SESSION",
            "bad",
            json!({"response_url":"file:///tmp/nope"})
        ))
        .status,
        400
    );
}

#[test]
fn sync_tracks_faults_tariffs_and_delivery_acknowledgments() {
    let mut t = Test::new(false);
    t.drain();
    let mut station = kwt_ocpp::Station::new(
        &t.n,
        t.outlet().charger_id,
        kwt_ocpp::Version::V16,
        EPOCH.parse().unwrap(),
    )
    .unwrap();
    station.connected();
    let boot = station.take_outbound().pop().unwrap();
    station
        .receive(
            &json!([3,boot.id(),{"interval":60,"currentTime":EPOCH,"status":"Accepted"}])
                .to_string(),
        )
        .unwrap();
    t.n.apply(&Command::Site {
        site: 1,
        input: Input::Fault { outlet: 0 },
    })
    .unwrap();
    t.n.apply(&Command::Site {
        site: 1,
        input: Input::Price { price: 0.65 },
    })
    .unwrap();
    t.sync();
    station.sync(&t.n).unwrap();
    let mut fault = false;
    while let Some(frame) = station.take_outbound().pop() {
        if let kwt_ocpp::Frame::Call {
            ref action,
            ref payload,
            ..
        } = frame
            && action == "StatusNotification"
            && payload["status"] == "Faulted"
        {
            assert_eq!(payload["errorCode"], "GroundFailure");
            fault = true;
        }
        station
            .receive(&json!([3, frame.id(), {}]).to_string())
            .unwrap();
    }
    assert!(fault);
    assert_eq!(
        t.data("locations/loc-site-1")["evses"][0]["status"],
        "OUTOFORDER"
    );
    let head = &t.data("locations/loc-site-1")["evses"][0]["connectors"][0];
    let tariff = head["tariff_ids"][0].as_str().unwrap().to_lowercase();
    assert_eq!(
        t.data(&format!("tariffs/{tariff}"))["elements"][0]["price_components"][0]["price"],
        0.65
    );
    let deliveries = t.c.take_outbound();
    assert!(
        deliveries
            .iter()
            .any(|m| m.method == Method::Patch && m.body["status"] == "OUTOFORDER")
    );
    t.restore();
    assert!(t.c.take_outbound().is_empty());
    let id = deliveries[0].id;
    assert!(
        t.c.receive_response(id, &json!({"status_code":3000}))
            .is_err()
    );
    t.c.retry(id).unwrap();
    assert_eq!(t.drain()[0].id, id);
    assert!(
        t.c.receive_response(id, &json!({"status_code":1000}))
            .is_err()
    );
}

#[test]
fn commands_settle_once_after_an_in_flight_restart() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    let preferences = Request {
        method: Method::Put,
        request_id: "green".into(),
        body: json!({"profile_type":"GREEN"}),
        ..Request::get(&format!("sessions/{id}/charging_preferences"))
    };
    assert_eq!(
        t.c.handle_request(&preferences).body.data,
        "PROFILE_TYPE_NOT_SUPPORTED"
    );
    assert_eq!(t.c.meter(&id).unwrap().meter_wh, t.outlet().wh);
    let stop = json!({"session_id":id,"response_url":CALLBACK});
    assert_eq!(t.command("halt", "STOP_SESSION", stop.clone()), "ACCEPTED");
    let request = t.c.take_commands().pop().unwrap();
    t.restore();
    assert!(t.c.take_commands().is_empty());
    assert!(t.drain().is_empty());
    t.c.command_result(request.id, t.n.execute(&request.command))
        .unwrap();
    t.sync();
    t.restore();
    t.until(|t| t.c.cdrs().count() == 1);
    let session = t.c.session(&id).unwrap();
    assert_eq!(session.status, SessionStatus::Completed);
    let cdr = t.c.cdr(&id).unwrap();
    assert_eq!(session.kwh, cdr.total_energy);
    assert_eq!(cdr.cdr_token.uid, "TAG");
    assert_eq!(cdr.cdr_location.connector_id, session.connector_id);
    let deliveries = t.drain();
    assert_eq!(deliveries.iter().filter(|d| d.path == CALLBACK).count(), 1);
    assert_eq!(deliveries.iter().filter(|d| d.path == "cdrs").count(), 1);
    t.restore();
    t.sync();
    assert_eq!(t.command("halt", "STOP_SESSION", stop.clone()), "ACCEPTED");
    assert_eq!(t.command("new", "STOP_SESSION", stop), "UNKNOWN_SESSION");
    assert!(t.c.take_commands().is_empty());
    assert!(t.drain().is_empty());
    assert_eq!(t.c.cdrs().count(), 1);
}

#[test]
fn tokens_update_reserve_and_real_time_authorization() {
    let mut t = Test::new(false);
    let path = "tokens/US/ABC/tag";
    let mut req = Request {
        method: Method::Put,
        body: token(),
        ..Request::get(path)
    };
    assert_eq!(t.c.handle_request(&req).body.status_code, 1000);
    assert_eq!(t.data(path), token());
    req.method = Method::Patch;
    req.body = json!({"valid":false});
    assert_eq!(t.c.handle_request(&req).body.status_code, 2001);
    req.body["last_updated"] = json!(EPOCH);
    assert_eq!(t.c.handle_request(&req).body.status_code, 1000);
    assert_eq!(t.data(path)["valid"], false);
    let tag: TokenIdentity = serde_json::from_value(token()).unwrap();
    let reserve = json!({"token":token(),"location_id":"LOC-site-1","reservation_id":"one","expiry_date":"2026-01-01T01:00:00Z","response_url":CALLBACK});
    assert_eq!(
        t.command("reserve", "RESERVE_NOW", reserve.clone()),
        "REJECTED"
    );
    // The peer authorizes its command. A local reader's older cache cannot
    // overrule that decision, but the simulation still needs a visit binding.
    t.c.bind_token(&tag, "customer").unwrap();
    assert_eq!(t.command("retry", "RESERVE_NOW", reserve), "ACCEPTED");
    assert_eq!(t.data(path)["valid"], false);
    t.sync();
    t.restore();
    assert_eq!(
        t.data("locations/loc-site-1")["evses"][0]["status"],
        "RESERVED"
    );
    assert_eq!(
        t.command(
            "cancel",
            "CANCEL_RESERVATION",
            json!({"reservation_id":"one","response_url":CALLBACK})
        ),
        "ACCEPTED"
    );
    t.sync();
    assert!(t.outlet().reservation.is_none());
    let mut t = Test::new(true);
    t.until(|s| s.outlet().awaiting_admission);
    t.drain();
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    assert_eq!(tag.token_type, TokenType::Rfid);
    t.c.authorize(attempt, tag).unwrap();
    let message = t.c.take_outbound().pop().unwrap();
    assert!(message.path.ends_with("/authorize?type=RFID"));
    t.restore();
    t.c.receive_response(
        message.id,
        &json!({"status_code":1000,"data":{"allowed":"ALLOWED","token":token()}}),
    )
    .unwrap();
    t.sync();
    t.until(|t| t.outlet().charging);
    assert_eq!(t.c.sessions().next().unwrap().cdr_token.uid, "TAG");
}

#[test]
fn an_absolute_profile_keeps_the_time_elapsed_before_startup() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    let mut req = Request::post(
        &format!("chargingprofiles/{id}"),
        "prior",
        json!({"response_url":CALLBACK,"charging_profile":{
        "start_date_time":"2025-12-31T23:00:00Z","charging_rate_unit":"W","duration":3720,
        "charging_profile_period":[{"start_period":0,"limit":30000},{"start_period":3600,"limit":20000}]}}),
    );
    req.method = Method::Put;
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    t.sync();
    t.restore();
    t.n.step();
    t.sync();
    assert_eq!(t.outlet().kw, 20.);
}

#[test]
fn profile_updates_delivery_and_expires_without_clearing_an_operator_limit() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    t.n.apply(&Command::Site {
        site: 1,
        input: Input::Limit {
            outlet: 0,
            kw: Some(45.),
            until: None,
        },
    })
    .unwrap();
    t.sync();
    let mut req = Request::post(
        &format!("chargingprofiles/{id}"),
        "cap",
        json!({"response_url":CALLBACK,"charging_profile":{
        "charging_rate_unit":"W","duration":4,"charging_profile_period":[{"start_period":0,"limit":30000},{"start_period":2,"limit":20000}]}}),
    );
    req.method = Method::Put;
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    t.sync();
    t.until(|t| t.outlet().kw == 30.);
    t.restore();
    let mut get = Request::get(&req.path);
    get.request_id = "query".into();
    get.query.response_url = Some(CALLBACK.into());
    get.query.duration = Some(10);
    assert_eq!(t.c.handle_request(&get).body.data["result"], "ACCEPTED");
    let report = t
        .drain()
        .into_iter()
        .find(|m| m.body.get("profile").is_some())
        .unwrap();
    assert_eq!(
        report.body["profile"]["charging_profile"]["charging_profile_period"][2]["limit"],
        45000.
    );
    t.until(|t| t.outlet().kw == 20.);
    t.until(|t| t.outlet().kw == 45.);
    get.request_id = "clear".into();
    get.method = Method::Delete;
    assert_eq!(t.c.handle_request(&get).body.data["result"], "ACCEPTED");
    t.sync();
    assert_eq!(t.outlet().limit, Some(45.));
}

#[test]
fn unexecuted_commands_timeout_once_even_if_the_host_took_them() {
    for issued in [false, true] {
        let mut t = Test::new(true);
        t.start();
        let id = t.c.sessions().next().unwrap().id.clone();
        let stop = json!({"session_id":id,"response_url":CALLBACK});
        assert_eq!(t.command("stop", "STOP_SESSION", stop.clone()), "ACCEPTED");
        let request = issued.then(|| t.c.take_commands().pop().unwrap());
        t.restore();
        for _ in 0..60 * HZ {
            t.n.step();
        }
        t.c.sync(&t.n).unwrap();
        let replies: Vec<_> = t
            .drain()
            .into_iter()
            .filter(|m| m.path == CALLBACK)
            .collect();
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].body["result"], "TIMEOUT");
        if let Some(request) = request {
            assert!(
                t.c.command_result(request.id, t.n.outcome(Err("late")))
                    .is_err()
            );
        }
        t.restore();
        assert_eq!(t.command("stop", "STOP_SESSION", stop), "ACCEPTED");
        assert!(t.c.take_commands().is_empty());
        assert!(t.drain().is_empty());
    }
}

#[test]
fn authorization_encodes_token_ids_as_one_logical_segment() {
    let mut t = Test::new(true);
    t.until(|s| s.outlet().awaiting_admission);
    t.drain();
    let mut tag = token();
    tag["uid"] = json!("TAG?type=OTHER#1");
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    t.c.authorize(attempt, serde_json::from_value(tag).unwrap())
        .unwrap();
    let delivery = t.c.take_outbound().pop().unwrap();
    assert_eq!(
        delivery.path,
        "tokens/TAG%3Ftype%3DOTHER%231/authorize?type=RFID"
    );
}

#[test]
fn two_networks_sharing_one_party_keep_sessions_and_settlement_separate() {
    let start = |network: &str, code: &str| {
        let cfg = kwt_ocpi::Config {
            network_code: Some(code.into()),
            ..Default::default()
        };
        let mut t = Test::with_party(
            true,
            kwt_server::NetworkId::new(network).unwrap(),
            cfg.clone(),
        );
        t.start();
        t.restore();
        let live = t.outlet().contact.as_ref().unwrap().session.unwrap();
        let id = cfg.session_id(live);
        let session = t.c.session(&id).unwrap();
        assert_eq!(session.location_id, cfg.location_id(live.charger.location));
        assert_eq!(session.evse_uid, cfg.evse_uid(live.charger));
        let loc = t.c.location(live.charger.location).unwrap();
        assert_eq!(loc.id, session.location_id);
        assert_eq!(loc.evses[0].uid, session.evse_uid);
        (t, id)
    };
    let (mut east, a) = start("tenant E", "E01");
    let (mut west, b) = start("tenant W", "W01");
    assert_eq!(east.outlet().contact, west.outlet().contact);
    assert_ne!(a, b);
    let site = east.outlet().charger_id.location;
    let x = east.c.location(site).unwrap();
    let y = west.c.location(site).unwrap();
    assert_eq!(
        (&x.country_code, &x.party_id),
        (&y.country_code, &y.party_id)
    );
    assert_ne!(x.id, y.id);
    assert_ne!(x.evses[0].evse_id, y.evses[0].evse_id);
    assert_ne!(
        x.evses[0].connectors[0].tariff_ids,
        y.evses[0].connectors[0].tariff_ids
    );
    let saved = east.c.checkpoint(&east.n).unwrap();
    assert!(Cpo::restore(&west.n, &saved).is_err());
    let mut swapped: Value = serde_json::from_str(&saved).unwrap();
    swapped["config"]["network_code"] = json!("W01");
    assert!(Cpo::restore(&east.n, &swapped.to_string()).is_err());
    let stop = json!({"session_id":a,"response_url":CALLBACK});
    assert_eq!(
        west.command("crossed", "STOP_SESSION", stop.clone()),
        "UNKNOWN_SESSION"
    );
    assert!(west.c.take_commands().is_empty());
    assert_eq!(east.command("halt", "STOP_SESSION", stop), "ACCEPTED");
    let command = east.c.take_commands().pop().unwrap();
    east.restore();
    let before = west.n.checkpoint().unwrap();
    let adapter = west.c.checkpoint(&west.n).unwrap();
    assert_eq!(
        west.n.execute(&command.command).reason.as_deref(),
        Some("wrong network")
    );
    east.c
        .command_result(command.id, east.n.execute(&command.command))
        .unwrap();
    east.sync();
    east.until(|t| t.c.cdrs().count() == 1);
    east.restore();
    assert_eq!(
        east.c.cdr(&a).unwrap().session_id.as_deref(),
        Some(a.as_str())
    );
    assert_eq!(west.n.checkpoint().unwrap(), before);
    assert_eq!(west.c.checkpoint(&west.n).unwrap(), adapter);
    assert!(west.c.session(&a).is_none());
    assert_eq!(west.c.session(&b).unwrap().status, SessionStatus::Active);
    assert_eq!(west.c.cdrs().count(), 0);
    let stop = json!({"session_id":b,"response_url":CALLBACK});
    assert_eq!(west.command("halt", "STOP_SESSION", stop), "ACCEPTED");
    west.sync();
    west.until(|t| t.c.cdrs().count() == 1);
    west.restore();
    assert!(west.c.cdr(&b).is_some());
    assert!(west.c.cdr(&a).is_none());
}

/// A host without a `Network` passes the same events and sites. A property
/// it adds later starts empty and gets its chargers as installations.
#[test]
fn plain_data_gives_the_same_messages_as_a_network() {
    let mut t = Test::new(true);
    let mut n = Network::restore(&t.n.checkpoint().unwrap()).unwrap();
    let clock =
        |n: &Network| kwt_server::adapter::Timeline::new(n, EPOCH.parse().unwrap()).unwrap();
    fn sites(n: &Network) -> Vec<kwt_ocpi::Site<'_>> {
        n.locations()
            .map(|location| kwt_ocpi::Site {
                location,
                supervised: n.sites[&location.id.0].config.supervised,
                visits: &n.sites[&location.id.0].observations().active,
            })
            .collect()
    }
    let mut plain = Cpo::open(clock(&n), Default::default(), &sites(&n)).unwrap();
    assert_eq!(plain.take_outbound().len(), t.c.take_outbound().len());
    for _ in 0..10 * HZ {
        t.n.step();
        t.c.sync(&t.n).unwrap();
        n.step();
        let batch = n.events_since(plain.cursor()).unwrap();
        plain.observe(&batch, n.tick, &sites(&n)).unwrap();
        let sent = |c: &mut Cpo| serde_json::to_value(c.take_outbound()).unwrap();
        assert_eq!(sent(&mut t.c), sent(&mut plain));
    }

    let known: Vec<_> = sites(&n).into_iter().take(1).collect();
    let mut late = Cpo::open(clock(&n), Default::default(), &known).unwrap();
    let equipment = n.locations().nth(1).unwrap().outlets[0].equipment();
    let after = late.cursor();
    let batch = kwt_server::EventBatch {
        network_id: n.id().clone(),
        after,
        through: after + 1,
        events: vec![kwt_server::NetworkEvent {
            sequence: after + 1,
            tick: n.tick,
            location: equipment.id.location,
            event: kwt_server::Transition::ChargerInstalled(equipment.clone()),
        }],
    };
    late.observe(&batch, n.tick, &sites(&n)).unwrap();
    let added = late.location(equipment.id.location).unwrap();
    assert_eq!(added.evses.len(), 1);
    assert_eq!(added.evses[0].uid, evse_uid(equipment.id));
}

#[test]
fn a_restart_is_inoperative_and_a_payment_fault_still_charging_is_not_out_of_order() {
    let mut t = Test::new(true);
    t.start();
    let site = t.n.sites.get_mut(&1).unwrap();
    let id = site.entity(0).unwrap();
    site.world_mut()
        .get_mut::<kwt_engine::charger::Charger>(id)
        .unwrap()
        .inject_fault(kwt_server::FaultType::PaymentError, 0.);
    t.n.step();
    t.sync();
    assert!(t.outlet().charging);
    assert_eq!(t.status(), "CHARGING");
    t.until(|t| t.outlet().contact.is_none());
    // An OCPI app start can bypass the failed physical card reader.
    assert_eq!(t.status(), "AVAILABLE");
    let charger = t.outlet().charger_id;
    let network_id = t.n.id().clone();
    t.n.apply(&Command::Operate {
        network_id,
        operation: Operation::Reset { charger },
    })
    .unwrap();
    t.sync();
    assert_eq!(t.status(), "INOPERATIVE");
    t.restore();
    t.until(|t| !t.outlet().isolated);
    assert_eq!(t.status(), "AVAILABLE");
}
