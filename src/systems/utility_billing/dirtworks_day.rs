//! Real site, routing, charging, settlement and feeds. One simulated minute per update.
#[cfg(test)]
use crate::components::{Charger, Transformer};
use crate::{
    components::{ConnectorStandard, PatienceLevel, VehicleType},
    events::TransformerWarningEvent,
    ocpi::{message_gen::*, queue::OcpiMessageQueue},
    ocpp::{message_gen::*, ports_registry::PortsRegistry, queue::OcppMessageQueue},
    openadr::{message_gen::*, queue::OpenAdrMessageQueue},
    resources::*,
    states::{AppState, day_end::report::prepare_day_end_report},
    systems::{
        station::{load_site, station_app},
        *,
    },
};
use bevy::prelude::*;
use serde_json::json;
#[cfg(test)]
use std::io::Write;

fn station() -> App {
    let mut site = load_site(SiteArchetype::Dirtworks);
    site.grid.transformers[0].kva = 2500.;
    for y in [7, 11] {
        site.grid.place_solar(0, y).unwrap();
    }
    for x in [0, 2] {
        site.grid.place_battery(x, 13).unwrap();
    }
    site.bess_state
        .add_capacity(site.grid.total_battery_kwh, site.grid.total_battery_kw);
    site.bess_state.mode = BessMode::GridExport;
    site.service_strategy.solar_export_policy = SolarExportPolicy::ExcessOnly;
    site.demand_state.enabled = false;
    use VehicleType::*;
    let trucks = [
        (HaulTruck, 350.),
        (WheelLoader, 135.),
        (Excavator, 160.),
        (Bulldozer, 150.),
    ];
    for (i, hour) in [
        0., 0.4, 1.5, 3., 4., 5., 6., 7., 8., 8.5, 10., 14., 15., 15.4, 16., 17., 17.1, 17.2, 18.,
        19., 20., 21., 21.5, 22.,
    ]
    .into_iter()
    .enumerate()
    {
        let (vehicle, charge_needed_kwh) = trucks[i % 4];
        site.driver_schedule.drivers.push(DriverData {
            max_charge_kw: None,
            id: format!("pit-{i:02}"),
            evcc_id: Some(format!("{:012X}", i + 1)),
            inlet: Some(ConnectorStandard::Mcs),
            vehicle,
            vehicle_name: format!("{vehicle:?}"),
            arrival_time: hour * 3600.,
            target_charger: None,
            patience: PatienceLevel::High,
            charge_needed_kwh,
            notes: String::new(),
        });
    }
    let mut app = station_app(
        site,
        &[4, 8, 12].map(|x| ((x, 10), ChargerPadType::MCS1000)),
        24,
        GameSpeed::Normal,
    );
    app.world_mut()
        .resource_mut::<AmbientTrafficTimer>()
        .timer
        .pause();
    app.insert_resource(ScriptRandom(rand::SeedableRng::seed_from_u64(42)))
        .init_resource::<TransformerSyncRevision>()
        .init_resource::<PortsRegistry>()
        .init_resource::<OcppMessageQueue>()
        .init_resource::<OcpiMessageQueue>()
        .init_resource::<OpenAdrMessageQueue>()
        .init_resource::<CarbonCreditMarket>()
        .init_resource::<AchievementState>()
        .add_message::<TransformerWarningEvent>()
        .add_systems(PreUpdate, sync_transformers_with_grid)
        .add_systems(
            Update,
            (
                power_system.in_set(GameSystemSet::PowerUpdate),
                (
                    ocpp_boot_system,
                    ocpp_heartbeat_system,
                    ocpp_start_transaction_system,
                    ocpp_stop_transaction_system,
                    ocpp_status_system,
                    ocpp_meter_values_system,
                    ocpp_charging_profile_system,
                )
                    .chain()
                    .after(day_ending_system),
                (
                    ocpi_location_system,
                    ocpi_session_start_system,
                    ocpi_session_update_system,
                    ocpi_cdr_system,
                    ocpi_tariff_system,
                )
                    .chain()
                    .after(day_ending_system),
                (
                    openadr_program_system,
                    openadr_register_system,
                    openadr_solar_telemetry_system,
                    openadr_bess_telemetry_system,
                    openadr_grid_telemetry_system,
                    openadr_event_system,
                    openadr_event_response_system,
                    openadr_export_event_system,
                    openadr_customer_price_system,
                    openadr_bess_grid_export_system,
                )
                    .chain()
                    .after(utility_billing_system),
            ),
        );
    app
}

/// Advance exactly the same scripted day in the example and regression test.
fn run(mut observe: impl FnMut(usize, &mut World)) -> (App, f32) {
    let mut app = station();
    let opening = app.world().resource::<GameState>().cash;
    for minute in 1..=2300 {
        let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
        let site = sites.active_site_mut().unwrap();
        site.grid_events.active_event =
            if (721..=750).contains(&minute) || (1081..=1140).contains(&minute) {
                Some(GridEventType::Brownout)
            } else {
                None
            };
        app.update();
        let w = app.world_mut();
        observe(minute, w);
        if matches!(
            w.resource::<NextState<AppState>>(),
            NextState::Pending(AppState::DayEnd)
        ) {
            break;
        }
    }
    let w = app.world_mut();
    let mut close = Schedule::default();
    close.add_systems((ocpp_day_end_system, prepare_day_end_report).chain());
    close.run(w);
    (app, opening)
}

#[cfg(feature = "headless")]
pub fn dirtworks_report() -> serde_json::Value {
    let mut intervals = 0;
    let mut transactions = 0;
    let mut stops = 0;
    let mut cdrs = 0;
    let (app, opening) = run(|_, w| {
        if !w.resource::<GameClock>().energy_closed() {
            intervals += 1;
        }
        for line in w.resource_mut::<OcppMessageQueue>().event_log.drain(..) {
            transactions += usize::from(line.action == "StartTransaction");
            stops += usize::from(line.action == "StopTransaction");
        }
        cdrs += w
            .resource_mut::<OcpiMessageQueue>()
            .event_log
            .drain(..)
            .filter(|l| l.action == "CDR POST")
            .count();
        w.resource_mut::<OpenAdrMessageQueue>().event_log.clear();
    });
    let game = app.world().resource::<GameState>();
    json!({"intervals":intervals,"starts":transactions,"stops":stops,"cdrs":cdrs,"record":game.daily_history.records.last(),"opening":opening,"cash":game.cash,"balanced":game.ledger.is_balanced(),"cash_ok":game.ledger.verify_cash(game.cash).is_ok()})
}

#[test]
fn dirtworks_full_day() {
    let mut out = std::env::var_os("KW_DAY_TRACE")
        .map(|path| std::io::BufWriter::new(std::fs::File::create(path).unwrap()));
    let mut minutes = 0;
    let mut starts = std::collections::HashMap::new();
    let mut transactions = 0;
    let mut wh = 0;
    let mut purchases = 0.;
    let mut credits = 0.;
    let mut sales = 0.;
    let mut readings = std::collections::VecDeque::new();
    let mut peak = 0_f64;
    let (app, opening) = run(|minute, w| {
        let mut chargers = w.query::<&Charger>();
        let mut transformers = w.query::<&Transformer>();
        let ocpp = std::mem::take(&mut w.resource_mut::<OcppMessageQueue>().event_log);
        let adr = std::mem::take(&mut w.resource_mut::<OpenAdrMessageQueue>().event_log);
        let ocpi = std::mem::take(&mut w.resource_mut::<OcpiMessageQueue>().event_log);
        let clock = w.resource::<GameClock>();
        let game = w.resource::<GameState>();
        let site = w.resource::<MultiSiteManager>().active_site().unwrap();
        let m = &site.utility_meter;
        let sample = m
            .latest(clock.total_game_time)
            .filter(|_| !clock.energy_closed());
        let bank: f32 = transformers.iter(w).map(|t| t.current_load_kva).sum();
        if let Some(sample) = sample {
            minutes += 1;
            assert_eq!(sample.seconds, 60.);
            let grid = sample.grid;
            assert!((grid.gross_load_kva - bank).abs() < 0.001);
            assert!(grid.current_kva <= sample.limit_kva + 0.001);
            assert!(m.energy.residual_kwh().abs() < 0.001);
            let mut telemetry = 0;
            for line in &adr {
                if !line.action.ends_with(" Telemetry") {
                    continue;
                }
                telemetry += 1;
                let data: serde_json::Value = serde_json::from_str(&line.msg).unwrap();
                let payloads = data["resources"][0]["intervals"][0]["payloads"]
                    .as_array()
                    .unwrap();
                let get = |name: &str| {
                    payloads.iter().find(|v| v["type"] == name).unwrap()["values"][0]
                        .as_f64()
                        .unwrap()
                };
                match line.action.as_str() {
                    "Grid Telemetry" => {
                        let kw = get("NET_IMPORT_KW");
                        assert_eq!(kw, f64::from(grid.current_kw));
                        assert_eq!(get("VEHICLE_KW"), f64::from(grid.vehicle_kw));
                        assert_eq!(get("IMPORT_LIMIT_KVA"), f64::from(sample.limit_kva));
                        let hours = get("INTERVAL_SECONDS") / 3600.;
                        purchases += kw * hours * get("IMPORT_RATE");
                        credits += get("EXPORT_KW") * hours * get("EXPORT_RATE");
                        readings.push_back(kw);
                        if readings.len() == 15 {
                            peak = peak.max(readings.iter().sum::<f64>() / 15.);
                            readings.pop_front();
                        }
                        assert!((peak - get("PEAK_DEMAND_KW")).abs() < 0.001);
                    }
                    "Solar Telemetry" => assert_eq!(get("GENERATION_KW"), f64::from(grid.solar_kw)),
                    "BESS Telemetry" => assert_eq!(get("POWER_KW"), f64::from(grid.bess_kw)),
                    _ => unreachable!(),
                }
            }
            assert_eq!(telemetry, 3);
        } else {
            assert!(clock.energy_closed());
            assert_eq!(bank, 0.);
            assert_eq!(site.grid_import.current_kw, 0.);
            assert!(!adr.iter().any(|l| l.action.ends_with(" Telemetry")));
        }
        for line in &ocpp {
            if !matches!(line.action.as_str(), "StartTransaction" | "StopTransaction") {
                continue;
            }
            let msg: serde_json::Value = serde_json::from_str(&line.msg).unwrap();
            if line.action == "StartTransaction" {
                let start = msg[3]["meterStart"].as_i64().unwrap();
                assert!(starts.insert(line.charge_point_id.clone(), start).is_none());
            } else {
                let start = starts.remove(&line.charge_point_id).unwrap();
                wh += msg[3]["meterStop"].as_i64().unwrap() - start;
                transactions += 1;
            }
        }
        for msg in ocpi.iter().filter(|l| l.action == "CDR POST") {
            let cdr: serde_json::Value = serde_json::from_str(&msg.msg).unwrap();
            assert_eq!(cdr["cdr_location"]["connector_standard"], "MCS");
            sales += cdr["total_cost"]["before_taxes"].as_f64().unwrap();
        }
        if let Some(file) = &mut out {
            let units:Vec<_>=chargers.iter(w).map(|c|json!({"unit":c.id,"input":c.flow.input_kw,"kva":c.flow.input_kva,"out":c.flow.output_kw,
          "billed":c.total_energy_delivered_kwh,"paid":c.total_revenue,"count":c.session_count})).collect();
            writeln!(file,"{}",json!({"minute":minute,"t":clock.total_game_time,"ending":clock.day_ending,"dt":sample.map(|s|s.seconds),
             "limit":site.dispatch_limit_kva(),"grid":site.grid_import,"bank":bank,"soc":site.bess_state.soc_kwh,"energy":m.energy,
             "peak":m.peak_demand_kw,"avg":m.current_avg_kw,"cost":m.total_energy_cost,"credit":m.total_export_revenue,
             "sales":game.total_energy_delivered_kwh,"cash":game.cash,"units":units,"ocpp":ocpp,"ocpi":ocpi,"adr":adr})).unwrap();
        }
    });
    let w = app.world();
    let game = w.resource::<GameState>();
    let record = game.daily_history.records.last().unwrap();
    let summary = json!({"record":record,"opening":opening,"cash":game.cash,"journal_cash":game.ledger.cash_balance().to_string(),"profit":record.net_profit(),"sessions":game.sessions_completed,"failed":game.sessions_failed,"ledger":game.ledger.is_balanced(),"cash_ok":game.ledger.verify_cash(game.cash).is_ok(),"ocpp":w.resource::<OcppMessageQueue>().event_log});
    if let Some(file) = &mut out {
        writeln!(file, "{summary}").unwrap();
    }
    println!(
        "closing cash {} -> {} profit {} revenue {} sessions {} failed {} financials {:?}",
        opening,
        game.cash,
        record.net_profit(),
        record.total_revenue(),
        game.sessions_completed,
        game.sessions_failed,
        record.financials
    );
    #[cfg(feature = "headless")]
    {
        let independent = dirtworks_report();
        assert_eq!(independent["record"], json!(record));
        assert_eq!(independent["cash"], json!(game.cash));
        assert_eq!(independent["intervals"], 1440);
        for key in ["starts", "stops", "cdrs"] {
            assert_eq!(independent[key], transactions);
        }
    }
    assert!(game.ledger.is_balanced());
    game.ledger.verify_cash(game.cash).unwrap();
    assert_eq!(minutes, 1440);
    assert!(starts.is_empty());
    assert_eq!(transactions, game.sessions_completed);
    assert!(transactions > 0);
    let energy = record.energy;
    assert_eq!(energy.seconds, 86400.);
    assert!(energy.solar > 0. && energy.storage_loss > 0.);
    assert!(energy.battery_export > 0.);
    assert_eq!(energy.open, 0.);
    assert!((wh as f64 / 1000. - energy.vehicle).abs() < 0.005);
    let f = &record.financials;
    assert!((sales - f64::from(f.charging_revenue)).abs() < 0.001);
    assert!((purchases - f64::from(f.energy_cost)).abs() < 0.006);
    assert!((credits - f64::from(f.solar_export_revenue + f.battery_export_revenue)).abs() < 0.006);
    assert!((peak * 15. / 30. - f64::from(f.demand_charge)).abs() < 0.006);
    assert_eq!(f.maintenance, 240.);
    assert!(matches!(
        w.resource::<NextState<AppState>>(),
        NextState::Pending(AppState::DayEnd)
    ));
}
