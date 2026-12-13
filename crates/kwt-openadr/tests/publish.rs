use kwt_openadr::{
    publish::{Battery, GridEvent, Live, Message, Meter, Row, Sample, Site, alert, program},
    wire::event::{EventRequest, EventType},
};
use serde_json::{Value, json};

fn sample(seconds: f32) -> Sample<'static> {
    let start: chrono::DateTime<chrono::Utc> = "2026-01-01T00:00:00Z".parse().unwrap();
    Sample {
        time: start + chrono::Duration::seconds(seconds as i64),
        seconds,
        solar_peak_kw: 40.,
        solar_generated_kwh: 3.,
        battery: Some(Battery {
            capacity_kwh: 200.,
            max_charge_kw: 100.,
            max_discharge_kw: 100.,
            soc_percent: 50.,
            mode: "Peak Shaving",
        }),
        carbon_intensity: 400.,
        live: Some(Live {
            retail_price: 0.451,
            pricing: "Flat",
            grid_event: None,
            transformer_fire: false,
            transformer_outage: false,
            service_kva: 500.,
            meter: Some(Meter {
                seconds: 60.,
                import_kw: 100.,
                import_kva: 100.,
                limit_kva: 500.,
                tariff_period: "Off-Peak",
                buy_price: 0.1,
                sell_price: 0.05,
                ..Default::default()
            }),
        }),
    }
}
fn live<'a, 'b>(s: &'b mut Sample<'a>) -> &'b mut Live<'a> {
    s.live.as_mut().unwrap()
}
fn meter<'a, 'b>(s: &'b mut Sample<'a>) -> &'b mut Meter<'a> {
    live(s).meter.as_mut().unwrap()
}
fn actions(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|r| r.action).collect()
}
fn body(rows: &[Row], action: &str) -> Value {
    let row = rows.iter().find(|r| r.action == action);
    serde_json::to_value(&row.unwrap_or_else(|| panic!("no {action}")).message).unwrap()
}
fn value(body: &Value) -> &Value {
    &body["intervals"][0]["payloads"][0]["values"][0]
}

#[test]
fn a_site_registers_once_then_reports_every_minute_and_signals_changes() {
    let mut site = Site::new(1);
    let first = site.publish(&sample(0.));
    assert_eq!(
        actions(&first),
        [
            "Solar VEN Register",
            "Resource Register",
            "BESS VEN Register",
            "Resource Register",
            "Price Signal",
            "Export Price",
            "Customer Price Signal",
            "GHG Signal",
        ]
    );
    assert_eq!(
        body(&first, "Customer Price Signal")["targets"],
        json!(["site-1"])
    );
    assert_eq!(
        value(&body(&first, "Customer Price Signal")),
        0.45f32 as f64
    );
    assert!(site.publish(&sample(59.)).is_empty());
    let due = site.publish(&sample(60.));
    assert_eq!(
        actions(&due),
        ["Solar Telemetry", "BESS Telemetry", "Grid Telemetry"]
    );
    let grid = body(&due, "Grid Telemetry");
    assert_eq!(grid["clientName"], "grid-site-1");
    let interval = &grid["resources"][0]["intervals"][0];
    assert_eq!(interval["id"], 3);
    assert_eq!(
        interval["payloads"][0],
        json!({"type":"NET_IMPORT_KW","values":[100.0]})
    );

    let mut next = sample(61.);
    meter(&mut next).buy_price = 0.3;
    assert_eq!(
        actions(&site.publish(&next)),
        ["Price Signal", "Export Price"]
    );
    let mut closed = sample(200.);
    live(&mut closed).meter = None;
    assert!(site.publish(&closed).is_empty());
    let hidden = Sample {
        live: None,
        carbon_intensity: 500.,
        ..sample(201.)
    };
    assert_eq!(actions(&site.publish(&hidden)), ["GHG Signal"]);
}

#[test]
fn the_demand_warning_has_hysteresis_and_follows_a_new_limit() {
    let mut site = Site::new(1);
    site.publish(&sample(0.));
    let mut at = |kva: f32, limit: f32| {
        let mut s = sample(1.);
        meter(&mut s).import_kva = kva;
        meter(&mut s).limit_kva = limit;
        let rows = site.publish(&s);
        rows.iter()
            .map(|r| serde_json::to_value(&r.message).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(at(426., 500.)[0]["eventName"], "Demand Limit Warning");
    assert!(at(380., 500.).is_empty());
    assert!(at(370., 500.).is_empty());
    assert!(at(420., 500.).is_empty());
    let lowered = &at(100., 300.)[0];
    assert_eq!(lowered["eventName"], "Import Limit Updated");
    assert_eq!(value(lowered), 300.);
    assert_eq!(lowered["payloadDescriptors"][0]["units"], "KVA");
}

#[test]
fn a_discharging_battery_is_dispatched_and_its_export_is_not_solar() {
    let mut site = Site::new(1);
    site.publish(&sample(0.));
    let mut s = sample(10.);
    meter(&mut s).battery_kw = 80.;
    meter(&mut s).battery_export_kw = 30.;
    let rows = site.publish(&s);
    assert_eq!(actions(&rows), ["BESS Discharge Start", "BESS Grid Export"]);
    let export = body(&rows, "BESS Grid Export");
    assert_eq!(export["targets"], json!(["bess-site-1", "bess-unit"]));
    assert_eq!(value(&export), 30.);
    s.seconds = 60.;
    let rows = site.publish(&s);
    assert_eq!(actions(&rows)[3..], ["BESS Dispatch", "BESS DR Response"]);
    meter(&mut s).solar_export_kw = 5.;
    s.seconds = 61.;
    assert_eq!(actions(&site.publish(&s)), ["Solar Export"]);
}

#[test]
fn grid_events_and_fires_are_announced_once_and_cleared() {
    let mut site = Site::new(1);
    site.publish(&sample(0.));
    let mut s = sample(1.);
    live(&mut s).grid_event = Some(GridEvent {
        name: "Brownout",
        alert: EventType::AlertGridEmergency,
        export_price: 0.2,
        announced: true,
    });
    for _ in 0..2 {
        let rows = site.publish(&s);
        assert_eq!(actions(&rows), ["Grid Event Start", "Grid Alert"]);
        assert_eq!(value(&body(&rows, "Grid Alert")), "Brownout");
        assert!(site.publish(&s).is_empty());
        assert!(site.publish(&sample(2.)).is_empty());
    }
    let mut s = sample(3.);
    live(&mut s).transformer_fire = true;
    live(&mut s).transformer_outage = true;
    let rows = site.publish(&s);
    assert_eq!(value(&body(&rows, "Transformer Fire Capacity Loss")), 0.);
    live(&mut s).transformer_fire = false;
    assert!(site.publish(&s).is_empty());
    let rows = site.publish(&sample(4.));
    assert_eq!(value(&body(&rows, "Transformer Capacity Restored")), 500.);
}

#[test]
fn messages_are_valid_openadr() {
    let time = sample(0.).time;
    assert_eq!(program(time).message.kind(), "Program");
    let message = alert(time, 2, "Test", 1, EventType::AlertOther, "reason");
    let Message::Event(sent) = &message else {
        panic!()
    };
    let wire = serde_json::to_value(&message).unwrap();
    assert_eq!(wire["objectType"], "EVENT");
    assert_eq!(&serde_json::from_value::<EventRequest>(wire).unwrap(), sent);
}
