//! Exercise both negotiated subprotocols against the same physical fixture.
//! Only the test harness plays the role of a CSMS.
use kwt_ocpp::{Admission, CommandSource, Direction, Frame, Registration, Station, Version};
use kwt_server::{Command, Config, HZ, Layout, Network, Operation, RESTART_TICKS};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

const NOW: &str = "2026-01-01T00:00:00Z";
const BOTH: [Version; 2] = Version::ALL;

fn record(v: Version, action: &str, payload: &Value, response: bool) {
    v.validate(action, payload, response)
        .unwrap_or_else(|e| panic!("{v:?} {action} response={response} {payload} {e}"));
    if let Some(path) = std::env::var_os("KWT_OCPP_SAMPLES") {
        let line = json!([v, action, response, payload]).to_string() + "\n";
        std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .unwrap()
            .write_all(line.as_bytes())
            .unwrap();
    }
}

struct Rig {
    network: Network,
    station: Station,
    version: Version,
    messages: Vec<(String, Value)>,
    replies: BTreeMap<String, Value>,
    calls: BTreeMap<String, String>,
}
impl Rig {
    fn new(version: Version) -> Self {
        Self::build(version, 1)
    }
    fn build(version: Version, arrivals_until: u64) -> Self {
        let mut network = Network::new(vec![Config {
            arrivals_until,
            supervised: true,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        network.step();
        let mut station = Station::new(
            &network,
            network.equipment().next().unwrap().id,
            version,
            NOW.parse().unwrap(),
        )
        .unwrap();
        station.connected();
        Self {
            network,
            station,
            version,
            messages: Vec::new(),
            replies: BTreeMap::new(),
            calls: BTreeMap::new(),
        }
    }
    fn modern(&self) -> bool {
        self.version == Version::V201
    }
    fn send(&mut self, id: &str, action: &str, payload: Value) {
        record(self.version, action, &payload, false);
        self.calls.insert(id.into(), action.into());
        self.station
            .receive(&json!([2, id, action, payload]).to_string())
            .unwrap();
    }
    fn ask(&mut self, id: &str, action: &str, payload: Value) -> Value {
        self.send(id, action, payload);
        self.flush();
        self.replies
            .remove(id)
            .unwrap_or_else(|| panic!("no response to {action}"))
    }
    fn sync(&mut self) {
        self.station
            .dispatch(|command| self.network.execute(command))
            .unwrap();
        self.station.sync(&self.network).unwrap();
    }
    fn flush(&mut self) {
        for _ in 0..64 {
            self.sync();
            let frames = self.station.take_outbound();
            if frames.is_empty() {
                self.sync();
                return;
            }
            for frame in frames {
                assert_eq!(Frame::parse(&frame.encode()).unwrap(), frame);
                match frame {
                    Frame::Call {
                        id,
                        action,
                        payload,
                    } => {
                        record(self.version, &action, &payload, false);
                        self.messages.push((action.clone(), payload));
                        let result = match action.as_str() {
                            "BootNotification" => {
                                json!({"status":"Accepted","interval":5,"currentTime":NOW})
                            }
                            "Heartbeat" => json!({"currentTime":NOW}),
                            "Authorize" if self.modern() => {
                                json!({"idTokenInfo":{"status":"Accepted"}})
                            }
                            "Authorize" => json!({"idTagInfo":{"status":"Accepted"}}),
                            "StartTransaction" => {
                                json!({"transactionId":73,"idTagInfo":{"status":"Accepted"}})
                            }
                            "DataTransfer" => json!({"status":"Accepted"}),
                            _ => json!({}),
                        };
                        record(self.version, &action, &result, true);
                        self.station
                            .receive(&json!([3, id, result]).to_string())
                            .unwrap();
                    }
                    Frame::Result { id, payload } => {
                        record(self.version, &self.calls[&id], &payload, true);
                        self.replies.insert(id, payload);
                    }
                    e => panic!("unexpected wire error {e:?}"),
                }
            }
        }
        panic!("outbound queue failed to settle");
    }
    fn step(&mut self) {
        self.network.step();
        self.flush();
    }
    fn until(&mut self, condition: impl Fn(&kwt_server::Outlet) -> bool) {
        for _ in 0..100 * HZ {
            if condition(self.outlet()) {
                return;
            }
            self.step();
        }
        panic!("timeout {:?}", self.outlet());
    }
    fn outlet(&self) -> &kwt_server::Outlet {
        self.network.outlet(self.station.charger()).unwrap()
    }
    fn restore(&mut self) {
        let saved = self.station.checkpoint(&self.network).unwrap();
        self.network = Network::restore(&self.network.checkpoint().unwrap()).unwrap();
        self.station = Station::restore(&self.network, &saved).unwrap();
        assert_eq!(self.station.checkpoint(&self.network).unwrap(), saved);
    }
    fn count(&self, action: &str) -> usize {
        self.messages.iter().filter(|(a, _)| a == action).count()
    }
    fn end(&self) -> bool {
        self.messages
            .iter()
            .any(|(a, p)| a == "StopTransaction" || p["eventType"] == "Ended")
    }
    fn breaker(&mut self, open: bool) {
        self.network
            .apply(&Command::Operate {
                network_id: self.network.id().clone(),
                operation: Operation::Breaker {
                    charger: self.station.charger(),
                    open,
                },
            })
            .unwrap();
        self.flush();
    }

    fn expected_meter(&self, wh: f64) -> f64 {
        if self.modern() {
            (wh * 1000.).round() / 1000.
        } else {
            wh.round()
        }
    }

    fn final_reading(&self) -> (&str, f64) {
        let mut stops = self
            .messages
            .iter()
            .filter(|(a, p)| a == "StopTransaction" || p["eventType"] == "Ended");
        let (_, stop) = stops.next().unwrap();
        assert!(stops.next().is_none(), "duplicate transaction settlement");
        if self.modern() {
            (
                stop["transactionInfo"]["stoppedReason"].as_str().unwrap(),
                stop["meterValue"][0]["sampledValue"][0]["value"]
                    .as_f64()
                    .unwrap(),
            )
        } else {
            (
                stop["reason"].as_str().unwrap(),
                stop["meterStop"].as_f64().unwrap(),
            )
        }
    }

    fn profile(&self) -> Value {
        let mut schedule = json!({"duration":90,"chargingRateUnit":"W","chargingSchedulePeriod":[{"startPeriod":0,"limit":32000},{"startPeriod":2,"limit":18000}]});
        if self.modern() {
            schedule["id"] = json!(1);
            json!({"evseId":1,"chargingProfile":{"id":3,"stackLevel":1,"chargingProfilePurpose":"TxDefaultProfile","chargingProfileKind":"Relative","chargingSchedule":[schedule]}})
        } else {
            json!({"connectorId":0,"csChargingProfiles":{"chargingProfileId":3,"stackLevel":1,"chargingProfilePurpose":"TxDefaultProfile","chargingProfileKind":"Relative","chargingSchedule":schedule}})
        }
    }
}

#[test]
fn breaker_loss_silences_the_endpoint_and_boots_once_before_reporting_the_stop() {
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.flush();
        assert_eq!(
            rig.ask("set", "SetChargingProfile", rig.profile())["status"],
            "Accepted"
        );
        rig.until(|o| o.wh > 10.);
        let wh = rig.outlet().wh;
        let at = rig.messages.len();
        rig.breaker(true);
        assert_eq!(rig.outlet().kw, 0.);
        assert!(!rig.station.powered());
        assert_eq!(rig.station.registration(), Registration::Unregistered);
        rig.restore();
        rig.station.disconnected();
        rig.station.connected();
        for _ in 0..6 * HZ {
            rig.step();
        }
        assert!(
            rig.station
                .receive(r#"[2,"off","Reset",{"type":"Immediate"}]"#)
                .is_err()
        );
        assert_eq!(rig.messages.len(), at);
        assert_eq!(rig.outlet().wh, wh);
        rig.restore();
        rig.breaker(false);
        assert_eq!(rig.messages[at].0, "BootNotification");
        if rig.modern() {
            assert_eq!(rig.messages[at].1["reason"], "PowerUp");
        }
        assert_eq!(rig.final_reading(), ("PowerLoss", rig.expected_meter(wh)));
        assert_eq!(rig.station.registration(), Registration::Accepted);
        rig.breaker(false);
        rig.station.disconnected();
        rig.station.connected();
        rig.flush();
        assert_eq!(rig.count("BootNotification"), 2);
        assert_eq!(rig.outlet().receipts, 1);
        assert!(!rig.outlet().constraints.contains_key("ocpp"));
        rig.restore();
    }
}

#[test]
fn remote_resets_during_delivery_honor_timing_final_meter_and_boot_order() {
    for (version, mode, reason) in [
        (Version::V16, "Hard", "HardReset"),
        (Version::V16, "Soft", "SoftReset"),
        (Version::V201, "Immediate", "ImmediateReset"),
    ] {
        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        let wh = rig.outlet().wh;
        let request = json!({"type":mode});
        assert_eq!(
            rig.ask("reset", "Reset", request.clone())["status"],
            "Accepted"
        );
        assert!(!rig.station.powered());
        assert!(rig.outlet().isolated && rig.outlet().kw == 0.);
        assert_eq!(rig.end(), mode != "Hard");
        rig.restore();
        for _ in 1..RESTART_TICKS {
            rig.step();
        }
        assert!(!rig.station.powered());
        assert_eq!(rig.count("BootNotification"), 1);
        rig.step();
        assert_eq!(rig.count("BootNotification"), 2);
        assert!(rig.station.powered());
        assert!(!rig.outlet().isolated);
        assert_eq!(rig.final_reading(), (reason, rig.expected_meter(wh)));
        assert_eq!(rig.outlet().wh, wh);
        assert_eq!(rig.outlet().receipts, 1);
        if rig.modern() {
            let boot = rig
                .messages
                .iter()
                .rev()
                .find(|(a, _)| a == "BootNotification")
                .unwrap();
            assert_eq!(boot.1["reason"], "RemoteReset");
            let end = rig
                .messages
                .iter()
                .find(|(_, p)| p["eventType"] == "Ended")
                .unwrap();
            assert_eq!(end.1["triggerReason"], "ResetCommand");
        }
        assert_eq!(rig.ask("reset", "Reset", request)["status"], "Accepted");
        assert!(rig.station.powered());
        assert_eq!(rig.count("BootNotification"), 2);
        rig.restore();
    }
}

#[test]
fn on_idle_survives_a_checkpoint_and_evse_reset_keeps_the_station_registered() {
    for evse in [false, true] {
        let mut rig = Rig::new(Version::V201);
        rig.until(|o| o.wh > 10.);
        let wh = rig.outlet().wh;
        let mut request = json!({"type":"OnIdle"});
        if evse {
            request["evseId"] = json!(1);
        }
        assert_eq!(rig.ask("reset", "Reset", request)["status"], "Scheduled");
        rig.restore();
        rig.step();
        assert!(rig.outlet().charging && rig.outlet().wh > wh);
        assert_eq!(rig.count("BootNotification"), 1);
        rig.until(|o| !o.charging && o.engaged.is_none());
        assert_eq!(rig.final_reading().0, "Local");
        assert_eq!(rig.count("BootNotification"), if evse { 1 } else { 2 });
        assert_eq!(rig.station.registration(), Registration::Accepted);
        if evse {
            assert!(rig.outlet().isolated && rig.station.powered());
            rig.restore();
            rig.until(|o| !o.isolated);
            assert_eq!(rig.count("BootNotification"), 1);
        }
    }
}

#[test]
fn power_loss_during_boot_discards_the_stale_registration() {
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        let old = rig.station.take_outbound().pop().unwrap();
        rig.breaker(true);
        rig.restore();
        assert!(rig.station.in_flight().is_none());
        rig.breaker(false);
        assert_eq!(rig.station.registration(), Registration::Accepted);
        assert_eq!(rig.count("BootNotification"), 1);
        assert!(
            rig.station
                .receive(
                    &json!([3, old.id(), {"status":"Accepted","interval":2,"currentTime":NOW}])
                        .to_string()
                )
                .is_err()
        );
    }
}

#[test]
fn unanswered_telemetry_does_not_block_a_physical_restart() {
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        let wh = rig.outlet().wh;
        rig.send(
            "read",
            "TriggerMessage",
            json!({"requestedMessage":"MeterValues"}),
        );
        let frames = rig.station.take_outbound();
        let stale = rig.station.in_flight().unwrap();
        assert!(matches!(stale, Frame::Call { action, .. } if action == "MeterValues"));
        assert!(frames.contains(stale));
        let id = stale.id().to_owned();
        rig.breaker(true);
        rig.restore();
        assert!(rig.station.in_flight().is_none());
        rig.step();
        rig.breaker(false);
        assert_eq!(rig.count("BootNotification"), 2);
        assert_eq!(rig.final_reading(), ("PowerLoss", rig.expected_meter(wh)));
        assert!(
            rig.station
                .receive(&json!([3, id, {}]).to_string())
                .is_err()
        );
        assert_eq!(rig.outlet().receipts, 1);
    }
}

#[test]
fn dlm_stack_priority_is_independent_of_storage_and_survives_restart() {
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.flush();
        let modern = rig.modern();
        let capabilities = if modern {
            let variables = ["ProfileStackLevel", "MaxChargingProfilesInstalled"].map(
                |name| json!({"component":{"name":"SmartChargingCtrlr"},"variable":{"name":name}}),
            );
            let result = rig.ask("get", "GetVariables", json!({"getVariableData":variables}));
            let values = &result["getVariableResult"];
            [
                values[0]["attributeValue"].clone(),
                values[1]["attributeValue"].clone(),
            ]
        } else {
            let keys = ["ChargeProfileMaxStackLevel", "MaxChargingProfilesInstalled"];
            let result = rig.ask("get", "GetConfiguration", json!({"key":keys}));
            keys.map(|key| {
                result["configurationKey"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v["key"] == key && v["readonly"] == true)
                    .unwrap()["value"]
                    .clone()
            })
        };
        assert_eq!(capabilities, [json!("200"), json!("64")]);

        let base = rig.profile();
        let profile = |level, watts| {
            let mut request = base.clone();
            let body = &mut request[if modern {
                "chargingProfile"
            } else {
                "csChargingProfiles"
            }];
            body[if modern { "id" } else { "chargingProfileId" }] = json!(level + 1);
            body["stackLevel"] = json!(level);
            let schedule = if modern {
                &mut body["chargingSchedule"][0]
            } else {
                &mut body["chargingSchedule"]
            };
            schedule["chargingSchedulePeriod"] = json!([{"startPeriod":0, "limit":watts}]);
            request
        };
        let clear = |level| {
            if modern {
                json!({"chargingProfileCriteria":{"stackLevel":level}})
            } else {
                json!({"stackLevel":level})
            }
        };
        for (level, watts) in [(100, 24000), (0, 12000), (200, 8000)] {
            assert_eq!(
                rig.ask(
                    &format!("set-{level}"),
                    "SetChargingProfile",
                    profile(level, watts)
                )["status"],
                "Accepted"
            );
        }
        assert_eq!(
            rig.ask("over", "SetChargingProfile", profile(201, 0))["status"],
            "Rejected"
        );
        rig.until(|o| o.kw > 0.);
        assert_eq!(rig.outlet().limit, Some(8.));
        assert!(rig.outlet().kw <= 8.001);
        rig.restore();
        let query = if modern {
            json!({"evseId":1,"duration":3})
        } else {
            json!({"connectorId":1,"duration":3})
        };
        for (level, fallback) in [(200, 24.), (100, 12.)] {
            assert_eq!(
                rig.ask(
                    &format!("clear-{level}"),
                    "ClearChargingProfile",
                    clear(level)
                )["status"],
                "Accepted"
            );
            assert_eq!(rig.outlet().constraints["ocpp"].kw, fallback);
            let result = rig.ask(
                &format!("view-{level}"),
                "GetCompositeSchedule",
                query.clone(),
            );
            let schedule = &result[if modern {
                "schedule"
            } else {
                "chargingSchedule"
            }];
            assert_eq!(
                schedule["chargingSchedulePeriod"][0]["limit"].as_f64(),
                Some(f64::from(fallback) * 1000.)
            );
            rig.step();
            assert!(rig.outlet().kw > 0. && rig.outlet().kw <= fallback + 0.001);
        }
        assert_eq!(
            rig.ask("remove-last", "ClearChargingProfile", clear(0))["status"],
            "Accepted"
        );
        assert!(rig.outlet().limit.is_none());
    }
}

#[test]
fn a_daily_schedule_already_running_at_boot_keeps_its_phase_after_restore() {
    for version in BOTH {
        let mut r = Rig::new(version);
        r.flush();
        let mut request = r.profile();
        let profile = if r.modern() {
            &mut request["chargingProfile"]
        } else {
            &mut request["csChargingProfiles"]
        };
        profile["chargingProfileKind"] = json!("Recurring");
        profile["recurrencyKind"] = json!("Daily");
        let schedule = if r.modern() {
            &mut profile["chargingSchedule"][0]
        } else {
            &mut profile["chargingSchedule"]
        };
        schedule["startSchedule"] = json!("2025-12-30T23:59:50Z");
        assert_eq!(
            r.ask("daily", "SetChargingProfile", request)["status"],
            "Accepted"
        );
        r.restore();
        r.until(|o| o.kw > 0.);
        assert_eq!(r.outlet().kw, 18.);
    }
}

#[test]
fn physical_session_resumes_with_same_transaction_and_scheduled_limit() {
    for version in BOTH {
        let mut r = Rig::new(version);
        r.flush();
        assert_eq!(r.station.registration(), Registration::Accepted);
        assert_eq!(
            r.ask("profile", "SetChargingProfile", r.profile())["status"],
            "Accepted"
        );
        r.until(|o| o.kw > 0.);
        assert!(r.outlet().kw <= 32.001);
        let first = r.outlet().wh;
        r.restore();
        for _ in 0..3 * HZ {
            r.step();
        }
        assert!(r.outlet().wh > first && r.outlet().kw > 0. && r.outlet().kw <= 18.001);
        let query = if r.modern() {
            json!({"evseId":1,"duration":120})
        } else {
            json!({"connectorId":1,"duration":120})
        };
        assert_eq!(
            r.ask("composite", "GetCompositeSchedule", query)["status"],
            "Accepted"
        );
        let clear = if r.modern() {
            json!({"chargingProfileId":3})
        } else {
            json!({"id":3})
        };
        assert_eq!(
            r.ask("drop", "ClearChargingProfile", clear)["status"],
            "Accepted"
        );
        r.until(|o| o.kw > 32.);
        let (action, tx) = if r.modern() {
            assert_eq!(
                r.ask(
                    "profiles",
                    "GetChargingProfiles",
                    json!({"requestId":7,"chargingProfile":{}})
                )["status"],
                "NoProfiles"
            );
            let tx = r
                .messages
                .iter()
                .find(|(_, p)| p["eventType"] == "Started")
                .unwrap()
                .1["transactionInfo"]["transactionId"]
                .clone();
            assert_eq!(
                r.ask(
                    "status",
                    "GetTransactionStatus",
                    json!({"transactionId":tx})
                )["ongoingIndicator"],
                true
            );
            ("RequestStopTransaction", tx)
        } else {
            ("RemoteStopTransaction", json!(73))
        };
        let stop = json!({"transactionId":tx});
        assert_eq!(r.ask("stop", action, stop.clone())["status"], "Accepted");
        r.until(|o| !o.charging);
        r.restore();
        assert_eq!(r.ask("stop", action, stop.clone())["status"], "Accepted");
        assert_eq!(r.ask("stale", action, stop)["status"], "Rejected");
        assert!(r.end());
        assert_eq!(r.count("Authorize"), 1);
        if r.modern() {
            let mut events = r
                .messages
                .iter()
                .filter(|(a, _)| a == "TransactionEvent")
                .enumerate();
            for (n, (_, p)) in events.by_ref() {
                assert_eq!(p["transactionInfo"]["transactionId"], tx);
                assert_eq!(p["seqNo"], n);
            }
            assert_eq!(
                r.messages
                    .iter()
                    .filter(|(_, p)| p["eventType"] == "Ended")
                    .count(),
                1
            );
        } else {
            assert_eq!(r.count("StartTransaction"), 1);
            assert_eq!(r.count("StopTransaction"), 1);
            assert!(r.count("MeterValues") >= 2);
            let last = &r
                .messages
                .iter()
                .find(|(a, _)| a == "StopTransaction")
                .unwrap()
                .1;
            assert_eq!(last["transactionId"], 73);
            assert_eq!(last["reason"], "Remote");
            assert_eq!(last["meterStop"], r.outlet().wh.round() as i64);
        }
    }
}

#[test]
fn remote_admission_requires_a_real_seated_attempt_and_a_start_reply() {
    for version in BOTH {
        let mut r = Rig::new(version);
        r.station.set_admission(Admission::External);
        r.flush();
        let (action, p) = if r.modern() {
            (
                "RequestStartTransaction",
                json!({"evseId":1,"remoteStartId":5,"idToken":{"idToken":"TEST","type":"Local"}}),
            )
        } else {
            ("RemoteStartTransaction", json!({"idTag":"TEST"}))
        };
        assert_eq!(r.ask("early", action, p.clone())["status"], "Rejected");
        r.until(|o| o.awaiting_admission);
        assert_eq!(r.count("Authorize"), 0);
        r.send("remote", action, p);
        let sent = r.station.take_outbound();
        let [
            Frame::Result { payload, .. },
            Frame::Call {
                id,
                action,
                payload: body,
            },
        ] = sent.as_slice()
        else {
            panic!("{sent:?}")
        };
        assert_eq!(payload["status"], "Accepted");
        record(version, action, body, false);
        for _ in 0..HZ {
            r.network.step();
        }
        r.sync();
        assert!(r.outlet().awaiting_admission && r.outlet().wh == 0.);
        r.restore();
        assert!(r.station.take_outbound().is_empty());
        assert_eq!(r.station.in_flight().unwrap().id(), id);
        assert!(r.station.receive("[3,\"unsolicited\",{}]").is_err());
        let response = if r.modern() {
            assert_eq!(body["transactionInfo"]["remoteStartId"], 5);
            json!({})
        } else {
            assert!(r.station.receive(&json!([3, id, {}]).to_string()).is_err());
            json!({"idTagInfo":{"status":"Accepted"},"transactionId":73})
        };
        r.station
            .receive(&json!([3, id, response]).to_string())
            .unwrap();
        r.flush();
        r.until(|o| o.wh > 0.);
        assert_eq!(r.outlet().attempt, 1);
    }
}

fn documented_actions(v: Version) -> BTreeMap<&'static str, &'static str> {
    let mut rows = BTreeMap::new();
    let version = if v == Version::V16 { "1.6J" } else { "2.0.1" };
    for line in include_str!("../../../spec/PROTOCOL_SUPPORT.md").lines() {
        let fields: Vec<_> = line.split('|').map(str::trim).collect();
        if fields
            .get(1)
            .is_some_and(|&value| value == version || value == "Both")
        {
            assert_eq!(fields.len(), 9, "{line}");
            let action = fields[2];
            let caller = v
                .direction(action)
                .unwrap_or_else(|| panic!("unknown {v:?} {action}"));
            assert_eq!(fields[3], format!("{caller:?}"), "{line}");
            assert!(matches!(fields[4], "Simulated" | "Host"), "{line}");
            assert!(fields[5..8].iter().all(|cell| !cell.is_empty()), "{line}");
            assert!(rows.insert(action, fields[4]).is_none(), "duplicate {line}");
        }
    }
    assert_eq!(
        rows.keys().copied().collect::<BTreeSet<_>>(),
        v.actions().iter().copied().collect(),
        "{version} support matrix"
    );
    rows
}

#[test]
fn public_action_names_round_trip_and_enforce_the_sender() {
    use kwt_ocpp::{v16, v201};
    for version in Version::ALL {
        assert_eq!(
            Version::from_subprotocol(version.subprotocol()),
            Some(version)
        );
        for &name in version.actions() {
            let encoded = match version {
                Version::V16 => json!(name.parse::<v16::Action>().unwrap()),
                Version::V201 => json!(name.parse::<v201::Action>().unwrap()),
            };
            assert_eq!(encoded, name);
        }
        assert!(!version.host_can_send("BootNotification"));
        assert!(!version.host_can_send("Authorize"));
        assert!(!version.host_can_send("Reset"));
        assert!(!version.host_can_send("Unknown"));
        assert!(version.host_can_send("DataTransfer"));
        assert!(version.host_can_send("FirmwareStatusNotification"));
    }
    assert!(Version::from_subprotocol("ocpp2").is_none());
    assert!("TransactionEvent".parse::<v16::Action>().is_err());
    assert!("StartTransaction".parse::<v201::Action>().is_err());
    assert_eq!(v201::Action::TransactionEvent.as_str(), "TransactionEvent");
    assert!(!v16::Action::StartTransaction.host_can_send());
}

#[test]
fn complete_crate_catalogues_and_defensive_envelopes() {
    for (version, len) in [(Version::V16, 28), (Version::V201, 64)] {
        assert_eq!(version.actions().iter().collect::<BTreeSet<_>>().len(), len);
        assert_eq!(documented_actions(version).len(), len);
        let mut r = Rig::new(version);
        r.flush();
        for (action, payload, expected) in [
            ("Unknown", json!({}), "NotImplemented"),
            ("Heartbeat", json!({}), "NotSupported"),
            (
                "Reset",
                json!({}),
                if r.modern() {
                    "FormatViolation"
                } else {
                    "FormationViolation"
                },
            ),
        ] {
            r.station
                .receive(&json!([2, action, action, payload]).to_string())
                .unwrap();
            assert!(
                matches!(&r.station.take_outbound()[..],[Frame::Error{code,..}] if code==expected)
            );
        }
        assert!(r.station.receive("[3,\"id\",{}]").is_err());
        assert!(r.station.receive("[2,null]").is_err());
        assert!(r.station.take_commands().is_empty());
    }
}

#[test]
fn registration_interval_correlation_and_online_state_survive_restore() {
    for v in BOTH {
        let mut r = Rig::new(v);
        let boot = r.station.take_outbound().pop().unwrap();
        r.station
            .receive(
                &json!([3,boot.id(),{"currentTime":NOW,"interval":1,"status":"Pending"}])
                    .to_string(),
            )
            .unwrap();
        assert_eq!(r.station.registration(), Registration::Pending);
        r.restore();
        r.station.disconnected();
        for _ in 0..HZ {
            r.step();
        }
        assert!(r.messages.is_empty());
        r.station.connected();
        r.flush();
        assert_eq!(r.count("BootNotification"), 1);
        assert_eq!(r.station.registration(), Registration::Accepted);
        r.station.disconnected();
        r.station.connected();
        r.flush();
        assert_eq!(r.count("BootNotification"), 1);
        for _ in 0..5 * HZ {
            r.step();
        }
        assert!(r.count("Heartbeat") >= 1);
        r.network.step();
        assert!(r.station.checkpoint(&r.network).is_err());
    }
}

#[test]
fn management_uses_real_operations_and_one_response_per_request() {
    for v in BOTH {
        let mut r = Rig::build(v, 0);
        r.flush();
        let modern = r.modern();
        let reset = if modern {
            json!({"type":"OnIdle"})
        } else {
            json!({"type":"Soft"})
        };
        assert_eq!(r.ask("reset", "Reset", reset)["status"], "Accepted");
        let availability = |enabled: bool| {
            let mode = if enabled { "Operative" } else { "Inoperative" };
            if modern {
                json!({"evse":{"id":1},"operationalStatus":mode})
            } else {
                json!({"connectorId":0,"type":mode})
            }
        };
        r.send("off", "ChangeAvailability", availability(false));
        r.send("off", "ChangeAvailability", availability(false));
        let cmds = r.station.take_commands();
        assert_eq!(cmds.len(), 1);
        r.restore();
        assert!(r.station.take_commands().is_empty());
        let result = r.network.execute(&cmds[0].command);
        r.station
            .command_result(cmds[0].id, result.clone())
            .unwrap();
        assert!(r.station.command_result(cmds[0].id, result).is_err());
        r.flush();
        assert_eq!(r.replies["off"]["status"], "Accepted");
        assert!(r.outlet().withdrawing);
        assert_eq!(
            r.ask("on", "ChangeAvailability", availability(true))["status"],
            "Accepted"
        );
        assert!(!r.outlet().withdrawing);
        let unlock = if modern {
            json!({"evseId":1,"connectorId":1})
        } else {
            json!({"connectorId":1})
        };
        assert_eq!(
            r.ask("release", "UnlockConnector", unlock)["status"],
            "Unlocked"
        );
        r.station.bind_token("TAG", "expected").unwrap();
        let reserve = if modern {
            json!({"evseId":1,"id":77,"expiryDateTime":"2026-01-01T00:01:00Z","idToken":{"idToken":"TAG","type":"Local"}})
        } else {
            json!({"connectorId":1,"reservationId":77,"expiryDate":"2026-01-01T00:01:00Z","idTag":"TAG"})
        };
        assert_eq!(
            r.ask("reserve", "ReserveNow", reserve)["status"],
            "Accepted"
        );
        assert_eq!(r.outlet().reservation.as_ref().unwrap().visit, "expected");
        r.restore();
        assert_eq!(
            r.ask("cancel", "CancelReservation", json!({"reservationId":77}))["status"],
            "Accepted"
        );
        assert!(r.outlet().reservation.is_none());
    }
}

#[test]
fn shared_authorization_list_configuration_reports_and_triggers() {
    for v in BOTH {
        let mut r = Rig::new(v);
        r.flush();
        let (list, name) = if r.modern() {
            (
                json!({"versionNumber":3,"updateType":"Full","localAuthorizationList":[{"idToken":{"type":"Local","idToken":"tag"},"idTokenInfo":{"status":"Accepted"}}]}),
                "versionNumber",
            )
        } else {
            (
                json!({"listVersion":3,"updateType":"Full","localAuthorizationList":[{"idTag":"tag","idTagInfo":{"status":"Accepted"}}]}),
                "listVersion",
            )
        };
        assert_eq!(
            r.ask("list", "SendLocalList", list.clone())["status"],
            "Accepted"
        );
        let mut stale = list;
        stale["updateType"] = json!("Differential");
        assert_eq!(
            r.ask("stale", "SendLocalList", stale)["status"],
            "VersionMismatch"
        );
        assert_eq!(
            r.ask("cache", "ClearCache", json!({}))["status"],
            "Accepted"
        );
        r.restore();
        assert_eq!(r.ask("version", "GetLocalListVersion", json!({}))[name], 3);
        if r.modern() {
            let variable = json!({"component":{"name":"OCPPCommCtrlr"},"variable":{"name":"HeartbeatInterval"}});
            let mut setting = variable.clone();
            setting["attributeValue"] = json!("77");
            let set = r.ask("set", "SetVariables", json!({"setVariableData":[setting]}));
            assert_eq!(set["setVariableResult"][0]["attributeStatus"], "Accepted");
            let get = r.ask("get", "GetVariables", json!({"getVariableData":[variable]}));
            assert_eq!(get["getVariableResult"][0]["attributeValue"], "77");
            assert_eq!(
                r.ask(
                    "report",
                    "GetBaseReport",
                    json!({"requestId":6,"reportBase":"FullInventory"})
                )["status"],
                "Accepted"
            );
            assert_eq!(
                r.ask(
                    "filtered",
                    "GetReport",
                    json!({"requestId":9,"componentVariable":[variable]})
                )["status"],
                "Accepted"
            );
            assert_eq!(r.count("NotifyReport"), 2);
        } else {
            assert_eq!(
                r.ask(
                    "set",
                    "ChangeConfiguration",
                    json!({"key":"HeartbeatInterval","value":"77"})
                )["status"],
                "Accepted"
            );
            let get = r.ask(
                "get",
                "GetConfiguration",
                json!({"key":["HeartbeatInterval","Unknown"]}),
            );
            assert_eq!(get["configurationKey"][0]["value"], "77");
            assert_eq!(get["unknownKey"], json!(["Unknown"]));
        }
        for msg in [
            "StatusNotification",
            "Heartbeat",
            "MeterValues",
            "BootNotification",
            "FirmwareStatusNotification",
            if r.modern() {
                "LogStatusNotification"
            } else {
                "DiagnosticsStatusNotification"
            },
        ] {
            let before = r.count(msg);
            assert_eq!(
                r.ask(msg, "TriggerMessage", json!({"requestedMessage":msg}))["status"],
                "Accepted"
            );
            assert!(r.count(msg) > before);
        }
    }
}

#[test]
fn device_operations_are_owned_by_the_host() {
    for v in BOTH {
        let mut r = Rig::new(v);
        r.flush();
        let mut requests = vec![(
            "DataTransfer",
            json!({"vendorId":"KWT"}),
            json!({"status":"UnknownVendorId"}),
        )];
        if !r.modern() {
            requests.push((
                "GetDiagnostics",
                json!({"location":"https://example.invalid/diagnostics"}),
                json!({"fileName":"trial.txt"}),
            ));
            requests.push((
                "UpdateFirmware",
                json!({"location":"https://example.invalid/fw","retrieveDate":NOW}),
                json!({}),
            ));
        } else {
            requests.push((
                "InstallCertificate",
                json!({"certificateType":"CSMSRootCertificate","certificate":"example"}),
                json!({"status":"Rejected"}),
            ));
        }
        for (action, payload, reply) in requests {
            r.send(action, action, payload.clone());
            assert!(r.station.take_outbound().is_empty());
            assert!(r.station.checkpoint(&r.network).is_err());
            let request = r.station.take_host_requests();
            assert_eq!(
                request,
                vec![Frame::Call {
                    id: action.into(),
                    action: action.into(),
                    payload
                }]
            );
            r.restore();
            assert_eq!(r.station.pending_host_requests()[action], action);
            r.station.host_reply(action, reply.clone()).unwrap();
            r.flush();
            assert_eq!(r.replies[action], reply);
        }
        let id = r
            .station
            .send("DataTransfer", json!({"vendorId":"KWT"}))
            .unwrap();
        r.flush();
        assert_eq!(r.station.take_host_results()[0].id(), id);
    }
}

// Route one independent request per action. A host-delegated call must
// never acquire an implicit success or silently change the simulation.
fn check_routing(v: Version, action: &str, payload: Value) {
    let delegated = documented_actions(v)[action] == "Host";
    let mut r = Rig::build(v, 0);
    r.flush();
    let direction = v.direction(action).unwrap();
    if direction != Direction::Station {
        r.send("probe", action, payload.clone());
        let pending = r.station.take_host_requests();
        assert_eq!(!pending.is_empty(), delegated, "{v:?} {action}");
        if delegated {
            assert_eq!(pending.len(), 1);
            assert!(r.station.take_commands().is_empty());
            r.station.host_unavailable("probe").unwrap();
            assert!(
                matches!(&r.station.take_outbound()[..], [Frame::Error {code, ..}] if code == "NotSupported")
            );
        }
    }
    if direction != Direction::Central && delegated {
        r.station
            .send(action, payload)
            .unwrap_or_else(|e| panic!("{v:?} {action}: {e}"));
    }
}

#[test]
fn independent_schema_fixtures_when_provided() {
    let Some(file) = std::env::var_os("KWT_OCPP_FIXTURES") else {
        return;
    };
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();
    for line in std::fs::read_to_string(file).unwrap().lines() {
        let (v, action, response, payload): (Version, String, bool, Value) =
            serde_json::from_str(line).unwrap();
        if let Err(e) = v.validate(&action, &payload, response) {
            errors.push(format!("{v:?} {action} response={response} {e}"));
        } else {
            record(v, &action, &payload, response);
            if seen.insert((v.subprotocol(), action.clone(), response)) && !response {
                check_routing(v, &action, payload);
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    for v in BOTH {
        for &action in v.actions() {
            for response in [false, true] {
                assert!(
                    seen.contains(&(v.subprotocol(), action.to_owned(), response)),
                    "missing {v:?} {action} response={response}"
                );
            }
        }
    }
}

#[test]
fn invalid_equipment_selectors_never_become_unscoped_profiles() {
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        rig.flush();
        let mut set = rig.profile();
        set[if rig.modern() {
            "evseId"
        } else {
            "connectorId"
        }] = json!(-1);
        rig.station
            .receive(&json!([2, "bad", "SetChargingProfile", set]).to_string())
            .unwrap();
        let output = rig.station.take_outbound();
        assert_eq!(output.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&output[0].encode()).unwrap()[0],
            4
        );
        assert!(rig.station.take_commands().is_empty());
        assert!(rig.outlet().limit.is_none());
    }
}
