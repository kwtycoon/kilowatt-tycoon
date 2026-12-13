use super::*;
use Input::*;
use kwt_engine::clock::GameClock;
use kwt_engine::technician::TechStatus;

fn advance(station: &mut Station, seconds: u64) {
    for _ in 0..seconds * HZ {
        station.step();
    }
}

#[test]
fn physical_visit_queues_drives_and_walks_before_power() {
    let mut s = Station::new(Config::accelerated(1, Layout::Express)).unwrap();
    advance(&mut s, 120);
    let world = s.engine.world_mut();
    // Do not link rendering just to check for accidental asset resources.
    assert!(
        !world
            .iter_resources()
            .any(|(_, r, _)| r.name().contains("bevy_asset::"))
    );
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
    assert_eq!(s.site().sessions, 4);
    assert!((s.site().meter.energy.vehicle - 1.4).abs() < 1e-4);
    assert!((s.site().meter.energy.seconds - 120.).abs() < 1e-4);
    assert!((s.site().revenue - 0.63).abs() < 1e-5);
}

#[test]
fn one_clock_two_grids_and_both_update_orders() {
    let edison = Config::accelerated(1, Layout::Edison);
    let street = Config::accelerated(2, Layout::FirstStreet);
    let mut a = Station::new(edison.clone()).unwrap();
    let mut b = Station::new(street.clone()).unwrap();
    advance(&mut a, 100);
    advance(&mut b, 100);
    for reverse in [false, true] {
        let mut x = Station::new(edison.clone()).unwrap();
        let mut y = Station::new(street.clone()).unwrap();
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
        assert_eq!(x.site().meter.energy, a.site().meter.energy);
        assert_eq!(y.site().meter.energy, b.site().meter.energy);
    }
    let kw = |s: &Station, i: usize| s.observations().outlets[i].kw;
    assert!(
        // An EV9 and an Ioniq 6, each on its own onboard charger.
        (b.site().grid_import.vehicle_kw - 21.9).abs() < 0.01,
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
    let until = a.tick() + 3;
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
    assert!((b.site().grid_import.vehicle_kw - 21.9).abs() < 0.01);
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
    let mut cfg = Config::accelerated(1, Layout::Edison);
    cfg.supervised = true;
    let mut s = Station::new(cfg).unwrap();
    advance(&mut s, 50);
    assert_eq!(s.site().meter.energy.vehicle, 0.);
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
    assert!(s.site().revenue > 0.);
    assert_eq!(s.site().sessions, 0);
}

#[test]
fn jam_keeps_the_driver_and_bay_after_settlement() {
    let mut cfg = Config::accelerated(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg).unwrap();
    advance(&mut s, 24);
    s.apply(&Jam { outlet: 0 }).unwrap();
    advance(&mut s, 70);
    assert_eq!(s.observations().active["visit-00000"].stage, "stuck");
    assert_eq!(s.observations().exits, 0);
    assert_eq!(s.observations().outlets[0].receipts, 1);
}

#[test]
fn midnight_splits_a_receipt_and_keeps_the_oldest_vehicle_first() {
    let mut config = Config::accelerated(1, Layout::Edison);
    config.start = 86400 - 24;
    let mut s = Station::new(config).unwrap();
    let mut west = Station::new(Config {
        start: 86400 - 24 - 3 * 3600,
        ..Config::accelerated(2, Layout::FirstStreet)
    })
    .unwrap();
    s.set_price(0.30);
    advance(&mut s, 24);
    let early = s.observations().outlets[0].wh / 1000.;
    assert!(early > 0.);
    s.set_price(0.60);
    advance(&mut s, 30);
    advance(&mut west, 54);
    assert!(west.engine.periods.is_empty());
    assert_eq!(s.engine.periods.len(), 1);
    assert!(s.observations().outlets[0].kw > s.observations().outlets[1].kw);
    advance(&mut s, 300);
    let first = &s.observations().outlets[0];
    assert_eq!(first.receipts, 1);
    assert!((f64::from(first.revenue) - (0.30 * early + 0.60 * (5. - early))).abs() < 0.0001);
    assert!((s.engine.periods[0].energy.settled - early).abs() < 1e-5);
    assert!((s.site().meter.energy.settled + early - 10.).abs() < 1e-5);
    assert_eq!(s.engine.periods[0].energy.open, 0.);
    assert_eq!(s.site().sessions, 2);
}

#[test]
fn unavailable_during_approach_cannot_energize() {
    let mut cfg = Config::accelerated(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg).unwrap();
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
    assert_eq!(s.site().sessions, 1);
}

#[test]
fn technician_must_walk_before_releasing_a_stuck_visit() {
    let mut cfg = Config::accelerated(1, Layout::Express);
    cfg.arrivals_until = 1;
    let mut s = Station::new(cfg).unwrap();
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
    assert_eq!(s.site().sessions, 1);
}

#[test]
fn one_booking_and_one_payment_survive_price_changes_and_replays() {
    let mut configs = vec![
        Config::accelerated(1, Layout::Express),
        Config::accelerated(2, Layout::Express),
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
        Config::accelerated(1, Layout::Edison),
        Config::accelerated(2, Layout::FirstStreet),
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
    let mut s = Station::new(Config::accelerated(1, Layout::Edison)).unwrap();
    advance(&mut s, 60);
    s.apply(&Limit {
        outlet: 0,
        kw: Some(20.),
        until: None,
    })
    .unwrap();
    s.apply(&Import {
        kw: Some(45.),
        until: Some(s.tick() + 1),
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
        let mut config = Config::accelerated(1, Layout::Edison);
        config.start = 7200 - 24;
        let mut s = Station::new(config).unwrap();
        advance(&mut s, 24);
        s.apply(&Input::ZoneChange { seconds }).unwrap();
        advance(&mut s, 30);
        let o = &s.observations().outlets;
        assert!(o[0].kw > o[1].kw);
        assert!((s.site().meter.energy.seconds - 54.).abs() < 0.001);
        assert!(s.engine.periods.is_empty());
        assert_eq!(
            s.engine.world().resource::<GameClock>().game_time,
            (7200 + seconds + 30) as f32
        );
    }
}

#[test]
fn next_arrival_after_midnight_cannot_jump_the_queue() {
    let mut s = Station::new(Config {
        start: 86400 - 24,
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Edison)
    })
    .unwrap();
    advance(&mut s, 25);
    s.fleet("fleet-later".into(), 0.25, 5.);
    // Only the second pad has space. Use its compatible inlet.
    s.engine
        .world_mut()
        .resource_mut::<StationSite>()
        .arrivals
        .drivers
        .last_mut()
        .unwrap()
        .inlet = Some(ConnectorStandard::Nacs);
    advance(&mut s, 60);
    let o = &s.observations().outlets;
    assert!(o[0].kw > o[1].kw && o[1].kw > 0.);
    assert_eq!(s.engine.periods.len(), 1);
}

#[test]
fn one_daily_contract_one_vehicle_one_retainer() {
    let configs = (1..=2)
        .map(|site| Config {
            utc_start: 86400 - 100,
            arrivals_until: 0,
            ..Config::accelerated(site, Layout::Express)
        })
        .collect();
    let mut n = Network::new(configs).unwrap();
    let mut definition = serde_json::from_str::<FleetContractDef>(include_str!(
        "../../../assets/data/fleets/grabfood_saigon.fleet.json"
    ))
    .unwrap();
    definition.id = "acme".into();
    definition.site_archetype = "GasStation".into();
    definition.vehicle_types = vec![VehicleType::Sedan];
    definition.vehicles_per_day = 1;
    definition.time_windows = vec![kwt_engine::fleet::FleetTimeWindow {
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
    for tick in 1..=101 * HZ {
        n.step();
        if tick == 100 * HZ {
            assert_eq!(n.accounts.postings["contract/acme/0/retainer"], 1000);
        }
        if tick == 25 * HZ || tick == 100 * HZ || tick == 101 * HZ {
            n = Network::restore(&n.checkpoint().unwrap()).unwrap();
            assert!(n.apply(&command).is_err());
        }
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
fn consumed_manifests_do_not_accumulate_or_evict_pending_arrivals() {
    let mut s = Station::new(Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::EightBay)
    })
    .unwrap();
    {
        let site = &mut *s.engine.site_mut();
        for n in 0..=64 {
            Layout::EightBay.script(site.id, &mut site.arrivals, (n / 8 * 300 + n % 8 * 2) * HZ);
        }
        let schedule = &mut site.arrivals;
        schedule.next_driver_index = 64;
        schedule.drivers[64].arrival_time = 2.;
    }
    advance(&mut s, 1);
    let schedule = &s.site().arrivals;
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
        Config::accelerated(1, Layout::EightBay),
        Config::accelerated(253, Layout::EightBay),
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
        assert_eq!((obs.arrivals, obs.exits, site.site().sessions), (8, 8, 8));
        assert!(obs.outlets.iter().all(|o| o.receipts == 1));
    }
    assert_eq!(network.accounts.postings.len(), 16);
}

#[test]
fn scripted_fault_uses_site_monitoring_and_real_elapsed_time_across_midnight() {
    let mut station = Station::new(Config {
        start: 86400 - 5,
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    })
    .unwrap();
    station.step();
    {
        let site = &mut *station.engine.site_mut();
        site.monitoring.delay_secs = Some(10.);
        site.maintenance = 0.;
    }
    station.apply(&Fault { outlet: 0 }).unwrap();
    let before = unit_at(&station, 0).clone();
    assert!(!before.fault_is_detected);
    advance(&mut station, 9);
    assert!(!unit_at(&station, 0).fault_is_detected);
    advance(&mut station, 2);
    let after = unit_at(&station, 0);
    assert!(after.fault_is_detected && after.fault_discovered);
    assert_eq!(after.current_fault, Some(FaultType::GroundFault));
    assert!(after.reliability < before.reliability);
    assert_eq!(after.hours_since_last_fault, before.hours_since_last_fault);
    assert_eq!(station.observations().outlets[0].wh, 0.);
    assert!(unit_at(&station, 1).hours_since_last_fault > 0.);
}

fn unit_at(s: &Station, index: usize) -> &Charger {
    s.engine
        .world()
        .get::<Charger>(s.entity(index).unwrap())
        .unwrap()
}

#[test]
fn seeded_faults_replay_without_changing_scripted_station_defaults() {
    let cfg = Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    };
    let mut scripted = Station::new(cfg.clone()).unwrap();
    scripted.step();
    assert_eq!(unit_at(&scripted, 0).connector_jam_chance, 0.);
    let cfg = Config {
        random_faults: true,
        ..cfg
    };
    let mut a = Station::new(cfg.clone()).unwrap();
    let mut b = Station::new(cfg).unwrap();
    for s in [&mut a, &mut b] {
        advance(s, 2);
        assert!(unit_at(s, 0).connector_jam_chance > 0.);
    }
    assert_eq!(a.observations(), b.observations());
    let next = |s: &mut Station| {
        use rand::Rng;
        s.engine
            .world_mut()
            .resource_mut::<kwt_engine::headless::FaultRolls>()
            .0
            .as_mut()
            .unwrap()
            .random::<u64>()
    };
    let draw = next(&mut a);
    assert_eq!(draw, next(&mut b));
    let mut untouched = <rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(a.config.seed);
    assert_ne!(draw, rand::Rng::random::<u64>(&mut untouched));
}

#[test]
fn standalone_station_matches_network_outlets_each_tick() {
    use kwt_engine::{charger::Charger as Unit, lifecycle::ChargerIndex};
    for layout in [
        Layout::Express,
        Layout::Edison,
        Layout::FirstStreet,
        Layout::EightBay,
    ] {
        let cfg = Config::accelerated(1, layout);
        let id = SiteId(cfg.site);
        let mut local =
            kwt_engine::headless::Station::new(maps(), id, layout, cfg.start, cfg.seed).unwrap();
        let mut network = Station::new(cfg.clone()).unwrap();
        for t in 0..120 * HZ {
            if t < cfg.arrivals_until {
                local.script();
            }
            network.step();
            local.step();
            let world = local.world();
            for outlet in &network.observations().outlets {
                let (x, y) = outlet.pad;
                let entity = world
                    .resource::<ChargerIndex>()
                    .get_by_position(id, x, y)
                    .unwrap();
                let c = world.get::<Unit>(entity).unwrap();
                assert_eq!(
                    (
                        c.is_charging,
                        c.connectors.engaged,
                        c.flow.output_kw,
                        c.total_revenue,
                        c.receipt.as_ref().map_or(0, |r| r.serial)
                    ),
                    (
                        outlet.charging,
                        outlet.engaged,
                        outlet.kw,
                        outlet.revenue,
                        outlet.receipts
                    ),
                    "{layout:?} tick {t} pad {x},{y}",
                );
            }
        }
        assert_eq!(
            local.site().meter.energy.vehicle,
            network.site().meter.energy.vehicle
        );
    }
}

#[test]
fn repeated_restores_match_continuous_network_during_mixed_traffic() {
    let configs: Vec<_> = [
        Layout::Express,
        Layout::EightBay,
        Layout::FirstStreet,
        Layout::Edison,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, layout)| Config {
        start: 86400 - 28,
        arrivals_until: 360 * HZ,
        random_faults: true,
        ..Config::accelerated(i as u32 + 1, layout)
    })
    .collect();
    let mut a = Network::new(configs.clone()).unwrap();
    let mut b = Network::new(configs).unwrap();
    let mut cursor = 0;
    for tick in 1..=380 * HZ {
        for n in [&mut a, &mut b] {
            match tick {
                2 => n
                    .apply(&Command::Fleet {
                        id: "shift".into(),
                        eligible: vec![1],
                        due: 900,
                        kwh: 1.,
                        price: 0.25,
                    })
                    .unwrap(),
                420 => n
                    .apply(&Command::Site {
                        site: 4,
                        input: Limit {
                            outlet: 0,
                            kw: Some(22.),
                            until: Some(1300),
                        },
                    })
                    .unwrap(),
                480 => n
                    .apply(&Command::Site {
                        site: 4,
                        input: Import {
                            kw: Some(80.),
                            until: Some(1670),
                        },
                    })
                    .unwrap(),
                900 => n
                    .apply(&Command::Site {
                        site: 4,
                        input: Price { price: 0.89 },
                    })
                    .unwrap(),
                _ => {}
            }
            n.step();
        }
        if [
            1, 177, 525, 680, 820, 841, 903, 1122, 1270, 1530, 2110, 2740, 4600, 7100, 9480, 10300,
        ]
        .contains(&tick)
        {
            let checkpoint = b.checkpoint().unwrap();
            b = Network::restore(&checkpoint).unwrap();
            assert_eq!(a.snapshot(), b.snapshot(), "restore tick {tick}");
        }
        for (id, site) in &a.sites {
            let other = &b.sites[id];
            assert_eq!(
                site.observations(),
                other.observations(),
                "site {id} tick {tick}"
            );
            assert_eq!(
                site.site().meter.energy,
                other.site().meter.energy,
                "energy site {id} tick {tick}"
            );
        }
        if tick % HZ == 0 {
            let expected = a.events_since(cursor).unwrap();
            assert_eq!(
                expected,
                b.events_since(cursor).unwrap(),
                "transitions at tick {tick}"
            );
            cursor = expected.through;
            assert_eq!(a.snapshot(), b.snapshot(), "tick {tick}");
            assert_eq!(a.accounts.postings, b.accounts.postings);
        }
    }
    assert_eq!(b.fleet["shift"].completed, Some(true));
}

#[test]
fn checkpoint_preserves_pending_admission_and_release() {
    let mut a = Network::new(vec![Config {
        supervised: true,
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Edison)
    }])
    .unwrap();
    for _ in 0..45 * HZ {
        a.step();
    }
    let mut b = Network::restore(&a.checkpoint().unwrap()).unwrap();
    let allow = Command::Site {
        site: 1,
        input: Admission {
            outlet: 0,
            visit: "visit-00000".into(),
            attempt: 1,
            allow: true,
        },
    };
    for n in [&mut a, &mut b] {
        n.apply(&allow).unwrap();
        n.step();
        assert!(n.apply(&allow).is_err());
    }
    for i in 0..100 * HZ {
        if i == 180 {
            b = Network::restore(&b.checkpoint().unwrap()).unwrap();
        }
        if i == 240 {
            for n in [&mut a, &mut b] {
                n.apply(&Command::Site {
                    site: 1,
                    input: Stop {
                        outlet: 0,
                        attempt: 1,
                    },
                })
                .unwrap();
            }
        }
        a.step();
        b.step();
        assert_eq!(
            a.sites[&1].observations(),
            b.sites[&1].observations(),
            "tick {i}"
        );
    }
    assert_eq!(a.accounts.postings, b.accounts.postings);
    assert_eq!(b.accounts.postings.len(), 1);
}

#[test]
fn checkpoint_keeps_worker_and_stuck_driver_in_sync() {
    let mut live = Network::new(vec![Config {
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    for _ in 0..24 * HZ {
        live.step();
    }
    live.apply(&Command::Site {
        site: 1,
        input: Jam { outlet: 0 },
    })
    .unwrap();
    for _ in 0..20 * HZ {
        live.step();
    }
    live.calendar.location = Some(1);
    live.apply(&Command::Order {
        id: "onsite".into(),
        site: 1,
        outlet: 0,
        incident: live.sites[&1].incident(0).unwrap(),
        priority: 1,
    })
    .unwrap();
    live.apply(&Command::Dispatch {
        id: "onsite".into(),
        revision: 1,
        window: Some((0, 1000 * HZ)),
    })
    .unwrap();
    for _ in 0..HZ {
        live.step();
    }
    assert!(live.sites.get_mut(&1).unwrap().worker_position().is_some());
    let mut resumed = Network::restore(&live.checkpoint().unwrap()).unwrap();
    for tick in 0..460 * HZ {
        if tick == 80 * HZ {
            assert_eq!(live.sites[&1].technician().status(), TechStatus::Repairing);
            resumed = Network::restore(&resumed.checkpoint().unwrap()).unwrap();
        }
        if tick % HZ == 0 {
            assert_eq!(live.snapshot(), resumed.snapshot(), "tick {tick}");
        }
        live.step();
        resumed.step();
    }
    assert_eq!(
        resumed.calendar.orders["onsite"].status,
        operations::Status::Resolved
    );
    assert_eq!(resumed.sites[&1].observations().exits, 1);
    let batch = resumed.events_since(0).unwrap();
    assert_eq!(batch, live.events_since(0).unwrap());
    let faults: Vec<_> = batch
        .events
        .iter()
        .filter_map(|e| match e.event {
            Transition::FaultRaised { charger, fault } => Some((charger, fault, true)),
            Transition::FaultCleared { charger, fault, .. } => Some((charger, fault, false)),
            _ => None,
        })
        .collect();
    let charger = resumed.sites[&1].observations().outlets[0].charger_id;
    assert_eq!(
        faults,
        vec![
            (charger, FaultType::StuckConnector, true),
            (charger, FaultType::StuckConnector, false)
        ]
    );
    assert_eq!(live.accounts.postings, resumed.accounts.postings);
}

#[test]
fn refit_checks_the_entire_cabinet_order_before_publishing_anything() {
    use kwt_engine::{control::OutletControl, grid::ChargerPadType};
    let mut n = Network::new(vec![Config {
        arrivals_until: 0,
        supervised: true,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.step();
    let site = n.sites[&1].site();
    let pad = site.pads[1];
    let retained = site.pads[0];
    let mut grid = site.grid.clone();
    let model = grid.get_tile(pad.0, pad.1).unwrap().charger_type.unwrap();
    grid.remove_equipment(pad.0, pad.1).unwrap();
    n.refit(1, grid.clone()).unwrap();
    grid.install_at_pad(pad, model).unwrap();
    let setup = ChargerSetup {
        pad,
        model,
        finish: 2,
        swivel: true,
        video_ad_enabled: false,
    };
    let wrong = if model == ChargerPadType::L2 {
        ChargerPadType::DCFC150
    } else {
        ChargerPadType::L2
    };
    let cursor = n.event_cursor();
    let before = n.snapshot_for(|_| true);
    let serial = n.sites[&1].next_charger;
    for invalid in [
        setup,
        ChargerSetup { finish: 3, ..setup },
        ChargerSetup {
            pad: retained,
            ..setup
        },
        ChargerSetup {
            pad: (-1, 0),
            ..setup
        },
        ChargerSetup {
            model: wrong,
            ..setup
        },
    ] {
        assert!(n.refit_with(1, grid.clone(), &[invalid, setup]).is_err());
        assert_eq!(n.event_cursor(), cursor);
        assert_eq!(n.sites[&1].next_charger, serial);
        assert!(
            n.snapshot_for(|_| true) == before,
            "refusal changed the station"
        );
    }
    n.refit_with(1, grid, &[setup]).unwrap();
    let station = &n.sites[&1];
    let (index, outlet) = station
        .observations()
        .outlets
        .iter()
        .enumerate()
        .find(|(_, o)| o.pad == pad)
        .unwrap();
    assert_eq!(outlet.finish, 2);
    assert_eq!(outlet.charger_id.serial, serial);
    let entity = station.entity(index).unwrap();
    let unit = station.world().get::<Charger>(entity).unwrap();
    assert_eq!(unit.connectors.finish, outlet.finish);
    assert!(unit.connectors.reinforced_guide[0]);
    assert!(
        station
            .world()
            .get::<OutletControl>(entity)
            .unwrap()
            .supervised
    );
    assert_eq!(n.events_since(cursor).unwrap().events.len(), 1);
}

#[test]
fn refit_preserves_the_running_sale_and_resumes_the_edited_lot() {
    let mut n = Network::new(vec![Config::accelerated(1, Layout::Express)]).unwrap();
    for _ in 0..720 {
        n.step();
    }
    let index = n.sites[&1]
        .observations()
        .outlets
        .iter()
        .position(|o| o.charging && o.wh > 0.)
        .unwrap();
    let entity = n.sites[&1].entity(index).unwrap();
    let before = n.sites[&1].observations().outlets[index].clone();
    let mut sale = n.sites[&1].site().grid.clone();
    sale.remove_equipment(before.pad.0, before.pad.1).unwrap();
    assert!(n.refit(1, sale).is_err());
    let mut grid = n.sites[&1].site().grid.clone();
    let width = grid.width;
    let pad = (0..grid.height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .find(|&(x, y)| {
            grid.install(x, y, kwt_engine::grid::Equipment::Booster)
                .is_ok()
        })
        .unwrap();
    n.refit(1, grid).unwrap();
    assert_eq!(n.sites[&1].entity(index).unwrap(), entity);
    assert_eq!(n.sites[&1].observations().outlets[index], before);
    assert_eq!(
        n.sites[&1].site().grid.get_content(pad.0, pad.1),
        kwt_engine::grid::TileContent::BoosterPad
    );
    let mut resumed = Network::restore(&n.checkpoint().unwrap()).unwrap();
    for _ in 0..90 {
        n.step();
        resumed.step();
        assert_eq!(n.sites[&1].observations(), resumed.sites[&1].observations());
    }
    assert!(n.sites[&1].observations().outlets[index].wh > before.wh);
    assert_eq!(n.accounts.postings, resumed.accounts.postings);
    assert_eq!(n.snapshot_for(|_| true), resumed.snapshot_for(|_| true));
}

#[test]
fn selling_an_earlier_pad_preserves_the_other_cabinet_identity() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.step();
    let name = unit_at(&n.sites[&1], 1).id.clone();
    let mut grid = n.sites[&1].site().grid.clone();
    grid.remove_equipment(2, 1).unwrap();
    n.refit(1, grid).unwrap();
    assert_eq!(n.sites[&1].observations().outlets.len(), 1);
    let mut resumed = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(unit_at(&resumed.sites[&1], 0).id, name);
    for network in [&mut n, &mut resumed] {
        let mut grid = network.sites[&1].site().grid.clone();
        grid.install_at_pad((2, 1), kwt_engine::grid::ChargerPadType::DCFC50)
            .unwrap();
        network.refit(1, grid).unwrap();
        assert_eq!(network.sites[&1].observations().outlets[1].rating, 50.);
    }
    resumed = Network::restore(&resumed.checkpoint().unwrap()).unwrap();
    resumed.step();
    n.step();
    assert_eq!(n.snapshot_for(|_| true), resumed.snapshot_for(|_| true));
}
