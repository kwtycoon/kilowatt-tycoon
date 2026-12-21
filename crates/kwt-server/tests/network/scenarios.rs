//! The same fixed-step worlds run in a live host and in accelerated tests.
use kwt_server::{operations::Status, *};

fn company() -> Network {
    Network::new((1..=2).map(|i| Config::new(i, Layout::Express)).collect()).unwrap()
}
fn id(site: u32) -> ChargerId {
    ChargerId {
        location: LocationId(site),
        serial: 1,
    }
}
fn driver(site: u32, tick: u64) -> Arrival {
    Arrival {
        location: LocationId(site),
        tick,
        visit: "guest".into(),
        energy_kwh: 0.5,
        patience: PatienceLevel::Low,
        vehicle: VehicleType::Sedan,
        model: None,
        inlet: Some(ConnectorStandard::Ccs1),
    }
}
fn advance(n: &mut Network, tick: u64) {
    while n.tick < tick {
        n.step()
    }
}
fn restore(n: &mut Network) -> Network {
    let report = n.business_report();
    let copy = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(report, copy.business_report());
    copy
}
fn plan() -> Scenario {
    Scenario {
        // Intentionally unordered. Both sites can receive the same local visit ID.
        arrivals: [driver(2, 120 * HZ), driver(1, 100 * HZ)].into(),
        faults: [
            ScheduledFault {
                tick: 3,
                charger: id(1),
                fault: FaultType::GroundFault,
            },
            ScheduledFault {
                tick: 1,
                charger: id(2),
                fault: FaultType::CableDamage,
            },
        ]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 20,
            available_until: 600 * HZ,
            travel_ticks: 30,
            repair_ticks: 3 * HZ as u32,
        }),
    }
}

#[test]
fn invalid_scenarios_do_not_partially_install() {
    let mut n = company();
    let mut bad = plan();
    bad.arrivals.push_back(driver(1, 42));
    assert!(n.configure_scenario(bad).is_err());
    let mut bad = plan();
    bad.faults[1].charger = id(7);
    assert!(n.configure_scenario(bad).is_err());
    let mut bad = plan();
    bad.technician.as_mut().unwrap().repair_ticks = 0;
    assert!(n.configure_scenario(bad).is_err());
    n.configure_scenario(plan()).unwrap();
    assert!(n.configure_scenario(plan()).is_err());
    n.step();
    assert_eq!(
        n.outlet(id(2)).unwrap().active_fault,
        Some(FaultType::CableDamage)
    );
    assert_eq!(n.outlet(id(1)).unwrap().active_fault, None);
}

#[test]
fn queued_inputs_active_worker_and_lifetime_meter_survive_restart() {
    let mut n = company();
    n.configure_scenario(plan()).unwrap();
    n.step();
    let mut n = restore(&mut n);
    advance(&mut n, 5);
    let faults: Vec<_> = n
        .events_since(0)
        .unwrap()
        .events
        .into_iter()
        .filter_map(|e| match e.event {
            Transition::FaultRaised { charger, .. } => Some((e.tick, charger)),
            _ => None,
        })
        .collect();
    assert_eq!(faults, [(1, id(2)), (3, id(1))]);
    for site in [2, 1] {
        let incident = n.sites[&site].incident(0).unwrap();
        assert_eq!(
            n.dispatch_repair(id(site), incident, if site == 1 { 10 } else { 1 })
                .unwrap(),
            CommandStatus::Pending
        );
        assert!(n.dispatch_repair(id(site), incident, 1).is_err());
    }
    advance(&mut n, 20);
    assert!(n.calendar.active.is_none());
    n.step();
    let job = n.calendar.active.clone().unwrap();
    assert_eq!(n.calendar.orders[&job].site, 1);
    assert_eq!(n.calendar.orders[&job].status, Status::Travelling);
    advance(&mut n, 60);
    assert_eq!(n.calendar.orders[&job].status, Status::OnSite);
    let mut resumed = restore(&mut n);
    for tick in [40 * HZ, 105 * HZ, 135 * HZ, 200 * HZ] {
        advance(&mut n, tick);
        advance(&mut resumed, tick);
        assert_eq!(n.business_report(), resumed.business_report());
        assert_eq!(n.accounts.postings, resumed.accounts.postings);
        resumed = restore(&mut resumed);
    }
    let report = n.business_report();
    assert_eq!(report.technician.travel_ticks, 60);
    assert!(report.technician.on_site_ticks >= 2 * 3 * HZ);
    assert!(report.repair_cost_cents > 0);
    assert!(
        n.calendar
            .orders
            .values()
            .all(|o| o.status == Status::Resolved)
    );
    assert_eq!(
        report.repair_cost_cents,
        -n.accounts
            .postings
            .iter()
            .filter(|(k, _)| k.contains("/repair/"))
            .map(|(_, v)| v)
            .sum::<i64>()
    );
    for s in &report.locations {
        assert_eq!((s.arrivals, s.served, s.abandoned, s.retried), (1, 1, 0, 0));
        assert_eq!(
            s.chargers
                .iter()
                .map(|c| c.successful_attempts)
                .sum::<u64>(),
            1
        );
        let energy = s.chargers.iter().map(|c| c.energy_wh).sum::<f64>();
        assert!((energy - 500.).abs() < 0.01);
        let c = &s.chargers[0];
        assert!(c.fault_ticks > 0);
        assert_eq!(
            c.availability,
            Some(1. - c.fault_ticks as f64 / report.tick as f64)
        );
    }
}

#[test]
fn mid_charge_fault_counts_the_attempt_and_preserves_the_physical_meter() {
    let mut n = company();
    let mut guest = driver(1, 2);
    guest.energy_kwh = 3.;
    n.configure_scenario(Scenario {
        arrivals: [guest].into(),
        faults: [ScheduledFault {
            tick: 30 * HZ,
            charger: id(1),
            fault: FaultType::GroundFault,
        }]
        .into(),
        ..Scenario::default()
    })
    .unwrap();
    n.step();
    n.apply(&Command::Operate {
        network_id: n.id().clone(),
        operation: Operation::Reserve {
            charger: id(1),
            reservation: Reservation {
                id: "test".into(),
                visit: "guest".into(),
                until: 50 * HZ,
            },
        },
    })
    .unwrap();
    advance(&mut n, 30 * HZ - 1);
    let delivered = n.outlet(id(1)).unwrap().wh;
    assert!(delivered > 0., "{:?}", n.sites[&1].observations());
    let mut copy = restore(&mut n);
    n.step();
    copy.step();
    assert_eq!(n.business_report(), copy.business_report());
    let mut copy = restore(&mut copy);
    advance(&mut copy, 210 * HZ);
    advance(&mut n, 210 * HZ);
    let report = n.business_report();
    assert_eq!(report, copy.business_report());
    let s = &report.locations[0];
    let c = &s.chargers[0];
    assert_eq!(c.energy_wh, delivered);
    assert_eq!((c.successful_attempts, c.failed_attempts), (0, 1));
    assert_eq!(s.served + s.abandoned, 1);
    assert_eq!(c.fault_ticks, 180 * HZ);
}

#[test]
fn an_arrival_is_a_known_model_with_room_for_its_energy() {
    let plan = |model: Option<&str>, energy_kwh| {
        let mut n = Network::new(vec![Config {
            random_faults: false,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        n.configure_scenario(Scenario {
            arrivals: [Arrival {
                model: model.map(Into::into),
                energy_kwh,
                ..driver(1, 2)
            }]
            .into(),
            ..Default::default()
        })
    };
    plan(None, 74.).unwrap();
    plan(Some("Tesla Model S"), 90.).unwrap();
    assert!(plan(None, 90.).unwrap_err().contains("Ioniq 6 holds 74"));
    assert!(plan(Some("Batmobile"), 1.).unwrap_err().contains("unknown"));
}

mod runtime_arrival {
    use super::*;

    fn quiet(config: Config) -> Network {
        Network::new(vec![Config {
            arrivals_until: 0,
            ..config
        }])
        .unwrap()
    }

    fn arrive(n: &mut Network, arrival: Arrival) -> CommandOutcome {
        let command = Command::Arrive { arrival };
        // The same decimal-safe decode path a host uses.
        let json = serde_json::to_string(&command).unwrap();
        n.execute(&Command::from_json(&json).unwrap())
    }

    fn refused(n: &mut Network, arrival: Arrival, reason: ArrivalRefusal) {
        let outcome = arrive(n, arrival);
        assert_eq!(outcome.status, CommandStatus::Rejected);
        assert_eq!(outcome.reason.as_deref(), Some(reason.as_str()));
    }

    fn guest_events(n: &Network) -> Vec<Transition> {
        n.events_since(0)
            .unwrap()
            .events
            .into_iter()
            .map(|e| e.event)
            .collect()
    }

    #[test]
    fn a_runtime_arrival_matches_the_same_configured_arrival() {
        let mut configured = company();
        configured
            .configure_scenario(Scenario {
                arrivals: [driver(1, 2 * HZ)].into(),
                ..Scenario::default()
            })
            .unwrap();
        let mut runtime = Network::new(
            (1..=2)
                .map(|i| Config {
                    arrivals_until: 0,
                    ..Config::new(i, Layout::Express)
                })
                .collect(),
        )
        .unwrap();
        advance(&mut configured, HZ);
        advance(&mut runtime, HZ);
        assert_eq!(
            arrive(&mut runtime, driver(1, 2 * HZ)).status,
            CommandStatus::Applied
        );
        advance(&mut configured, 200 * HZ);
        advance(&mut runtime, 200 * HZ);
        assert_eq!(configured.business_report(), runtime.business_report());
        assert_eq!(guest_events(&configured), guest_events(&runtime));
        let s = &runtime.business_report().locations[0];
        assert_eq!((s.arrivals, s.served), (1, 1));
    }

    #[test]
    fn a_pending_runtime_arrival_survives_a_checkpoint() {
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        advance(&mut n, HZ);
        arrive(&mut n, driver(1, 3 * HZ));
        let mut copy = restore(&mut n);
        assert_eq!(
            arrive(&mut copy, driver(1, 3 * HZ)).status,
            CommandStatus::Applied
        );
        for tick in [3 * HZ, 3 * HZ + 1, 200 * HZ] {
            advance(&mut n, tick);
            advance(&mut copy, tick);
            assert_eq!(n.business_report(), copy.business_report());
        }
        assert_eq!(copy.sites[&1].observations().arrivals, 1);
        assert_eq!(copy.business_report().locations[0].served, 1);
    }

    #[test]
    fn refusals_name_the_reason_and_a_repeat_applies_once() {
        for reason in [ArrivalRefusal::PastTick, ArrivalRefusal::AboveBattery] {
            assert_eq!(
                serde_json::to_value(reason).unwrap(),
                serde_json::json!(reason.as_str())
            );
        }
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        advance(&mut n, HZ);
        let now = n.tick;
        refused(&mut n, driver(1, now), ArrivalRefusal::PastTick);
        refused(&mut n, driver(9, now + 5), ArrivalRefusal::UnknownLocation);
        let fleet = Arrival {
            visit: "fleet-1".into(),
            ..driver(1, now + 5)
        };
        refused(&mut n, fleet, ArrivalRefusal::InvalidVisit);
        let empty = Arrival {
            energy_kwh: 0.,
            ..driver(1, now + 5)
        };
        refused(&mut n, empty, ArrivalRefusal::InvalidEnergy);
        let big = Arrival {
            energy_kwh: 90.,
            ..driver(1, now + 5)
        };
        refused(&mut n, big, ArrivalRefusal::AboveBattery);
        let unknown = Arrival {
            model: Some("Batmobile".into()),
            ..driver(1, now + 5)
        };
        refused(&mut n, unknown, ArrivalRefusal::UnknownModel);

        let guest = driver(1, now + 5);
        assert_eq!(arrive(&mut n, guest.clone()).status, CommandStatus::Applied);
        assert_eq!(arrive(&mut n, guest.clone()).status, CommandStatus::Applied);
        let changed = Arrival {
            energy_kwh: 0.6,
            ..guest.clone()
        };
        refused(&mut n, changed, ArrivalRefusal::DuplicateVisit);
        // Another location has its own visits.
        let mut two = company();
        assert_eq!(
            arrive(&mut two, driver(2, 5)).status,
            CommandStatus::Applied
        );
        assert_eq!(
            arrive(&mut two, driver(1, 5)).status,
            CommandStatus::Applied
        );
        // A queued arrival is a scenario, so configure it first.
        assert!(two.configure_scenario(Scenario::default()).is_err());

        // The step that completes the arrival's tick drives the car in.
        advance(&mut n, now + 4);
        assert!(!n.sites[&1].observations().active.contains_key("guest"));
        n.step();
        assert!(n.sites[&1].observations().active.contains_key("guest"));
        let later = driver(1, n.tick + 5);
        refused(&mut n, later, ArrivalRefusal::DuplicateVisit);
        advance(&mut n, 200 * HZ);
        assert_eq!(n.sites[&1].observations().arrivals, 1);

        n.apply(&Command::Drain).unwrap();
        let after = Arrival {
            visit: "late".into(),
            ..driver(1, n.tick + 5)
        };
        refused(&mut n, after, ArrivalRefusal::Draining);
    }

    #[test]
    fn runs_with_random_faults_and_normal_traffic() {
        let mut n = Network::new(vec![Config {
            random_faults: true,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        advance(&mut n, HZ);
        let guest = Arrival {
            visit: "extra".into(),
            ..driver(1, n.tick + 1)
        };
        assert_eq!(arrive(&mut n, guest).status, CommandStatus::Applied);
        let mut seen = false;
        while n.tick < 60 * HZ && !seen {
            n.step();
            seen = n.sites[&1].observations().active.contains_key("extra");
        }
        assert!(seen, "the extra driver never drove in");
        let config = &n.sites[&1].config;
        assert!(config.random_faults);
        assert_ne!(config.arrivals_until, 0);
        let mut copy = restore(&mut n);
        let end = n.tick + 10 * HZ;
        advance(&mut n, end);
        advance(&mut copy, end);
        assert_eq!(n.business_report(), copy.business_report());
    }

    #[test]
    fn a_remote_start_charges_the_arrived_visit() {
        let mut n = quiet(Config {
            supervised: true,
            ..Config::accelerated(1, Layout::Express)
        });
        n.step();
        let guest = driver(1, n.tick + 1);
        assert_eq!(arrive(&mut n, guest).status, CommandStatus::Applied);
        let connected = |n: &Network| {
            n.sites[&1]
                .observations()
                .outlets
                .iter()
                .find(|o| o.awaiting_admission)
                .and_then(|o| o.contact.clone())
        };
        while connected(&n).is_none() {
            assert!(n.tick < 120 * HZ, "the guest never plugged in");
            n.step();
        }
        let contact = connected(&n).unwrap();
        assert_eq!(contact.visit, "guest");
        let start = Command::Operate {
            network_id: n.id().clone(),
            operation: Operation::Start {
                attempt: contact.attempt,
                visit: contact.visit,
            },
        };
        assert_eq!(n.execute(&start).status, CommandStatus::Pending);
        let end = n.tick + 200 * HZ;
        advance(&mut n, end);
        let events = guest_events(&n);
        assert!(
            events.iter().any(
                |e| matches!(e, Transition::ChargingStarted { visit, .. } if visit == "guest")
            )
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Transition::MeterUpdated(r) if r.energy_wh > 0.))
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Transition::ChargingStopped { .. }))
        );
        let s = &n.business_report().locations[0];
        assert_eq!((s.arrivals, s.served), (1, 1));
    }
}
