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
        energy_kwh: Some(0.5),
        patience: Some(PatienceLevel::Low),
        vehicle: Some(VehicleType::Sedan),
        model: None,
        inlet: Some(ConnectorStandard::Ccs1),
        connector: None,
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
    guest.energy_kwh = Some(3.);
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
                energy_kwh: Some(energy_kwh),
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
            energy_kwh: Some(0.),
            ..driver(1, now + 5)
        };
        refused(&mut n, empty, ArrivalRefusal::InvalidEnergy);
        let big = Arrival {
            energy_kwh: Some(90.),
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
            energy_kwh: Some(0.6),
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

    fn by_connector(tick: u64, visit: &str, connector: ConnectorStandard) -> Arrival {
        Arrival {
            tick,
            location: LocationId(1),
            visit: visit.into(),
            energy_kwh: None,
            patience: None,
            vehicle: None,
            model: None,
            inlet: None,
            connector: Some(connector),
        }
    }

    fn dispatched(n: &mut Network, arrival: Arrival) -> DispatchedArrival {
        let outcome = arrive(n, arrival);
        assert_eq!(outcome.status, CommandStatus::Applied, "{outcome:?}");
        outcome
            .arrival
            .expect("an applied arrival reports its driver")
    }

    #[test]
    fn a_connector_dispatch_draws_a_compatible_car_the_same_way_each_time() {
        let catalog = vehicle_catalog();
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        let mut same = quiet(Config::accelerated(1, Layout::Express));
        advance(&mut n, HZ);
        advance(&mut same, HZ);
        let mut models = std::collections::BTreeSet::new();
        for (i, lead) in ConnectorStandard::ALL.into_iter().enumerate() {
            for k in 0..8 {
                let request = by_connector(10 * HZ + i as u64, &format!("{lead:?}-{k}"), lead);
                let got = dispatched(&mut n, request.clone());
                assert_eq!(got, dispatched(&mut same, request.clone()));
                // A retry reports the same driver.
                assert_eq!(got, dispatched(&mut n, request));
                let a = &got.arrival;
                let spec = catalog
                    .iter()
                    .find(|s| Some(s.vehicle) == a.vehicle && Some(&s.model) == a.model.as_ref())
                    .unwrap();
                assert_eq!(a.inlet, Some(spec.inlet));
                assert!(spec.connectors.contains(&lead), "{spec:?}");
                assert_eq!(a.connector, Some(lead));
                let kwh = a.energy_kwh.unwrap();
                assert!(
                    spec.targets
                        .iter()
                        .any(|t| (t.min_kwh..=t.max_kwh).contains(&kwh))
                );
                assert!(a.patience.is_some());
                if lead != ConnectorStandard::Mcs {
                    assert!(
                        spec.vehicle == VehicleType::Sedan
                            || spec.vehicle == VehicleType::Crossover
                            || spec.vehicle == VehicleType::Suv
                    );
                }
                models.insert(spec.model.clone());
            }
        }
        assert!(models.len() > 4, "{models:?}");
        // Another seed draws other cars.
        let mut other = quiet(Config {
            seed: 7,
            ..Config::accelerated(1, Layout::Express)
        });
        advance(&mut other, HZ);
        let draws = |n: &mut Network| {
            (0..8)
                .map(|k| {
                    let request =
                        by_connector(20 * HZ, &format!("again-{k}"), ConnectorStandard::Ccs1);
                    dispatched(n, request).arrival
                })
                .collect::<Vec<_>>()
        };
        assert_ne!(draws(&mut n), draws(&mut other));
    }

    #[test]
    fn explicit_fields_win_and_a_contradiction_is_refused() {
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        advance(&mut n, HZ);
        let now = n.tick;
        let mut request = by_connector(now + 5, "tesla", ConnectorStandard::Nacs);
        request.model = Some("Tesla Model 3".into());
        request.energy_kwh = Some(12.5);
        let got = dispatched(&mut n, request.clone()).arrival;
        assert_eq!(got.vehicle, Some(VehicleType::Sedan));
        assert_eq!(got.inlet, Some(ConnectorStandard::Nacs));
        assert_eq!(got.energy_kwh, Some(12.5));
        // The same visit with a different explicit field is another driver.
        let changed = Arrival {
            energy_kwh: Some(13.),
            ..request
        };
        refused(&mut n, changed, ArrivalRefusal::DuplicateVisit);

        // A Tesla sold with NACS takes no CCS1 lead, even with an adapter.
        let mut ccs = by_connector(now + 5, "ccs", ConnectorStandard::Ccs1);
        ccs.model = Some("Tesla Model 3".into());
        refused(&mut n, ccs.clone(), ArrivalRefusal::IncompatibleConnector);
        // A CCS1 inlet fitted to the same car does.
        ccs.inlet = Some(ConnectorStandard::Ccs1);
        assert_eq!(
            dispatched(&mut n, ccs).arrival.inlet,
            Some(ConnectorStandard::Ccs1)
        );
        // No scooter takes a fast charging lead.
        let mut scooter = by_connector(now + 5, "scooter", ConnectorStandard::Ccs1);
        scooter.vehicle = Some(VehicleType::Scooter);
        refused(&mut n, scooter, ArrivalRefusal::UnsupportedConnector);
        for reason in [
            ArrivalRefusal::IncompatibleConnector,
            ArrivalRefusal::UnsupportedConnector,
        ] {
            assert_eq!(
                serde_json::to_value(reason).unwrap(),
                serde_json::json!(reason.as_str())
            );
        }
    }

    #[test]
    fn a_car_no_charger_takes_drives_in_and_leaves_unserved() {
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        advance(&mut n, HZ);
        let mut semi = by_connector(n.tick + 2, "semi", ConnectorStandard::Mcs);
        semi.model = Some("Tesla Semi".into());
        let got = dispatched(&mut n, semi);
        assert!(!got.site_compatible);
        assert_eq!(got.arrival.vehicle, Some(VehicleType::Semi));
        assert_eq!(got.arrival.inlet, Some(ConnectorStandard::Mcs));
        let missed = |n: &Network| n.sites[&1].site().connector_demand.missed[3];
        assert_eq!(missed(&n), 0);
        advance(&mut n, 200 * HZ);
        assert_eq!(missed(&n), 1);
        assert!(!n.sites[&1].observations().active.contains_key("semi"));
        assert_eq!(n.business_report().locations[0].served, 0);

        // The site's own chargers take whatever comes without a connector.
        let open = Arrival {
            connector: None,
            ..by_connector(n.tick + 2, "open", ConnectorStandard::J1772)
        };
        assert!(dispatched(&mut n, open).site_compatible);
    }
}

mod runtime_fault {
    use super::*;
    use FaultType::*;

    const ALL: [FaultType; 7] = [
        CommunicationError,
        StuckConnector,
        CableDamage,
        PaymentError,
        GroundFault,
        FirmwareFault,
        CableTheft,
    ];
    /// The guest is charging at the first charger by then.
    const DUE: u64 = 30 * HZ;

    fn second() -> ChargerId {
        ChargerId {
            location: LocationId(1),
            serial: 2,
        }
    }

    fn at(tick: u64, fault: FaultType) -> ScheduledFault {
        ScheduledFault {
            tick,
            charger: id(1),
            fault,
        }
    }

    fn inject(n: &mut Network, fault: ScheduledFault) -> CommandOutcome {
        let command = Command::Fault { fault };
        // The same decimal-safe decode path a host uses.
        let json = serde_json::to_string(&command).unwrap();
        n.execute(&Command::from_json(&json).unwrap())
    }

    fn refused(n: &mut Network, fault: ScheduledFault, reason: FaultRefusal) {
        let outcome = inject(n, fault);
        assert_eq!(outcome.status, CommandStatus::Rejected);
        assert_eq!(outcome.reason.as_deref(), Some(reason.as_str()));
    }

    fn operate(n: &mut Network, operation: Operation) -> CommandOutcome {
        n.execute(&Command::Operate {
            network_id: n.id().clone(),
            operation,
        })
    }

    fn quiet(config: Config) -> Network {
        let mut n = Network::new(vec![Config {
            arrivals_until: 0,
            ..config
        }])
        .unwrap();
        n.step();
        n
    }

    fn step_until(n: &mut Network, limit: u64, done: impl Fn(&Network) -> bool) {
        while !done(n) {
            assert!(n.tick < limit, "timed out at {}", n.tick);
            n.step();
        }
    }

    fn skipped(n: &Network) -> Vec<(u64, FaultType, FaultSkip)> {
        n.events_since(0)
            .unwrap()
            .events
            .into_iter()
            .filter_map(|e| match e.event {
                Transition::FaultSkipped { fault, reason, .. } => Some((e.tick, fault, reason)),
                _ => None,
            })
            .collect()
    }

    /// One guest who is charging at the first charger when the fault is due.
    fn charging_guest(faults: Vec<ScheduledFault>) -> Network {
        let mut n = Network::new(vec![Config::new(1, Layout::Express)]).unwrap();
        n.configure_scenario(Scenario {
            arrivals: [Arrival {
                energy_kwh: Some(3.),
                ..driver(1, 2)
            }]
            .into(),
            faults: faults.into(),
            technician: Some(TechnicianPlan {
                available_from: 0,
                available_until: 1000 * HZ,
                travel_ticks: 30,
                repair_ticks: 3 * HZ as u32,
            }),
        })
        .unwrap();
        n.step();
        let reserve = Operation::Reserve {
            charger: id(1),
            reservation: Reservation {
                id: "test".into(),
                visit: "guest".into(),
                until: 50 * HZ,
            },
        };
        assert_eq!(operate(&mut n, reserve).status, CommandStatus::Applied);
        n
    }

    /// Wait for the fault, then clear it the normal way: a remote restart
    /// for software, the technician for hardware.
    fn recover(n: &mut Network, fault: FaultType) {
        let raised = |n: &Network| n.outlet(id(1)).unwrap().active_fault == Some(fault);
        step_until(n, DUE + 300 * HZ, raised);
        let reset = operate(n, Operation::Reset { charger: id(1) });
        if fault.requires_technician() {
            assert_eq!(reset.reason.as_deref(), Some("technician required"));
            step_until(n, DUE + 400 * HZ, |n| n.sites[&1].incident(0).is_some());
            let incident = n.sites[&1].incident(0).unwrap();
            assert_eq!(
                n.dispatch_repair(id(1), incident, 1).unwrap(),
                CommandStatus::Pending
            );
        } else {
            assert_eq!(reset.status, CommandStatus::Applied, "{reset:?}");
        }
        step_until(n, DUE + 800 * HZ, |n| {
            let o = n.outlet(id(1)).unwrap();
            o.active_fault.is_none() && !o.isolated
        });
    }

    #[test]
    fn every_runtime_fault_matches_the_same_configured_fault_and_recovers() {
        for fault in ALL {
            let run = |runtime: bool| {
                let planned = at(DUE, fault);
                let mut n = charging_guest(if runtime { vec![] } else { vec![planned] });
                advance(&mut n, HZ);
                if runtime {
                    assert_eq!(inject(&mut n, planned).status, CommandStatus::Applied);
                }
                // The queued fault survives a checkpoint before it is due.
                let mut n = restore(&mut n);
                recover(&mut n, fault);
                advance(&mut n, DUE + 900 * HZ);
                (n.events_since(0).unwrap().events, n.business_report())
            };
            let (configured, report) = run(false);
            let (runtime, same) = run(true);
            assert_eq!(configured, runtime, "{fault:?}");
            assert_eq!(report, same, "{fault:?}");
            let cleared = runtime.iter().any(
                |e| matches!(e.event, Transition::FaultCleared { fault: f, .. } if f == fault),
            );
            assert!(cleared, "{fault:?} never cleared");
            let c = &report.locations[0].chargers[0];
            // A jam is raised only when the finished car tries to leave.
            if fault.stops_charging() && fault != StuckConnector {
                assert_eq!(c.failed_attempts, 1, "{fault:?}");
            }
            if fault.requires_technician() {
                assert!(report.repair_cost_cents > 0, "{fault:?}");
            }
        }
    }

    #[test]
    fn refusals_name_the_reason_and_a_repeat_applies_once() {
        for reason in [FaultRefusal::PastTick, FaultRefusal::UnknownCharger] {
            assert_eq!(
                serde_json::to_value(reason).unwrap(),
                serde_json::json!(reason.as_str())
            );
        }
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        let now = n.tick;
        refused(&mut n, at(now, GroundFault), FaultRefusal::PastTick);
        for charger in [
            ChargerId {
                location: LocationId(9),
                serial: 1,
            },
            ChargerId {
                location: LocationId(1),
                serial: 0,
            },
            ChargerId {
                location: LocationId(1),
                serial: 7,
            },
        ] {
            let fault = ScheduledFault {
                charger,
                ..at(now + 5, GroundFault)
            };
            refused(&mut n, fault, FaultRefusal::UnknownCharger);
        }
        let ground = at(now + 5, GroundFault);
        assert_eq!(inject(&mut n, ground).status, CommandStatus::Applied);
        assert_eq!(inject(&mut n, ground).status, CommandStatus::Applied);
        refused(&mut n, at(now + 5, PaymentError), FaultRefusal::Duplicate);
        // A queued fault is a scenario, so configure it first.
        assert!(n.configure_scenario(Scenario::default()).is_err());
        advance(&mut n, now + 5);
        assert_eq!(n.outlet(id(1)).unwrap().active_fault, Some(GroundFault));
        assert!(skipped(&n).is_empty());

        n.apply(&Command::Drain).unwrap();
        let late = at(n.tick + 5, PaymentError);
        refused(&mut n, late, FaultRefusal::Draining);
    }

    #[test]
    fn a_fault_that_cannot_happen_is_reported() {
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        let now = n.tick;
        for fault in [
            at(now + 2, GroundFault),
            at(now + 4, PaymentError),
            ScheduledFault {
                charger: second(),
                ..at(now + 4, StuckConnector)
            },
        ] {
            assert_eq!(inject(&mut n, fault).status, CommandStatus::Applied);
        }
        advance(&mut n, now + 4);
        assert_eq!(n.outlet(id(1)).unwrap().active_fault, Some(GroundFault));
        assert_eq!(
            skipped(&n),
            [
                (now + 4, PaymentError, FaultSkip::AlreadyFaulted),
                (now + 4, StuckConnector, FaultSkip::NotCharging),
            ]
        );
        let charger = second();
        assert_eq!(n.outlet(charger).unwrap().active_fault, None);
        let skip = n
            .events_since(0)
            .unwrap()
            .events
            .into_iter()
            .find_map(|e| match e.event {
                Transition::FaultSkipped {
                    fault: StuckConnector,
                    ..
                } => Some(e.event),
                _ => None,
            });
        assert_eq!(
            serde_json::to_value(skip.unwrap()).unwrap(),
            serde_json::json!({"fault_skipped": {
                "charger": charger, "fault": "stuck_connector", "reason": "not_charging",
            }})
        );
    }

    #[test]
    fn a_jammed_plug_refuses_a_second_fault() {
        let jam = at(DUE, StuckConnector);
        for second in [GroundFault, CableDamage, StuckConnector] {
            let mut n = charging_guest(vec![jam, at(DUE + 1, second)]);
            advance(&mut n, DUE + 1);
            let o = n.outlet(id(1)).unwrap();
            assert!(o.jammed && o.charging && o.active_fault.is_none());
            assert_eq!(skipped(&n), [(DUE + 1, second, FaultSkip::AlreadyFaulted)]);
        }
    }

    #[test]
    fn a_replacement_at_the_same_pad_is_never_faulted() {
        let mut n = quiet(Config::accelerated(1, Layout::Express));
        let first = n.equipment().next().unwrap();
        let due = at(n.tick + 5, CableDamage);
        assert_eq!(due.charger, first.id);
        assert_eq!(inject(&mut n, due).status, CommandStatus::Applied);
        let mut grid = n.sites[&1].site().grid.clone();
        grid.remove_equipment(first.pad.0, first.pad.1).unwrap();
        n.refit(1, grid).unwrap();
        let mut grid = n.sites[&1].site().grid.clone();
        grid.install_at_pad(first.pad, kwt_engine::grid::ChargerPadType::DCFC50)
            .unwrap();
        n.refit(1, grid).unwrap();
        let mut n = restore(&mut n);
        advance(&mut n, due.tick);
        assert_eq!(
            skipped(&n),
            [(due.tick, CableDamage, FaultSkip::ChargerRemoved)]
        );
        assert!(
            n.equipment()
                .all(|unit| n.outlet(unit.id).unwrap().active_fault.is_none())
        );
    }

    #[test]
    fn runs_with_random_faults_and_normal_traffic() {
        let mut n = Network::new(vec![Config {
            random_faults: true,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        advance(&mut n, HZ);
        let fault = at(n.tick + 2, FirmwareFault);
        assert_eq!(inject(&mut n, fault).status, CommandStatus::Applied);
        let mut copy = restore(&mut n);
        let end = n.tick + 10 * HZ;
        advance(&mut n, end);
        advance(&mut copy, end);
        assert_eq!(n.business_report(), copy.business_report());
        assert_eq!(n.events_since(0).unwrap(), copy.events_since(0).unwrap());
        let raised = n.events_since(0).unwrap().events.into_iter().any(|e| {
            e.tick == fault.tick
                && e.event
                    == Transition::FaultRaised {
                        charger: id(1),
                        fault: FirmwareFault,
                    }
        });
        assert!(raised || !skipped(&n).is_empty());
    }

    /// A remote restart clears a software fault 19 times in 20. The roll
    /// comes from the site's seeded fault stream.
    #[test]
    fn a_remote_restart_can_fail_on_the_seeded_roll() {
        let restart = |seed: u64| {
            let mut n = quiet(Config {
                seed,
                random_faults: true,
                ..Config::accelerated(1, Layout::Express)
            });
            let fault = at(n.tick + 1, PaymentError);
            assert_eq!(inject(&mut n, fault).status, CommandStatus::Applied);
            n.step();
            if n.outlet(id(1)).unwrap().active_fault != Some(PaymentError) {
                return None;
            }
            let reset = operate(&mut n, Operation::Reset { charger: id(1) });
            assert_eq!(reset.status, CommandStatus::Applied);
            let station = &n.sites[&1];
            let unit = station
                .world()
                .get::<kwt_engine::charger::Charger>(station.entity(0).unwrap())
                .unwrap();
            Some((unit.restart.as_ref().unwrap().clears, n))
        };
        let rolls: Vec<_> = (1..=100)
            .filter_map(|seed| restart(seed).map(|(clears, _)| (seed, clears)))
            .collect();
        let failed = rolls
            .iter()
            .find(|(_, clears)| !clears)
            .map(|(seed, _)| *seed);
        let failed = failed.expect("no restart failed in 100 seeds");
        assert!(rolls.iter().filter(|(_, clears)| *clears).count() > 80);
        // The same seed fails the same way, and the fault stays.
        let (clears, mut n) = restart(failed).unwrap();
        assert!(!clears);
        let end = n.tick + ResetMode::Soft.ticks() + 1;
        advance(&mut n, end);
        let o = n.outlet(id(1)).unwrap();
        assert!(!o.isolated);
        assert_eq!(o.active_fault, Some(PaymentError));
    }
}
