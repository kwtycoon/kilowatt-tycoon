use super::{ocpi::*, ocpp::*, *};
use crate::components::{ChargerTier, FaultType, RemoteAction};
use crate::events::{HackerAttackEvent, HackerDetectedEvent};
use crate::resources::{ChargerPadType, SiteArchetype, SiteState};
use kwt_engine::rf::LinkState;
use serde_json::Value;

const HOME: SiteId = SiteId(1);

/// Two sites under the player's control. They see the first.
pub(super) fn game() -> App {
    let mut sites = MultiSiteManager::default();
    for n in [1, 2] {
        let name = format!("Site {n}");
        let lot = SiteArchetype::ParkingLot;
        let site = SiteState::new(SiteId(n), lot, name, 500., 1., 1, (16, 13));
        sites.owned_sites.insert(site.id, site);
    }
    sites.viewed_site_id = Some(HOME);
    let mut app = App::new();
    app.insert_resource(sites)
        .init_resource::<GameClock>()
        .init_resource::<Outlets>()
        .init_resource::<Ocpp>()
        .init_resource::<Ocpi>()
        .add_message::<RemoteActionResultEvent>()
        .add_message::<HackerAttackEvent>()
        .add_message::<HackerDetectedEvent>()
        .add_systems(
            Update,
            (
                collect_outlets,
                ocpp_attack_system,
                ocpp_system,
                ocpi_system,
                ocpi_attack_system,
            )
                .chain(),
        );
    app
}

pub(super) fn build(app: &mut App, site: SiteId, id: &str) -> Entity {
    let model = ChargerPadType::DCFC150Mixed;
    let charger = Charger {
        id: id.into(),
        tier: ChargerTier::Standard,
        rated_power_kw: model.power_kw(),
        max_power_kw: model.power_kw(),
        leads: Some(model.lead_set()),
        ..default()
    };
    app.world_mut()
        .spawn((charger, BelongsToSite::new(site)))
        .id()
}

pub(super) fn run_to(app: &mut App, seconds: f32) {
    app.world_mut().resource_mut::<GameClock>().total_game_time = seconds;
    app.update();
}

pub(super) fn charger(app: &mut App, id: Entity) -> Mut<'_, Charger> {
    app.world_mut().get_mut::<Charger>(id).unwrap()
}

/// A car takes the lead and charges. Call [`charge`] and [`leave`] next.
fn arrive(app: &mut App, unit: Entity, evcc: &str, head: usize) -> Entity {
    let mut c = charger(app, unit);
    c.mate_connector(head, 10.);
    c.is_charging = true;
    let driver = Driver {
        id: format!("driver-{evcc}"),
        evcc_id: evcc.into(),
        state: DriverState::Charging,
        assigned_charger: Some(unit),
        ..default()
    };
    app.world_mut().spawn(driver).id()
}

fn charge(app: &mut App, unit: Entity, driver: Entity, kwh: f32) {
    let mut d = app.world_mut().get_mut::<Driver>(driver).unwrap();
    d.charge_received_kwh = kwh;
    charger(app, unit).flow.output_kw = 100.;
}

fn leave(app: &mut App, unit: Entity, driver: Entity, price: f32) {
    let mut car = app.world().get::<Driver>(driver).unwrap().clone();
    let mut c = charger(app, unit);
    c.close_meter(&mut car, 0., price, None);
    c.release_connector(0.);
    c.flow.output_kw = 0.;
    app.world_mut().despawn(driver);
}

/// Action, seconds of arrival and payload of one charger's messages.
fn ocpp(app: &App, name: &str) -> Vec<(String, i64, Value)> {
    let rows = app.world().resource::<Ocpp>().log.rows.iter();
    rows.filter(|r| r.charge_point_id == name)
        .map(|r| {
            let frame: Value = serde_json::from_str(&r.msg).unwrap();
            let body = &frame[if r.action.is_empty() { 2 } else { 3 }];
            (r.action.clone(), seconds(app, &r.timestamp), body.clone())
        })
        .collect()
}

fn calls(app: &App, name: &str, action: &str) -> Vec<Value> {
    let rows = ocpp(app, name).into_iter();
    rows.filter(|r| r.0 == action).map(|r| r.2).collect()
}

fn ocpi(app: &App, action: &str) -> Vec<(OcpiLogEntry, Value)> {
    let rows = app.world().resource::<Ocpi>().log.rows.iter();
    rows.filter(|r| r.action == action)
        .map(|r| (r.clone(), serde_json::from_str(&r.msg).unwrap()))
        .collect()
}

fn seconds(app: &App, at: &str) -> i64 {
    let at: DateTime<Utc> = at.parse().unwrap();
    (at - app.world().resource::<Outlets>().epoch).num_seconds()
}

fn near(value: &Value, expected: f64) -> bool {
    (value.as_f64().unwrap() - expected).abs() < 0.001
}

#[test]
fn both_protocols_report_the_same_visit() {
    let mut app = game();
    let unit = build(&mut app, HOME, "chg_01");
    charger(&mut app, unit).total_energy_delivered_kwh = 20.;
    run_to(&mut app, 86_400.);
    let car = arrive(&mut app, unit, "0A0000000001", 1);
    let driver = app.world().get::<Driver>(car).unwrap();
    let arrived = driver.battery().percent();
    let first_minute = driver.battery_after(1.).percent();
    for minute in 1..=3 {
        charge(&mut app, unit, car, minute as f32);
        run_to(&mut app, 86_400. + 60. * minute as f32);
    }
    let charged = app.world().get::<Driver>(car).unwrap().battery().percent();
    assert!(charged > arrived);
    charge(&mut app, unit, car, 3.5);
    leave(&mut app, unit, car, 0.5);
    run_to(&mut app, 86_640.);

    let start = &calls(&app, "chg_01", "StartTransaction")[0];
    let stop = &calls(&app, "chg_01", "StopTransaction")[0];
    assert_eq!(start["idTag"], "VID:0A0000000001");
    assert_eq!(start["connectorId"], 2);
    assert_eq!(start["meterStart"], 20_000);
    assert_eq!(stop["meterStop"], 23_500);
    // The viewer joins both protocols by charger, car and starting time.
    let sessions = ocpi(&app, "Session PUT");
    let (row, session) = &sessions[0];
    assert_eq!(row.charger.as_deref(), Some("chg_01"));
    assert_eq!(row.site, Some(1));
    assert_eq!(session["cdr_token"]["uid"], "0A0000000001");
    assert_eq!(session["connector_id"], "2");
    assert_eq!(seconds(&app, &row.timestamp), 86_400);
    assert_eq!(seconds(&app, start["timestamp"].as_str().unwrap()), 86_400);
    // Both also show the car's battery, but a bill doesn't.
    let readings = calls(&app, "chg_01", "MeterValues");
    let percent = |reading: &Value| reading["meterValue"][0]["sampledValue"][2].clone();
    assert_eq!(percent(&readings[0])["measurand"], "SoC");
    assert_eq!(percent(&readings[0])["value"], first_minute.to_string());
    let last = percent(readings.last().unwrap());
    assert_eq!(last["value"], charged.to_string());
    let periods = &session["charging_periods"][0]["dimensions"];
    assert_eq!(periods[2]["type"], "STATE_OF_CHARGE");
    assert!(near(&periods[2]["volume"], f64::from(arrived)));
    let receipts = ocpi(&app, "CDR POST");
    assert_eq!(receipts.len(), 1);
    assert!(!receipts[0].1.to_string().contains("STATE_OF_CHARGE"));
    let (row, cdr) = &receipts[0];
    assert_eq!(row.session_id.as_deref(), session["id"].as_str());
    assert!(near(&cdr["total_energy"], 3.5));
    assert!(near(&cdr["total_cost"]["before_taxes"], 1.75));
    assert!(near(&cdr["total_time"], 240. / 3600.));
    let status = ocpp(&app, "chg_01").into_iter().rev();
    let mut status = status.filter(|r| r.0 == "StatusNotification");
    assert_eq!(status.next().unwrap().2["status"], "Available");
}

#[test]
fn a_fast_first_frame_still_opens_with_the_battery_on_arrival() {
    let mut app = game();
    let unit = build(&mut app, HOME, "chg_01");
    run_to(&mut app, 86_400.);
    let car = arrive(&mut app, unit, "0A0000000001", 0);
    let battery = |app: &App| app.world().get::<Driver>(car).unwrap().battery().percent();
    let arrived = battery(&app);
    charge(&mut app, unit, car, 5.);
    run_to(&mut app, 86_496.);
    let opening = &ocpi(&app, "Session PUT")[0].1["charging_periods"][0]["dimensions"][2];
    assert!(near(&opening["volume"], f64::from(arrived)));
    // The first minute elapsed before the 96-second frame delivered its charge.
    run_to(&mut app, 86_520.);
    let readings = calls(&app, "chg_01", "MeterValues");
    assert_eq!(readings.len(), 2);
    let sample = |i: usize| &readings[i]["meterValue"][0]["sampledValue"][2]["value"];
    assert_eq!(sample(0), &arrived.to_string());
    assert_eq!(sample(1), &battery(&app).to_string());
    assert!(battery(&app) > arrived);
}

#[test]
fn visits_shorter_than_a_frame_are_still_reported() {
    let mut app = game();
    let unit = build(&mut app, HOME, "chg_01");
    run_to(&mut app, 0.);
    // The first car came and went. The second is charging already.
    let first = arrive(&mut app, unit, "0A0000000001", 0);
    charge(&mut app, unit, first, 1.);
    leave(&mut app, unit, first, 0.5);
    let second = arrive(&mut app, unit, "0A0000000002", 1);
    run_to(&mut app, 60.);
    charge(&mut app, unit, second, 2.);
    leave(&mut app, unit, second, 0.5);
    run_to(&mut app, 120.);
    run_to(&mut app, 180.);
    let starts = calls(&app, "chg_01", "StartTransaction");
    let stops = calls(&app, "chg_01", "StopTransaction");
    let meters: Vec<_> = starts.iter().map(|s| &s["meterStart"]).collect();
    assert_eq!(meters, [0, 1000]);
    let meters: Vec<_> = stops.iter().map(|s| &s["meterStop"]).collect();
    assert_eq!(meters, [1000, 3000]);
    assert_eq!(starts[1]["idTag"], "VID:0A0000000002");
    let cdrs = ocpi(&app, "CDR POST");
    assert!(near(&cdrs[0].1["total_energy"], 1.));
    assert!(near(&cdrs[1].1["total_energy"], 2.));
    assert!(near(&cdrs[1].1["total_cost"]["before_taxes"], 1.));
}

#[test]
fn a_charger_without_a_link_or_power_is_silent_and_reports_its_visits_later() {
    for cut_power in [false, true] {
        let mut app = game();
        let unit = build(&mut app, HOME, "chg_01");
        run_to(&mut app, 0.);
        let car = arrive(&mut app, unit, "0A0000000001", 0);
        charge(&mut app, unit, car, 1.);
        run_to(&mut app, 60.);
        let sent = ocpp(&app, "chg_01").len();
        assert_eq!(calls(&app, "chg_01", "BootNotification").len(), 1);

        let mut c = charger(&mut app, unit);
        if cut_power {
            c.isolated = true;
            c.connectors.interrupted = true;
        } else {
            c.link = LinkState::Offline;
            charge(&mut app, unit, car, 2.);
        }
        leave(&mut app, unit, car, 0.5);
        for minute in 2..20 {
            run_to(&mut app, 60. * minute as f32);
        }
        assert_eq!(ocpp(&app, "chg_01").len(), sent, "cut_power: {cut_power}");
        let point = app.world().resource::<Ocpp>();
        assert_eq!(point.reachable("chg_01"), Some(false));

        let mut c = charger(&mut app, unit);
        c.isolated = false;
        c.link = LinkState::Online;
        run_to(&mut app, 1200.);
        let rows = ocpp(&app, "chg_01");
        let stop = rows.iter().position(|r| r.0 == "StopTransaction").unwrap();
        assert!(stop >= sent);
        assert_eq!(rows[stop].1, 1200);
        let stopped = rows[stop].2["timestamp"].as_str().unwrap();
        assert_eq!(seconds(&app, stopped), 120);
        let energy = if cut_power { 1000 } else { 2000 };
        assert_eq!(rows[stop].2["meterStop"], energy);
        // Only a charger that lost its power registers again.
        let boots = calls(&app, "chg_01", "BootNotification").len();
        assert_eq!(boots, 1 + usize::from(cut_power));
        // OCPI's operator keeps its ledger in the meantime.
        assert_eq!(ocpi(&app, "CDR POST").len(), 1);
    }
}

#[test]
fn a_sold_charger_sends_what_it_stored() {
    for (offline, isolated) in [(false, false), (true, false), (false, true)] {
        let mut app = game();
        let unit = build(&mut app, HOME, "chg_01");
        run_to(&mut app, 0.);
        let car = arrive(&mut app, unit, "0A0000000001", 0);
        charge(&mut app, unit, car, 1.);
        run_to(&mut app, 60.);
        let mut c = charger(&mut app, unit);
        c.isolated = isolated;
        if offline {
            c.link = LinkState::Offline;
        }
        run_to(&mut app, 120.);
        app.world_mut().despawn(unit);
        app.world_mut().despawn(car);
        run_to(&mut app, 180.);
        let stops = calls(&app, "chg_01", "StopTransaction");
        assert_eq!(stops.len(), 1, "offline: {offline}, isolated: {isolated}");
        assert_eq!(stops[0]["meterStop"], 1000);
        assert_eq!(ocpi(&app, "CDR POST").len(), 1);
        let status = ocpi(&app, "EVSE Status").pop().unwrap();
        assert_eq!(status.1["status"], "REMOVED");
        assert_eq!(status.0.charger.as_deref(), Some("chg_01"));
        let point = app.world().resource::<Ocpp>();
        assert_eq!(point.reachable("chg_01"), None);
        assert!(point.ports.iter().all(|p| p.decommissioned_ts.is_some()));

        // A new charger on the same pad can have the same name.
        build(&mut app, HOME, "chg_01");
        run_to(&mut app, 240.);
        let ports = &app.world().resource::<Ocpp>().ports;
        assert_eq!(ports.len(), 4);
        assert!(ports[2].decommissioned_ts.is_none());
    }
}

#[test]
fn a_charger_sold_without_power_modules_never_reports_a_recovery() {
    let mut app = game();
    let unit = build(&mut app, HOME, "chg_01");
    run_to(&mut app, 0.);
    for module in &mut charger(&mut app, unit).rack.modules {
        module.tripped = true;
    }
    run_to(&mut app, 60.);
    let status = calls(&app, "chg_01", "StatusNotification").pop().unwrap();
    assert_eq!(status["status"], "Faulted");
    assert_eq!(status["info"], "All power modules off");
    let sent = calls(&app, "chg_01", "StatusNotification").len();
    app.world_mut().despawn(unit);
    run_to(&mut app, 120.);
    let after = calls(&app, "chg_01", "StatusNotification").split_off(sent);
    assert!(
        after.iter().all(|s| s["status"] != "Available"),
        "{after:?}"
    );
}

#[test]
fn chargers_of_other_sites_have_their_own_names_and_rest() {
    let mut app = game();
    let home = build(&mut app, HOME, "chg_01");
    let away = build(&mut app, SiteId(2), "chg_01");
    build(&mut app, SiteId(9), "unowned");
    run_to(&mut app, 0.);
    let car = arrive(&mut app, home, "0A0000000001", 0);
    charge(&mut app, home, car, 1.);
    // A stored station keeps its last load.
    charger(&mut app, away).is_charging = true;
    charger(&mut app, away).flow.output_kw = 65.;
    run_to(&mut app, 60.);
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .viewed_site_id = Some(SiteId(2));
    charger(&mut app, away).is_charging = false;
    for minute in 2..6 {
        run_to(&mut app, 60. * minute as f32);
    }
    assert!(calls(&app, "s2-chg_01", "StartTransaction").is_empty());
    assert_eq!(calls(&app, "s2-chg_01", "BootNotification").len(), 1);
    let readings = calls(&app, "chg_01", "MeterValues");
    let last = readings.last().unwrap()["meterValue"][0]["sampledValue"].clone();
    assert_eq!(last[0]["value"], "1000.000");
    assert_eq!(last[1]["value"], "0.000");
    assert!(calls(&app, "chg_01", "StopTransaction").is_empty());
    let ports = &app.world().resource::<Ocpp>().ports;
    let of = |name: &'static str| ports.iter().filter(move |p| p.charge_point_id == name);
    assert!(of("chg_01").all(|p| p.location_id == "site-1"));
    let types: Vec<_> = of("s2-chg_01").map(|p| &p.connector_type).collect();
    assert_eq!(types, ["CCS1", "NACS"]);
}

#[test]
fn a_charger_reports_faults_limits_attacks_and_restarts() {
    let mut app = game();
    let unit = build(&mut app, HOME, "chg_01");
    charger(&mut app, unit).profile_kw = Some(90.);
    run_to(&mut app, 0.);
    let limits = |app: &App| {
        let sent = calls(app, "chg_01", "SetChargingProfile").into_iter();
        sent.map(|p| {
            let schedule = &p["csChargingProfiles"]["chargingSchedule"];
            schedule["chargingSchedulePeriod"][0].clone()
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(limits(&app).len(), 1);
    assert_eq!(limits(&app)[0]["limit"].as_f64(), Some(90_000.));
    assert_eq!(limits(&app)[0]["numberPhases"], 3);
    let mut replies = ocpp(&app, "chg_01").into_iter().filter(|r| r.0.is_empty());
    assert!(replies.next_back().unwrap().2["status"] == "Accepted");

    charger(&mut app, unit).current_fault = Some(FaultType::PaymentError);
    run_to(&mut app, 60.);
    let status = calls(&app, "chg_01", "StatusNotification").pop().unwrap();
    // The failed payment terminal still allows authorized token starts.
    assert_eq!(status["status"], "Available");
    assert_eq!(status["errorCode"], "ReaderFailure");
    charger(&mut app, unit).current_fault = None;
    let site_id = HOME;
    let attack_type = crate::components::hacker::HackerAttackType::PriceSlash;
    app.world_mut().write_message(HackerAttackEvent {
        site_id,
        attack_type,
        charger: None,
    });
    run_to(&mut app, 120.);
    let alert = &calls(&app, "chg_01", "DataTransfer")[0];
    assert_eq!(alert["messageId"], "CYBER_PRICE_SLASH");
    assert_eq!(ocpi(&app, "CyberAttack").len(), 1);

    app.world_mut().write_message(RemoteActionResultEvent {
        charger_entity: unit,
        charger_id: "chg_01".into(),
        action: RemoteAction::HardReboot,
        success: true,
    });
    run_to(&mut app, 180.);
    assert_eq!(calls(&app, "chg_01", "BootNotification").len(), 2);
    assert_eq!(limits(&app).len(), 1, "the station keeps its profile");
}

#[test]
fn a_refused_hardware_restart_does_not_send_a_boot_notification() {
    use crate::events::RemoteActionRequestEvent;

    let mut app = game();
    app.add_message::<RemoteActionRequestEvent>().add_systems(
        Update,
        crate::systems::action_system.before(collect_outlets),
    );
    let unit = build(&mut app, HOME, "chg_01");
    run_to(&mut app, 0.);
    charger(&mut app, unit).inject_fault(FaultType::GroundFault, 1.);
    for (time, action) in [
        (60., RemoteAction::SoftReboot),
        (120., RemoteAction::HardReboot),
    ] {
        app.world_mut().write_message(RemoteActionRequestEvent {
            charger_entity: unit,
            action,
        });
        run_to(&mut app, time);
        assert!(!charger(&mut app, unit).is_restarting());
        assert_eq!(
            charger(&mut app, unit).current_fault,
            Some(FaultType::GroundFault)
        );
        assert_eq!(calls(&app, "chg_01", "BootNotification").len(), 1);
    }
}

#[test]
fn a_quiet_charger_sends_heartbeats_and_every_message_gets_a_reply() {
    let mut app = game();
    build(&mut app, HOME, "chg_01");
    build(&mut app, HOME, "chg_02");
    for minute in 0..=60 {
        run_to(&mut app, 60. * minute as f32);
    }
    let rows = ocpp(&app, "chg_01").into_iter();
    let beats: Vec<_> = rows.filter(|r| r.0 == "Heartbeat").map(|r| r.1).collect();
    assert_eq!(beats, (1..=12).map(|n| 300 * n).collect::<Vec<_>>());
    let mut open = HashSet::new();
    let mut used = HashSet::new();
    for row in &app.world().resource::<Ocpp>().log.rows {
        let frame: Value = serde_json::from_str(&row.msg).unwrap();
        let id = frame[1].as_str().unwrap().to_owned();
        if frame[0] == 2 {
            assert!(used.insert(id.clone()), "{id} is used twice");
            open.insert(id);
        } else {
            assert_eq!(frame[0], 3);
            assert!(open.remove(&id), "nobody asked for {id}");
        }
    }
    assert!(open.is_empty(), "{open:?}");
}

#[test]
fn the_log_keeps_every_row_until_its_readers_had_a_frame() {
    let mut log = Log::default();
    let mut read = 0;
    log.rows.extend(0..5_000);
    log.trim();
    assert_eq!(log.rows.len(), MAX_LOG);
    assert_eq!(log.since(&mut read).first(), Some(&3_000));
    log.rows.push(5_000);
    assert_eq!(log.since(&mut read), [5_000]);
    log.take();
    log.rows.push(5_001);
    assert_eq!(log.since(&mut read), [5_001]);
}
