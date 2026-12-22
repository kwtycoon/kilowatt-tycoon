//! Exercise both negotiated subprotocols against the same physical fixture.
//! Only the test harness plays the role of a CSMS.
use kwt_engine::{grid::AmenityType, headless::StationSite};
use kwt_ocpp::{
    Admission, CommandSource, Direction, Frame, OfflineReason, Registration, Station, Version,
};
use kwt_server::{Command, Config, HZ, Layout, Network, Operation, RESTART_TICKS, ResetMode};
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
        assert_eq!(self.exchange(|_, _| false), None);
    }
    /// Answer every call up to the first that matches. It stays unanswered.
    fn exchange(&mut self, matches: impl Fn(&str, &Value) -> bool) -> Option<Frame> {
        for _ in 0..256 {
            self.sync();
            let frames = self.station.take_outbound();
            if frames.is_empty() {
                self.sync();
                return None;
            }
            for frame in frames {
                assert_eq!(Frame::parse(&frame.encode()).unwrap(), frame);
                if let Frame::Call {
                    action, payload, ..
                } = &frame
                    && matches(action, payload)
                {
                    return Some(frame);
                }
                self.answer(frame);
            }
        }
        panic!("outbound queue failed to settle");
    }
    fn hold(&mut self, matches: fn(&str, &Value) -> bool) -> Frame {
        for _ in 0..100 * HZ {
            if let Some(frame) = self.exchange(matches) {
                return frame;
            }
            self.network.step();
        }
        panic!("no matching call");
    }
    fn answer(&mut self, frame: Frame) {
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
                    // 73 for the first one
                    "StartTransaction" => {
                        let id = 72 + self.count("StartTransaction");
                        json!({"transactionId":id,"idTagInfo":{"status":"Accepted"}})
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
    fn operate(&mut self, operation: Operation) {
        self.network
            .apply(&Command::Operate {
                network_id: self.network.id().clone(),
                operation,
            })
            .unwrap();
    }
    fn breaker(&mut self, open: bool) {
        self.operate(Operation::Breaker {
            charger: self.station.charger(),
            open,
        });
        self.flush();
    }

    /// A hundred busy lounges between the entrance and the chargers drown out
    /// the signal. Nothing tells the host's socket.
    fn radio(&mut self, clear: bool) {
        let site = self.network.sites.get_mut(&1).unwrap();
        let mut site = site.world_mut().resource_mut::<StationSite>();
        site.grid.amenities.clear();
        if !clear {
            let lounge = (0, 5, AmenityType::LoungeSnacks);
            site.grid.amenities.extend([lounge; 100]);
        }
        self.network.step();
        self.sync();
        assert_eq!(self.outlet().offline, !clear);
        assert_eq!(self.station.reachable(), clear);
    }
    fn signal(&mut self, clear: bool) {
        self.radio(clear);
        self.flush();
    }

    fn expected_meter(&self, wh: f64) -> f64 {
        if self.modern() {
            (wh * 1000.).round() / 1000.
        } else {
            wh.round()
        }
    }

    /// The code, text and end of every fault event so far.
    fn events(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        let events = self.messages.iter().filter(|(a, _)| a == "NotifyEvent");
        events.map(|(_, p)| {
            let data = &p["eventData"][0];
            let text = |key: &str| data[key].as_str().unwrap();
            let cleared = data["cleared"].as_bool().unwrap();
            (text("techCode"), text("techInfo"), cleared)
        })
    }
    /// The triggerReason and stoppedReason of the only OCPP 2.0.1 end.
    fn ended(&self) -> (&str, &str) {
        let reason = self.final_reading().0;
        let mut ends = self.messages.iter();
        let (_, end) = ends.find(|(_, p)| p["eventType"] == "Ended").unwrap();
        (end["triggerReason"].as_str().unwrap(), reason)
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
fn a_breaker_reboots_the_charger_and_a_lost_link_only_reconnects_it() {
    use kwt_ocpp::v16::Action::{BootNotification, MeterValues, StopTransaction};
    use kwt_ocpp::v201::Action::TransactionEvent;
    for version in BOTH {
        // The host closes and opens the socket the same way for both.
        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        let (wh, at) = (rig.outlet().wh, rig.messages.len());
        rig.breaker(true);
        assert_eq!(rig.station.offline_reason(), Some(OfflineReason::PowerOff));
        rig.station.disconnected();
        for _ in 0..6 * HZ {
            rig.step();
        }
        assert_eq!(rig.messages.len(), at);
        rig.breaker(false);
        assert_eq!(rig.station.offline_reason(), None);
        rig.station.connected();
        rig.flush();
        assert_eq!(rig.messages[at].0, BootNotification.as_str());
        if rig.modern() {
            assert_eq!(rig.messages[at].1["reason"], "PowerUp");
        }
        assert_eq!(rig.count(BootNotification.as_str()), 2);
        assert_eq!(rig.final_reading(), ("PowerLoss", rig.expected_meter(wh)));

        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        rig.signal(false);
        assert_eq!(rig.station.offline_reason(), Some(OfflineReason::LinkLost));
        assert!(rig.station.powered());
        rig.station.disconnected();
        let at = rig.messages.len();
        // The car keeps charging and finishes while nobody hears it.
        rig.until(|o| o.contact.is_none());
        let wh = rig.outlet().wh;
        assert_eq!(rig.messages.len(), at);
        rig.signal(true);
        let back = rig.network.tick;
        assert_eq!(rig.station.offline_reason(), None);
        rig.station.connected();
        rig.flush();
        assert_eq!(rig.count(BootNotification.as_str()), 1);
        assert_eq!(rig.station.registration(), Registration::Accepted);
        let (reason, meter) = rig.final_reading();
        assert_ne!(reason, "PowerLoss");
        assert_eq!(meter, rig.expected_meter(wh));
        // Readings and the stop stored during the outage, in order.
        let stored_actions = [
            MeterValues.as_str(),
            StopTransaction.as_str(),
            TransactionEvent.as_str(),
        ];
        let stored: Vec<_> = rig.messages[at..]
            .iter()
            .filter(|(a, _)| stored_actions.contains(&a.as_str()))
            .map(|(_, p)| event_tick(p))
            .collect();
        assert!(stored.len() >= 2 && stored.is_sorted() && stored.iter().all(|&t| t < back));
    }
}

/// The time a message says its event happened, as a simulation tick.
fn event_tick(payload: &Value) -> u64 {
    let at = payload.get("timestamp");
    let at = at.unwrap_or(&payload["meterValue"][0]["timestamp"]);
    let at: chrono::DateTime<chrono::Utc> = at.as_str().unwrap().parse().unwrap();
    let start: chrono::DateTime<chrono::Utc> = NOW.parse().unwrap();
    ((at - start).num_milliseconds() as f64 * HZ as f64 / 1000.).round() as u64
}

#[test]
fn an_offline_charger_drops_its_connection_and_reports_the_session_afterwards() {
    for version in BOTH {
        // The host can notice the dead socket or stay unaware of it.
        for closes in [true, false] {
            let mut rig = Rig::new(version);
            rig.until(|o| o.wh > 10.);
            assert!(rig.station.reachable());
            let wh = rig.outlet().wh;
            // Nobody needs this one any more when the link returns.
            let beat = json!({"requestedMessage":"Heartbeat"});
            rig.send("beat", "TriggerMessage", beat);
            rig.signal(false);
            if closes {
                rig.station.disconnected();
            }
            let (lost, at) = (rig.network.tick, rig.messages.len());
            assert!(rig.station.powered());
            assert_eq!(rig.station.registration(), Registration::Accepted);
            // A heartbeat falls due in this time, and again after the visit.
            for _ in 0..6 * HZ {
                rig.step();
            }
            assert!(rig.outlet().charging && rig.outlet().wh > wh);
            let reset = if rig.modern() { "Immediate" } else { "Hard" };
            assert!(
                rig.station
                    .receive(&json!([2, "off", "Reset", {"type":reset}]).to_string())
                    .is_err()
            );
            rig.restore();
            rig.until(|o| o.contact.is_none());
            assert_eq!(rig.outlet().receipts, 1);
            let wh = rig.outlet().wh;
            for _ in 0..6 * HZ {
                rig.step();
            }
            assert_eq!(rig.messages.len(), at);
            rig.restore();

            rig.signal(true);
            let back = rig.network.tick;
            if closes {
                assert_eq!(rig.messages.len(), at);
                rig.station.connected();
                rig.flush();
            }
            // Only transaction messages kept, in order, from when they
            // happened. The connector status is current.
            let late = &rig.messages[at..];
            let end = late
                .iter()
                .position(|(a, p)| a == "StopTransaction" || p["eventType"] == "Ended")
                .unwrap();
            assert!(end >= 6);
            let ticks: Vec<_> = late[..=end].iter().map(|(_, p)| event_tick(p)).collect();
            assert!(ticks.is_sorted() && ticks[0] >= lost && ticks[end] < back);
            for (action, p) in &late[..=end] {
                if version == Version::V201 {
                    assert_eq!(action, "TransactionEvent");
                    assert_eq!(p["offline"], true);
                } else {
                    assert_eq!(p["transactionId"], 73);
                }
            }
            let leads = rig.outlet().leads.len();
            let statuses = &late[end + 1..=end + leads];
            for (n, (action, p)) in statuses.iter().enumerate() {
                assert_eq!(
                    (action.as_str(), event_tick(p)),
                    ("StatusNotification", back)
                );
                let status = p.get("status").unwrap_or(&p["connectorStatus"]);
                assert_eq!(
                    (status, &p["connectorId"]),
                    (&json!("Available"), &json!(n + 1))
                );
            }
            let rest: Vec<_> = late[end + leads + 1..].iter().map(|(a, _)| a).collect();
            assert_eq!(rest, ["Heartbeat"]);
            assert_eq!(rig.final_reading().1, rig.expected_meter(wh));
            assert_eq!(rig.count("BootNotification"), 1);
            assert!(rig.station.in_flight().is_none());
            if version == Version::V201 {
                let events = rig.messages.iter().filter(|(a, _)| a == "TransactionEvent");
                for (n, (_, p)) in events.enumerate() {
                    assert_eq!(p["seqNo"], n);
                    assert_eq!(p.get("offline").is_some(), event_tick(p) > lost);
                }
            }
            rig.restore();
        }
    }
}

fn starts(action: &str, p: &Value) -> bool {
    action == "StartTransaction" || p["eventType"] == "Started"
}

#[test]
fn a_visit_finished_offline_is_reported_in_full_and_no_new_car_starts() {
    for version in BOTH {
        // The link can also drop while the start waits for its answer.
        for unanswered in [false, true] {
            let mut rig = Rig::build(version, 1800);
            rig.station.set_admission(Admission::External);
            rig.flush();
            let admit = |rig: &mut Rig| {
                if rig.outlet().awaiting_admission {
                    let contact = rig.outlet().contact.clone().unwrap();
                    rig.operate(Operation::Authorize {
                        attempt: contact.attempt,
                        visit: contact.visit,
                        allow: true,
                    });
                }
            };
            if unanswered {
                while rig.exchange(starts).is_none() {
                    admit(&mut rig);
                    rig.network.step();
                }
            } else {
                while !rig.outlet().charging {
                    admit(&mut rig);
                    rig.step();
                }
            }
            rig.signal(false);
            let at = rig.messages.len();
            // The car already charging finishes. Nobody else can start
            // while the charger can't reach its network.
            while rig.outlet().contact.is_some() {
                rig.step();
            }
            for _ in 0..30 * HZ {
                rig.step();
                assert!(rig.outlet().contact.is_none());
            }
            assert_eq!(rig.messages.len(), at);
            assert_eq!(rig.outlet().receipts, 1);
            rig.restore();
            rig.signal(true);
            let late: Vec<_> = rig.messages[at..]
                .iter()
                .filter(|(a, _)| a == "MeterValues" || a.contains("Transaction"))
                .collect();
            assert!(late.is_sorted_by_key(|(_, p)| event_tick(p)), "{late:?}");
            let mut names: Vec<_> = late
                .iter()
                .map(|(a, p)| p["eventType"].as_str().unwrap_or(a))
                .collect();
            let visit = if rig.modern() {
                ["Started", "Updated", "Ended"]
            } else {
                ["StartTransaction", "MeterValues", "StopTransaction"]
            };
            assert!(names.len() > 3, "{names:?}");
            names.dedup();
            if unanswered {
                assert_eq!(names, visit);
            } else {
                assert_eq!(names, visit[1..]);
            }
            for (sequence, (action, p)) in late.into_iter().enumerate() {
                if version == Version::V16 && !starts(action, p) {
                    assert_eq!(p["transactionId"], 73);
                }
                if version == Version::V201 {
                    assert_eq!(p["offline"], json!(true));
                    if unanswered {
                        assert_eq!(p["seqNo"], json!(sequence));
                    }
                }
            }
            rig.restore();
        }
    }
}

#[test]
fn after_a_power_cut_the_registration_goes_before_an_unanswered_start() {
    for version in BOTH {
        for (outage, reset) in [(false, false), (true, false), (false, true)] {
            let mut rig = Rig::new(version);
            let mut start = rig.hold(starts);
            let at = rig.messages.len();
            // The station has answered this question, but not sent it yet.
            rig.send("asked", "GetLocalListVersion", json!({}));
            let mut reason = "PowerLoss";
            if reset {
                let mode;
                (mode, reason) = if rig.modern() {
                    ("Immediate", "ImmediateReset")
                } else {
                    ("Hard", "HardReset")
                };
                rig.send("reset", "Reset", json!({"type":mode}));
                rig.sync();
                assert!(!rig.station.powered() && rig.station.reachable());
            }
            rig.breaker(true);
            assert!(!rig.station.reachable());
            assert_eq!(rig.station.in_flight(), None);
            rig.station.disconnected();
            rig.restore();
            if outage {
                rig.signal(false);
            }
            let charger = rig.station.charger();
            rig.operate(Operation::Breaker {
                charger,
                open: false,
            });
            rig.sync();
            rig.station.connected();
            if outage {
                rig.radio(true);
            }
            let again = rig.hold(starts);
            assert_eq!(rig.messages.len(), at + 1);
            assert_eq!(rig.messages[at].0, "BootNotification");
            assert!(rig.replies.is_empty());
            if let Frame::Call { payload, .. } = &mut start
                && version == Version::V201
            {
                payload["offline"] = json!(true);
            }
            assert_eq!(again, start);
            rig.answer(again);
            rig.flush();
            let rest: Vec<_> = rig.messages[at + 2..].iter().map(|(a, _)| a).collect();
            assert_eq!(rest.len(), 1 + rig.outlet().leads.len());
            assert!(rest[1..].iter().all(|a| *a == "StatusNotification"));
            assert_eq!(rig.final_reading().0, reason);
            assert_eq!(rig.station.registration(), Registration::Accepted);
            rig.restore();
        }
    }
}

#[test]
fn a_reset_finishes_what_it_can_and_closes_the_connection_before_the_restart() {
    let reading = |action: &str, p: &Value| {
        action == "MeterValues" || p["triggerReason"] == "MeterValuePeriodic"
    };
    for (version, mode) in [(Version::V16, "Soft"), (Version::V201, "Immediate")] {
        for answered in [true, false] {
            let mut rig = Rig::new(version);
            let mut open = rig.hold(reading);
            rig.send("reset", "Reset", json!({"type":mode}));
            // The host stores the result first and passes it on later.
            let request = rig.station.take_commands().pop().unwrap();
            let result = rig.network.execute(&request.command);
            for _ in 0..3 {
                rig.station.sync(&rig.network).unwrap();
                assert!(!rig.station.powered() && rig.station.reachable());
                assert_eq!(rig.station.take_outbound(), []);
                rig.restore();
                rig.network.step();
            }
            rig.station.command_result(request.id, result).unwrap();
            rig.flush();
            assert_eq!(rig.replies.remove("reset").unwrap()["status"], "Accepted");
            // One call at a time, so the stop waits for the reading.
            assert!(!rig.end() && rig.station.reachable());
            let at = rig.messages.len();
            if answered {
                rig.answer(open);
                rig.flush();
                assert!(rig.end() && !rig.station.reachable());
                assert_eq!(rig.messages.len(), at + 2);
                continue;
            }
            let mut reachable = true;
            while !rig.station.powered() {
                reachable = rig.station.reachable();
                if !reachable {
                    rig.station.disconnected();
                }
                rig.network.step();
                rig.sync();
            }
            assert!(!reachable && rig.station.reachable());
            assert_eq!(rig.station.in_flight(), None);
            rig.station.connected();
            let again = rig.hold(reading);
            assert_eq!(rig.messages.len(), at + 1);
            assert_eq!(rig.messages[at].0, "BootNotification");
            if let Frame::Call { payload, .. } = &mut open
                && version == Version::V201
            {
                payload["offline"] = json!(true);
            }
            assert_eq!(again, open);
            rig.answer(again);
            rig.flush();
            assert!(rig.end());
            assert_eq!(rig.station.registration(), Registration::Accepted);
        }
    }
}

#[test]
fn a_registration_answered_during_a_reset_does_not_count() {
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        rig.flush();
        let boot = json!({"requestedMessage":"BootNotification"});
        rig.send("boot", "TriggerMessage", boot);
        let open = rig.hold(|action, _| action == "BootNotification");
        let mode = if rig.modern() { "Immediate" } else { "Hard" };
        rig.send("reset", "Reset", json!({"type":mode}));
        rig.sync();
        let at = rig.messages.len();
        rig.answer(open);
        rig.flush();
        assert_eq!(rig.messages.len(), at + 1);
        assert_eq!(rig.station.registration(), Registration::Unregistered);
        assert!(!rig.station.reachable());
        for _ in 0..RESTART_TICKS {
            rig.step();
        }
        assert_eq!(rig.messages[at + 1].0, "BootNotification");
        assert_eq!(rig.station.registration(), Registration::Accepted);
    }
}

#[test]
fn a_refused_registration_never_blocks_the_queue() {
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        rig.flush();
        let transfer = json!({"vendorId":"KWT"});
        rig.station.send("DataTransfer", transfer).unwrap();
        let open = rig.hold(|action, _| action == "DataTransfer");
        for id in ["once", "twice"] {
            let boot = json!({"requestedMessage":"BootNotification"});
            rig.send(id, "TriggerMessage", boot);
        }
        rig.signal(false);
        rig.radio(true);
        let boot = rig.hold(|action, _| action == "BootNotification");
        let refused = json!({"status":"Rejected","interval":1,"currentTime":NOW});
        let refused = json!([3, boot.id(), refused]).to_string();
        rig.station.receive(&refused).unwrap();
        assert_eq!(rig.hold(|action, _| action == "DataTransfer"), open);
        assert_eq!(rig.station.registration(), Registration::Accepted);
    }
}

#[test]
fn a_new_connection_can_reuse_message_ids_only_with_1_6() {
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        rig.flush();
        for sent in [true, false] {
            rig.send("1", "GetLocalListVersion", json!({}));
            if sent {
                rig.flush();
            }
            rig.station.disconnected();
            rig.station.connected();
            if version == Version::V16 {
                let reply = rig.ask("1", "GetConfiguration", json!({}));
                assert!(reply["configurationKey"].is_array());
            } else {
                let reply = rig.ask("1", "GetLocalListVersion", json!({}));
                assert_eq!(reply["versionNumber"], 0);
            }
        }
    }
}

#[test]
fn a_sold_charger_closes_its_connection_after_the_last_message() {
    for version in BOTH {
        for offline in [false, true] {
            let mut rig = Rig::build(version, 0);
            rig.flush();
            if offline {
                rig.signal(false);
            }
            let (x, y) = rig.outlet().pad;
            let mut grid = rig.network.sites[&1].site().grid.clone();
            grid.remove_equipment(x, y).unwrap();
            rig.network.refit(1, grid).unwrap();
            rig.sync();
            assert!(rig.station.is_retired());
            assert_eq!(rig.station.reachable(), !offline);
            rig.flush();
            assert!(!rig.station.reachable());
            rig.station.disconnected();
            assert!(!rig.station.reachable());
            let (_, last) = rig.messages.last().unwrap();
            let status = last.get("status").unwrap_or(&last["connectorStatus"]);
            assert_eq!(status == "Unavailable", !offline);
        }
    }
}

#[test]
fn a_long_outage_is_covered_evenly_by_a_limited_number_of_readings() {
    let reads = |action: &str, p: &Value| {
        action == "MeterValues" || p["triggerReason"] == "MeterValuePeriodic"
    };
    for version in BOTH {
        // The radio is down, or the central system no longer answers.
        for radio in [true, false] {
            let mut rig = Rig::new(version);
            rig.until(|o| o.wh > 10.);
            let slow = Operation::Limit {
                charger: rig.station.charger(),
                kw: Some(3.),
                until: None,
            };
            rig.operate(slow);
            let open = (!radio).then(|| rig.hold(reads));
            if radio {
                rig.signal(false);
            }
            let (lost, mut at) = (rig.network.tick, rig.messages.len());
            for _ in 0..300 * HZ {
                rig.step();
            }
            assert!(rig.outlet().charging);
            if let Some(open) = open {
                at += 1;
                rig.answer(open);
                rig.flush();
            } else {
                rig.signal(true);
            }
            let ticks: Vec<_> = rig.messages[at..]
                .iter()
                .filter(|(a, p)| reads(a, p))
                .map(|(_, p)| event_tick(p))
                .collect();
            // One reading a second fills the memory twice, which leaves one
            // every four seconds.
            assert!(ticks.len() < 120);
            assert!(ticks.windows(2).all(|t| t[1] - t[0] == 4 * HZ), "{ticks:?}");
            assert!(ticks[0] <= lost + 4 * HZ);
            assert!(ticks.last().unwrap() + 4 * HZ >= rig.network.tick);
            let at = rig.messages.len();
            for _ in 0..3 * HZ {
                rig.step();
            }
            assert!(rig.messages[at..].len() >= 3, "back to one a second");
        }
    }
}

#[test]
fn unanswered_calls_go_out_again_with_the_same_id_after_an_outage() {
    let kinds: [fn(&str, &Value) -> bool; 5] = [
        |action, _| action == "DataTransfer",
        |action, _| action == "Authorize",
        |action, p| action == "StartTransaction" || p["eventType"] == "Started",
        |action, p| action == "MeterValues" || p["triggerReason"] == "MeterValuePeriodic",
        |action, p| action == "StopTransaction" || p["eventType"] == "Ended",
    ];
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.station
            .send("DataTransfer", json!({"vendorId":"KWT"}))
            .unwrap();
        for kind in kinds {
            let mut open = rig.hold(kind);
            assert_eq!(rig.station.in_flight(), Some(&open));
            // The station has answered this question, but not sent it yet.
            let id = format!("asked-{}", open.id());
            rig.send(&id, "GetLocalListVersion", json!({}));
            rig.signal(false);
            assert_eq!(rig.station.in_flight(), None);
            let answer = json!([3, open.id(), {}]).to_string();
            assert!(rig.station.receive(&answer).is_err());
            rig.station.disconnected();
            rig.restore();

            rig.radio(true);
            rig.station.connected();
            let again = rig.hold(kind);
            assert!(!rig.replies.contains_key(&id));
            if let Frame::Call { payload, .. } = &mut open
                && payload.get("eventType").is_some()
            {
                payload["offline"] = json!(true);
            }
            assert_eq!(again, open);
            // With 1.6 a new connection may use the same ID for something
            // else. Later versions never do.
            if version == Version::V16 {
                let reply = rig.ask(&id, "GetConfiguration", json!({}));
                assert!(reply["configurationKey"].is_array());
            } else {
                rig.ask(&id, "GetLocalListVersion", json!({}));
            }
            rig.answer(again);
        }
        rig.until(|o| o.contact.is_none());
        assert_eq!(rig.outlet().receipts, 1);
        assert_eq!(rig.station.take_host_results().len(), 1);
        assert_eq!(rig.count("BootNotification"), 1);
        rig.restore();
    }
}

#[test]
fn a_power_cut_during_an_outage_still_needs_a_new_registration() {
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        rig.signal(false);
        let at = rig.messages.len();
        rig.breaker(true);
        assert!(!rig.station.powered());
        rig.breaker(false);
        assert!(rig.station.powered() && !rig.station.reachable());
        assert_eq!(rig.messages.len(), at);
        rig.restore();
        rig.signal(true);
        assert_eq!(rig.messages[at].0, "BootNotification");
        assert_eq!(rig.count("BootNotification"), 2);
        assert_eq!(rig.final_reading().0, "PowerLoss");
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
        rig.send("reset", "Reset", request.clone());
        rig.sync();
        // The socket stays open for the reply and the last message.
        assert!(!rig.station.powered() && rig.station.reachable());
        rig.flush();
        assert!(!rig.station.reachable());
        assert_eq!(rig.replies.remove("reset").unwrap()["status"], "Accepted");
        assert!(!rig.station.powered());
        assert!(rig.outlet().isolated && rig.outlet().kw == 0.);
        assert_eq!(rig.end(), mode != "Hard");
        rig.restore();
        let reset = if mode == "Soft" {
            ResetMode::Soft
        } else {
            ResetMode::Immediate
        };
        for _ in 1..reset.ticks() {
            rig.step();
        }
        assert!(!rig.station.powered());
        assert_eq!(rig.count("BootNotification"), 1);
        rig.step();
        assert_eq!(rig.count("BootNotification"), 2);
        assert!(rig.station.powered() && rig.station.reachable());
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
        assert_eq!(rig.count("BootNotification"), 1);
        // Once idle the charger restarts for a minute.
        assert!(rig.outlet().isolated);
        assert_eq!(rig.station.powered(), evse);
        rig.restore();
        rig.until(|o| !o.isolated);
        assert_eq!(rig.count("BootNotification"), if evse { 1 } else { 2 });
        assert_eq!(rig.station.registration(), Registration::Accepted);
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
        // Even an idle charger is down for a minute and registers again.
        assert!(r.outlet().isolated && !r.station.reachable());
        r.until(|o| !o.isolated);
        assert_eq!(r.count("BootNotification"), 2);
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
            json!({"evseId":1,"id":77,"expiryDateTime":"2026-01-01T00:10:00Z","idToken":{"idToken":"TAG","type":"Local"}})
        } else {
            json!({"connectorId":1,"reservationId":77,"expiryDate":"2026-01-01T00:10:00Z","idTag":"TAG"})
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
        // An answer that comes after an outage has nobody waiting for it.
        r.send("late", "DataTransfer", json!({"vendorId":"KWT"}));
        assert_eq!(r.station.take_host_requests().len(), 1);
        r.signal(false);
        r.signal(true);
        let reply = json!({"status":"Accepted"});
        r.station.host_reply("late", reply).unwrap();
        r.flush();
        assert!(!r.replies.contains_key("late"));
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

#[test]
fn the_csms_follows_the_cars_battery() {
    for version in BOTH {
        let mut r = Rig::build(version, 0);
        // Half full, and here for 80% of a 74 kWh pack.
        let car = json!({
            "id": "visit", "vehicle": "crossover", "vehicle_name": "Hyundai Ioniq 5",
            "inlet": "Ccs1", "target_charger": "chg_01", "arrival_time": 0., "patience": "high",
            "arrival_soc": 0.5, "charge_needed_kwh": 22.2,
        });
        let world = r.network.sites.get_mut(&1).unwrap().world_mut();
        let mut site = world.resource_mut::<kwt_engine::headless::StationSite>();
        site.arrivals
            .drivers
            .push(serde_json::from_value(car).unwrap());
        let mut battery = Vec::new();
        for _ in 0..1800 * HZ {
            r.network.step();
            r.flush();
            let world = r.network.sites.get_mut(&1).unwrap().world_mut();
            let mut cars = world.query::<&kwt_engine::driver::Driver>();
            let cars: Vec<_> = cars.iter(world).map(|c| c.battery().percent()).collect();
            if let Some(percent) = r.outlet().soc_percent {
                assert_eq!(cars, [percent]);
                battery.push(percent);
            } else if !battery.is_empty() {
                break;
            }
        }
        assert!(battery.is_sorted());
        assert_eq!((battery.first(), battery.last()), (Some(&50), Some(&80)));
        let samples = r.messages.iter().flat_map(|(_, p)| {
            let points = p["meterValue"].as_array().into_iter().flatten();
            points.flat_map(|m| m["sampledValue"].as_array().unwrap())
        });
        let sent: Vec<u8> = samples
            .filter(|s| s["measurand"] == "SoC")
            .map(|s| match &s["value"] {
                Value::String(text) => text.parse().unwrap(),
                number => number.as_u64().unwrap() as u8,
            })
            .collect();
        assert!(sent.len() > 10 && sent.is_sorted());
        assert_eq!(sent.first(), battery.first());
        assert_eq!(sent.last(), battery.last());
    }
}

#[test]
fn every_fault_has_its_own_code_and_a_valid_notify_event() {
    use kwt_ocpp::v16::{ChargePointErrorCode::*, chargex_code, fault_to_ocpp_error as code};
    use kwt_server::FaultType::*;
    let expected = [
        (
            CommunicationError,
            EVCommunicationError,
            None,
            "EVCommunicationError",
        ),
        (PaymentError, ReaderFailure, None, "ReaderFailure"),
        (FirmwareFault, InternalError, None, "InternalError"),
        (GroundFault, GroundFailure, Some("CX002"), "GroundFailure"),
        (CableDamage, OtherError, Some("CX001"), "CX001"),
        (
            StuckConnector,
            ConnectorLockFailure,
            None,
            "ConnectorLockFailure",
        ),
        (CableTheft, OtherError, Some("CX026"), "CX026"),
    ];
    assert_eq!(expected.len(), kwt_server::FaultType::ALL.len());
    for (fault, error, chargex, tech) in expected {
        assert_eq!((code(fault), chargex_code(fault)), (error, chargex));
        assert_eq!(kwt_ocpp::faults::tech_code(fault), tech);
        for cleared in [false, true] {
            let event = kwt_ocpp::v201::fault_event(fault, 4, cleared, NOW.into());
            record(Version::V201, "NotifyEvent", &event, false);
            let data = &event["eventData"][0];
            assert_eq!(data["cleared"], cleared);
            assert_eq!(data["trigger"], "Alerting");
            assert_eq!(data["techCode"], tech);
            assert_eq!(data["techInfo"], fault.display_name());
        }
    }
}

impl Rig {
    fn inject(&mut self, fault: kwt_server::FaultType) {
        let site = self.network.sites.get_mut(&1).unwrap();
        let id = site.entity(0).unwrap();
        let mut unit = site
            .world_mut()
            .get_mut::<kwt_engine::charger::Charger>(id)
            .unwrap();
        unit.inject_fault(fault, 0.);
    }
    fn trip_modules(&mut self, tripped: bool) {
        let site = self.network.sites.get_mut(&1).unwrap();
        let id = site.entity(0).unwrap();
        let mut unit = site
            .world_mut()
            .get_mut::<kwt_engine::charger::Charger>(id)
            .unwrap();
        for module in &mut unit.rack.modules {
            module.tripped = tripped;
        }
    }
    fn last(&self, action: &str) -> &Value {
        &self
            .messages
            .iter()
            .rev()
            .find(|(a, _)| a == action)
            .unwrap()
            .1
    }
}

#[test]
fn a_payment_fault_warns_while_the_car_finishes_and_a_restart_clears_it() {
    for version in BOTH {
        let mut rig = Rig::new(version);
        rig.until(|o| o.wh > 10.);
        rig.inject(kwt_server::FaultType::PaymentError);
        rig.step();
        assert!(rig.outlet().charging);
        if rig.modern() {
            let data = &rig.last("NotifyEvent")["eventData"][0];
            assert_eq!(data["techCode"], "ReaderFailure");
            assert_eq!(data["component"]["name"], "TokenReader");
            assert_eq!(data["cleared"], false);
            assert_eq!(
                rig.last("StatusNotification")["connectorStatus"],
                "Occupied"
            );
        } else {
            // A warning on the lead in use: the car keeps charging.
            let lead = rig
                .outlet()
                .contact
                .as_ref()
                .unwrap()
                .attempt
                .connector
                .number;
            let status = rig
                .messages
                .iter()
                .rev()
                .find(|(a, p)| a == "StatusNotification" && p["connectorId"] == lead)
                .unwrap();
            assert_eq!(status.1["status"], "Charging");
            assert_eq!(status.1["errorCode"], "ReaderFailure");
        }
        rig.until(|o| o.contact.is_none());
        assert_eq!(rig.final_reading().0, "Local");
        let status = rig.last("StatusNotification");
        if rig.modern() {
            assert_eq!(status["connectorStatus"], "Available");
            assert_eq!(rig.count("NotifyEvent"), 1);
        } else {
            assert_eq!(status["status"], "Available");
            assert_eq!(status["errorCode"], "ReaderFailure");
        }
        let charger = rig.station.charger();
        rig.operate(Operation::Reset { charger });
        rig.flush();
        assert_eq!(rig.outlet().status, kwt_server::ChargerStatus::Unavailable);
        rig.until(|o| !o.isolated);
        rig.flush();
        assert_eq!(rig.count("BootNotification"), 2);
        assert!(rig.outlet().active_fault.is_none());
        let status = rig.last("StatusNotification");
        if rig.modern() {
            assert_eq!(status["connectorStatus"], "Available");
            let data = &rig.last("NotifyEvent")["eventData"][0];
            assert_eq!(
                (&data["cleared"], &data["techCode"]),
                (&json!(true), &json!("ReaderFailure"))
            );
            assert_eq!(rig.count("NotifyEvent"), 2);
        } else {
            assert_eq!(status["status"], "Available");
            assert_eq!(status["errorCode"], "NoError");
        }
        rig.restore();
    }
}

#[test]
fn a_charger_without_power_modules_reports_why() {
    use kwt_server::{FaultType::PaymentError, HardwareReason};
    let reason = HardwareReason::PowerModulesOff.display_name();
    for version in BOTH {
        let mut rig = Rig::build(version, 0);
        rig.flush();
        // The card reader fails first. It must not take the blame.
        rig.inject(PaymentError);
        rig.step();
        rig.trip_modules(true);
        rig.step();
        assert_eq!(rig.outlet().status, kwt_server::ChargerStatus::Faulted);
        if rig.modern() {
            let events: Vec<_> = rig.events().collect();
            assert_eq!(
                events,
                [
                    ("ReaderFailure", "Payment Error", false),
                    ("OtherError", reason, false)
                ]
            );
            let data = &rig.last("NotifyEvent")["eventData"][0];
            assert_eq!(data["component"], json!({"name":"EVSE","evse":{"id":1}}));
        } else {
            let status = rig.last("StatusNotification");
            assert_eq!(
                (&status["status"], &status["errorCode"], &status["info"]),
                (&json!("Faulted"), &json!("OtherError"), &json!(reason))
            );
        }
        rig.restore();
        rig.trip_modules(false);
        rig.step();
        if rig.modern() {
            assert_eq!(rig.events().count(), 3);
            assert_eq!(rig.events().last(), Some(("OtherError", reason, true)));
        } else {
            let status = rig.last("StatusNotification");
            assert_eq!(status["status"], "Available");
            assert_eq!(status["errorCode"], "ReaderFailure");
        }
        // Without a payment fault the reason stands alone.
        let mut rig = Rig::build(version, 0);
        rig.flush();
        rig.trip_modules(true);
        rig.step();
        if rig.modern() {
            assert_eq!(rig.events().last(), Some(("OtherError", reason, false)));
        } else {
            assert_eq!(rig.last("StatusNotification")["info"], reason);
        }
    }
}

#[test]
fn a_charge_ended_by_a_fault_says_so() {
    use kwt_server::FaultType::*;
    // The reason in 2.0.1. OCPP 1.6 has none closer than Other.
    let cases = [
        (Some(GroundFault), "GroundFault"),
        (Some(CableDamage), "Other"),
        (Some(FirmwareFault), "Other"),
        (None, "Other"),
    ];
    for version in BOTH {
        for (fault, reason) in cases {
            let mut rig = Rig::new(version);
            rig.until(|o| o.wh > 10.);
            match fault {
                Some(fault) => rig.inject(fault),
                None => rig.trip_modules(true),
            }
            rig.until(|o| !o.charging);
            if rig.modern() {
                assert_eq!(rig.ended(), ("AbnormalCondition", reason), "{fault:?}");
            } else {
                assert_eq!(rig.final_reading().0, "Other", "{fault:?}");
            }
        }
    }
}

#[test]
fn a_payment_fault_does_not_explain_a_stop() {
    let charging = || {
        let mut rig = Rig::new(Version::V201);
        rig.until(|o| o.wh > 10.);
        rig.inject(kwt_server::FaultType::PaymentError);
        rig.step();
        assert!(rig.outlet().charging);
        rig
    };
    let mut rig = charging();
    let session = rig.outlet().contact.as_ref().unwrap().session.unwrap();
    rig.operate(Operation::Stop { session });
    rig.until(|o| !o.charging);
    assert_eq!(rig.ended(), ("RemoteStop", "Remote"));
    // The driver gives up without power.
    let mut rig = charging();
    let charger = rig.station.charger();
    rig.operate(Operation::Limit {
        charger,
        kw: Some(0.),
        until: None,
    });
    for _ in 0..60 * HZ {
        rig.step();
    }
    rig.until(|o| !o.charging);
    assert_eq!(rig.ended(), ("ChargingStateChanged", "Other"));
}

#[test]
fn a_fault_that_comes_and_goes_offline_is_never_notified() {
    let mut rig = Rig::build(Version::V201, 0);
    rig.flush();
    rig.signal(false);
    rig.inject(kwt_server::FaultType::FirmwareFault);
    rig.network.step();
    let site = rig.network.sites.get_mut(&1).unwrap();
    let id = site.entity(0).unwrap();
    site.world_mut()
        .get_mut::<kwt_engine::charger::Charger>(id)
        .unwrap()
        .restart_on_site(0., 1.);
    rig.network.step();
    rig.signal(true);
    assert_eq!(rig.count("NotifyEvent"), 0);
    // One still there when the link returns is reported then.
    rig.signal(false);
    rig.inject(kwt_server::FaultType::GroundFault);
    rig.network.step();
    rig.signal(true);
    let data = &rig.last("NotifyEvent")["eventData"][0];
    assert_eq!(
        (&data["techCode"], &data["variable"]["name"]),
        (&json!("GroundFailure"), &json!("Tripped"))
    );
}

impl Rig {
    /// Connect to a network that has already been set up.
    fn attach(version: Version, network: Network) -> Self {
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
}

#[test]
fn a_runtime_fault_reports_and_recovers_like_a_configured_one() {
    use kwt_server::{
        Arrival, ChargerId, CommandStatus, FaultType::*, LocationId, Scenario, ScheduledFault,
        TechnicianPlan,
    };
    let charger = ChargerId {
        location: LocationId(1),
        serial: 1,
    };
    let guest = Arrival {
        tick: 2,
        location: LocationId(1),
        visit: "guest".into(),
        energy_kwh: Some(3.),
        patience: Some(kwt_server::PatienceLevel::High),
        vehicle: Some(kwt_server::VehicleType::Sedan),
        model: None,
        inlet: Some(kwt_server::ConnectorStandard::Ccs1),
        connector: None,
    };
    let run = |version, fault, runtime: bool| {
        // The guest is charging at the first charger when the fault is due.
        let due = ScheduledFault {
            tick: 30 * HZ,
            charger,
            fault,
        };
        let mut network = Network::new(vec![Config {
            supervised: true,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        network
            .configure_scenario(Scenario {
                arrivals: [guest.clone()].into(),
                faults: if runtime { [].into() } else { [due].into() },
                technician: Some(TechnicianPlan {
                    available_from: 0,
                    available_until: 1000 * HZ,
                    travel_ticks: 30,
                    repair_ticks: 3 * HZ as u32,
                }),
            })
            .unwrap();
        network.step();
        let mut rig = Rig::attach(version, network);
        rig.operate(Operation::Reserve {
            charger,
            reservation: kwt_server::Reservation {
                id: "test".into(),
                visit: "guest".into(),
                until: 50 * HZ,
            },
        });
        rig.flush();
        if runtime {
            let fault = Command::Fault { fault: due };
            assert_eq!(rig.network.execute(&fault).status, CommandStatus::Applied);
        }
        // A jam is raised only when the car has finished and tries to leave.
        while rig.outlet().active_fault != Some(fault) {
            assert!(rig.network.tick < 400 * HZ, "{fault:?} never raised");
            rig.step();
        }
        assert!(rig.network.tick >= due.tick);
        if fault.requires_technician() {
            for _ in 0..100 * HZ {
                if rig.network.sites[&1].incident(0).is_some() {
                    break;
                }
                rig.step();
            }
            let incident = rig.network.sites[&1].incident(0).unwrap();
            rig.network.dispatch_repair(charger, incident, 1).unwrap();
        } else {
            rig.operate(Operation::Reset { charger });
        }
        // A firmware fault takes the three minute hard restart.
        let end = rig.network.tick + 400 * HZ;
        while rig.outlet().active_fault.is_some() || rig.outlet().isolated {
            assert!(rig.network.tick < end, "{fault:?} never cleared");
            rig.step();
        }
        rig.messages
    };
    for version in BOTH {
        for fault in [
            CommunicationError,
            StuckConnector,
            CableDamage,
            PaymentError,
            GroundFault,
            FirmwareFault,
            CableTheft,
        ] {
            let configured = run(version, fault, false);
            assert_eq!(
                configured,
                run(version, fault, true),
                "{version:?} {fault:?}"
            );
            let reported = configured.iter().any(|(action, p)| {
                if version == Version::V201 {
                    action == "NotifyEvent" && p["eventData"][0]["cleared"] == false
                } else {
                    action == "StatusNotification" && p["errorCode"] != "NoError"
                }
            });
            assert!(reported, "{version:?} {fault:?} was never reported");
        }
    }
}
