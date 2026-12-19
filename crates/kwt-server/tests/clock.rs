//! Live pacing is a calculation. No test sleeps or samples the host clock.
use chrono::{DateTime, TimeDelta, Utc};
use kwt_engine::clock::GameClock;
use kwt_server::{Command, Config, HZ, Input, Layout, Network, NetworkId, adapter::Timeline};

fn anchored(epoch: &str) -> Network {
    let configs = [-5 * 3600, 5 * 3600 + 1800]
        .into_iter()
        .enumerate()
        .map(|(i, offset)| Config {
            utc_offset_seconds: Some(offset),
            arrivals_until: 0,
            ..Config::new(i as u32 + 1, Layout::Express)
        })
        .collect();
    Network::with_epoch(NetworkId::default(), epoch.parse().unwrap(), configs).unwrap()
}

#[test]
fn signed_offsets_have_the_same_meaning_with_or_without_a_live_anchor() {
    let configs: Vec<Config> = serde_json::from_str(
        r#"[
            {"site":1,"layout":"Express","utc_start":600,"utc_offset_seconds":-18000},
            {"site":2,"layout":"FirstStreet","utc_start":600,"utc_offset_seconds":19800}
        ]"#,
    )
    .unwrap();
    let mut offline = Network::new(configs.clone()).unwrap();
    let mut live = Network::live(
        NetworkId::default(),
        offline.epoch().timestamp_millis(),
        configs.clone(),
    )
    .unwrap();
    assert_eq!(offline.sites[&1].config.start, 69_000);
    assert_eq!(offline.sites[&2].config.start, 20_400);
    assert_eq!(offline.snapshot(), live.snapshot());
    offline.step();
    live.step();
    let saved = offline.checkpoint().unwrap();
    let mut resumed = Network::restore(&saved).unwrap();
    assert_eq!(resumed.snapshot(), live.snapshot());

    let mut inconsistent = configs;
    inconsistent[0].start = 20_400;
    assert!(Network::new(inconsistent).is_err());
}

#[test]
fn live_deadlines_and_replay_share_one_utc_timeline() {
    let mut network = anchored("2026-12-31T23:59:59Z");
    let epoch = network.epoch();
    let zero = epoch.timestamp_millis();
    let mut adapter = Timeline::new(&network, epoch).unwrap();
    let baseline = network.snapshot();
    assert_eq!(baseline["clock"]["utc"], "2026-12-31T23:59:59Z");
    assert_eq!(baseline["sites"][0]["local_seconds"], 68_399.);
    assert_eq!(baseline["sites"][1]["local_seconds"], 19_799.);
    assert_eq!(network.ticks_due(zero - 50), 0);
    assert_eq!(network.ticks_due(zero + 33), 0);
    assert_eq!(network.ticks_due(zero + 34), 1);
    assert_eq!(network.ticks_due(zero + 67), 2);
    assert_eq!(network.ticks_due(zero + 86_400_000), 86_400 * HZ);
    // Irregular wakeups, a backward jump and a reboot partway through a second.
    for delay in [0, 34, 34, 201, 112, 999, 1000, 1388, 3001] {
        let now = zero + delay;
        let backlog = network.ticks_due(now);
        let before = network.tick;
        for _ in 0..backlog {
            let clock = network.clock();
            assert_eq!(network.ticks_due(clock.next_tick_ms - 1), 0);
            assert_eq!(network.ticks_due(clock.next_tick_ms), 1);
            network.step();
            if network.tick == 17 {
                network = Network::restore(&network.checkpoint().unwrap()).unwrap();
            }
            let events = adapter.read(&network).unwrap();
            adapter.accept(&events, network.tick).unwrap();
            assert_eq!(adapter.now(), network.clock().utc);
            assert_eq!(adapter.tick_at(adapter.now()), network.tick);
        }
        assert_eq!(network.tick, before + backlog);
        assert_eq!(network.ticks_due(now), 0);
        if delay == 1000 {
            let frame = network.snapshot();
            assert_eq!(frame["clock"]["utc"], "2027-01-01T00:00:00Z");
            assert_eq!(frame["clock"]["utc_day"], 2);
            assert_eq!(frame["sites"][0]["local_seconds"], 68_400.);
        }
    }
    assert_eq!(network.tick, 3 * HZ);
    assert_eq!(network.clock().utc, epoch + TimeDelta::seconds(3));
    for station in network.sites.values() {
        let world = station.world();
        let time = world.resource::<bevy::prelude::Time>();
        assert_eq!(time.elapsed(), std::time::Duration::from_secs(3));
        assert_eq!(world.resource::<GameClock>().total_game_time, 3.);
        assert_eq!(station.tick(), network.tick);
    }
}

#[test]
fn a_repeated_local_midnight_keeps_the_open_meter_and_session_on_restore() {
    // Enter the repeated hour either exactly at midnight or one second before it.
    for before in [3600, 3599] {
        let mut network = Network::new(vec![Config {
            start: before - 24,
            utc_start: before - 24,
            arrivals_until: 1,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        for _ in 0..24 * HZ {
            network.step();
        }
        let mut reference = Network::restore(&network.checkpoint().unwrap()).unwrap();
        assert!(reference.sites[&1].observations().outlets[0].wh > 0.);
        network.set_utc_offset(1, -3600).unwrap();
        for second in 0..25 {
            if second <= 1 {
                network = Network::restore(&network.checkpoint().unwrap()).unwrap();
            }
            let site = &network.sites[&1];
            assert!(site.closed_periods().is_empty());
            assert_eq!(site.world().resource::<GameClock>().day, 1);
            assert_eq!(network.clock(), reference.clock());
            assert_eq!(network.delivered_wh(), reference.delivered_wh());
            for _ in 0..HZ {
                network.step();
                reference.step();
            }
        }
        let station = &network.sites[&1];
        let outlet = &station.observations().outlets[0];
        assert_eq!((outlet.receipts, outlet.attempt), (1, 1));
        assert_eq!(
            station.site().meter.energy,
            reference.sites[&1].site().meter.energy
        );
    }
}

#[test]
fn only_local_time_changes_at_a_zone_transition() {
    let mut network = anchored("2026-03-08T06:59:59Z");
    for _ in 0..HZ {
        network.step();
    }
    let before = network.snapshot();
    network
        .apply(&Command::Site {
            site: 1,
            input: Input::ZoneChange { seconds: 3600 },
        })
        .unwrap();
    let after = network.snapshot();
    assert_eq!(before["clock"], after["clock"]);
    assert_eq!(before["sites"][1], after["sites"][1]);
    assert_eq!(before["sites"][0]["local_seconds"], 7200.);
    assert_eq!(after["sites"][0]["local_seconds"], 10800.);
    assert_eq!(after["sites"][0]["utc_offset_seconds"], -14400);
    assert_eq!(
        network.sites[&1].world().resource::<GameClock>().game_time,
        10800.
    );
    let resumed = Network::restore(&network.checkpoint().unwrap()).unwrap();
    assert_eq!(resumed.clock(), network.clock());
    assert_eq!(resumed.sites[&1].config.offset_seconds(), -14400);
    assert_eq!(
        resumed.sites[&1].world().resource::<GameClock>().game_time,
        10800.
    );
}

#[test]
fn adapter_epoch_and_deadline_precision_are_checked() {
    let network = anchored("2026-01-01T11:00:00Z");
    let wrong = anchored("2026-01-02T11:00:00Z");
    let clock = Timeline::new(&network, network.epoch()).unwrap();
    assert!(Timeline::new(&network, wrong.epoch()).is_err());
    assert!(clock.check(&wrong).is_err());
    assert!(clock.read(&wrong).is_err());
    let origin = network.epoch();
    assert_eq!(
        clock.signed_tick_at(origin - TimeDelta::seconds(7200)),
        -(7200 * HZ as i64)
    );
    assert_eq!(clock.tick_at(origin + TimeDelta::nanoseconds(1)), 1);
    for t in [1, 2, 3, 29, 30, 31, 86400 * HZ + 1, 365 * 86400 * HZ + 29] {
        assert_eq!(clock.tick_at(clock.at(t)), t);
    }
    let bad: DateTime<Utc> = "2026-01-01T11:00:00.001Z".parse().unwrap();
    assert!(
        Network::with_epoch(
            NetworkId::default(),
            bad,
            vec![Config::new(1, Layout::Express)]
        )
        .is_err()
    );
}

#[test]
fn a_local_midnight_on_a_live_clock_is_visible_at_the_exact_boundary() {
    let start: DateTime<Utc> = "2027-01-02T02:59:59Z".parse().unwrap();
    let zero = start.timestamp_millis();
    let mut n = Network::live(
        NetworkId::default(),
        zero + 520,
        vec![Config {
            utc_offset_seconds: Some(-10800),
            arrivals_until: 0,
            ..Config::new(1, Layout::FirstStreet)
        }],
    )
    .unwrap();
    assert_eq!(n.epoch(), start);
    assert_eq!(n.ticks_due(zero + 520), 15);
    let local = |n: &Network| {
        let clock = n.sites[&1].world().resource::<GameClock>();
        (clock.day, clock.game_time, clock.total_game_time)
    };
    assert_eq!(local(&n), (1, 86399., 0.));
    for _ in 0..HZ {
        n.step();
    }
    assert_eq!(local(&n), (2, 0., 1.));
    assert_eq!(n.clock().utc_day, 1);
    n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(local(&n), (2, 0., 1.));
    n.set_utc_offset(1, -7200).unwrap();
    n.set_utc_offset(1, -7200).unwrap();
    assert_eq!(local(&n), (2, 3600., 1.));
    n.step();
    assert_eq!(local(&n).0, 2);
    assert_eq!(n.sites[&1].closed_periods().len(), 1);
}
