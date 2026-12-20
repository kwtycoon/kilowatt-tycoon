#![cfg(feature = "northstar")]
//! Run the actual TMX stations without linking the campaign or installing
//! presentation plugins.
use kwt_engine::{
    charger::Charger,
    clock::GameClock,
    driver::{Driver, DriverState},
    handling::{ConnectorOperation, PlugPhase},
    headless::{Layout, Maps, Station, StationCheckpoint},
    lifecycle::ChargerIndex,
    period::HZ,
    power::Transformer,
    site::SiteId,
};
fn station(id: u32, layout: Layout, start: u32) -> Station {
    Station::new(Maps::Bundled, SiteId(id), layout, start, 42).unwrap()
}

#[test]
fn bundled_and_directory_maps_have_the_same_revision_without_fallback() {
    let maps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps");
    for &layout in Layout::ALL {
        let packaged = layout.installed(Maps::Bundled).unwrap();
        let external = layout.installed(&maps).unwrap();
        assert_eq!(packaged.revision, external.revision, "{layout:?}");
        assert_eq!(packaged.units, external.units, "{layout:?}");
        let missing = maps.join("missing-maps");
        let error = layout.installed(&missing).err().expect("missing directory");
        assert!(error.contains("missing-maps"), "{error}");
    }
}

#[test]
fn passenger_station_queues_connects_charges_and_empties() {
    let mut site = station(1, Layout::Express, 0);
    let mut queued = false;
    let mut fitting = false;
    let mut charging = false;
    let mut returning = false;
    let mut visits = site
        .world_mut()
        .query::<(&Driver, Option<&ConnectorOperation>)>();
    for tick in 0..120 * HZ {
        if tick < 4 * HZ {
            site.script();
        }
        site.step();
        for (d, op) in visits.iter(site.world()) {
            queued |= d.state == DriverState::Queued;
            if let Some(op) = op {
                fitting |= op.phase == PlugPhase::Fitting;
                returning |= op.phase == PlugPhase::Returning;
            }
            if d.state == DriverState::Charging {
                assert_eq!(op.unwrap().phase, PlugPhase::Seated);
                charging = true;
            }
        }
    }
    assert!(queued && fitting && charging && returning);
    assert_eq!(site.site().sessions, 4);
    assert_eq!(visits.iter(site.world()).count(), 0);
    assert_eq!(site.world().resource::<GameClock>().game_time, 120.);
    assert!((site.site().meter.energy.vehicle - 1.4).abs() < 1e-4);
    assert!((site.site().meter.energy.settled - 1.4).abs() < 1e-4);
    assert!((site.site().revenue - 0.63).abs() < 1e-4);
}

#[test]
fn station_layouts_build_independent_equipment_and_navigation() {
    for (layout, count) in [
        (Layout::Express, 2),
        (Layout::Edison, 2),
        (Layout::FirstStreet, 3),
        (Layout::EightBay, 8),
    ] {
        let mut s = station(9, layout, 3600);
        s.step();
        let w = s.world_mut();
        assert_eq!(w.resource::<ChargerIndex>().count(), count);
        assert_eq!(w.query::<&Charger>().iter(w).count(), count);
        assert_eq!(
            w.query::<&Transformer>().single(w).unwrap().site_id,
            SiteId(9)
        );
        assert_eq!(
            w.query::<&bevy_northstar::prelude::CardinalGrid>()
                .iter(w)
                .count(),
            1
        );
    }
}

#[test]
fn midnight_preserves_open_receipts_and_prices_in_isolated_worlds() {
    let mut east = station(1, Layout::Edison, 86400 - 24);
    let mut west = station(2, Layout::FirstStreet, 0);
    east.site_mut().pricing.flat.price_kwh = 0.30;
    for t in 0..24 * HZ {
        if t == 0 {
            east.script();
        }
        east.step();
        west.step();
    }
    assert!(east.periods.is_empty());
    let before = east.site().meter.energy.vehicle;
    assert!(before > 0.);
    east.site_mut().pricing.flat.price_kwh = 0.60;
    for _ in 0..300 * HZ {
        east.step();
    }
    assert!(west.periods.is_empty());
    assert_eq!(west.world().resource::<GameClock>().total_game_time, 24.);
    assert_eq!(east.periods.len(), 1);
    assert_eq!(east.site().sessions, 1);
    assert_eq!(east.periods[0].energy.open, 0.);
    assert!((east.periods[0].energy.settled - before).abs() < 1e-5);
    assert!((east.site().meter.energy.settled + before - 5.).abs() < 1e-5);
    let daily: f32 = east
        .world_mut()
        .query::<&Charger>()
        .iter(east.world())
        .map(|c| c.energy_delivered_kwh_today)
        .sum();
    assert!((f64::from(daily) - east.site().meter.energy.vehicle).abs() < 1e-5);
    assert!((east.site().revenue - (0.30 * before + 0.60 * (5. - before))).abs() < 1e-4);
}

#[test]
fn a_checkpoint_requires_the_installed_layout_weather_and_operating_policy() {
    let mut original = station(1, Layout::FirstStreet, 16 * 3600 - 1);
    original.step();
    let data = serde_json::to_value(original.checkpoint().unwrap()).unwrap();
    for (parent, field) in [
        ("", "layout_revision"),
        ("/site", "weather"),
        ("/site", "weather_clock"),
        ("/site/weather", "forecast"),
        ("/site", "policy"),
        ("/site/policy", "waiting_cost_factor"),
        ("/site", "solar_policy"),
    ] {
        let mut incomplete = data.clone();
        let object = incomplete
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap();
        assert!(object.remove(field).is_some());
        assert!(
            serde_json::from_value::<StationCheckpoint>(incomplete).is_err(),
            "missing {parent}/{field}"
        );
    }
    let saved = serde_json::from_value(data).unwrap();
    let resumed = Station::restore(Maps::Bundled, saved).unwrap();
    assert_eq!(resumed.site().weather, original.site().weather);
}

#[test]
fn checkpoint_restores_routes_queue_handoffs_and_meter_carries() {
    let mut reference = station(1, Layout::Express, 86376);
    let mut resumed = station(1, Layout::Express, 86376);
    for tick in 0..120 * HZ {
        if tick < 4 * HZ {
            reference.script();
            resumed.script();
        }
        reference.step();
        resumed.step();
        if [1, 120, 510, 740, 820, 1201, 1510, 1900, 2900].contains(&(tick + 1)) {
            let data = serde_json::to_vec(&resumed.checkpoint().unwrap()).unwrap();
            resumed = Station::restore(
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/maps"),
                serde_json::from_slice(&data).unwrap(),
            )
            .unwrap();
            let time = |s: &Station| {
                let t = s.world().resource::<bevy::prelude::Time>();
                (t.elapsed(), t.delta())
            };
            assert_eq!(time(&reference), time(&resumed));
        }
        assert_eq!(
            reference.site().meter.energy,
            resumed.site().meter.energy,
            "energy tick {tick}"
        );
        assert_eq!(
            reference.site().revenue,
            resumed.site().revenue,
            "revenue tick {tick}"
        );
        assert_eq!(
            reference.site().meter.net_bill(),
            resumed.site().meter.net_bill()
        );
        let positions = |s: &mut Station| {
            s.world_mut()
                .query::<(&Driver, &bevy::prelude::Transform)>()
                .iter(s.world())
                .map(|(d, t)| {
                    (
                        d.id.clone(),
                        (
                            t.translation,
                            d.state,
                            d.assigned_bay,
                            d.charge_received_kwh,
                        ),
                    )
                })
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        assert_eq!(
            positions(&mut reference),
            positions(&mut resumed),
            "visit tick {tick}"
        );
    }
    assert_eq!(resumed.site().sessions, 4);
    assert_eq!(
        reference.periods[0].interval.unwrap().end_kwh,
        resumed.periods[0].interval.unwrap().end_kwh
    );
    assert_eq!(reference.periods[0].energy, resumed.periods[0].energy);
}

#[test]
fn realistic_demand_obeys_the_installed_hardware_seed_and_local_hour() {
    use kwt_engine::{headless::TrafficProfile, lifecycle::TrafficLevel};
    // Inspect demand in isolation. Service speed and outages must not move
    // a later arrival or change the random draws made for that driver.
    let sample = |layout, id, seed, start| {
        let mut s = station(id, layout, start);
        let mut requests = Vec::new();
        for second in 0..86400 {
            s.tick = second * HZ;
            s.generate_traffic(&TrafficProfile::Realistic, seed, TrafficLevel::High);
            let arrival = s.site_mut().arrivals.drivers.pop();
            if let Some(d) = arrival {
                let kwh = d.charge_needed_kwh;
                assert_eq!(d.max_charge_kw, None);
                let plan = s.site_mut().arrivals.plans.remove(&d.id).unwrap();
                let minutes = (plan.budget_seconds / 60.) as f32;
                // A real battery, filled from its arrival level to 80%.
                let battery = d.port().model.battery_kwh;
                let target = d.arrival_soc.unwrap() + kwh / battery;
                assert!((target - 0.8).abs() < 1e-4, "{d:?}");
                let duration = if layout == Layout::FirstStreet {
                    59.999..=480.001
                } else {
                    9.999..=45.001
                };
                assert!(
                    duration.contains(&minutes),
                    "{layout:?}: {kwh} in {minutes}"
                );
                requests.push((second, kwh, minutes));
            }
        }
        requests
    };
    let mut peak = 0;
    let mut overnight = 0;
    for &layout in Layout::ALL {
        let requests = sample(layout, 1, 42, 0);
        assert!(!requests.is_empty());
        assert_eq!(requests, sample(layout, 1, 42, 0));
        for (second, _, _) in requests {
            match second / 3600 {
                0..=3 => overnight += 1,
                7..=8 | 17..=18 => peak += 1,
                _ => (),
            }
        }
    }
    assert!(peak > 3 * overnight, "peak={peak}, overnight={overnight}");
    let base = sample(Layout::Express, 1, 42, 0);
    assert_ne!(base, sample(Layout::Express, 1, 43, 0));
    assert_ne!(base, sample(Layout::Express, 2, 42, 0));
    assert_ne!(base, sample(Layout::Express, 1, 42, 12 * 3600));
}
