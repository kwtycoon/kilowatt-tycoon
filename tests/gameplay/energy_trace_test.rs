//! End-to-end checks across the utility meter, outlet, settlement and local protocol queues.
#![cfg(all(feature = "ocpp", feature = "ocpi", feature = "openadr"))]
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, ChargePlan, Charger, ChargerTier, ConnectorStandard, Driver, DriverState,
        LeadSet, VehicleMovement, VehicleType,
    },
    events::*,
    openadr::{OpenAdrMessageQueue, openadr_system},
    protocols::{
        Outlets, collect_outlets,
        ocpi::{Ocpi, ocpi_system},
        ocpp::{Ocpp, ocpp_system},
    },
    resources::*,
    systems::*,
};
use kwt_engine::control::OutletControl;
use serde_json::Value;
fn setup(export: Option<SolarExportPolicy>, event: bool) -> App {
    let mut app = App::new();
    let id = SiteId(1);
    let mut site = SiteState::new(
        id,
        SiteArchetype::Dirtworks,
        "a".into(),
        2500.,
        1.,
        1,
        (30, 20),
    );
    site.grid.place_transformer(2, 2, 2500.).unwrap();
    if let Some(policy) = export {
        site.service_strategy.solar_export_policy = policy;
        site.grid.total_solar_kw = 20.;
        site.grid.total_battery_kwh = 200.;
        site.grid.total_battery_kw = 60.;
        site.bess_state.add_capacity(200., 60.);
        site.bess_state.mode = BessMode::GridExport;
    }
    if event {
        site.challenge_level = 3;
        site.grid_events.active_event = Some(GridEventType::Brownout);
    }
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(id, site);
    sites.viewed_site_id = Some(id);
    let mut time = Time::<()>::default();
    time.advance_by(std::time::Duration::from_secs_f64(1. / 48.));
    let mut clock = GameClock::default();
    clock.set_speed(GameSpeed::Fast);
    clock.game_time = 0.;
    app.insert_resource(sites)
        .insert_resource(time)
        .insert_resource(clock)
        .init_resource::<SiteConfig>()
        .init_resource::<GameState>()
        .init_resource::<EnvironmentState>()
        .init_resource::<PlayerProfile>()
        .init_resource::<TechnicianState>()
        .init_resource::<Assets<Image>>()
        .init_resource::<ImageAssets>()
        .add_message::<ChargerFaultEvent>()
        .add_message::<DriverLeftEvent>()
        .add_message::<RemoteActionResultEvent>()
        .add_message::<ChargingCompleteEvent>()
        .init_resource::<FleetContractManager>()
        .init_resource::<Outlets>()
        .init_resource::<Ocpp>()
        .init_resource::<Ocpi>()
        .init_resource::<OpenAdrMessageQueue>()
        .init_resource::<CarbonCreditMarket>()
        .add_systems(
            Update,
            (
                (
                    power_dispatch_system,
                    charging_system,
                    utility_billing_system,
                )
                    .chain(),
                collect_outlets,
                ocpp_system,
                ocpi_system,
                openadr_system,
            )
                .chain(),
        );
    app
}
fn add_mcs(app: &mut App, kwh: f32, i: i32) -> (Entity, Entity) {
    let tag = || BelongsToSite::new(SiteId(1));
    let mut c = Charger {
        id: format!("chg_{i}"),
        leads: Some(LeadSet::single(ConnectorStandard::Mcs)),
        tier: ChargerTier::Premium,
        rated_power_kw: 1000.,
        max_power_kw: 1000.,
        session_start_game_time: Some(0.),
        is_charging: true,
        requested_power_kw: 1000.,
        connector_jam_chance: 0.,
        ..default()
    };
    c.mate_connector(0, 10.);
    let unit = app
        .world_mut()
        .spawn((c, tag(), GlobalTransform::default()))
        .id();
    let d = Driver {
        evcc_id: "000000000009".into(),
        assigned_charger: Some(unit),
        state: DriverState::Charging,
        // Takes the full megawatt until it is 70% charged.
        vehicle_type: VehicleType::Semi,
        vehicle_name: "Tesla Semi".into(),
        arrival_soc: Some(0.2),
        inlet: Some(ConnectorStandard::Mcs),
        charge_needed_kwh: kwh,
        ..default()
    };
    (unit, app.world_mut().spawn((d, tag())).id())
}
fn step(app: &mut App) {
    // In the game a charger stands there before its first car charges.
    let world = app.world_mut();
    world.run_system_once(collect_outlets).unwrap();
    world.run_system_once(ocpp_system).unwrap();
    world.run_system_once(ocpi_system).unwrap();
    let mut clock = app.world_mut().resource_mut::<GameClock>();
    clock.game_time += 60.;
    clock.total_game_time += 60.;
    app.update();
}

fn site(app: &App) -> &SiteState {
    app.world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap()
}

fn configure(app: &mut App, edit: impl FnOnce(&mut SiteState)) {
    edit(
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .owned_sites
            .get_mut(&SiteId(1))
            .unwrap(),
    );
}

fn close_day(app: &mut App) -> DailyFinancials {
    let mut game = app.world().resource::<GameState>().clone();
    game.flush_site_costs(
        &mut app
            .world_mut()
            .resource_mut::<MultiSiteManager>()
            .owned_sites,
    );
    assert!(game.ledger.is_balanced());
    game.ledger.verify_cash(game.cash).unwrap();
    game.ledger.daily_totals(game.ledger.current_date)
}

fn signal(app: &App, action: &str) -> Vec<f64> {
    app.world()
        .resource::<OpenAdrMessageQueue>()
        .event_log
        .iter()
        .filter(|l| l.action == action)
        .map(|l| {
            serde_json::from_str::<Value>(&l.msg).unwrap()["intervals"][0]["payloads"][0]["values"]
                [0]
            .as_f64()
            .unwrap()
        })
        .collect()
}

#[test]
fn opening_and_delayed_sales_cost_the_same_for_both_demand_windows() {
    for minutes in [15, 30] {
        for idle in [0, minutes] {
            let mut app = setup(None, false);
            configure(&mut app, |s| {
                s.site_energy_config.demand_window_seconds = minutes as f32 * 60.
            });
            for _ in 0..idle {
                step(&mut app);
            }
            add_mcs(&mut app, 40., 1);
            for _ in 0..minutes {
                step(&mut app);
            }
            let meter = &site(&app).utility_meter;
            assert!((meter.peak_demand_kw - 2500. / minutes as f32).abs() < 0.001);
            assert!((meter.energy.imported - 40. / 0.96).abs() < 0.0001);
            assert!(meter.energy.residual_kwh().abs() < 0.0001);
            assert!(meter.energy.unsettled_kwh() < 0.0001);
            assert!((meter.energy.settled - 40.).abs() < 0.0001);
            let totals = close_day(&mut app);
            assert!((totals.demand_charge - 1250. / minutes as f32).abs() < 0.006);
            assert_eq!(totals.charging_revenue, 18.);
        }
    }
}

#[test]
fn one_tick_and_interrupted_sales_each_close_exactly_once() {
    for (requested, delivered, cost) in [(12., 12., 5.4), (100., 16., 7.2)] {
        let mut app = setup(None, false);
        let (unit, _) = add_mcs(&mut app, requested, 1);
        let opening = app.world().resource::<GameState>().cash;
        step(&mut app);
        if requested > delivered {
            app.world_mut()
                .get_mut::<Charger>(unit)
                .unwrap()
                .connectors
                .interrupted = true;
            step(&mut app);
        }
        step(&mut app);
        let messages: Vec<_> = app
            .world()
            .resource::<Ocpp>()
            .log
            .rows
            .iter()
            .filter(|l| matches!(l.action.as_str(), "StartTransaction" | "StopTransaction"))
            .map(|l| serde_json::from_str::<Value>(&l.msg).unwrap())
            .collect();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0][2], "StartTransaction");
        assert_eq!(messages[0][3]["meterStart"], 0);
        assert_eq!(messages[1][2], "StopTransaction");
        assert_eq!(messages[1][3]["meterStop"], (delivered * 1000.) as u32);
        let records: Vec<_> = app
            .world()
            .resource::<Ocpi>()
            .log
            .rows
            .iter()
            .filter(|l| l.action == "CDR POST")
            .collect();
        assert_eq!(records.len(), 1);
        let cdr: Value = serde_json::from_str(&records[0].msg).unwrap();
        assert!((cdr["total_energy"].as_f64().unwrap() - f64::from(delivered)).abs() < 0.0001);
        assert!((cdr["total_cost"]["before_taxes"].as_f64().unwrap() - cost).abs() < 0.0001);
        assert!((site(&app).utility_meter.energy.settled - f64::from(delivered)).abs() < 0.0001);
        let game = app.world().resource::<GameState>();
        let completed = i32::from(requested == delivered);
        assert_eq!(game.sessions_completed, completed);
        assert_eq!(site(&app).sessions_today, completed);
        assert!((site(&app).total_revenue - cost as f32).abs() < 0.0001);
        assert_eq!(game.cash, opening + cost as f32);
        game.ledger.verify_cash(game.cash).unwrap();
        assert_eq!(close_day(&mut app).charging_revenue, cost as f32);
    }
}

#[test]
fn a_driver_giving_up_posts_one_partial_sale_and_one_failure() {
    for limit in [0., 30.] {
        let mut app = setup(None, false);
        let (unit, car) = add_mcs(&mut app, 200., 1);
        let opening = app.world().resource::<GameState>().cash;
        app.world_mut().get_mut::<Driver>(car).unwrap().plan = Some(ChargePlan::new(30.));
        step(&mut app);
        app.world_mut().entity_mut(unit).insert(OutletControl {
            ceiling_kw: Some(limit),
            ..default()
        });
        step(&mut app);
        assert!(app.world().get::<Charger>(unit).unwrap().receipt.is_none());
        step(&mut app);
        step(&mut app);
        let d = app.world().get::<Driver>(car).unwrap();
        assert_eq!(d.state, DriverState::LeftAngry);
        assert_eq!(d.unbilled_kwh(), 0.);
        let c = app.world().get::<Charger>(unit).unwrap();
        let r = c.receipt.as_ref().unwrap();
        assert!(r.interrupted && r.revenue > 0.);
        assert_eq!((r.serial, c.session_count), (1, 0));
        assert_eq!(r.energy_kwh, d.charge_received_kwh);
        assert_eq!(
            site(&app).utility_meter.energy.settled,
            f64::from(r.energy_kwh)
        );
        assert_eq!(site(&app).sessions_today, 0);
        let game = app.world().resource::<GameState>();
        assert_eq!((game.sessions_completed, game.sessions_failed), (0, 1));
        assert_eq!(game.cash, opening + r.revenue);
        let records: Vec<_> = app
            .world()
            .resource::<Ocpi>()
            .log
            .rows
            .iter()
            .filter(|l| l.action == "CDR POST")
            .collect();
        assert_eq!(records.len(), 1);
        let cdr: Value = serde_json::from_str(&records[0].msg).unwrap();
        assert!((cdr["total_energy"].as_f64().unwrap() - f64::from(r.energy_kwh)).abs() < 0.0001);
    }
}

#[test]
fn impatience_settles_only_the_drivers_own_meter() {
    let mut app = setup(None, false);
    app.add_systems(
        Update,
        patience_system
            .after(charging_system)
            .before(utility_billing_system),
    );
    let (unit, car) = add_mcs(&mut app, 200., 1);
    let opening = app.world().resource::<GameState>().cash;
    app.world_mut().entity_mut(car).insert((
        VehicleMovement::default(),
        FleetVehicle {
            contract_id: "fleet".into(),
            contracted_price_per_kwh: 0.25,
            company_color: Color::WHITE,
            service_from: 0.,
            outcome_recorded: false,
        },
    ));
    app.world_mut().spawn((
        Driver {
            assigned_charger: Some(unit),
            state: DriverState::Queued,
            patience: 0.,
            ..default()
        },
        VehicleMovement::default(),
        BelongsToSite::new(SiteId(1)),
    ));
    step(&mut app);
    let c = app.world().get::<Charger>(unit).unwrap();
    assert!(c.is_charging && c.receipt.is_none());
    assert_eq!(app.world().resource::<GameState>().cash, opening);
    app.world_mut().get_mut::<Driver>(car).unwrap().patience = 0.;
    step(&mut app);
    let departure = app
        .world()
        .resource::<Messages<DriverLeftEvent>>()
        .iter_current_update_messages()
        .find(|e| e.driver_entity == car)
        .unwrap();
    assert!(departure.angry);
    let paid = departure.revenue;
    assert!((paid - 8.).abs() < 0.0001);
    step(&mut app);
    let c = app.world().get::<Charger>(unit).unwrap();
    let r = c.receipt.as_ref().unwrap();
    assert!(r.interrupted && !c.is_charging);
    assert_eq!((r.serial, r.revenue), (1, paid));
    assert!((r.energy_kwh - 32.).abs() < 0.0001);
    assert_eq!(r.contract.as_deref(), Some("fleet"));
    let game = app.world().resource::<GameState>();
    assert_eq!((game.sessions_completed, game.sessions_failed), (0, 2));
    assert_eq!(game.cash, opening + 8.);
    assert_eq!(
        site(&app).utility_meter.energy.settled,
        f64::from(r.energy_kwh)
    );
    assert_eq!(close_day(&mut app).charging_revenue, 8.);
}

#[test]
fn battery_export_at_night_is_credited_only_to_storage() {
    for policy in [SolarExportPolicy::Never, SolarExportPolicy::MaxExport] {
        let mut app = setup(Some(policy), true);
        step(&mut app);
        let energy = site(&app).utility_meter.energy;
        assert!((energy.battery_export - 1.).abs() < 0.0001);
        assert_eq!(energy.solar_export, 0.);
        assert!(energy.residual_kwh().abs() < 0.0001);
        assert_eq!(signal(&app, "BESS Grid Export"), vec![60.]);
        assert!(signal(&app, "Solar Export").is_empty());
        let totals = close_day(&mut app);
        assert_eq!(totals.solar_export_revenue, 0.);
        assert_eq!(totals.battery_export_revenue, 0.32);
    }
}

#[test]
fn solar_charging_loss_and_curtailment_reconcile() {
    let mut app = setup(Some(SolarExportPolicy::Never), false);
    configure(&mut app, |s| {
        s.bess_state.mode = BessMode::PeakShaving;
        s.bess_state.soc_kwh = 199.95;
    });
    app.world_mut().resource_mut::<GameClock>().game_time = 12. * 3600.;
    step(&mut app);
    let energy = site(&app).utility_meter.energy;
    assert!(
        energy.storage_loss > 0. && energy.curtailed > 0.,
        "{energy:?}"
    );
    assert_eq!(energy.solar_export, 0.);
    assert!(energy.residual_kwh().abs() < 0.0001);
}

#[test]
fn brownout_profile_price_and_demand_limit_follow_dispatch() {
    let mut app = setup(None, true);
    add_mcs(&mut app, 150., 1);
    add_mcs(&mut app, 150., 2);
    step(&mut app);
    let meter = &site(&app).utility_meter;
    assert!((meter.total_energy_cost - 7.125).abs() < 0.001);
    assert_eq!(site(&app).grid_import.current_kva, 1500.);
    assert_eq!(signal(&app, "Demand Limit"), vec![1500.]);
    let mut profiles = 0;
    for l in &app.world().resource::<Ocpp>().log.rows {
        if l.action == "SetChargingProfile" {
            profiles += 1;
            let msg: Value = serde_json::from_str(&l.msg).unwrap();
            assert_eq!(
                msg[3]["csChargingProfiles"]["chargingSchedule"]["chargingSchedulePeriod"][0]["limit"],
                1000000
            );
        }
    }
    assert_eq!(profiles, 2);
    configure(&mut app, |s| s.grid_events.active_event = None);
    step(&mut app);
    let prices = signal(&app, "Price Signal");
    assert_eq!(prices.len(), 2);
    assert!((prices[0] - 0.30).abs() < 0.0001 && (prices[1] - 0.12).abs() < 0.0001);
}

#[test]
fn crossing_a_tariff_edge_splits_the_interval() {
    let mut app = setup(None, false);
    app.world_mut().resource_mut::<GameClock>().game_time = 9. * 3600. - 30.;
    configure(&mut app, |s| {
        let pricing = &mut s.service_strategy.pricing;
        pricing.mode = PricingMode::TouLinked;
        pricing.tou.off_peak_price = 0.30;
        pricing.tou.on_peak_price = 0.60;
    });
    add_mcs(&mut app, 40., 1);
    step(&mut app);
    let meter = &site(&app).utility_meter;
    assert!((meter.on_peak_kwh - 1000. / 120.).abs() < 0.001);
    assert!((meter.off_peak_kwh - 1000. / 120.).abs() < 0.001);
    assert!((meter.total_energy_cost - 1000. / 120. * (0.12 + 0.28)).abs() < 0.001);
    step(&mut app);
    step(&mut app);
    // Eight kWh off-peak and 32 on-peak. A final-rate repricing would charge $24.
    let log = &app.world().resource::<Ocpi>().log.rows;
    let cdr = log.iter().find(|r| r.action == "CDR POST").unwrap();
    let cdr: Value = serde_json::from_str(&cdr.msg).unwrap();
    assert_eq!(cdr["total_cost"]["before_taxes"], 21.6);
    // A partner arrives at the same amount from the periods and their tariffs.
    let periods = cdr["charging_periods"].as_array().unwrap();
    let tariffs = cdr["tariffs"].as_array().unwrap();
    assert_eq!(periods.len(), 2);
    let sum: f64 = periods
        .iter()
        .map(|p| {
            let tariff = tariffs.iter().find(|t| t["id"] == p["tariff_id"]).unwrap();
            let price = &tariff["elements"][0]["price_components"][0]["price"];
            p["dimensions"][0]["volume"].as_f64().unwrap() * price.as_f64().unwrap()
        })
        .sum();
    assert!((sum - 21.6).abs() < 0.0001);
    assert_eq!(close_day(&mut app).charging_revenue, 21.60);
}

#[test]
fn advertised_rates_follow_site_hours_and_exclude_operator_costs() {
    let mut app = setup(None, false);
    configure(&mut app, |s| {
        s.site_energy_config = SiteEnergyConfig::scooter_hub();
        s.service_strategy.pricing.mode = PricingMode::TouLinked;
    });
    let idle = (Charger::default(), BelongsToSite::new(SiteId(1)));
    app.world_mut().spawn(idle);
    let mut expected = vec![];
    for hour in [1., 2., 12.] {
        app.world_mut().resource_mut::<GameClock>().game_time = hour * 3600.;
        step(&mut app);
        let now = app.world().resource::<GameClock>().game_time;
        expected.push(f64::from(site(&app).customer_price(now)));
    }
    // The second hour has the same price, so there is nothing to publish.
    assert_eq!(expected.remove(0), expected[0]);
    let log = &app.world().resource::<Ocpi>().log.rows;
    let rates: Vec<_> = log
        .iter()
        .filter(|l| l.action == "Tariff PUT")
        .map(|l| {
            let tariff: Value = serde_json::from_str(&l.msg).unwrap();
            tariff["elements"][0]["price_components"][0]["price"]
                .as_f64()
                .unwrap()
        })
        .collect();
    assert_eq!(rates.len(), 2);
    assert!(
        rates
            .iter()
            .zip(&expected)
            .all(|(a, b)| (a - b).abs() < 0.0001)
    );
    assert_eq!(
        log.iter().filter(|l| l.action == "Tariff DELETE").count(),
        1
    );
}

#[test]
fn outlet_reports_its_register_and_ignores_inactive_site_readings() {
    let mut app = setup(None, false);
    let (_, car) = add_mcs(&mut app, 40., 1);
    let other = SiteId(2);
    let mut idle = SiteState::new(
        other,
        SiteArchetype::ParkingLot,
        "idle".into(),
        100.,
        1.,
        1,
        (16, 13),
    );
    idle.grid_import.current_kw = 65.;
    app.world_mut()
        .resource_mut::<MultiSiteManager>()
        .owned_sites
        .insert(other, idle);
    app.world_mut().spawn((
        Charger {
            id: "secondary".into(),
            is_charging: true,
            current_power_kw: 65.,
            ..default()
        },
        BelongsToSite::new(other),
    ));
    step(&mut app);
    let energy = site(&app).utility_meter.energy;
    assert!((energy.open - 16.).abs() < 0.0001);
    assert!(energy.unbilled_kwh() < 0.0001);
    let log = &app.world().resource::<Ocpp>().log.rows;
    let meter = log.iter().rfind(|l| l.action == "MeterValues").unwrap();
    let payload = serde_json::from_str::<Value>(&meter.msg).unwrap();
    let reading = &payload[3]["meterValue"][0]["sampledValue"];
    for (i, expected) in [(0, 16_000.), (1, 960_000.)] {
        let value: f64 = reading[i]["value"].as_str().unwrap().parse().unwrap();
        assert!((value - expected).abs() < 0.1, "{value}");
    }
    // The battery, not the share of what this driver came for.
    assert_eq!(reading[2]["measurand"], "SoC");
    let visit = app.world().get::<Driver>(car).unwrap();
    assert_eq!(reading[2]["value"], visit.battery().percent().to_string());
    assert!(!log.iter().any(|l| matches!(
        l.action.as_str(),
        "SetChargingProfile" | "StartTransaction" | "MeterValues"
    ) && l.charge_point_id.contains("secondary")));
    let reports: Vec<_> = app
        .world()
        .resource::<OpenAdrMessageQueue>()
        .event_log
        .iter()
        .filter(|l| l.action == "Grid Telemetry")
        .collect();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].msg.contains("grid-site-1"));
    assert_eq!(
        app.world()
            .resource::<MultiSiteManager>()
            .get_site(other)
            .unwrap()
            .utility_meter
            .energy
            .seconds,
        0.
    );
}

#[test]
fn the_same_sale_reconciles_on_every_connector_and_ac_or_dc_nacs() {
    use ChargerPadType::*;
    use ConnectorStandard::*;
    for (pad, inlet, head, vehicle) in [
        (L2, Ccs1, 0, VehicleType::Sedan), // J1772 fits a CCS1 vehicle's AC inlet.
        (L2Nacs, Nacs, 0, VehicleType::Sedan),
        (DCFC150Mixed, Ccs1, 0, VehicleType::Sedan),
        (DCFC150Mixed, Nacs, 1, VehicleType::Sedan),
        (MCS1000, Mcs, 0, VehicleType::HaulTruck),
    ] {
        let mut app = setup(None, false);
        let (unit, driver) = add_mcs(&mut app, 1., 1);
        {
            let mut c = app.world_mut().get_mut::<Charger>(unit).unwrap();
            c.charger_type = pad.to_charger_type();
            c.tier = pad.tier();
            c.rated_power_kw = pad.power_kw();
            c.max_power_kw = pad.power_kw();
            c.requested_power_kw = pad.power_kw();
            c.leads = Some(pad.lead_set());
            c.connectors = default();
            c.mate_connector(head, 10.);
        }
        {
            let mut d = app.world_mut().get_mut::<Driver>(driver).unwrap();
            d.vehicle_type = vehicle;
            d.inlet = Some(inlet);
        }
        for _ in 0..8 {
            step(&mut app);
        }
        let energy = site(&app).utility_meter.energy;
        assert!((energy.vehicle - 1.).abs() < 0.0001, "{pad:?} {energy:?}");
        assert_eq!(energy.settled, 1.);
        assert!(energy.residual_kwh().abs() < 0.0001);
        let messages = &app.world().resource::<Ocpp>().log.rows;
        let payload = |action: &str| {
            let line = messages.iter().find(|l| l.action == action).unwrap();
            serde_json::from_str::<Value>(&line.msg).unwrap()[3].clone()
        };
        assert_eq!(payload("StartTransaction")["connectorId"], head + 1);
        assert_eq!(payload("StopTransaction")["meterStop"], 1000);
        assert_eq!(
            payload("SetChargingProfile")["csChargingProfiles"]["chargingSchedule"]["chargingSchedulePeriod"]
                [0]["numberPhases"],
            if pad.is_dcfc() { 3 } else { 1 }
        );
        assert_eq!(close_day(&mut app).charging_revenue, 0.45);
    }
}
