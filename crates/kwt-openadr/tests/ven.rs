//! The test plays the VTN. The network is a real one.
use kwt_openadr::{CommandSource, Config, Outbound, Ven};
use kwt_server::{Command, HZ, Layout, LocationId, Network, Operation};
use serde_json::{Value, json};

const EPOCH: &str = "2026-01-01T00:00:00Z";
const LIMIT: &str = "IMPORT_CAPACITY_LIMIT";

fn event(id: &str, targets: Value, unit: &str, start: u64, seconds: u64, value: Value) -> Value {
    let start = chrono::DateTime::from_timestamp(1_767_225_600 + start as i64, 0).unwrap();
    json!({"objectType":"EVENT","id":id,"programID":"p","targets":targets,
        "payloadDescriptors":[{"objectType":"EVENT_PAYLOAD_DESCRIPTOR","payloadType":LIMIT,"units":unit}],
        "intervalPeriod":{"start":start.to_rfc3339(),"duration":format!("PT{seconds}S")},
        "intervals":[{"id":0,"payloads":[{"type":LIMIT,"values":[value]}]}]})
}

struct Test {
    n: Network,
    v: Ven,
}
impl Test {
    fn new() -> Self {
        let site = |id, layout, arrivals_until| kwt_server::Config {
            arrivals_until,
            ..kwt_server::Config::accelerated(id, layout)
        };
        let mut n = Network::new(vec![
            site(1, Layout::Express, 1),
            site(2, Layout::FirstStreet, 0),
        ])
        .unwrap();
        n.step();
        let config = json!({"program_id":"p","ven_name":"kwt","resources":{"1":"express","2":"first-street"}});
        let config: Config = serde_json::from_value(config).unwrap();
        let v = Ven::new(&n, config, EPOCH.parse().unwrap()).unwrap();
        let mut test = Self { n, v };
        test.register();
        test
    }
    fn register(&mut self) {
        let vens = self.v.take_outbound();
        assert_eq!(vens.len(), 1);
        assert_eq!(vens[0].path, "vens");
        assert_eq!(
            vens[0].body,
            json!({"objectType":"VEN_VEN_REQUEST","venName":"kwt"})
        );
        self.v
            .receive_response(vens[0].id, &json!({"id":"v1"}))
            .unwrap();
        let resources = self.v.take_outbound();
        assert_eq!(
            resources[0].body,
            json!({"objectType":"VEN_RESOURCE_REQUEST","resourceName":"express","venID":"v1"})
        );
        assert_eq!(resources.len(), 2);
        for r in resources {
            self.v.receive_response(r.id, &json!({"id":"r"})).unwrap();
        }
    }
    fn sync(&mut self) {
        self.v.sync(&self.n).unwrap();
        self.v.dispatch(|command| self.n.execute(command)).unwrap();
        self.v.sync(&self.n).unwrap();
    }
    fn step(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.n.step();
            self.sync();
        }
    }
    fn import_kw(&self) -> f32 {
        self.n.sites[&1].site().grid_import.current_kw
    }
    fn utility(&self, site: u32) -> Option<f32> {
        self.n.sites[&site].import_limits().utility.map(|c| c.kw)
    }
    /// Run until the site draws more than the limit used in these tests.
    fn busy(&mut self) {
        for _ in 0..90 * HZ {
            if self.import_kw() > 60. {
                return;
            }
            self.step(1);
        }
        panic!("no customer draws enough power");
    }
    fn now(&self) -> u64 {
        self.n.tick / HZ
    }
    fn restore(&mut self) {
        let saved = self.v.checkpoint(&self.n).unwrap();
        self.n = Network::restore(&self.n.checkpoint().unwrap()).unwrap();
        self.v = Ven::restore(&self.n, &saved).unwrap();
        assert_eq!(self.v.checkpoint(&self.n).unwrap(), saved);
    }
}

fn reading(report: &Outbound, index: usize) -> f64 {
    report.body["resources"][0]["intervals"][0]["payloads"][index]["values"][0]
        .as_f64()
        .unwrap()
}

#[test]
fn cancellation_withdraws_an_import_request_still_under_review() {
    use kwt_server::adapter::CommandReview;
    let mut t = Test::new();
    let e = event("e", json!(["express"]), "W", t.now(), 180, json!(50_000));
    t.v.receive_events(&[e]).unwrap();
    t.v.sync(&t.n).unwrap();
    let (id, _) = t.v.queued_commands().next().unwrap();
    t.v.receive_events(&[]).unwrap();
    t.v.sync(&t.n).unwrap();
    assert!(t.v.take_command(id).is_none());
    assert!(t.v.take_commands().is_empty());
    assert_eq!(t.utility(1), None);
}

#[test]
fn a_utility_limit_reaches_the_station_and_its_cancellation_lifts_it() {
    let mut t = Test::new();
    t.busy();
    let e = event("e", json!(["express"]), "W", t.now(), 180, json!(50_000));
    t.v.receive_events(&[e]).unwrap();
    t.sync();
    assert_eq!((t.utility(1), t.utility(2)), (Some(50.), None));
    t.restore();

    let mut imports = Vec::new();
    for _ in 0..HZ {
        t.step(1);
        imports.push(f64::from(t.import_kw()));
        assert!(t.import_kw() <= 50.001);
    }
    assert!(imports.iter().any(|&kw| kw > 0.));
    t.restore();
    t.v.receive_events(&[]).unwrap();
    t.sync();
    assert_eq!(t.utility(1), None);

    let reports = t.v.take_outbound();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].path, "reports");
    let body = &reports[0].body;
    assert_eq!(
        (&body["eventID"], &body["clientName"]),
        (&json!("e"), &json!("kwt"))
    );
    assert_eq!(body["resources"][0]["resourceName"], "express");
    let sum: f64 = imports.iter().sum();
    assert!((reading(&reports[0], 0) - sum / HZ as f64).abs() < 1e-3);
    assert!((reading(&reports[0], 1) - sum / (HZ * 3600) as f64).abs() < 1e-6);

    t.v.retry(reports[0].id).unwrap();
    assert_eq!(t.v.take_outbound(), reports);
    t.restore();
    assert_eq!(t.v.take_outbound(), reports);
    t.v.receive_response(reports[0].id, &json!({})).unwrap();
    assert!(t.v.receive_response(reports[0].id, &json!({})).is_err());
    t.step(1);
    assert!(t.import_kw() > 50.001);
}

#[test]
fn the_lowest_active_limit_wins_and_each_expires_by_itself() {
    let mut t = Test::new();
    let now = t.now();
    let both = json!(["express", "first-street"]);
    t.v.receive_events(&[
        event("long", both, "KW", now, 6, json!(40.5)),
        event("short", json!(["express"]), "KW", now + 2, 2, json!(20)),
        event("later", json!(["express"]), "KW", now + 60, 2, json!(1)),
    ])
    .unwrap();
    let mut seen = vec![];
    for _ in 0..8 * HZ {
        t.step(1);
        let limits = (t.utility(1), t.utility(2));
        if seen.last() != Some(&limits) {
            seen.push(limits);
        }
    }
    assert_eq!(
        seen,
        [
            (Some(40.5), Some(40.5)),
            (Some(20.), Some(40.5)),
            (Some(40.5), Some(40.5)),
            (None, None)
        ]
    );
}

#[test]
fn intervals_follow_each_other_and_accept_openadr_3_0_targets() {
    let mut t = Test::new();
    let typed = json!([{"type":"VEN_NAME","values":["first-street"]},
        {"type":"RESOURCE_NAME","values":["express"]}]);
    let mut e = event("e", typed, "KW", t.now(), 2, json!(30));
    e["intervals"] = json!([
        {"id":0,"payloads":[{"type":LIMIT,"values":[30]}]},
        {"id":1,"intervalPeriod":{"duration":"PT1S"},"payloads":[{"type":LIMIT,"values":[10.5]}]},
    ]);
    t.v.receive_events(&[e]).unwrap();
    t.step(1);
    assert_eq!((t.utility(1), t.utility(2)), (Some(30.), None));
    t.step(2 * HZ);
    assert_eq!(t.utility(1), Some(10.5));
    t.step(HZ);
    assert_eq!(t.utility(1), None);
}

#[test]
fn foreign_events_are_ignored_and_invalid_ones_change_nothing() {
    let mut t = Test::new();
    let now = t.now();
    let mine = json!(["express"]);
    let good = event("good", mine.clone(), "KW", now, 60, json!(25));
    let mut elsewhere = good.clone();
    elsewhere["programID"] = json!("other");
    elsewhere["intervals"] = json!("nonsense");
    let ignored = [
        elsewhere,
        event("untargeted", Value::Null, "KW", now, 60, json!(1)),
        event("neighbour", json!(["depot"]), "KW", now, 60, json!(1)),
        event("unit", mine.clone(), "KVA", now, 60, json!(1)),
    ];
    t.v.receive_events(&ignored).unwrap();
    t.step(1);
    assert_eq!(t.utility(1), None);
    t.v.receive_events(std::slice::from_ref(&good)).unwrap();
    t.step(1);
    assert_eq!(t.utility(1), Some(25.));

    let change = |path: &str, value: Value| {
        let mut e = good.clone();
        *e.pointer_mut(path).unwrap() = value;
        e
    };
    let payload = "/intervals/0/payloads/0/values";
    let mut random = good.clone();
    random["intervalPeriod"]["randomizeStart"] = json!("PT5M");
    let mut undated = good.clone();
    undated["intervalPeriod"] = json!({"duration":"PT5M"});
    for bad in [
        change(payload, json!([-1])),
        change(payload, json!(["25"])),
        change(payload, json!([true])),
        change(payload, json!([1, 2])),
        change(payload, json!([1e300])),
        change("/intervalPeriod/duration", json!("PT0S")),
        change("/intervalPeriod/duration", json!("PT25H")),
        change("/intervalPeriod/duration", json!("P1M")),
        change("/intervalPeriod/duration", json!("P9999Y")),
        change("/intervalPeriod/duration", json!("PT1e30S")),
        change("/intervalPeriod/start", json!("2026-01-01T00:00:00")),
        random,
        undated,
        json!({"id":"e"}),
    ] {
        assert!(
            t.v.receive_events(std::slice::from_ref(&bad)).is_err(),
            "{bad}"
        );
        t.step(1);
        assert_eq!(t.utility(1), Some(25.));
    }
}

#[test]
fn no_event_leaves_the_operators_limit_alone() {
    let mut t = Test::new();
    let network_id = t.n.id().clone();
    let operation = Operation::OperatorImport {
        location: LocationId(1),
        kw: Some(25.),
        until: None,
    };
    t.n.apply(&Command::Operate {
        network_id,
        operation,
    })
    .unwrap();
    t.v.sync(&t.n).unwrap();
    assert!(t.v.take_commands().is_empty());
    assert_eq!(t.n.sites[&1].import_limits().operator.unwrap().kw, 25.);
}

#[test]
fn reports_repeat_and_stop_piling_up_when_nobody_answers() {
    let mut t = Test::new();
    let start = t.now();
    let e = event("e", json!(["express"]), "KW", start, 86_000, json!(500));
    t.v.receive_events(&[e]).unwrap();
    t.step(61 * HZ);
    let reports = t.v.take_outbound();
    assert_eq!(reports.len(), 2);
    let period = &reports[1].body["resources"][0]["intervals"][0]["intervalPeriod"];
    assert_eq!(period["duration"], "P0Y0M0DT0H0M30S");
    t.step(64 * 30 * HZ);
    assert!(t.v.missed_reports() > 0);
    assert_eq!(t.v.take_outbound().len() + reports.len(), 64);
}

#[test]
fn an_unanswered_message_goes_out_again_after_a_restart() {
    let mut t = Test::new();
    t.busy();
    let e = event("e", json!(["express"]), "KW", t.now(), 60, json!(50));
    t.v.receive_events(&[e]).unwrap();
    t.step(31 * HZ);
    let sent = t.v.take_outbound();
    assert_eq!(sent.len(), 1);
    assert!(t.v.take_outbound().is_empty());
    let saved = t.v.checkpoint(&t.n).unwrap();
    t.v = Ven::restore(&t.n, &saved).unwrap();
    assert_eq!(t.v.take_outbound(), sent);
}

#[test]
fn an_incompatible_or_mismatched_checkpoint_is_refused() {
    let mut t = Test::new();
    let saved = t.v.checkpoint(&t.n).unwrap();
    let mut other: Value = serde_json::from_str(&saved).unwrap();
    other["format"] = json!(99);
    assert!(Ven::restore(&t.n, &other.to_string()).is_err());
    t.n.step();
    assert!(Ven::restore(&t.n, &saved).is_err());
}
