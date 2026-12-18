use super::*;
use Input::*;

fn advance(station: &mut Station, seconds: u64) {
    for _ in 0..seconds * HZ {
        station.step();
    }
}

#[test]
fn physical_visit_queues_drives_and_walks_before_power() {
    let mut s = Station::new(Config::new(1, Layout::Express));
    advance(&mut s, 120);
    let o = s.observations();
    assert_eq!((o.arrivals, o.exits, o.peak_queue), (4, 4, 2));
    let mut path = o.trace.iter().filter(|e| e.visit == "visit-00002");
    let mut tick = 0;
    for stage in [
        "drive",
        "queue",
        "drive",
        "parked",
        "approach",
        "insert",
        "seated",
        "retrieve",
        "extract",
        "dock",
        "walk_back",
        "board",
        "depart",
        "exit",
    ] {
        let event = path
            .find(|e| e.state.stage == stage)
            .unwrap_or_else(|| panic!("missing {stage}"));
        assert!(event.tick > tick);
        tick = event.tick;
        if stage == "seated" {
            assert_eq!(event.state.kwh, 0.);
        }
    }
    assert_eq!(s.site().sessions_today, 4);
    assert!((s.site().utility_meter.energy.vehicle - 1.4).abs() < 1e-4);
    assert!((s.site().utility_meter.energy.seconds - 120.).abs() < 1e-4);
    assert!((s.site().total_revenue - 0.63).abs() < 1e-5);
}

#[test]
fn one_clock_two_grids_and_both_update_orders() {
    let edison = Config::new(1, Layout::Edison);
    let street = Config::new(2, Layout::FirstStreet);
    let mut a = Station::new(edison.clone());
    let mut b = Station::new(street.clone());
    advance(&mut a, 100);
    advance(&mut b, 100);
    for reverse in [false, true] {
        let mut x = Station::new(edison.clone());
        let mut y = Station::new(street.clone());
        for _ in 0..100 * HZ {
            if reverse {
                y.step();
                x.step();
            } else {
                x.step();
                y.step();
            }
        }
        assert_eq!(x.observations(), a.observations());
        assert_eq!(y.observations(), b.observations());
        assert_eq!(x.site().utility_meter.energy, a.site().utility_meter.energy);
        assert_eq!(y.site().utility_meter.energy, b.site().utility_meter.energy);
    }
    let kw = |s: &Station, i: usize| s.observations().outlets[i].kw;
    assert!(
        (b.site().grid_import.vehicle_kw - 23.).abs() < 0.01,
        "{:?}",
        b.observations().outlets
    );
    assert!(a.site().grid_import.current_kva <= 180.001);
    let (first, second) = (kw(&a, 0), kw(&a, 1));
    assert!(
        first > second && second > 0.,
        "{:?}",
        a.observations().outlets
    );
    let until = a.tick + 3;
    a.apply(&Limit {
        outlet: 0,
        kw: Some(20.),
        until: Some(until),
    })
    .unwrap();
    b.apply(&Availability {
        outlet: 2,
        enabled: false,
    })
    .unwrap();
    a.step();
    b.step();
    assert!((kw(&a, 0) - 20.).abs() < 0.01 && kw(&a, 1) > second);
    assert!(b.observations().outlets[2].disabled);
    b.apply(&Availability {
        outlet: 2,
        enabled: true,
    })
    .unwrap();
    b.step();
    assert!(!b.observations().outlets[2].disabled);
    assert!((b.site().grid_import.vehicle_kw - 23.).abs() < 0.01);
    for _ in 0..3 {
        a.step();
    }
    assert!((kw(&a, 0) - first).abs() < 0.01);
    for cap in [Some(0.), None] {
        a.apply(&Limit {
            outlet: 0,
            kw: cap,
            until: None,
        })
        .unwrap();
        a.step();
        assert_eq!(kw(&a, 0) == 0., cap.is_some());
    }
}

#[test]
fn pending_approval_holds_contact_and_denial_releases_without_payment() {
    let mut cfg = Config::new(1, Layout::Edison);
    cfg.supervised = true;
    let mut s = Station::new(cfg);
    advance(&mut s, 50);
    assert_eq!(s.site().utility_meter.energy.vehicle, 0.);
    assert!(
        s.observations()
            .outlets
            .iter()
            .all(|o| o.engaged.is_some() && !o.charging)
    );
    for outlet in 0..2 {
        let grant = Admission {
            outlet,
            attempt: 1,
            visit: format!("visit-{outlet:05}"),
            allow: outlet == 0,
        };
        s.apply(&grant).unwrap();
        s.step();
        assert!(s.apply(&grant).is_err());
    }
    advance(&mut s, 10);
    let stop = Stop {
        outlet: 0,
        attempt: 1,
    };
    s.apply(&stop).unwrap();
    s.step();
    assert!(s.apply(&stop).is_err());
    advance(&mut s, 60);
    assert_eq!(s.observations().exits, 2);
    assert_eq!(s.observations().outlets[0].receipts, 1);
    assert_eq!(s.observations().outlets[1].wh, 0.);
    assert!(s.site().total_revenue > 0.);
    assert_eq!(s.site().sessions_today, 0);
}

#[test]
fn jam_keeps_the_driver_and_bay_after_settlement() {
    let mut cfg = Config::new(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg);
    advance(&mut s, 24);
    s.apply(&Jam { outlet: 0 }).unwrap();
    advance(&mut s, 70);
    assert_eq!(s.observations().active["visit-00000"].stage, "stuck");
    assert_eq!(s.observations().exits, 0);
    assert_eq!(s.observations().outlets[0].receipts, 1);
}

#[test]
fn midnight_splits_a_receipt_and_keeps_the_oldest_vehicle_first() {
    let mut config = Config::new(1, Layout::Edison);
    config.start = 86400 - 24;
    let mut s = Station::new(config);
    let mut west = Station::new(Config {
        start: 86400 - 24 - 3 * 3600,
        ..Config::new(2, Layout::FirstStreet)
    });
    s.set_price(0.30);
    advance(&mut s, 24);
    let early = s.observations().outlets[0].wh / 1000.;
    assert!(early > 0.);
    s.set_price(0.60);
    advance(&mut s, 30);
    advance(&mut west, 54);
    assert!(west.periods.is_empty());
    assert_eq!(s.periods.len(), 1);
    assert!(s.observations().outlets[0].kw > s.observations().outlets[1].kw);
    advance(&mut s, 300);
    let first = &s.observations().outlets[0];
    assert_eq!(first.receipts, 1);
    assert!((f64::from(first.revenue) - (0.30 * early + 0.60 * (5. - early))).abs() < 0.0001);
    assert!((s.periods[0].energy.settled - early).abs() < 1e-5);
    assert!((s.site().utility_meter.energy.settled + early - 10.).abs() < 1e-5);
    assert_eq!(s.periods[0].energy.open, 0.);
    assert_eq!(s.site().sessions_today, 2);
}

#[test]
fn unavailable_during_approach_cannot_energize() {
    let mut cfg = Config::new(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg);
    advance(&mut s, 5);
    s.apply(&Availability {
        outlet: 0,
        enabled: false,
    })
    .unwrap();
    advance(&mut s, 20);
    assert_eq!(s.observations().outlets[0].wh, 0.);
    assert_eq!(s.observations().exits, 0);
    s.apply(&Availability {
        outlet: 0,
        enabled: true,
    })
    .unwrap();
    advance(&mut s, 110);
    assert_eq!(s.observations().exits, 1);
    assert_eq!(s.site().sessions_today, 1);
}

#[test]
fn technician_must_walk_before_releasing_a_stuck_visit() {
    let mut cfg = Config::new(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg);
    advance(&mut s, 24);
    s.apply(&Jam { outlet: 0 }).unwrap();
    advance(&mut s, 20);
    let req = s.incident(0).unwrap();
    s.send_worker(0, req).unwrap();
    advance(&mut s, 1);
    assert!(!s.technician().is_available());
    assert!(s.worker_position().is_some());
    assert!(s.observations().outlets[0].jammed);
    advance(&mut s, 80);
    assert_eq!(s.technician().status(), TechStatus::Repairing);
    advance(&mut s, 380);
    assert!(s.technician().is_available());
    assert!(s.incident(0).is_none());
    assert!(s.send_worker(0, req).is_err());
    assert_eq!(s.observations().exits, 1);
    assert_eq!(s.site().sessions_today, 1);
}

#[test]
fn one_booking_and_one_payment_survive_price_changes_and_replays() {
    let mut configs = vec![
        Config::new(1, Layout::Express),
        Config::new(2, Layout::Express),
    ];
    for c in &mut configs {
        c.arrivals_until = 0;
    }
    let mut net = Network::new(configs).unwrap();
    let command = Command::Fleet {
        id: "shift".into(),
        eligible: vec![2, 1],
        due: 10,
        price: 0.25,
        kwh: 1.,
    };
    net.apply(&command).unwrap();
    for _ in 0..30 * HZ {
        net.step();
    }
    net.sites.get_mut(&1).unwrap().set_price(1.25);
    net.apply(&command).unwrap();
    for _ in 0..70 * HZ {
        net.step();
    }
    assert_eq!(net.fleet["shift"].completed, Some(true));
    assert_eq!(net.sites[&2].observations().arrivals, 0);
    assert_eq!(net.accounts.postings.len(), 1);
    assert_eq!(net.accounts.cash_cents, 100_000_025);
}

#[test]
fn four_visits_and_seven_leads_share_one_company() {
    let mut n = Network::new(vec![
        Config::new(1, Layout::Edison),
        Config::new(2, Layout::FirstStreet),
    ])
    .unwrap();
    for _ in 0..320 * HZ {
        n.step();
    }
    assert_eq!(
        n.sites
            .values()
            .flat_map(|s| &s.observations().outlets)
            .map(|o| o.leads.len())
            .sum::<usize>(),
        7
    );
    assert_eq!(n.accounts.postings.len(), 4);
    assert!(n.accounts.cash_cents > 100_000_000);
    let cash = n.accounts.cash_cents;
    let (id, &amount) = n.accounts.postings.first_key_value().unwrap();
    assert!(!n.accounts.post(id.clone(), amount).unwrap());
    assert_eq!(cash, n.accounts.cash_cents);
}

#[test]
fn utility_import_limit_and_station_profile_are_distinct() {
    let mut s = Station::new(Config::new(1, Layout::Edison));
    advance(&mut s, 60);
    s.apply(&Limit {
        outlet: 0,
        kw: Some(20.),
        until: None,
    })
    .unwrap();
    s.apply(&Import {
        kw: Some(45.),
        until: Some(s.tick + 1),
    })
    .unwrap();
    s.step();
    assert!((s.site().grid_import.current_kw - 45.).abs() < 0.01);
    assert_eq!(s.observations().outlets[0].kw, 20.);
    assert!(s.observations().outlets[1].kw < 25.);
    s.step();
    assert!(s.site().grid_import.current_kw > 100.);
    assert_eq!(s.observations().outlets[0].kw, 20.);
}

#[test]
fn clock_changes_preserve_real_duration_and_priority() {
    for seconds in [-3600, 3600] {
        let mut config = Config::new(1, Layout::Edison);
        config.start = 7200 - 24;
        let mut s = Station::new(config);
        advance(&mut s, 24);
        s.apply(&Input::ZoneChange { seconds }).unwrap();
        advance(&mut s, 30);
        let o = &s.observations().outlets;
        assert!(o[0].kw > o[1].kw);
        assert!((s.site().utility_meter.energy.seconds - 54.).abs() < 0.001);
        assert!(s.periods.is_empty());
        assert_eq!(
            s.app.world().resource::<GameClock>().game_time,
            (7200 + seconds + 30) as f32
        );
    }
}

#[test]
fn next_arrival_after_midnight_cannot_jump_the_queue() {
    let mut s = Station::new(Config {
        start: 86400 - 24,
        arrivals_until: 1,
        ..Config::new(1, Layout::Edison)
    });
    advance(&mut s, 25);
    s.fleet("fleet-later".into(), 0.25, 5.);
    // Only the second pad has space. Use its compatible inlet.
    let mut sites = s.app.world_mut().resource_mut::<MultiSiteManager>();
    sites
        .active_site_mut()
        .unwrap()
        .driver_schedule
        .drivers
        .last_mut()
        .unwrap()
        .inlet = Some(ConnectorStandard::Nacs);
    advance(&mut s, 60);
    let o = &s.observations().outlets;
    assert!(o[0].kw > o[1].kw && o[1].kw > 0.);
    assert_eq!(s.periods.len(), 1);
}

#[test]
fn one_daily_contract_one_vehicle_one_retainer() {
    let configs = (1..=2)
        .map(|site| Config {
            utc_start: 86400 - 100,
            arrivals_until: 0,
            ..Config::new(site, Layout::Express)
        })
        .collect();
    let mut n = Network::new(configs).unwrap();
    let mut definition = builtin_fleet_contracts().pop().unwrap();
    definition.id = "acme".into();
    definition.site_archetype = SiteArchetype::GasStation;
    definition.vehicle_types = vec![VehicleType::Sedan];
    definition.vehicles_per_day = 1;
    definition.time_windows = vec![FleetTimeWindow {
        start_hour: 23,
        end_hour: 24,
        vehicle_count: 1,
    }];
    definition.daily_payment = 10.;
    definition.contracted_price_per_kwh = 0.25;
    let command = Command::Contract {
        definition: Box::new(definition),
        kwh: 1.,
    };
    n.apply(&command).unwrap();
    assert!(n.apply(&command).is_err());
    for _ in 0..101 * HZ {
        n.step();
    }
    assert_eq!(n.fleet.len(), 1);
    assert_eq!(n.fleet["daily/acme/0/0/1"].completed, Some(true));
    assert_eq!(n.sites[&1].observations().arrivals, 1);
    assert_eq!(n.sites[&2].observations().arrivals, 0);
    assert_eq!(n.accounts.cash_cents, 100_001_025);
    assert_eq!(n.accounts.postings.len(), 2);
}

/// A v2 fixture driven by the campaign clock, independent of Station::step.
/// The same hands, route and work must yield identical sale observations.
#[test]
fn campaign_clock_and_elapsed_host_agree_at_service_speed() {
    let config = Config::new(1, Layout::Express);
    let mut host = Station::new(config.clone());
    let mut site = station::load_site(SiteArchetype::GasStation);
    site.demand_state.enabled = false;
    let units = vec![
        ((2, 1), ChargerPadType::DCFC150),
        ((4, 1), ChargerPadType::DCFC150),
    ];
    let mut game = station::station_app(site, &units, HZ as usize, GameSpeed::Service);
    game.world_mut()
        .resource_mut::<AmbientTrafficTimer>()
        .timer
        .pause();
    game.insert_resource(ScriptRandom(rand::SeedableRng::seed_from_u64(config.seed)))
        .insert_resource(PhysicalConnections)
        .insert_resource(control::Mode(false))
        .add_systems(PreUpdate, (control::configure, control::refresh).chain())
        .init_resource::<TransformerSyncRevision>()
        .add_message::<TransformerWarningEvent>()
        .add_systems(PreUpdate, sync_transformers_with_grid)
        .add_systems(Update, power_system.in_set(GameSystemSet::PowerUpdate))
        .add_systems(PostUpdate, handle);
    observe::install(&mut game, units);
    for t in 0..120 * HZ {
        if t < config.arrivals_until {
            let mut sites = game.world_mut().resource_mut::<MultiSiteManager>();
            script(sites.active_site_mut().unwrap(), config.layout, t);
        }
        game.update();
        host.step();
        let other = game.world().resource::<Observations>();
        assert_eq!(
            other.active,
            host.observations().active,
            "movement tick {t}"
        );
        assert_eq!(
            other.outlets,
            host.observations().outlets,
            "energy tick {t}"
        );
    }
    let other = game
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    assert_eq!(host.site().utility_meter.energy, other.utility_meter.energy);
    assert_eq!(host.site().total_revenue, other.total_revenue);
}

#[test]
fn consumed_manifests_do_not_accumulate_or_evict_pending_arrivals() {
    let mut s = Station::new(Config {
        arrivals_until: 0,
        ..Config::new(1, Layout::EightBay)
    });
    {
        let mut sites = s.app.world_mut().resource_mut::<MultiSiteManager>();
        let site = sites.active_site_mut().unwrap();
        for n in 0..=64 {
            script(site, Layout::EightBay, (n / 8 * 300 + n % 8 * 2) * HZ);
        }
        let schedule = &mut site.driver_schedule;
        schedule.next_driver_index = 64;
        schedule.drivers[64].arrival_time = 2.;
    }
    advance(&mut s, 1);
    let schedule = &s.site().driver_schedule;
    assert_eq!(schedule.next_driver_index, 0);
    assert_eq!(schedule.drivers.len(), 1);
    assert_eq!(schedule.drivers[0].id, "visit-00064");
    advance(&mut s, 2);
    assert_eq!(s.observations().arrivals, 1);
    assert!(s.observations().active.contains_key("visit-00064"));
}

#[test]
fn eight_bay_sites_keep_charging_outside_the_subscription() {
    let mut network = Network::new(vec![
        Config::new(1, Layout::EightBay),
        Config::new(253, Layout::EightBay),
    ])
    .unwrap();
    for _ in 0..70 * HZ {
        network.step();
    }
    for site in network.sites.values() {
        let obs = site.observations();
        assert_eq!(obs.outlets.len(), 8);
        assert_eq!(obs.arrivals, 8);
        assert_eq!(
            obs.outlets.iter().filter(|o| o.kw > 0.).count(),
            8,
            "{obs:?}"
        );
    }
    let selected = network.snapshot_for(|id| id == 253);
    assert_eq!(selected["sites"].as_array().unwrap().len(), 1);
    assert_eq!(selected["sites"][0]["id"], 253);
    for _ in 0..200 * HZ {
        network.step();
    }
    for site in network.sites.values() {
        let obs = site.observations();
        assert_eq!(
            (obs.arrivals, obs.exits, site.site().sessions_today),
            (8, 8, 8)
        );
        assert!(obs.outlets.iter().all(|o| o.receipts == 1));
    }
    assert_eq!(network.accounts.postings.len(), 16);
}
