#![cfg(feature = "northstar")]
//! Drivers with a target, a time budget and a car of a known model, on a
//! running station.
use bevy::prelude::{Entity, With};
use kwt_engine::{
    charger::{Charger, ConnectorStandard, FaultType, OutletReceipt},
    control::{ImportLimit, PowerConstraint},
    driver::{
        Architecture, ChargePlan, Driver, DriverState, PatienceLevel, TARGET_SOC, VehicleType,
    },
    handling::{ConnectorOperation, PlugPhase},
    headless::{AgreedRate, Layout, Maps, Station, StationCheckpoint, TrafficProfile},
    lifecycle::{DriverData, TrafficLevel},
    period::HZ,
    site::SiteId,
};

fn station(layout: Layout) -> Station {
    Station::new(Maps::Bundled, SiteId(1), layout, 7 * 3600, 42).unwrap()
}

fn arrive(s: &mut Station, kwh: f32, plan: Option<ChargePlan>) {
    let mut site = s.site_mut();
    if let Some(plan) = plan {
        site.arrivals.plans.insert("visit".into(), plan);
    }
    site.arrivals.drivers.push(DriverData {
        id: "visit".into(),
        evcc_id: Some("000100000001".into()),
        vehicle: VehicleType::Sedan,
        inlet: Some(ConnectorStandard::Ccs1),
        vehicle_name: "Sedan".into(),
        arrival_time: 0.,
        target_charger: None,
        patience: PatienceLevel::High,
        charge_needed_kwh: kwh,
        max_charge_kw: None,
        arrival_soc: None,
        notes: String::new(),
    });
}

fn limit(s: &mut Station, kw: f32) {
    s.world_mut().insert_resource(ImportLimit {
        operator: Some(PowerConstraint { kw, until: None }),
        ..Default::default()
    });
}

fn driver(s: &mut Station) -> Option<Driver> {
    let w = s.world_mut();
    w.query::<&Driver>().iter(w).next().cloned()
}

fn receipts(s: &mut Station) -> Vec<OutletReceipt> {
    let w = s.world_mut();
    w.query::<&Charger>()
        .iter(w)
        .filter_map(|c| c.receipt.clone())
        .collect()
}

/// Step until the outlet is settled, then until the car is gone.
fn visit(s: &mut Station, mut each: impl FnMut(&mut Station)) -> Driver {
    let mut last = None;
    for _ in 0..3600 * HZ {
        s.step();
        each(s);
        match driver(s) {
            Some(d) => last = Some(d),
            None if last.is_some() => return last.unwrap(),
            None => {}
        }
    }
    panic!("the car never left: {last:?}");
}

#[test]
fn running_out_of_time_is_a_paid_sale_for_the_energy_received() {
    let mut s = station(Layout::Express);
    arrive(&mut s, 60., Some(ChargePlan::new(10.)));
    let last = visit(&mut s, |_| {});
    let receipt = &receipts(&mut s)[0];
    assert!(!receipt.interrupted);
    assert!(
        receipt.energy_kwh > 20. && receipt.energy_kwh < 26.,
        "{receipt:?}"
    );
    assert_eq!(receipt.energy_kwh, last.charge_received_kwh);
    assert!(receipt.revenue > 0.);
    assert_ne!(last.state, DriverState::LeftAngry);
    let site = s.site();
    assert_eq!(site.sessions, 1);
    assert!((site.revenue - f64::from(receipt.revenue)).abs() < 1e-6);
    assert!((site.meter.energy.settled - site.meter.energy.vehicle).abs() < 1e-3);
    assert!(site.arrivals.plans.is_empty());
}

#[test]
fn a_throttled_driver_pays_for_part_of_the_charge_and_frees_the_bay() {
    let mut s = station(Layout::Express);
    limit(&mut s, 20.);
    arrive(&mut s, 60., Some(ChargePlan::new(30.)));
    let last = visit(&mut s, |_| {});
    assert_eq!(last.state, DriverState::LeftAngry);
    let receipt = &receipts(&mut s)[0];
    assert!(receipt.interrupted && receipt.revenue > 0.);
    assert!((0.4..0.8).contains(&receipt.energy_kwh), "{receipt:?}");
    assert_eq!(s.site().sessions, 0);
    let energy = &s.site().meter.energy;
    assert!((energy.settled - energy.vehicle).abs() < 1e-3);
    // The same limit without a plan holds the car, as it always has.
    let mut s = station(Layout::Express);
    limit(&mut s, 20.);
    arrive(&mut s, 3., None);
    visit(&mut s, |_| {});
    assert_eq!(s.site().sessions, 1);
    assert!((receipts(&mut s)[0].energy_kwh - 3.).abs() < 1e-4);
}

#[test]
fn zero_power_timeout_only_bills_energy_delivered_before_the_pause() {
    for pause_at_start in [false, true] {
        let mut s = station(Layout::Express);
        arrive(&mut s, 60., None);
        let mut paused = pause_at_start;
        if paused {
            limit(&mut s, 0.);
        }
        let last = visit(&mut s, |s| {
            if !paused && driver(s).is_some_and(|d| d.charge_received_kwh >= 0.5) {
                limit(s, 0.);
                paused = true;
            }
        });
        assert_eq!(last.state, DriverState::LeftAngry);
        assert!(last.zero_power_seconds >= 120.);
        assert_eq!(last.unbilled_kwh(), 0.);
        assert_eq!(s.site().sessions, 0);
        let bills = receipts(&mut s);
        if pause_at_start {
            assert!(bills.is_empty());
            assert_eq!(s.site().revenue, 0.);
        } else {
            assert_eq!(bills.len(), 1);
            let r = &bills[0];
            assert!(r.interrupted && r.revenue > 0.);
            assert_eq!((r.serial, r.energy_kwh), (1, last.charge_received_kwh));
            assert_eq!(s.site().revenue, f64::from(r.revenue));
            assert_eq!(s.site().meter.energy.settled, f64::from(r.energy_kwh));
        }
    }
}

#[test]
fn patience_expiring_mid_charge_closes_the_contract_at_the_agreed_rate() {
    let mut s = station(Layout::Express);
    arrive(&mut s, 60., None);
    s.step();
    let w = s.world_mut();
    let car = w
        .query_filtered::<Entity, With<Driver>>()
        .single(w)
        .unwrap();
    w.entity_mut(car).insert(AgreedRate {
        id: "fleet".into(),
        price: 0.17,
    });
    let last = visit(&mut s, |s| {
        if let Some(mut d) = s.world_mut().get_mut::<Driver>(car)
            && d.state == DriverState::Charging
            && d.charge_received_kwh >= 0.5
        {
            d.patience = 0.;
        }
    });
    assert_eq!(last.state, DriverState::LeftAngry);
    assert_eq!(last.unbilled_kwh(), 0.);
    let bills = receipts(&mut s);
    assert_eq!(bills.len(), 1);
    let r = &bills[0];
    assert!(r.interrupted && r.energy_kwh >= 0.5);
    assert_eq!(r.contract.as_deref(), Some("fleet"));
    assert_eq!(r.revenue, r.energy_kwh * 0.17);
    assert_eq!(
        (s.site().sessions, s.site().revenue),
        (0, f64::from(r.revenue))
    );
    assert_eq!(
        s.site().meter.energy.settled,
        f64::from(last.charge_received_kwh)
    );
}

#[test]
fn a_second_outlet_only_bills_its_own_energy_after_a_fault() {
    for lose_modules in [false, true] {
        let mut s = station(Layout::Express);
        arrive(&mut s, 60., None);
        let mut first = None;
        let mut second = None;
        let last = visit(&mut s, |s| {
            let Some(d) = driver(s) else { return };
            if d.state != DriverState::Charging || second.is_some() {
                return;
            }
            let unit = d.assigned_charger.unwrap();
            if first.is_none() && d.charge_received_kwh >= 0.5 {
                first = Some(unit);
                s.world_mut()
                    .get_mut::<Charger>(unit)
                    .unwrap()
                    .inject_fault(FaultType::CableDamage, 1.);
            } else if first.is_some() && d.unbilled_kwh() >= 0.25 {
                assert_ne!(Some(unit), first);
                second = Some(unit);
                if lose_modules {
                    for m in &mut s.world_mut().get_mut::<Charger>(unit).unwrap().rack.modules {
                        m.tripped = true;
                    }
                } else {
                    limit(s, 0.);
                }
            }
        });
        let bill = |unit| {
            s.world()
                .get::<Charger>(unit)
                .unwrap()
                .receipt
                .as_ref()
                .unwrap()
        };
        let a = bill(first.unwrap());
        let b = bill(second.expect("the driver should try the free charger"));
        assert_eq!(last.state, DriverState::LeftAngry);
        assert_eq!(last.unbilled_kwh(), 0.);
        assert_eq!(last.zero_power_seconds >= 120., !lose_modules);
        assert!(a.interrupted && b.interrupted);
        assert_eq!((a.serial, b.serial, s.site().sessions), (1, 1, 0));
        assert!((0.5..0.51).contains(&a.energy_kwh));
        assert!((0.25..0.26).contains(&b.energy_kwh));
        assert_eq!(a.energy_kwh + b.energy_kwh, last.charge_received_kwh);
        assert_eq!(
            s.site().revenue,
            f64::from(a.revenue) + f64::from(b.revenue)
        );
    }
}

/// Cold slows every charger at the site. It is not this one's failure.
#[test]
fn deep_cold_does_not_drive_customers_away_from_a_healthy_charger() {
    use kwt_engine::weather::WeatherType;
    let mut s = station(Layout::Express);
    arrive(&mut s, 60., Some(ChargePlan::new(30.)));
    let last = visit(&mut s, |s| {
        let mut site = s.site_mut();
        site.weather.current_weather = WeatherType::Cold;
        site.weather.temperature_f = 35.;
    });
    assert_ne!(last.state, DriverState::LeftAngry);
    assert_eq!(s.site().sessions, 1);
    assert!((30.0..50.0).contains(&last.charge_received_kwh), "{last:?}");
}

#[test]
fn a_plan_continues_from_a_checkpoint() {
    let mut s = station(Layout::Express);
    arrive(&mut s, 60., Some(ChargePlan::new(10.)));
    // Once while the visit is pending, and again halfway through the charge.
    s.step();
    let copy = |s: &mut Station| {
        let text = serde_json::to_string(&s.checkpoint().unwrap()).unwrap();
        let saved: StationCheckpoint = serde_json::from_str(&text).unwrap();
        Station::restore(Maps::Bundled, saved).unwrap()
    };
    let mut twin = copy(&mut s);
    for tick in 0..900 * HZ {
        if tick == 300 * HZ {
            let d = driver(&mut s).unwrap();
            let plan = d.plan.unwrap();
            assert!(plan.elapsed_seconds > 200. && d.charge_received_kwh > 5.);
            twin = copy(&mut twin);
        }
        s.step();
        twin.step();
        let state = |s: &mut Station| driver(s).map(|d| (d.state, d.charge_received_kwh, d.plan));
        assert_eq!(state(&mut s), state(&mut twin), "tick {tick}");
    }
    assert_eq!(s.site().sessions, 1);
    assert_eq!(s.site().revenue, twin.site().revenue);
}

/// Every generated car must fit something installed, and only ever charge
/// from a plug of its own type, within its own voltage and cable limits.
#[test]
fn generated_cars_are_real_models_on_their_own_connector() {
    let watch = |layout| {
        let mut s = station(layout);
        let mut cars = std::collections::BTreeMap::new();
        for _ in 0..2 * 3600 * HZ {
            s.generate_traffic(&TrafficProfile::Realistic, 7, TrafficLevel::High);
            s.step();
            let w = s.world_mut();
            let mut seated = w.query::<(&Driver, &ConnectorOperation)>();
            for (d, op) in seated.iter(w) {
                if op.phase != PlugPhase::Seated || d.state != DriverState::Charging {
                    continue;
                }
                let c = w.get::<Charger>(op.charger).unwrap();
                let plan = d.plan.expect("a generated visit has a plan");
                let inlet = d.inlet.unwrap();
                let model = d.model();
                assert_eq!((d.vehicle_name.as_str(), inlet), (model.name, model.inlet));
                let battery = d.battery();
                assert_eq!(battery.capacity_kwh, model.battery_kwh);
                assert!((battery.target_soc - TARGET_SOC).abs() < 1e-4);
                let plug = c.lead_set().standard(c.connectors.engaged.unwrap());
                assert!(plug.fits(inlet), "{plug:?} in {inlet:?}");
                assert!(c.allocated_power_kw <= d.port().max_kw(c.charger_type) + 1e-3);
                assert!(plan.elapsed_seconds <= plan.budget_seconds + 1.);
                cars.insert(d.id.clone(), model);
            }
        }
        let high = cars
            .values()
            .filter(|c| c.architecture == Architecture::V800)
            .count();
        println!("{layout:?}: {} cars, {high} at 800 V", cars.len());
        assert!(!cars.is_empty());
    };
    std::thread::scope(|scope| {
        for &layout in Layout::ALL {
            scope.spawn(move || watch(layout));
        }
    });
}

#[test]
fn an_automatic_retry_or_real_replug_happens_before_the_only_sale() {
    use kwt_engine::faults::Handshake;
    for (roll, cycles) in [(0.005, 1), (0.018, 2)] {
        let mut s = station(Layout::Express);
        arrive(&mut s, 0.5, None);
        s.step();
        let w = s.world_mut();
        for mut c in w.query::<&mut Charger>().iter_mut(w) {
            c.next_connection_roll = Some(roll);
        }
        let mut retried = false;
        let mut reseated = false;
        let last = visit(&mut s, |s| {
            if let Some(d) = driver(s)
                && d.handshake != Handshake::Initial
            {
                assert_eq!(d.charge_received_kwh, 0.);
                assert!(receipts(s).is_empty());
                if !retried {
                    let snap = serde_json::to_string(&s.checkpoint().unwrap()).unwrap();
                    *s = Station::restore(Maps::Bundled, serde_json::from_str(&snap).unwrap())
                        .unwrap();
                }
                retried = true;
                reseated |= matches!(d.handshake, Handshake::Replug { .. });
            }
        });
        assert!(retried);
        assert_eq!(reseated, cycles == 2);
        assert_ne!(last.state, DriverState::LeftAngry);
        assert_eq!(s.site().sessions, 1);
        assert_eq!(receipts(&mut s).len(), 1);
        let w = s.world_mut();
        let unit = w
            .query::<&Charger>()
            .iter(w)
            .find(|c| c.receipt.is_some())
            .unwrap();
        assert_eq!(unit.connectors.heads[0].cycles, cycles);
        assert!(unit.current_fault.is_none());
    }
}
