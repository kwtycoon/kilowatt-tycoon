//! Verify the fixed-step service, not just the parameters of the generator.
use kwt_server::{Config, HZ, Layout, Network, NetworkId, TrafficProfile, TrafficSettings};

fn single(layout: Layout) -> Config {
    // Restrict a guaranteed arrival to the first second. Time on the
    // connector still runs through every physical 30 Hz interval.
    let mut hourly_weights = [0.; 24];
    hourly_weights[23] = 1.;
    Config {
        start: 86_370,
        arrivals_until: 1,
        traffic_profile: TrafficProfile::Custom(TrafficSettings {
            arrivals_per_day: Some(3600.),
            hourly_weights,
            dc_kwh: [20.; 2],
            dc_minutes: [10.; 2],
            ac_kwh: [10.; 2],
            ac_minutes: [60.; 2],
        }),
        ..Config::new(1, layout)
    }
}

fn session(layout: Layout, seconds: u64, expected_kwh: f64) {
    let mut n = Network::with_epoch(
        NetworkId::default(),
        "2026-12-31T23:59:30Z".parse().unwrap(),
        vec![single(layout)],
    )
    .unwrap();
    let mut first = None;
    let mut peak = 0_f32;
    let mut restored = false;
    let mut completed = None;
    for _ in 0..(seconds + 120) * HZ {
        n.step();
        let s = &n.sites[&1];
        let o = s.observations();
        for outlet in &o.outlets {
            if outlet.kw > 0. {
                first.get_or_insert(n.tick);
                peak = peak.max(outlet.kw);
            }
            if outlet.sale.is_some() {
                assert!(completed.replace(n.tick).is_none());
            }
        }
        if n.tick == seconds * HZ / 2 {
            let visit = &o.active["visit-00000"];
            assert_eq!(f64::from(visit.target_kwh), expected_kwh);
            assert!(visit.kwh > 0. && visit.kwh < visit.target_kwh);
            assert_eq!(visit.max_charge_kw, Some(peak));
            let checkpoint = n.checkpoint().unwrap();
            let snapshot = n.snapshot();
            drop(n);
            n = Network::restore(&checkpoint).unwrap();
            assert_eq!(snapshot, n.snapshot());
            restored = true;
        }
        if n.sites[&1].observations().exits > 0 {
            break;
        }
    }
    let ticks = completed.expect("settled") - first.expect("charged") + 1;
    let station = &n.sites[&1];
    let o = station.observations();
    let wh: f64 = o.outlets.iter().map(|o| o.wh).sum();
    let delivered =
        station.site().meter.energy.vehicle + station.closed_periods()[0].energy.vehicle;
    println!("{layout:?}: {wh:.2} Wh, {ticks} charging ticks, peak {peak} kW");
    assert!(restored);
    assert_eq!((o.arrivals, o.exits, station.site().sessions), (1, 1, 1));
    assert_eq!(o.outlets.iter().map(|o| o.receipts).sum::<u64>(), 1);
    assert!(ticks.abs_diff(seconds * HZ) <= 1);
    assert!((wh - expected_kwh * 1000.).abs() < 0.1);
    assert!((delivered - expected_kwh).abs() < 0.001);
}

#[test]
fn dc_delivery_survives_midnight_and_resume() {
    session(Layout::Express, 600, 20.);
}

#[test]
fn ac_delivery_survives_midnight_and_resume() {
    session(Layout::FirstStreet, 3600, 10.);
}

#[test]
fn defaults_and_invalid_profiles() {
    let cfg: Config = serde_json::from_str(r#"{"site":1,"layout":"Express","start":0}"#).unwrap();
    assert_eq!(cfg.traffic_profile, TrafficProfile::Realistic);
    assert_eq!(cfg.arrivals_until, u64::MAX);
    let make = |v| Config {
        traffic_profile: TrafficProfile::Custom(v),
        ..cfg.clone()
    };
    for value in [
        serde_json::json!({"arrivals_per_day": -1}),
        serde_json::json!({"arrivals_per_day": 86400}),
        serde_json::json!({"hourly_weights": vec![0;24]}),
        serde_json::json!({"dc_kwh":[60,20]}),
        serde_json::json!({"ac_minutes":[0,60]}),
    ] {
        let settings = serde_json::from_value(value).unwrap();
        let error = Network::new(vec![make(settings)]).err().unwrap();
        assert!(error.contains("site 1: traffic"), "{error}");
    }
    for json in [
        r#"{"custom":{"hourly_weights":[1]}}"#,
        r#"{"custom":{"typo":1}}"#,
        r#""other""#,
    ] {
        assert!(serde_json::from_str::<TrafficProfile>(json).is_err());
    }
}

#[test]
fn future_demand_is_identical_after_a_mid_second_fork() {
    let mut control = Network::new(vec![Config {
        traffic_profile: TrafficProfile::Custom(TrafficSettings {
            arrivals_per_day: Some(7200.),
            hourly_weights: [1.; 24],
            ..TrafficSettings::default()
        }),
        ..Config::new(1, Layout::Express)
    }])
    .unwrap();
    for _ in 0..17 {
        control.step();
    }
    let mut fork = Network::restore(&control.checkpoint().unwrap()).unwrap();
    for _ in 0..90 {
        for _ in 0..HZ {
            control.step();
            fork.step();
        }
        assert_eq!(control.snapshot(), fork.snapshot());
    }
    assert!(control.sites[&1].observations().arrivals > 1);
}
