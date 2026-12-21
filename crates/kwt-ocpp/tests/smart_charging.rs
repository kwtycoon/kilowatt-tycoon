//! What the CSMS asks for and what it is told must match the delivered power.
use kwt_ocpp::{CommandSource, Frame, Station, Version};
use kwt_server::{Config, HZ, Layout, Network, Operation, Outlet};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const NOW: &str = "2026-01-01T00:00:00Z";
const BOTH: [Version; 2] = Version::ALL;

struct Rig {
    network: Network,
    station: Station,
    version: Version,
    calls: Vec<(String, Value)>,
    replies: BTreeMap<String, Value>,
    serial: usize,
}

impl Rig {
    fn new(version: Version, layout: Layout) -> Self {
        let mut network = Network::new(vec![Config {
            arrivals_until: 1,
            supervised: true,
            ..Config::accelerated(1, layout)
        }])
        .unwrap();
        network.step();
        let charger = network.equipment().next().unwrap().id;
        let station = Station::new(&network, charger, version, NOW.parse().unwrap()).unwrap();
        let mut rig = Self {
            network,
            station,
            version,
            calls: vec![],
            replies: BTreeMap::new(),
            serial: 0,
        };
        rig.station.connected();
        rig.flush();
        rig
    }
    fn modern(&self) -> bool {
        self.version == Version::V201
    }
    fn outlet(&self) -> &Outlet {
        self.network.outlet(self.station.charger()).unwrap()
    }
    fn sync(&mut self) {
        self.station
            .dispatch(|command| self.network.execute(command))
            .unwrap();
        self.station.sync(&self.network).unwrap();
    }
    fn flush(&mut self) {
        loop {
            self.sync();
            let frames = self.station.take_outbound();
            if frames.is_empty() {
                return self.sync();
            }
            for frame in frames {
                match frame {
                    Frame::Call {
                        id,
                        action,
                        payload,
                    } => {
                        self.version.validate(&action, &payload, false).unwrap();
                        let reply = match action.as_str() {
                            "BootNotification" => {
                                json!({"status":"Accepted","interval":3600,"currentTime":NOW})
                            }
                            "Heartbeat" => json!({"currentTime":NOW}),
                            "Authorize" if self.modern() => {
                                json!({"idTokenInfo":{"status":"Accepted"}})
                            }
                            "Authorize" => json!({"idTagInfo":{"status":"Accepted"}}),
                            "StartTransaction" => {
                                json!({"transactionId":73,"idTagInfo":{"status":"Accepted"}})
                            }
                            _ => json!({}),
                        };
                        self.calls.push((action, payload));
                        self.station
                            .receive(&json!([3, id, reply]).to_string())
                            .unwrap();
                    }
                    Frame::Result { id, payload } => {
                        self.replies.insert(id, payload);
                    }
                    e => panic!("{e:?}"),
                }
            }
        }
    }
    fn ask(&mut self, action: &str, payload: Value) -> Value {
        self.version.validate(action, &payload, false).unwrap();
        self.serial += 1;
        let id = format!("ask-{}", self.serial);
        self.station
            .receive(&json!([2, id, action, payload]).to_string())
            .unwrap();
        self.flush();
        self.replies.remove(&id).unwrap()
    }
    fn charge(&mut self) {
        for _ in 0..100 * HZ {
            if self.outlet().kw > 0. {
                return;
            }
            self.network.step();
            self.flush();
        }
        panic!("no session {:?}", self.outlet());
    }
    /// Let the simulation run while the host does not poll the adapter.
    fn skip(&mut self, seconds: u64) {
        for _ in 0..seconds * HZ {
            self.network.step();
        }
    }
    fn limit(&mut self, kw: Option<f32>, until: Option<u64>) {
        let charger = self.station.charger();
        self.network
            .apply(&kwt_server::Command::Operate {
                network_id: self.network.id().clone(),
                operation: Operation::Limit { charger, kw, until },
            })
            .unwrap();
        self.flush();
    }
    fn set(&mut self, profile: Profile) -> Value {
        let modern = self.modern();
        let mut period = json!({"startPeriod":0,"limit":profile.limit});
        if let Some(n) = profile.phases {
            period["numberPhases"] = json!(n);
        }
        let mut schedule =
            json!({"chargingRateUnit":profile.unit,"chargingSchedulePeriod":[period]});
        let mut body = json!({"stackLevel":1,"chargingProfilePurpose":profile.purpose,
            "chargingProfileKind":"Relative"});
        if let Some(tx) = profile.transaction {
            body["transactionId"] = tx;
        }
        if modern {
            schedule["id"] = json!(1);
            body["id"] = json!(3);
            body["chargingSchedule"] = json!([schedule]);
            self.ask(
                "SetChargingProfile",
                json!({"evseId":1,"chargingProfile":body}),
            )
        } else {
            body["chargingProfileId"] = json!(3);
            body["chargingSchedule"] = schedule;
            let connector = self
                .outlet()
                .contact
                .as_ref()
                .map_or(1, |c| i32::from(c.attempt.connector.number));
            self.ask(
                "SetChargingProfile",
                json!({"connectorId":connector,"csChargingProfiles":body}),
            )
        }
    }
    /// Start second and watts (or amps) of each period in the projection.
    fn composite(&mut self, duration: u64, unit: &str) -> Vec<(u64, f64)> {
        let scope = if self.modern() {
            "evseId"
        } else {
            "connectorId"
        };
        let mut query = json!({"duration":duration,"chargingRateUnit":unit});
        query[scope] = json!(1);
        let reply = self.ask("GetCompositeSchedule", query);
        assert_eq!(reply["status"], "Accepted");
        let schedule = &reply[if self.modern() {
            "schedule"
        } else {
            "chargingSchedule"
        }];
        schedule["chargingSchedulePeriod"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["startPeriod"].as_u64().unwrap(),
                    p["limit"].as_f64().unwrap(),
                )
            })
            .collect()
    }
    fn sent(&self, action: &str) -> Vec<&Value> {
        self.calls
            .iter()
            .filter(|(a, _)| a == action)
            .map(|(_, p)| p)
            .collect()
    }
    /// Time in seconds and watts of every periodic reading.
    fn samples(&self) -> Vec<(i64, f64)> {
        let origin = chrono::DateTime::parse_from_rfc3339(NOW).unwrap();
        self.calls
            .iter()
            .filter_map(|(_, p)| p["meterValue"].as_array())
            .flatten()
            .filter(|m| m["sampledValue"][0]["context"] == "Sample.Periodic")
            .map(|m| {
                let at = m["timestamp"].as_str().unwrap();
                let at = chrono::DateTime::parse_from_rfc3339(at).unwrap();
                let power = &m["sampledValue"][1];
                assert_eq!(power["measurand"], "Power.Active.Import");
                let watts = &power["value"];
                let watts = watts
                    .as_f64()
                    .unwrap_or_else(|| watts.as_str().unwrap().parse().unwrap());
                ((at - origin).num_seconds(), watts)
            })
            .collect()
    }
    /// Value and unit of each measurand in the last periodic reading.
    fn last_reading(&self) -> BTreeMap<String, (f64, String)> {
        let reading = self
            .calls
            .iter()
            .filter_map(|(_, p)| p["meterValue"].as_array())
            .flatten()
            .rfind(|m| m["sampledValue"][0]["context"] == "Sample.Periodic")
            .unwrap();
        reading["sampledValue"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                let value = &v["value"];
                let value = value
                    .as_f64()
                    .unwrap_or_else(|| value.as_str().unwrap().parse().unwrap());
                let unit = v["unit"].as_str().or(v["unitOfMeasure"]["unit"].as_str());
                let name = v["measurand"].as_str().unwrap().to_string();
                (name, (value, unit.unwrap().to_string()))
            })
            .collect()
    }
    fn reading(&mut self) -> BTreeMap<String, (f64, String)> {
        self.calls.clear();
        self.skip(3);
        self.flush();
        self.last_reading()
    }
}

struct Profile {
    purpose: &'static str,
    unit: &'static str,
    limit: f32,
    phases: Option<u32>,
    transaction: Option<Value>,
}

fn default(unit: &'static str, limit: f32, phases: Option<u32>) -> Profile {
    Profile {
        purpose: "TxDefaultProfile",
        unit,
        limit,
        phases,
        transaction: None,
    }
}

#[test]
fn a_current_limit_does_not_grow_with_the_phase_count() {
    for version in BOTH {
        for (layout, amps, kw) in [
            (Layout::FirstStreet, 16., 3.84),
            (Layout::Express, 40., 20.),
        ] {
            for phases in [None, Some(1), Some(3)] {
                let mut r = Rig::new(version, layout);
                assert_eq!(r.set(default("A", amps, phases))["status"], "Accepted");
                r.charge();
                let case = format!("{version:?} {layout:?} {phases:?}");
                let applied = r.outlet().constraints["ocpp"].kw;
                assert!((applied - kw).abs() < 1e-3, "{case}: {applied} kW");
                assert!(r.outlet().kw <= kw + 1e-3, "{case}");
                // The projection reads back in the unit that was set.
                assert_eq!(r.composite(1, "A"), [(0, f64::from(amps))], "{case}");
            }
        }
    }
}

#[test]
fn meter_readings_continue_on_schedule_without_power() {
    for version in BOTH {
        let mut r = Rig::new(version, Layout::Express);
        r.charge();
        assert_eq!(r.set(default("W", 0., None))["status"], "Accepted");
        r.skip(1);
        r.flush();
        assert!(r.outlet().charging && r.outlet().kw == 0.);
        r.calls.clear();
        // A slow host gets each reading at its own simulation time.
        r.skip(40);
        r.flush();
        let readings = r.samples();
        assert!(readings.len() >= 3, "{version:?} {readings:?}");
        assert!(readings.iter().all(|(_, watts)| *watts == 0.));
        let gaps: Vec<_> = readings.windows(2).map(|w| w[1].0 - w[0].0).collect();
        assert!(gaps.iter().all(|g| *g == gaps[0] && *g > 0), "{gaps:?}");
        // Polling again at the same moment repeats nothing.
        r.flush();
        assert_eq!(r.samples().len(), readings.len());
        // Nothing is metered once the driver has gone.
        assert_eq!(r.set(default("W", 50_000., None))["status"], "Accepted");
        for _ in 0..200 * HZ {
            r.network.step();
            r.flush();
            if r.outlet().contact.is_none() {
                break;
            }
        }
        assert!(r.outlet().contact.is_none());
        assert!(r.samples().last().unwrap().1 > 0.);
        r.calls.clear();
        r.skip(60);
        r.flush();
        assert!(r.samples().is_empty());
    }
}

#[test]
fn the_csms_sees_limits_set_by_others() {
    for version in BOTH {
        let mut r = Rig::new(version, Layout::Express);
        let rating = f64::from(r.outlet().rating) * 1000.;
        assert_eq!(r.composite(60, "W"), [(0, rating)]);

        // The operator's ceiling applies below the CSMS limit, until it ends.
        let until = r.network.tick + 20 * HZ;
        r.limit(Some(40.), Some(until));
        assert_eq!(r.composite(60, "W"), [(0, 40_000.), (20, rating)]);
        assert_eq!(
            r.ask(
                "SetChargingProfile",
                if r.modern() {
                    json!({"evseId":0,"chargingProfile":{"id":9,"stackLevel":0,
                        "chargingProfilePurpose":"ChargingStationMaxProfile","chargingProfileKind":"Absolute",
                        "chargingSchedule":[{"id":1,"chargingRateUnit":"W","chargingSchedulePeriod":[{"startPeriod":0,"limit":45000}]}]}})
                } else {
                    json!({"connectorId":0,"csChargingProfiles":{"chargingProfileId":9,"stackLevel":0,
                        "chargingProfilePurpose":"ChargePointMaxProfile","chargingProfileKind":"Absolute",
                        "chargingSchedule":{"chargingRateUnit":"W","chargingSchedulePeriod":[{"startPeriod":0,"limit":45000}]}}})
                }
            )["status"],
            "Accepted"
        );
        assert_eq!(r.composite(60, "W"), [(0, 40_000.), (20, 45_000.)]);
        let restored =
            Station::restore(&r.network, &r.station.checkpoint(&r.network).unwrap()).unwrap();
        r.station = restored;
        assert_eq!(r.composite(60, "W"), [(0, 40_000.), (20, 45_000.)]);

        let notices = |r: &Rig| {
            (
                r.sent("NotifyChargingLimit").len(),
                r.sent("ClearedChargingLimit").len(),
            )
        };
        if !r.modern() {
            // 1.6 has no message for this, so only the projection changes.
            assert_eq!(notices(&r), (0, 0));
            continue;
        }
        // Reported once, not again for the CSMS's own limit or after a restore.
        assert_eq!(notices(&r), (1, 0));
        let notice = r.sent("NotifyChargingLimit")[0];
        assert_eq!(notice["evseId"], 1);
        assert_eq!(notice["chargingLimit"]["chargingLimitSource"], "Other");
        let period = &notice["chargingSchedule"][0]["chargingSchedulePeriod"][0];
        assert_eq!(period["limit"].as_f64(), Some(40_000.));
        r.skip(21);
        r.flush();
        assert_eq!(notices(&r), (1, 1), "expiry clears the limit");

        // Changes during an outage arrive as one current value.
        r.station.disconnected();
        for kw in [30., 20., 10.] {
            r.limit(Some(kw), None);
            r.network.step();
        }
        assert_eq!(notices(&r), (1, 1));
        r.station.connected();
        r.flush();
        assert_eq!(notices(&r), (2, 1));
        let last = r.sent("NotifyChargingLimit")[1];
        let period = &last["chargingSchedule"][0]["chargingSchedulePeriod"][0];
        assert_eq!(period["limit"].as_f64(), Some(10_000.));
    }
}

#[test]
fn a_session_limit_may_omit_the_transaction_only_in_1_6() {
    for version in BOTH {
        let mut r = Rig::new(version, Layout::Express);
        let session = |limit, transaction| Profile {
            purpose: "TxProfile",
            unit: "W",
            limit,
            phases: None,
            transaction,
        };
        assert_eq!(
            r.set(session(15_000., None))["status"],
            "Rejected",
            "no session yet"
        );
        r.charge();
        let wrong = if r.modern() {
            json!("other")
        } else {
            json!(74)
        };
        assert_eq!(r.set(session(15_000., Some(wrong)))["status"], "Rejected");
        let reply = r.set(session(15_000., None));
        if r.modern() {
            assert_eq!(reply["status"], "Rejected");
            assert!(!r.outlet().constraints.contains_key("ocpp"));
            continue;
        }
        assert_eq!(reply["status"], "Accepted");
        assert_eq!(r.outlet().constraints["ocpp"].kw, 15.);
        // It belongs to this session and ends with it.
        assert_eq!(
            r.ask("RemoteStopTransaction", json!({"transactionId":73}))["status"],
            "Accepted"
        );
        for _ in 0..60 * HZ {
            r.network.step();
            r.flush();
        }
        assert!(!r.outlet().constraints.contains_key("ocpp"));
    }
}

#[test]
fn the_operators_pause_reaches_the_csms() {
    for version in BOTH {
        let mut r = Rig::new(version, Layout::Express);
        r.charge();
        let contact = r.outlet().contact.clone().unwrap();
        let session = contact.session.unwrap();
        let rated = r.composite(60, "W");
        for suspended in [true, false] {
            let network_id = r.network.id().clone();
            let operation = Operation::SetSuspended { session, suspended };
            let command = kwt_server::Command::Operate {
                network_id,
                operation,
            };
            r.network.apply(&command).unwrap();
            r.network.step();
            r.flush();
            let expected = if suspended {
                vec![(0, 0.)]
            } else {
                rated.clone()
            };
            assert_eq!(r.composite(60, "W"), expected);
        }
        let notices = (
            r.sent("NotifyChargingLimit").len(),
            r.sent("ClearedChargingLimit").len(),
        );
        assert_eq!(notices, if r.modern() { (1, 1) } else { (0, 0) });
    }
}

/// A host without a `Network` passes the same events, tick and outlet.
#[test]
fn plain_data_gives_the_same_frames_as_a_network() {
    for version in BOTH {
        let mut network = Network::new(vec![Config {
            arrivals_until: 1,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        network.step();
        let charger = network.equipment().next().unwrap().id;
        let epoch = NOW.parse().unwrap();
        let mut whole = Station::new(&network, charger, version, epoch).unwrap();
        let clock = kwt_server::adapter::Timeline::new(&network, epoch).unwrap();
        let mut plain = Station::attach(network.outlet(charger).unwrap(), clock, version).unwrap();
        let mut cursor = plain.cursor();
        whole.connected();
        plain.connected();
        let mut stops = 0;
        for _ in 0..90 * HZ {
            network.step();
            whole.sync(&network).unwrap();
            let batch = network.events_since(cursor).unwrap();
            cursor = batch.through;
            plain.limited(network.outlet(charger).unwrap());
            plain.observe(&batch, network.tick).unwrap();
            loop {
                let frames = whole.take_outbound();
                assert_eq!(frames, plain.take_outbound());
                if frames.is_empty() {
                    break;
                }
                for frame in frames {
                    let Frame::Call {
                        action, payload, ..
                    } = &frame
                    else {
                        continue;
                    };
                    stops +=
                        usize::from(action == "StopTransaction" || payload["eventType"] == "Ended");
                    let body = match action.as_str() {
                        "BootNotification" => {
                            json!({"status":"Accepted","currentTime":NOW,"interval":60})
                        }
                        "Authorize" | "StartTransaction" => {
                            json!({"transactionId":7,"idTagInfo":{"status":"Accepted"},
                                "idTokenInfo":{"status":"Accepted"}})
                        }
                        "Heartbeat" => json!({"currentTime":NOW}),
                        _ => json!({}),
                    };
                    let reply = json!([3, frame.id(), body]).to_string();
                    for station in [&mut whole, &mut plain] {
                        station.receive(&reply).ok();
                    }
                }
            }
            if stops > 0 {
                break;
            }
        }
        assert_eq!(stops, 1, "{version:?}");
    }
}

#[test]
fn readings_show_what_the_charger_drew_and_offered() {
    use kwt_ocpp::measurand::*;
    for version in BOTH {
        for (layout, unit, limit) in [
            (Layout::FirstStreet, "A", 16.),
            (Layout::Express, "W", 20_000.),
        ] {
            let case = format!("{version:?} {layout:?}");
            let ac = unit == "A";
            let (offer, other) = if ac {
                (CURRENT_OFFERED, POWER_OFFERED)
            } else {
                (POWER_OFFERED, CURRENT_OFFERED)
            };
            let mut r = Rig::new(version, layout);
            r.charge();
            let rating = f64::from(r.outlet().rating) * 1000.;
            let volts = if ac { 240. } else { 500. };
            for expected in [if ac { rating / volts } else { rating }, limit] {
                if expected == limit {
                    assert_eq!(
                        r.set(default(unit, limit as f32, None))["status"],
                        "Accepted"
                    );
                }
                let m = r.reading();
                assert_eq!(m[VOLTAGE], (volts, "V".into()), "{case}");
                let (amps, ref amp_unit) = m[CURRENT_IMPORT];
                assert_eq!(amp_unit, "A", "{case}");
                let watts = m[POWER_ACTIVE_IMPORT].0;
                assert!(
                    watts > 0. && (amps * volts - watts).abs() < 1.,
                    "{case} {m:?}"
                );
                let (offered, ref offer_unit) = m[offer];
                assert_eq!(offer_unit, unit, "{case}");
                assert!((offered - expected).abs() < 1e-2, "{case} {m:?}");
                assert!(!m.contains_key(other), "{case}");
                let drawn = if ac { amps } else { watts };
                assert!(drawn <= offered + 1e-2, "{case} {m:?}");
                // The offer reads the same as the projection in its unit.
                let projected = r.composite(1, unit)[0].1;
                assert!((projected - offered).abs() < 0.1, "{case} {projected}");
            }
        }
    }
}

#[test]
fn the_csms_picks_the_measurands() {
    for version in BOTH {
        let mut r = Rig::new(version, Layout::FirstStreet);
        let (component, variable) = ("SampledDataCtrlr", "TxUpdatedMeasurands");
        let set = |r: &mut Rig, value: &str| {
            if r.modern() {
                let item = json!({"component":{"name":component},"variable":{"name":variable},"attributeValue":value});
                r.ask("SetVariables", json!({"setVariableData":[item]}))["setVariableResult"][0]
                    ["attributeStatus"]
                    .clone()
            } else {
                r.ask(
                    "ChangeConfiguration",
                    json!({"key":"MeterValuesSampledData","value":value}),
                )["status"]
                    .clone()
            }
        };
        let get = |r: &mut Rig| {
            if r.modern() {
                let item = json!({"component":{"name":component},"variable":{"name":variable}});
                r.ask("GetVariables", json!({"getVariableData":[item]}))["getVariableResult"][0]
                    ["attributeValue"]
                    .clone()
            } else {
                r.ask(
                    "GetConfiguration",
                    json!({"key":["MeterValuesSampledData"]}),
                )["configurationKey"][0]["value"]
                    .clone()
            }
        };
        assert_eq!(get(&mut r), kwt_ocpp::measurand::ALL.join(","));
        assert_eq!(set(&mut r, "Voltage,Frequency"), "Rejected");
        assert_eq!(
            set(&mut r, "Current.Import, Energy.Active.Import.Register"),
            "Accepted"
        );
        assert_eq!(get(&mut r), "Current.Import,Energy.Active.Import.Register");
        r.charge();
        let m = r.reading();
        let names: Vec<_> = m.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            ["Current.Import", "Energy.Active.Import.Register"],
            "{version:?}"
        );
        // With nothing selected a trigger still gets the energy register.
        assert_eq!(set(&mut r, ""), "Accepted");
        r.calls.clear();
        let trigger = r.ask("TriggerMessage", json!({"requestedMessage":"MeterValues"}));
        assert_eq!(trigger["status"], "Accepted");
        let sent: Vec<_> = r
            .calls
            .iter()
            .filter(|(action, _)| action == "MeterValues")
            .map(|(_, p)| p["meterValue"][0]["sampledValue"].clone())
            .collect();
        assert_eq!(sent.len(), 1, "{version:?}");
        assert_eq!(
            sent[0][0]["measurand"], "Energy.Active.Import.Register",
            "{version:?}"
        );
        assert_eq!(sent[0].as_array().unwrap().len(), 1, "{version:?}");
    }
}
