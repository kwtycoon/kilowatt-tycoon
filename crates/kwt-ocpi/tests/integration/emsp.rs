//! Exercise the CPO from the partner's side using OCPI 2.3.0 payloads.
use super::*;

fn planned() -> Test {
    let mut n = Network::new(vec![Config {
        supervised: true,
        random_faults: false,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.configure_scenario(
        serde_json::from_value(json!({"arrivals":[{
            "tick":60, "location":1, "visit":"booked", "energy_kwh":20.,
            "patience":"high", "inlet":"Ccs1", "vehicle":"sedan"
        }]}))
        .unwrap(),
    )
    .unwrap();
    n.step();
    let c = Cpo::new(&n, Default::default(), EPOCH.parse().unwrap()).unwrap();
    Test { n, c }
}

fn reservation(t: &mut Test, expiry: &str) -> Value {
    t.c.bind_token(&serde_json::from_value(token()).unwrap(), "booked")
        .unwrap();
    json!({"response_url":CALLBACK, "token":token(), "location_id":"LOC-site-1",
        "evse_uid":evse_uid(t.outlet().charger_id), "expiry_date":expiry,
        "reservation_id":"r-1", "authorization_reference":"from-reservation"})
}

fn profile(t: &Test, id: &str, value: Value) -> Request {
    let session =
        t.c.sessions()
            .find(|s| s.status == SessionStatus::Active)
            .unwrap();
    Request {
        method: Method::Put,
        request_id: id.into(),
        body: json!({"response_url":CALLBACK, "charging_profile":value}),
        ..Request::get(&format!("chargingprofiles/{}", session.id))
    }
}

#[test]
fn a_reservation_is_one_session_from_hold_through_the_final_bill() {
    let mut t = planned();
    let hold = reservation(&mut t, "2026-01-01T00:08:00Z");
    assert_eq!(
        t.command("reserve", "RESERVE_NOW", hold.clone()),
        "ACCEPTED"
    );
    assert_eq!(t.data("sessions"), json!([]));
    t.sync();
    t.restore();
    let first = t.data("sessions")[0].clone();
    assert_eq!(first["status"], "RESERVATION");
    assert_eq!(first["cdr_token"]["uid"], "TAG");
    assert_eq!(first["authorization_reference"], "from-reservation");
    assert_eq!(first["connector_id"], "#NA");
    let id = first["id"].as_str().unwrap();
    assert!(t.c.meter(id).is_none());
    assert!(
        t.drain()
            .iter()
            .any(|m| m.path.starts_with("sessions/") && m.body == first)
    );
    assert_eq!(t.command("reserve", "RESERVE_NOW", hold), "ACCEPTED");
    assert!(t.c.take_commands().is_empty());
    t.until(|s| s.outlet().awaiting_admission);
    t.restore();
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    t.c.authorize(attempt, serde_json::from_value(token()).unwrap())
        .unwrap();
    // A just-authorized RFID reservation must not prompt the same eMSP again.
    assert!(!t.drain().iter().any(|m| m.path.starts_with("tokens/")));
    t.sync();
    t.until(|s| s.outlet().wh > 0.);
    t.restore();
    let active = t.data(&format!("sessions/{id}"));
    assert_eq!(active["status"], "ACTIVE");
    assert_eq!(active["connector_id"], attempt.connector.number.to_string());
    assert_eq!(active["cdr_token"], first["cdr_token"]);
    assert_eq!(
        active["authorization_reference"],
        first["authorization_reference"]
    );
    assert_eq!(t.c.meter(id).unwrap().meter_wh, t.outlet().wh);
    assert_eq!(
        t.command(
            "stop",
            "STOP_SESSION",
            json!({
                "session_id":id,"response_url":CALLBACK
            })
        ),
        "ACCEPTED"
    );
    t.sync();
    t.until(|s| s.c.cdr(id).is_some());
    t.restore();
    assert_eq!(t.c.sessions().count(), 1);
    assert_eq!(t.c.session(id).unwrap().status, SessionStatus::Completed);
    let cdr = t.data(&format!("cdrs/{id}"));
    assert_eq!(cdr["session_id"], id);
    assert_eq!(cdr["authorization_reference"], "from-reservation");
    assert_eq!(cdr["cdr_token"], first["cdr_token"]);
    let completed = t.data(&format!("sessions/{id}"));
    let period = &completed["charging_periods"][0];
    assert_eq!(period["dimensions"][1]["type"], "POWER");
    assert_eq!(cdr["start_date_time"], first["start_date_time"]);
    assert_ne!(cdr["start_date_time"], completed["start_date_time"]);
    let held = &cdr["charging_periods"][0];
    assert_eq!(held["start_date_time"], first["start_date_time"]);
    assert_eq!(held["dimensions"][0]["type"], "RESERVATION_TIME");
    assert!(held["dimensions"][0]["volume"].as_f64().unwrap() > 0.);
    assert!(held.get("tariff_id").is_none());
    assert_eq!(
        cdr["charging_periods"][1]["dimensions"],
        json!([period["dimensions"][0]])
    );
    assert_eq!(cdr["charging_periods"][1]["tariff_id"], period["tariff_id"]);
    assert_eq!(t.c.cdrs().count(), 1);
}

#[test]
fn a_reservation_extension_cancel_and_expiry_leave_no_phantom_bill() {
    for cancel in [false, true] {
        let mut t = Test::new(false);
        let mut hold = reservation(&mut t, "2026-01-01T00:00:02Z");
        assert_eq!(t.command("hold", "RESERVE_NOW", hold.clone()), "ACCEPTED");
        t.sync();
        let first = t.data("sessions")[0].clone();
        assert_eq!(first["status"], "RESERVATION");
        hold["expiry_date"] = json!("2026-01-01T00:00:04Z");
        assert_eq!(t.command("extend", "RESERVE_NOW", hold), "ACCEPTED");
        t.sync();
        t.restore();
        t.until(|s| s.n.tick >= 3 * HZ);
        assert_eq!(t.outlet().reservation.as_ref().unwrap().until, 4 * HZ);
        if cancel {
            assert_eq!(
                t.command(
                    "cancel",
                    "CANCEL_RESERVATION",
                    json!({"response_url":CALLBACK,"reservation_id":"R-1"})
                ),
                "ACCEPTED"
            );
            t.sync();
        } else {
            t.until(|s| s.outlet().reservation.is_none());
        }
        t.restore();
        let closed = t.data("sessions");
        assert_eq!(closed.as_array().unwrap().len(), 1);
        assert_eq!(closed[0]["id"], first["id"]);
        assert_eq!(closed[0]["status"], "COMPLETED");
        assert!(closed[0]["end_date_time"].is_string());
        assert_eq!(closed[0]["total_cost"]["before_taxes"], 0.);
        assert!(t.outlet().reservation.is_none());
        assert_eq!(t.c.cdrs().count(), 0);
    }
}

#[test]
fn authorization_for_another_evse_cannot_start_this_visit() {
    let mut t = Test::new(true);
    t.until(|s| s.outlet().awaiting_admission);
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    t.drain();
    t.c.authorize(attempt, serde_json::from_value(token()).unwrap())
        .unwrap();
    let auth = t.c.take_outbound().pop().unwrap();
    t.restore();
    t.c.receive_response(
        auth.id,
        &json!({"status_code":1000, "data":{
            "allowed":"ALLOWED","token":token(),
            "location":{"location_id":"LOC-site-1","evse_uids":["another"]}
        }}),
    )
    .unwrap();
    let cmd = t.c.take_commands().pop().unwrap();
    assert!(matches!(
        cmd.command,
        Command::Operate {
            operation: kwt_server::Operation::Authorize { allow: false, .. },
            ..
        }
    ));
}

#[test]
fn unknown_token_is_a_final_denial_not_a_retryable_transport_failure() {
    let mut t = Test::new(true);
    t.until(|s| s.outlet().awaiting_admission);
    let attempt = t.outlet().contact.as_ref().unwrap().attempt;
    t.drain();
    t.c.authorize(attempt, serde_json::from_value(token()).unwrap())
        .unwrap();
    let auth = t.c.take_outbound().pop().unwrap();
    assert!(
        t.c.receive_response(auth.id, &json!({"status_code":3000}))
            .is_err()
    );
    t.c.receive_response(auth.id, &json!({"status_code":2004}))
        .unwrap();
    assert!(t.c.in_flight().next().is_none());
    t.sync();
    assert!(!t.outlet().awaiting_admission);
    assert!(t.c.sessions().next().is_none());
}

#[test]
fn relative_schedule_uses_session_start_and_reports_the_end_of_other_limits() {
    let mut t = Test::new(true);
    t.start();
    let now = t.n.tick;
    t.until(|s| s.n.tick >= now + 3 * HZ);
    t.n.apply(&Command::Site {
        site: 1,
        input: Input::Limit {
            outlet: 0,
            kw: Some(15.),
            until: Some(t.n.tick + 2 * HZ),
        },
    })
    .unwrap();
    t.sync();
    let req = profile(
        &t,
        "relative",
        json!({"duration":10, "charging_rate_unit":"W",
        "charging_profile_period":[{"start_period":0,"limit":9000},{"start_period":2,"limit":30000}]}),
    );
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    t.sync();
    t.restore();
    assert_eq!(t.outlet().limit, Some(15.));
    let mut get = Request::get(&req.path);
    get.request_id = "read".into();
    get.query.response_url = Some(CALLBACK.into());
    get.query.duration = Some(12);
    assert_eq!(t.c.handle_request(&get).body.data["result"], "ACCEPTED");
    let report = t
        .drain()
        .into_iter()
        .find(|m| m.body.get("profile").is_some())
        .unwrap();
    let periods = &report.body["profile"]["charging_profile"]["charging_profile_period"];
    assert_eq!(periods[0]["limit"], 15000.);
    assert_eq!(periods[1], json!({"start_period":2,"limit":30000.}));
    assert_eq!(periods[2]["start_period"], 7);
}

fn preference(id: &str, request: &str, body: Value) -> Request {
    Request {
        method: Method::Put,
        request_id: request.into(),
        body,
        ..Request::get(&format!("sessions/{id}/charging_preferences"))
    }
}

#[test]
fn driver_preferences_pace_real_energy_and_compose_with_hard_limits() {
    let mut t = planned();
    let hold = reservation(&mut t, "2026-01-01T00:08:00Z");
    assert_eq!(t.command("reserve", "RESERVE_NOW", hold), "ACCEPTED");
    t.sync();
    t.drain();
    t.start();
    let session = t.c.sessions().next().unwrap();
    let id = session.id.clone();
    let kwh = session.kwh;
    let departure = "2026-01-01T00:10:00Z";
    let goal = preference(
        &id,
        "goal",
        json!({"profile_type":"REGULAR",
        "energy_need":1.0, "departure_time":departure}),
    );
    let now = t.n.tick;
    let expected = (1. - kwh) * (3600 * HZ) as f64 / (600 * HZ - now) as f64;
    assert_eq!(t.c.handle_request(&goal).body.data, "ACCEPTED");
    assert_eq!(t.c.handle_request(&goal).body.data, "ACCEPTED");
    let early = preference(&id, "competing", json!({"profile_type":"FAST"}));
    assert_eq!(t.c.handle_request(&early).body.data, "NOT_POSSIBLE");
    t.sync();
    t.restore();
    t.until(|s| s.n.tick > now);
    assert!((f64::from(t.outlet().kw) - expected).abs() < 0.01);
    let hard = profile(
        &t,
        "hard",
        json!({"charging_rate_unit":"W",
        "charging_profile_period":[{"start_period":0,"limit":2000}]}),
    );
    assert_eq!(t.c.handle_request(&hard).body.data["result"], "ACCEPTED");
    t.sync();
    t.until(|s| s.n.tick >= now + 31 * HZ);
    assert_eq!(t.outlet().kw, 2.);
    t.restore();
    let limits = &t.outlet().constraints;
    assert!(limits["session:ocpi-preferences"].kw > expected as f32);
    assert_eq!(limits["session:ocpi"].kw, 2.);
    let fast = preference(&id, "fast", json!({"profile_type":"FAST"}));
    assert_eq!(t.c.handle_request(&fast).body.data, "ACCEPTED");
    t.sync();
    assert!(
        !t.outlet()
            .constraints
            .contains_key("session:ocpi-preferences")
    );
    assert_eq!(t.outlet().limit, Some(2.));
    assert_eq!(
        t.command(
            "done",
            "STOP_SESSION",
            json!({"session_id":id,"response_url":CALLBACK})
        ),
        "ACCEPTED"
    );
    t.sync();
    t.until(|s| s.c.cdr(&id).is_some());
    assert!(t.outlet().constraints.is_empty());
    assert_eq!(
        t.c.handle_request(&preference(&id, "late", goal.body))
            .body
            .data,
        "NOT_POSSIBLE"
    );
    t.restore();
}

#[test]
fn invalid_and_impossible_preferences_do_not_touch_the_charger() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    let departure = "2026-01-01T00:04:00Z";
    for (i, (body, expected)) in [
        (
            json!({"profile_type":"CHEAP"}),
            "PROFILE_TYPE_NOT_SUPPORTED",
        ),
        (json!({"profile_type":"REGULAR"}), "DEPARTURE_REQUIRED"),
        (
            json!({"profile_type":"REGULAR","departure_time":departure}),
            "ENERGY_NEED_REQUIRED",
        ),
        (
            json!({"profile_type":"REGULAR","energy_need":1.0,"departure_time":EPOCH}),
            "NOT_POSSIBLE",
        ),
        (
            json!({"profile_type":"FAST","energy_need":1e6,"departure_time":departure}),
            "NOT_POSSIBLE",
        ),
        (
            json!({"profile_type":"REGULAR","energy_need":-1.0,"departure_time":departure}),
            "NOT_POSSIBLE",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let r =
            t.c.handle_request(&preference(&id, &format!("goal-{i}"), body));
        assert_eq!(r.body.data, expected);
    }
    for (i, body) in [
        json!({}),
        json!({"profile_type":"FAST","departure_time":"yesterday"}),
        json!({"profile_type":"FAST","discharge_allowed":42}),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            t.c.handle_request(&preference(&id, &format!("invalid-{i}"), body))
                .body
                .status_code,
            2001
        );
    }
    assert!(t.c.take_commands().is_empty());
    assert!(t.outlet().constraints.is_empty());
}

fn other_charger(t: &Test) -> kwt_server::ChargerId {
    t.n.sites[&1].observations().outlets[1].charger_id
}

fn operate(t: &mut Test, operation: kwt_server::Operation) -> kwt_server::CommandStatus {
    let cmd = Command::Operate {
        network_id: t.n.id().clone(),
        operation,
    };
    t.n.execute(&cmd).status
}

#[test]
fn a_hold_moves_atomically_and_an_old_mutation_cannot_overwrite_it() {
    use kwt_server::{CommandStatus, Operation};
    let mut t = Test::new(false);
    let mut hold = reservation(&mut t, "2026-01-01T01:00:00Z");
    assert_eq!(t.command("hold", "RESERVE_NOW", hold.clone()), "ACCEPTED");
    t.sync();
    let before = t.data("sessions")[0].clone();
    let original = t.outlet().reservation.clone();
    let second = other_charger(&t);
    hold["evse_uid"] = json!(evse_uid(second));
    assert_eq!(t.command("move", "RESERVE_NOW", hold.clone()), "ACCEPTED");
    let stale = t.c.take_commands().pop().unwrap();
    assert_eq!(
        operate(
            &mut t,
            Operation::Availability {
                charger: second,
                enabled: false
            }
        ),
        CommandStatus::Applied
    );
    let outcome = t.n.execute(&stale.command);
    assert_eq!(outcome.status, CommandStatus::Rejected);
    t.c.command_result(stale.id, outcome).unwrap();
    t.sync();
    t.restore();
    assert_eq!(t.outlet().reservation, original);
    assert_eq!(t.data("sessions"), json!([before]));
    assert_eq!(
        operate(
            &mut t,
            Operation::Availability {
                charger: second,
                enabled: true
            }
        ),
        CommandStatus::Applied
    );
    t.sync();
    assert_eq!(t.command("retry", "RESERVE_NOW", hold), "ACCEPTED");
    let issued = t.c.take_commands().pop().unwrap();
    let result = t.n.execute(&issued.command);
    assert_eq!(result.status, CommandStatus::Applied);
    t.c.sync(&t.n).unwrap();
    t.restore();
    t.c.command_result(issued.id, result).unwrap();
    t.sync();
    assert_eq!(t.n.execute(&stale.command).status, CommandStatus::Rejected);
    assert!(t.outlet().reservation.is_none());
    assert_eq!(t.n.outlet(second).unwrap().reservation, original);
    let after = t.data("sessions");
    assert_eq!(after.as_array().unwrap().len(), 1);
    assert_eq!(after[0]["id"], before["id"]);
    assert_eq!(after[0]["evse_uid"], evse_uid(second));
    assert_eq!(after[0]["status"], "RESERVATION");
    assert_eq!(
        t.drain()
            .iter()
            .filter(|m| m.path.starts_with("sessions/"))
            .count(),
        2
    );
    t.restore();
}

#[test]
fn moving_a_hold_cannot_leave_the_driver_going_to_the_old_bay() {
    let mut t = planned();
    let mut hold = reservation(&mut t, "2026-01-01T01:00:00Z");
    assert_eq!(t.command("hold", "RESERVE_NOW", hold.clone()), "ACCEPTED");
    t.sync();
    t.drain();
    t.until(|t| {
        t.n.sites[&1]
            .observations()
            .active
            .get("booked")
            .is_some_and(|v| v.charger_id == Some(t.outlet().charger_id))
    });
    assert!(t.outlet().reservation.is_some());
    let original = t.outlet().reservation.clone();
    hold["evse_uid"] = json!(evse_uid(other_charger(&t)));
    assert_eq!(t.command("late", "RESERVE_NOW", hold), "ACCEPTED");
    t.sync();
    assert_eq!(
        t.drain()
            .into_iter()
            .find(|m| m.path == CALLBACK)
            .unwrap()
            .body["result"],
        "REJECTED"
    );
    assert_eq!(t.outlet().reservation, original);
    t.restore();
    t.until(|s| s.outlet().awaiting_admission);
    t.restore();
}

#[test]
fn an_unexecuted_profile_cannot_be_applied_after_the_sale_ends() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    let req = profile(
        &t,
        "delayed",
        json!({"charging_rate_unit":"W",
        "charging_profile_period":[{"start_period":0,"limit":7000}]}),
    );
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    let pending = t.c.take_commands().pop().unwrap();
    let mut second = req.clone();
    second.request_id = "another".into();
    assert_eq!(t.c.handle_request(&second).body.data["result"], "TOO_OFTEN");
    t.restore();
    assert_eq!(
        t.command(
            "end",
            "STOP_SESSION",
            json!({"response_url":CALLBACK,"session_id":id})
        ),
        "ACCEPTED"
    );
    t.sync();
    t.until(|t| t.c.cdr(&id).is_some());
    let callbacks = t.drain();
    assert_eq!(
        callbacks
            .iter()
            .filter(|m| m.path == CALLBACK && m.body["result"] == "REJECTED")
            .count(),
        1
    );
    assert!(
        !callbacks
            .iter()
            .any(|m| m.path.starts_with("chargingprofiles/"))
    );
    assert!(t.c.pending_commands().next().is_none());
    let rejected = t.n.execute(&pending.command);
    assert_eq!(rejected.status, kwt_server::CommandStatus::Rejected);
    assert!(t.c.command_result(pending.id, rejected).is_err());
    assert!(t.outlet().constraints.is_empty());
    t.restore();
}

#[test]
fn only_a_successful_set_subscribes_the_session_to_schedule_changes() {
    let mut t = Test::new(true);
    t.start();
    let id = t.c.sessions().next().unwrap().id.clone();
    let changes = |t: &mut Test| {
        t.drain()
            .into_iter()
            .filter(|m| m.path.starts_with("chargingprofiles/"))
            .map(|m| {
                assert_eq!(m.method, Method::Put);
                assert_eq!(m.path, format!("chargingprofiles/{id}"));
                m.body["charging_profile"]["charging_profile_period"][0]["limit"]
                    .as_f64()
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let cap = |t: &mut Test, kw| {
        t.n.apply(&Command::Site {
            site: 1,
            input: Input::Limit {
                outlet: 0,
                kw,
                until: None,
            },
        })
        .unwrap();
        t.sync();
    };
    cap(&mut t, Some(30.));
    assert!(changes(&mut t).is_empty());
    let mut req = profile(
        &t,
        "set",
        json!({"charging_rate_unit":"W",
        "charging_profile_period":[{"start_period":0,"limit":25000}]}),
    );
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    t.sync();
    assert_eq!(changes(&mut t), [25000.]);
    t.restore();
    cap(&mut t, Some(40.));
    assert!(changes(&mut t).is_empty());
    cap(&mut t, Some(12.));
    assert_eq!(changes(&mut t), [12000.]);
    req.method = Method::Delete;
    req.query.response_url = Some(CALLBACK.into());
    req.body = Value::Null;
    req.request_id = "clear".into();
    assert_eq!(t.c.handle_request(&req).body.data["result"], "ACCEPTED");
    t.sync();
    assert!(changes(&mut t).is_empty());
    t.restore();
    cap(&mut t, Some(22.));
    assert_eq!(changes(&mut t), [22000.]);
    assert_eq!(
        t.command(
            "stop",
            "STOP_SESSION",
            json!({"session_id":id,"response_url":CALLBACK})
        ),
        "ACCEPTED"
    );
    t.sync();
    t.until(|s| s.c.cdr(&id).is_some());
    cap(&mut t, None);
    assert!(changes(&mut t).is_empty());
}

#[test]
fn an_emsp_cannot_see_or_control_a_local_customer() {
    let selected = kwt_ocpi::Party {
        // The operator and the eMSP can share a party ID. The role that
        // supplied an authorization must still be accounted for.
        country_code: "US".into(),
        party_id: "KWT".into(),
    };
    let mut t = Test::with_party(
        true,
        Default::default(),
        kwt_ocpi::Config {
            emsp: Some(selected),
            ..Default::default()
        },
    );
    let identity: TokenIdentity = serde_json::from_value(token()).unwrap();
    let credentials = Request::post(
        "credentials",
        "peer",
        json!({
            "url":"https://example.invalid/versions","token":"test","roles":[{
                "role":"EMSP","country_code":"US","party_id":"ABC","business_details":{"name":"Test"}
            }]
        }),
    );
    assert_eq!(t.c.credentials(&credentials, false, "local").status, 403);
    assert!(t.c.import_tokens("US", "ABC", &[token()]).is_err());
    assert_eq!(
        t.c.handle_request(&Request::get("tokens/US/ABC/TAG"))
            .status,
        403
    );
    assert!(t.c.bind_token(&identity, "someone").is_err());
    t.until(|s| s.outlet().awaiting_admission);
    let contact = t.outlet().contact.clone().unwrap();
    assert!(t.c.authorize(contact.attempt, identity).is_err());
    assert_eq!(
        t.command(
            "unauthorized",
            "START_SESSION",
            json!({
                "response_url":CALLBACK,"location_id":"LOC-site-1","token":token()
            })
        ),
        "REJECTED"
    );
    let attempt = contact.attempt;
    assert_ne!(
        operate(
            &mut t,
            kwt_server::Operation::Start {
                attempt,
                visit: contact.visit
            }
        ),
        kwt_server::CommandStatus::Rejected
    );
    t.until(|s| s.outlet().wh > 0.);
    t.restore();
    let id = t.c.sessions().next().unwrap().id.clone();
    assert_eq!(
        t.c.handle_request(&Request::get("sessions")).headers["X-Total-Count"],
        "0"
    );
    assert_eq!(t.data("sessions"), json!([]));
    assert_eq!(
        t.c.handle_request(&Request::get(&format!("sessions/{id}")))
            .status,
        404
    );
    assert_eq!(
        t.command(
            "foreign",
            "STOP_SESSION",
            json!({"session_id":id,"response_url":CALLBACK})
        ),
        "UNKNOWN_SESSION"
    );
    let profile = profile(
        &t,
        "x",
        json!({"charging_rate_unit":"A",
        "charging_profile_period":[{"start_period":0,"limit":2}]}),
    );
    assert_eq!(
        t.c.handle_request(&profile).body.data["result"],
        "UNKNOWN_SESSION"
    );
    assert_eq!(
        t.c.handle_request(&preference(
            &id,
            "foreign-goal",
            json!({"profile_type":"FAST"})
        ))
        .status,
        404
    );
    assert!(t.c.take_commands().is_empty());
    t.until(|s| s.c.cdr(&id).is_some());
    t.restore();
    assert_eq!(t.data("cdrs"), json!([]));
    assert_eq!(
        t.c.handle_request(&Request::get(&format!("cdrs/{id}")))
            .status,
        404
    );
    let pushed = t.drain();
    assert!(
        pushed
            .iter()
            .all(|m| !m.path.starts_with("sessions/") && m.path != "cdrs")
    );
    assert!(pushed.iter().any(|m| m.path.starts_with("locations/")));
    assert_eq!(t.c.cdrs().count(), 1);
}

#[test]
fn whitelist_policy_and_offline_fallback_use_only_authenticated_current_tokens() {
    for (policy, stored, allowed) in [
        ("ALWAYS", true, true),
        ("ALLOWED_OFFLINE", true, true),
        ("ALLOWED", true, true),
        ("NEVER", true, false),
        ("ALLOWED_OFFLINE", false, false),
    ] {
        let mut t = Test::new(true);
        let mut value = token();
        value["whitelist"] = json!(policy);
        if stored {
            assert_eq!(t.c.import_tokens("US", "ABC", &[value.clone()]).unwrap(), 1);
        }
        t.until(|s| s.outlet().awaiting_admission);
        t.drain();
        let attempt = t.outlet().contact.as_ref().unwrap().attempt;
        let raw = json!({"country_code":"US","party_id":"abc","uid":"tag","type":"RFID"});
        t.c.authorize(attempt, serde_json::from_value(raw).unwrap())
            .unwrap();
        let messages = t.c.take_outbound();
        if policy == "ALWAYS" {
            assert!(messages.is_empty());
        } else {
            let id = messages[0].id;
            t.restore();
            t.c.authorization_offline(id).unwrap();
            assert!(t.c.authorization_offline(id).is_err());
            assert!(
                t.c.receive_response(
                    id,
                    &json!({"status_code":1000,"data":{
                        "allowed":"ALLOWED","token":value
                    }})
                )
                .is_err()
            );
        }
        t.sync();
        if allowed {
            t.until(|s| s.outlet().charging);
            assert_eq!(t.data("sessions")[0]["auth_method"], "WHITELIST");
        } else {
            t.until(|s| s.outlet().contact.is_none());
            assert!(t.c.sessions().next().is_none());
        }
    }
}

#[test]
fn delayed_pulls_and_authorizations_respect_a_newer_revocation() {
    for offline in [false, true] {
        let mut t = Test::new(true);
        let mut card = token();
        card["whitelist"] = json!("ALLOWED_OFFLINE");
        assert_eq!(t.c.import_tokens("US", "ABC", &[card.clone()]).unwrap(), 1);
        t.until(|s| s.outlet().awaiting_admission);
        t.drain();
        let attempt = t.outlet().contact.as_ref().unwrap().attempt;
        t.c.authorize(attempt, serde_json::from_value(card.clone()).unwrap())
            .unwrap();
        let auth = t.c.take_outbound().pop().unwrap();
        let patch = Request {
            method: Method::Patch,
            body: json!({"last_updated":"2026-01-01T00:01:00Z","valid":false}),
            ..Request::get("tokens/US/ABC/TAG")
        };
        assert_eq!(t.c.handle_request(&patch).body.status_code, 1000);
        assert_eq!(t.c.import_tokens("US", "ABC", &[card.clone()]).unwrap(), 0);
        t.restore();
        assert_eq!(t.data(&patch.path)["valid"], false);
        if offline {
            t.c.authorization_offline(auth.id).unwrap();
        } else {
            t.c.receive_response(
                auth.id,
                &json!({"status_code":1000,"data":{"allowed":"ALLOWED","token":card}}),
            )
            .unwrap();
        }
        t.sync();
        t.until(|s| s.outlet().contact.is_none());
        assert!(t.c.sessions().next().is_none());
    }
}

#[test]
fn only_an_operator_cancellation_notifies_the_latest_reservation_url() {
    use kwt_server::{CommandStatus, Operation};
    for source in ["operator", "partner", "race"] {
        let mut t = Test::new(false);
        let mut hold = reservation(&mut t, "2026-01-01T00:08:00Z");
        let cancel = json!({"response_url":CALLBACK,"reservation_id":"R-1"});
        assert_eq!(t.command("hold", "RESERVE_NOW", hold.clone()), "ACCEPTED");
        assert_eq!(
            t.command("early", "CANCEL_RESERVATION", cancel.clone()),
            "REJECTED"
        );
        t.sync();
        let update_url = "https://peer.example/extension";
        hold["response_url"] = json!(update_url);
        hold["expiry_date"] = json!("2026-01-01T00:09:00Z");
        assert_eq!(t.command("renew", "RESERVE_NOW", hold.clone()), "ACCEPTED");
        t.sync();
        t.drain();
        t.restore();
        let booking = t.outlet().reservation.clone().unwrap();
        let charger = t.outlet().charger_id;
        let from_partner = (source != "operator").then(|| {
            assert_eq!(
                t.command("cancel", "CANCEL_RESERVATION", cancel.clone()),
                "ACCEPTED"
            );
            assert_eq!(
                t.command("cancel", "CANCEL_RESERVATION", cancel.clone()),
                "ACCEPTED"
            );
            assert_eq!(
                t.command("duplicate", "CANCEL_RESERVATION", cancel.clone()),
                "REJECTED"
            );
            assert_eq!(
                t.command("renew-again", "RESERVE_NOW", hold.clone()),
                "REJECTED"
            );
            let mut pending = t.c.take_commands();
            assert_eq!(pending.len(), 1);
            pending.pop().unwrap()
        });
        if source != "partner" {
            assert_eq!(
                operate(
                    &mut t,
                    Operation::CancelReservation {
                        charger,
                        id: booking.id
                    }
                ),
                CommandStatus::Applied
            );
        }
        if let Some(request) = from_partner {
            let outcome = t.n.execute(&request.command);
            t.c.sync(&t.n).unwrap();
            t.restore();
            t.c.command_result(request.id, outcome).unwrap();
        }
        t.sync();
        t.restore();
        let deliveries = t.drain();
        let results = |url| {
            deliveries
                .iter()
                .filter(|m| m.path == url)
                .map(|m| m.body["result"].as_str().unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            results(update_url),
            if source == "partner" {
                vec![]
            } else {
                vec!["CANCELED_RESERVATION"]
            }
        );
        assert_eq!(
            results(CALLBACK),
            match source {
                "operator" => vec![],
                "race" => vec!["REJECTED"],
                _ => vec!["ACCEPTED"],
            }
        );
        assert_eq!(t.data("sessions")[0]["status"], "COMPLETED");
        assert_eq!(t.data("cdrs"), json!([]));
        t.sync();
        assert!(t.drain().is_empty());
    }
}

fn app_start(t: &mut Test, visit: &str) -> Value {
    let mut app = token();
    app["type"] = json!("APP_USER");
    app["whitelist"] = json!("NEVER");
    t.c.bind_token(&serde_json::from_value(app.clone()).unwrap(), visit)
        .unwrap();
    json!({"location_id":"LOC-site-1","token":app,"response_url":CALLBACK,
        "authorization_reference":"app-1"})
}

#[test]
fn app_start_waits_for_the_bound_visit_and_survives_retries_and_restore() {
    let mut t = planned();
    let start = app_start(&mut t, "booked");
    let mut bad = start.clone();
    bad["token"]["contract_id"] = json!("DIFFERENT");
    assert_eq!(
        t.command("wrong-contract", "START_SESSION", bad),
        "REJECTED"
    );
    assert_eq!(t.command("app", "START_SESSION", start.clone()), "ACCEPTED");
    assert_eq!(
        t.command("other", "START_SESSION", start.clone()),
        "REJECTED"
    );
    assert!(t.c.take_commands().is_empty());
    assert!(t.c.sessions().next().is_none());
    assert!(
        t.n.sites[&1]
            .observations()
            .outlets
            .iter()
            .all(|p| p.reservation.is_none())
    );
    for i in 0..520 {
        assert_eq!(
            t.command(
                &format!("stale-{i}"),
                "STOP_SESSION",
                json!({"session_id":"missing","response_url":CALLBACK})
            ),
            "UNKNOWN_SESSION"
        );
    }
    t.restore();
    assert_eq!(t.command("app", "START_SESSION", start), "ACCEPTED");
    t.until(|s| s.c.sessions().any(|r| r.kwh > 0.));
    t.restore();
    let session = t.c.sessions().next().unwrap();
    assert_eq!(session.cdr_token.token_type, TokenType::AppUser);
    assert_eq!(session.authorization_reference.as_deref(), Some("app-1"));
    let results: Vec<_> = t
        .drain()
        .into_iter()
        .filter(|m| m.path == CALLBACK)
        .map(|m| m.body["result"].clone())
        .collect();
    assert_eq!(results, vec![json!("ACCEPTED")]);
}

#[test]
fn an_absent_driver_times_out_without_energizing_a_different_visit() {
    let mut t = planned();
    let start = app_start(&mut t, "not-booked");
    assert_eq!(t.command("early", "START_SESSION", start), "ACCEPTED");
    t.until(|s| s.n.tick > 60 * HZ + 1);
    t.restore();
    assert!(t.c.take_commands().is_empty());
    assert_eq!(t.data("sessions"), json!([]));
    let results: Vec<_> = t
        .drain()
        .into_iter()
        .filter(|m| m.path == CALLBACK)
        .map(|m| m.body["result"].clone())
        .collect();
    assert_eq!(results, vec![json!("TIMEOUT")]);
    t.sync();
    assert!(t.drain().is_empty());
}

#[test]
fn removing_the_binding_cancels_a_start_before_plug_in() {
    let mut t = planned();
    let mut start = app_start(&mut t, "booked");
    let identity = serde_json::from_value(start["token"].clone()).unwrap();
    start["evse_uid"] = json!(evse_uid(t.outlet().charger_id));
    start["connector_id"] = json!("99");
    assert_eq!(t.command("bad", "START_SESSION", start.clone()), "REJECTED");
    start["connector_id"] = json!("1");
    assert_eq!(t.command("app", "START_SESSION", start.clone()), "ACCEPTED");
    t.restore();
    t.c.unbind_token(&identity);
    t.c.bind_token(&identity, "booked").unwrap();
    t.until(|s| {
        s.n.sites[&1]
            .observations()
            .outlets
            .iter()
            .any(|p| p.awaiting_admission)
    });
    assert!(t.c.take_commands().is_empty());
    assert_eq!(t.data("sessions"), json!([]));
    let results: Vec<_> = t
        .drain()
        .into_iter()
        .filter(|m| m.path == CALLBACK)
        .map(|m| m.body["result"].clone())
        .collect();
    assert_eq!(results, vec![json!("REJECTED")]);
}

#[test]
fn an_unsupervised_site_does_not_advertise_a_reader_or_accept_a_remote_start() {
    let mut t = Test::new(false);
    let mut start = app_start(&mut t, "other");
    start["location_id"] = json!("LOC-site-2");
    let site = t.data("locations/LOC-site-2");
    for evse in site["evses"].as_array().unwrap() {
        let capabilities = evse["capabilities"].as_array().unwrap();
        assert!(!capabilities.contains(&json!("REMOTE_START_STOP_CAPABLE")));
        assert!(!capabilities.contains(&json!("RFID_READER")));
    }
    assert_eq!(t.command("app", "START_SESSION", start), "REJECTED");
}

#[test]
fn credentials_require_distinct_230_roles_and_correct_hub_identity() {
    let t = Test::new(false);
    let role = json!({"country_code":"DE","party_id":"ABC","role":"EMSP","business_details":{"name":"Test"}});
    let mut req = Request::post(
        "credentials",
        "new-peer",
        json!({
            "token":"example","url":"https://peer.example/versions","hub_party_id":"NLHUB","roles":[role,role]
        }),
    );
    req.body["roles"][1]["role"] = json!("CPO");
    assert_eq!(t.c.credentials(&req, false, "local").status, 200);
    req.body["roles"][1]["role"] = json!("EMSP");
    req.body["roles"][1]["party_id"] = json!("abc");
    assert_eq!(t.c.credentials(&req, false, "local").status, 400);
    req.body["roles"][1]["role"] = json!("HUB");
    assert_eq!(t.c.credentials(&req, false, "local").status, 400);
    req.body["roles"][1]["role"] = json!("SCSP");
    req.body["hub_party_id"] = json!("NL*ABC");
    assert_eq!(t.c.credentials(&req, false, "local").status, 400);
}

#[test]
fn token_paths_decode_once_and_never_alias_a_malformed_escape() {
    let mut t = Test::new(false);
    let mut data = token();
    data["uid"] = json!("A%2F B/?");
    let mut req = Request::get("tokens/US/ABC/A%252F%20B%2F%3F");
    req.method = Method::Put;
    req.body = data.clone();
    assert_eq!(t.c.handle_request(&req).status, 200);
    assert_eq!(t.data(&req.path), data);
    assert_eq!(
        t.c.handle_request(&Request::get("tokens/US/ABC/A%2F%20B%2F%3F"))
            .status,
        404
    );
    for id in ["bad%", "%", "x%2", "%gg", "%FF", "%2e%2e", "BAD%0A"] {
        assert_eq!(
            t.c.handle_request(&Request::get(&format!("tokens/US/ABC/{id}")))
                .status,
            400,
            "{id}"
        );
    }
}

#[test]
fn an_online_block_or_unknown_token_stops_offline_reuse_until_reprovisioned() {
    for reason in ["BLOCKED", "EXPIRED", "unknown"] {
        let mut t = Test::new(true);
        let mut card = token();
        card["whitelist"] = json!("ALLOWED_OFFLINE");
        let presented: TokenIdentity = serde_json::from_value(card.clone()).unwrap();
        t.c.import_tokens("US", "ABC", &[card.clone()]).unwrap();
        t.until(|s| s.outlet().awaiting_admission);
        t.drain();
        let attempt = t.outlet().contact.as_ref().unwrap().attempt;
        t.c.authorize(attempt, presented.clone()).unwrap();
        let id = t.c.take_outbound().pop().unwrap().id;
        let reply = if reason == "unknown" {
            json!({"status_code":2004})
        } else {
            json!({"status_code":1000,"data":{"allowed":reason,"token":card}})
        };
        t.c.receive_response(id, &reply).unwrap();
        for stage in 0..3 {
            let pending = t.c.take_commands().pop().unwrap();
            assert!(matches!(pending.command, Command::Operate {
                operation: kwt_server::Operation::Authorize { allow, .. }, ..
            } if allow == (stage == 2)));
            // The host can decline execution and take another presentation
            // for the same contact without a simulated disconnect.
            t.c.command_result(pending.id, t.n.outcome(Err("retry presentation")))
                .unwrap();
            if stage == 2 {
                break;
            }
            if stage == 1 {
                card["last_updated"] = json!("2026-01-01T00:01:00Z");
                assert_eq!(t.c.import_tokens("US", "ABC", &[card.clone()]).unwrap(), 1);
            }
            t.restore();
            t.c.authorize(attempt, presented.clone()).unwrap();
            let delivery = t.c.take_outbound().pop().unwrap();
            t.c.authorization_offline(delivery.id).unwrap();
        }
    }
}

#[test]
fn a_bound_contract_cannot_be_replaced_while_the_reader_is_waiting() {
    let mut t = Test::new(true);
    t.until(|s| s.outlet().awaiting_admission);
    t.drain();
    let c = t.outlet().contact.clone().unwrap();
    let tag: TokenIdentity = serde_json::from_value(token()).unwrap();
    t.c.bind_token(&tag, &c.visit).unwrap();
    t.c.authorize(
        c.attempt,
        TokenIdentity {
            contract_id: None,
            ..tag.clone()
        },
    )
    .unwrap();
    let id = t.c.take_outbound().pop().unwrap().id;
    let mut wrong = token();
    wrong["contract_id"] = json!("US-ABC-02");
    assert!(
        t.c.receive_response(
            id,
            &json!({"status_code":1000,"data":{"allowed":"ALLOWED","token":wrong}})
        )
        .is_err()
    );
    assert!(t.c.take_commands().is_empty());
    t.c.unbind_token(&tag);
    t.restore();
    t.c.receive_response(
        id,
        &json!({"status_code":1000,"data":{"allowed":"ALLOWED","token":token()}}),
    )
    .unwrap();
    t.sync();
    t.until(|s| s.outlet().contact.is_none());
    assert!(t.c.sessions().next().is_none());
}

#[test]
fn restoring_a_pending_start_requires_the_same_token_owner_and_live_binding() {
    let mut t = planned();
    let start = app_start(&mut t, "booked");
    t.c.import_tokens("US", "ABC", &[token()]).unwrap();
    assert_eq!(t.command("early", "START_SESSION", start), "ACCEPTED");
    let snapshot = t.c.checkpoint(&t.n).unwrap();
    for (path, replacement) in [
        (
            "/config/emsp",
            json!({"country_code":"NL","party_id":"DEF"}),
        ),
        ("/bindings", json!({})),
        ("/starts/booked/callback/deadline", json!(0)),
        ("/format", json!(3)),
    ] {
        let mut saved: Value = serde_json::from_str(&snapshot).unwrap();
        if path == "/config/emsp" {
            saved["config"]["emsp"] = replacement;
        } else {
            *saved.pointer_mut(path).unwrap() = replacement;
        }
        assert!(Cpo::restore(&t.n, &saved.to_string()).is_err(), "{path}");
    }
    t.restore();
}
