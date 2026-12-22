//! Public network contracts, exercised independently of a renderer or host.
use super::*;
use CommandStatus::*;
use std::collections::BTreeSet;

fn network(supervised: bool) -> Network {
    let mut n = Network::with_id(
        NetworkId::new("trial").unwrap(),
        vec![Config {
            arrivals_until: 1,
            supervised,
            ..Config::accelerated(1, Layout::Express)
        }],
    )
    .unwrap();
    n.step();
    n
}

fn issue(n: &mut Network, operation: Operation) -> CommandOutcome {
    let c = Command::Operate {
        network_id: n.id().clone(),
        operation,
    };
    // The same decimal-safe decode path used by the host.
    let c = serde_json::from_value(serde_json::to_value(c).unwrap()).unwrap();
    n.execute(&c)
}

fn step_until(n: &mut Network, condition: impl Fn(&Network) -> bool) {
    let end = n.tick + HZ * 160;
    while !condition(n) && n.tick < end {
        n.step();
    }
    assert!(condition(n), "condition unmet by tick {}", n.tick);
}

fn waiting(n: &mut Network) -> Contact {
    step_until(n, |n| first(n).awaiting_admission);
    first(n).contact.clone().unwrap()
}

fn first(n: &Network) -> &Outlet {
    &n.sites[&1].observations().outlets[0]
}

#[test]
fn reviewing_one_request_preserves_the_others_and_respects_cancellation() {
    let mut queue = adapter::Commands::default();
    let network = NetworkId::new("fixture").unwrap();
    let operation = Operation::MainBreaker {
        location: LocationId(1),
        open: true,
    };
    let first = queue.submit(operation.clone(), "first");
    let second = queue.submit(operation.clone(), "second");
    let third = queue.submit(operation.clone(), "third");
    assert_eq!(
        queue.queued().map(|(id, _)| id).collect::<Vec<_>>(),
        [first, second, third]
    );
    let request = queue.take_one(&network, second).unwrap();
    let Command::Operate {
        network_id,
        operation: original,
    } = request.command
    else {
        panic!("expected operation")
    };
    assert_eq!(network_id, network);
    assert_eq!(original, operation);
    assert!(queue.take_one(&network, second).is_none());
    queue.cancel_queued(|&context| context != "first");
    assert!(queue.take_one(&network, third).is_none());
    assert_eq!(queue.complete(second).unwrap(), "second");
    assert_eq!(queue.take(&network).len(), 1);
    assert!(queue.take_one(&network, first).is_none());
    assert_eq!(queue.complete(first).unwrap(), "first");
}

#[test]
fn advertised_cabinets_accept_limits_before_the_clock_starts() {
    for &layout in Layout::ALL {
        let mut n = Network::new(vec![Config::new(1, layout)]).unwrap();
        let installed: Vec<_> = n.equipment().collect();
        for unit in &installed {
            let limit = Operation::Limit {
                charger: unit.id,
                kw: Some(17.25),
                until: None,
            };
            let result = issue(&mut n, limit);
            assert_eq!(result.status, Applied, "{layout:?} {result:?}");
            assert_eq!(result.tick, 0);
        }
        assert_eq!(n.tick, 0);
        n.step();
        assert_eq!(n.equipment().collect::<Vec<_>>(), installed);
        let mut restored = Network::restore(&n.checkpoint().unwrap()).unwrap();
        for network in [&mut n, &mut restored] {
            let station = network.sites.get_mut(&1).unwrap();
            assert!(
                station
                    .observations()
                    .outlets
                    .iter()
                    .all(|o| o.limit == Some(17.25))
            );
            let w = station.world_mut();
            assert_eq!(w.query::<&Charger>().iter(w).count(), installed.len());
        }
    }
}

#[test]
fn seeded_wear_targets_the_same_physical_chargers_after_restore() {
    use bevy::ecs::system::RunSystemOnce;
    use kwt_engine::{faults::StationFaults, headless::FaultRolls};
    let mut live = Network::new(vec![Config {
        random_faults: true,
        arrivals_until: 0,
        ..Config::accelerated(4, Layout::EightBay)
    }])
    .unwrap();
    live.step();
    let mut restored = Network::restore(&live.checkpoint().unwrap()).unwrap();
    // Accelerate just the wear pass to trigger a seeded incident without
    // simulating days of traffic in this regression.
    let faults = |world: &mut Network| {
        let station = world.sites.get_mut(&4).unwrap();
        station
            .world_mut()
            .run_system_once(
                |mut units: StationFaults<()>, mut rolls: ResMut<FaultRolls>| {
                    units.wear(
                        60. * 3600.,
                        1.,
                        Some(rolls.0.as_mut().unwrap()),
                        |_| None,
                        |_, _, _| {},
                    );
                },
            )
            .unwrap();
        let cursor = world.event_cursor();
        world.step();
        world.events_since(cursor).unwrap()
    };
    let expected = faults(&mut live);
    assert!(
        expected
            .events
            .iter()
            .any(|e| matches!(e.event, Transition::FaultRaised { .. }))
    );
    assert_eq!(expected, faults(&mut restored));
}

#[test]
fn mixed_cabinet_limits_reproduce_exact_grid_and_phase_totals_after_restore() {
    let mut live = Network::new(vec![Config::accelerated(4, Layout::EightBay)]).unwrap();
    live.step();
    let chargers: Vec<_> = live.equipment().map(|unit| unit.id).collect();
    // Unequal loads expose changes in the order of floating-point additions
    // when the restored world attaches controls in a different ECS order.
    let limits = [22.1, 23.2, 25.7, 41.3, 10.3, 21.1, 18.7, 25.2];
    assert_eq!(chargers.len(), limits.len());
    for (charger, kw) in chargers.into_iter().zip(limits) {
        let limit = Operation::Limit {
            charger,
            kw: Some(kw),
            until: None,
        };
        assert_eq!(issue(&mut live, limit).status, Applied);
    }
    let mut restored = Network::restore(&live.checkpoint().unwrap()).unwrap();
    let mut peak = 0;
    for _ in 0..50 * HZ {
        live.step();
        restored.step();
        let loads = |network: &Network| {
            let site = network.sites[&4].site();
            (
                site.meter.energy,
                site.grid_import.current_kw,
                site.grid_import.current_kva,
                site.phases.phase_a_kva,
                site.phases.phase_b_kva,
                site.phases.phase_c_kva,
                site.voltage.current_voltage_pct,
            )
        };
        assert_eq!(loads(&live), loads(&restored), "tick {}", live.tick);
        let outlets = &live.sites[&4].observations().outlets;
        peak = peak.max(outlets.iter().filter(|o| o.kw > 0.).count());
    }
    assert!(peak >= 5);
    assert_eq!(live.snapshot(), restored.snapshot());
}

#[test]
fn stable_identity_survives_compaction_but_not_reinstallation() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.step();
    let initial = n.equipment().collect::<Vec<_>>();
    let [a, b] = initial.as_slice() else { panic!() };
    let old = n.events_since(0).unwrap();
    let mut grid = n.sites[&1].site().grid.clone();
    grid.remove_equipment(a.pad.0, a.pad.1).unwrap();
    n.refit(1, grid).unwrap();
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    let mut grid = n.sites[&1].site().grid.clone();
    grid.install_at_pad(a.pad, kwt_engine::grid::ChargerPadType::DCFC50)
        .unwrap();
    n.refit(1, grid).unwrap();
    assert_eq!(n.equipment().next().as_ref(), Some(b));
    let replacement = n.equipment().nth(1).unwrap();
    assert_ne!(a.id, replacement.id);
    assert_ne!(a.evse, replacement.evse);
    assert_ne!(a.connectors[0].0, replacement.connectors[0].0);
    assert!(n.outlet(a.id).is_none());
    let limit = |charger| Operation::Limit {
        charger,
        kw: Some(22.5),
        until: None,
    };
    let cursor = n.event_cursor();
    assert_eq!(issue(&mut n, limit(a.id)).status, Rejected);
    assert_eq!(
        n.execute(&Command::Operate {
            network_id: NetworkId::new("another").unwrap(),
            operation: limit(b.id)
        })
        .status,
        Rejected
    );
    assert_eq!(n.event_cursor(), cursor);
    assert_eq!(issue(&mut n, limit(b.id)).status, Applied);
    assert_eq!(n.outlet(b.id).unwrap().limit, Some(22.5));
    assert_eq!(n.outlet(replacement.id).unwrap().limit, None);
    let events = n.events_since(0).unwrap().events;
    assert!(events.starts_with(&old.events));
    assert_eq!(
        events[2].event,
        Transition::ChargerRemoved { charger: a.id }
    );
    assert_eq!(events[3].event, Transition::ChargerInstalled(replacement));
    assert!(
        events
            .windows(2)
            .all(|pair| pair[1].sequence == pair[0].sequence + 1)
    );
}

#[test]
fn session_pause_survives_restore_preserves_caps_and_expires_on_stop() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 60.);
    let session = first(&n).contact.as_ref().unwrap().session.unwrap();
    let charger = session.charger;
    let pause = |suspended| Operation::SetSuspended { session, suspended };
    let initial_wh = first(&n).wh;
    assert_eq!(issue(&mut n, pause(true)).status, Applied);
    assert_eq!(issue(&mut n, pause(true)).status, Rejected);
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Suspended);
    // A bare pause must not migrate to an operator cap of zero.
    n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(first(&n).paused_session, Some(session));
    assert!(first(&n).constraints.is_empty());
    assert_eq!(first(&n).wh, initial_wh);
    let cap = Operation::Limit {
        charger,
        kw: Some(60.),
        until: None,
    };
    assert_eq!(issue(&mut n, cap).status, Applied);
    let external = Operation::Constraint {
        charger,
        source: "ocpp".into(),
        kw: Some(40.),
        until: Some(n.tick + 4),
    };
    assert_eq!(issue(&mut n, external).status, Applied);
    n.step();
    assert_eq!(first(&n).limit, Some(0.));
    assert_eq!(first(&n).wh, initial_wh);
    n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, pause(false)).status, Applied);
    assert_eq!(issue(&mut n, pause(false)).status, Rejected);
    n.step();
    assert_eq!(first(&n).kw, 40.);
    assert!(first(&n).wh > initial_wh);
    assert_eq!(first(&n).contact.as_ref().unwrap().session, Some(session));
    assert_eq!(issue(&mut n, pause(true)).status, Applied);
    for _ in 0..4 {
        n.step();
    }
    assert_eq!(first(&n).status, ChargerStatus::Suspended);
    assert!(!first(&n).constraints.contains_key("ocpp"));
    assert_eq!(issue(&mut n, Operation::Stop { session }).status, Pending);
    assert_eq!(issue(&mut n, pause(false)).status, Rejected);
    n.step();
    assert_eq!(first(&n).paused_session, None);
    assert_eq!(first(&n).limit, Some(60.));
    assert_eq!(first(&n).receipts, 1);
    assert_eq!(issue(&mut n, pause(true)).status, Rejected);
    assert_eq!(issue(&mut n, Operation::Stop { session }).status, Rejected);
}

#[test]
fn one_contact_one_session_across_pause_resume_stop_and_checkpoint() {
    let mut n = network(true);
    let contact = waiting(&mut n);
    let attempt = contact.attempt;
    assert!(contact.session.is_none());
    let mut wrong = attempt;
    wrong.connector.number += 1;
    let start = |attempt| Operation::Start {
        attempt,
        visit: contact.visit.clone(),
    };
    assert_eq!(issue(&mut n, start(wrong)).status, Rejected);
    assert_eq!(issue(&mut n, start(attempt)).status, Pending);
    assert_eq!(issue(&mut n, start(attempt)).status, Rejected);
    let before = n.events_since(0).unwrap();
    let mut restored = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.id(), n.id());
    assert_eq!(restored.events_since(0).unwrap(), before);
    for world in [&mut n, &mut restored] {
        world.step();
        assert!(first(world).kw > 60.);
        let limit = |kw| Operation::Limit {
            charger: attempt.charger(),
            kw,
            until: None,
        };
        assert_eq!(issue(world, limit(Some(0.))).status, Applied);
        let wh = first(world).wh;
        world.step();
        assert_eq!(first(world).status, ChargerStatus::Suspended);
        assert_eq!(first(world).wh, wh);
        assert_eq!(issue(world, limit(Some(60.))).status, Applied);
    }
    restored = Network::restore(&restored.checkpoint().unwrap()).unwrap();
    for world in [&mut n, &mut restored] {
        let session = first(world).contact.as_ref().unwrap().session.unwrap();
        let wh = first(world).wh;
        world.step();
        let o = first(world);
        assert_eq!(o.contact.as_ref().unwrap().session, Some(session));
        assert_eq!(o.kw, 60.);
        assert!(o.wh > wh);
        assert_eq!(issue(world, Operation::Unlock { attempt }).status, Rejected);
        assert_eq!(issue(world, Operation::Stop { session }).status, Pending);
        assert_eq!(issue(world, Operation::Stop { session }).status, Rejected);
    }
    restored = Network::restore(&restored.checkpoint().unwrap()).unwrap();
    for world in [&mut n, &mut restored] {
        step_until(world, |w| first(w).contact.is_none());
        assert_eq!(first(world).receipts, 1);
        assert_eq!(world.accounts.postings.len(), 1);
        assert_eq!(world.sites[&1].observations().arrivals, 1);
    }
    assert_eq!(n.snapshot(), restored.snapshot());
    let batch = n.events_since(0).unwrap();
    assert_eq!(batch, restored.events_since(0).unwrap());
    assert_eq!(batch, n.events_since(0).unwrap());
    assert_eq!(
        serde_json::from_str::<EventBatch>(&serde_json::to_string(&batch).unwrap()).unwrap(),
        batch
    );
    let mut labels = Vec::new();
    for e in batch.events {
        use Transition::*;
        labels.push(match e.event {
            VehicleConnected { .. } => "connected",
            AuthorizationRequested { .. } => "requested",
            AuthorizationDecided { allow: true, .. } => "allowed",
            ChargingStarted { .. } => "started",
            ChargingSuspended { .. } => "suspended",
            ChargingResumed { .. } => "resumed",
            MeterUpdated(m) => {
                assert!(m.energy_wh > 0.);
                "meter"
            }
            ChargingStopped {
                reading,
                interrupted: true,
                ..
            } => {
                assert_eq!(reading.meter_wh, first(&n).wh);
                "stopped"
            }
            VehicleDisconnected(_) => "disconnected",
            _ => continue,
        });
    }
    assert_eq!(
        labels,
        [
            "connected",
            "requested",
            "allowed",
            "started",
            "meter",
            "suspended",
            "resumed",
            "meter",
            "stopped",
            "disconnected"
        ]
    );
}

#[test]
fn admission_deadlines_survive_restart_and_bind_only_the_seated_attempt() {
    let config = Config {
        supervised: true,
        admission_timeout_ticks: Some(3),
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Express)
    };
    for invalid in [
        Config {
            supervised: false,
            ..config.clone()
        },
        Config {
            admission_timeout_ticks: Some(0),
            ..config.clone()
        },
    ] {
        assert!(Network::new(vec![invalid]).is_err());
    }
    let mut live = Network::new(vec![config]).unwrap();
    let contact = waiting(&mut live);
    assert_eq!(live.tick, contact.connected_tick);
    let admit = Operation::Authorize {
        visit: contact.visit.clone(),
        attempt: contact.attempt,
        allow: true,
    };
    let cursor = live.event_cursor();
    live.step();
    live.step();
    let mut resumed = Network::restore(&live.checkpoint().unwrap()).unwrap();
    assert_eq!(first(&resumed).contact.as_ref(), Some(&contact));
    assert!(first(&resumed).awaiting_admission);
    let mut on_time = Network::restore(&resumed.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut on_time, admit.clone()).status, Pending);
    step_until(&mut on_time, |n| first(n).wh > 0.);
    for n in [&mut live, &mut resumed] {
        n.step();
        assert_eq!(n.tick, contact.connected_tick + 3);
        assert!(!first(n).awaiting_admission);
        assert_eq!(issue(n, admit.clone()).status, Rejected);
        step_until(n, |n| first(n).contact.is_none());
        assert_eq!(first(n).receipts, 0);
        assert_eq!(first(n).wh, 0.);
        let events = n.events_since(cursor).unwrap().events;
        let decisions: Vec<_> = events
            .iter()
            .filter_map(|e| match e.event {
                Transition::AuthorizationDecided { attempt, allow } => {
                    Some((e.tick, attempt, allow))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            decisions,
            [(contact.connected_tick + 3, contact.attempt, false)]
        );
    }
    assert_eq!(live.events_since(cursor), resumed.events_since(cursor));
}

#[test]
fn refusal_or_unlock_releases_the_attempt_without_a_sale() {
    for deny in [true, false] {
        let mut n = network(true);
        let Contact { visit, attempt, .. } = waiting(&mut n);
        let action = if deny {
            Operation::Authorize {
                attempt,
                visit,
                allow: false,
            }
        } else {
            Operation::Unlock { attempt }
        };
        let cursor = n.event_cursor();
        assert_eq!(issue(&mut n, action).status, Pending);
        assert!(!first(&n).awaiting_admission);
        assert_eq!(first(&n).contact.as_ref().unwrap().attempt, attempt);
        let changes = n.events_since(cursor).unwrap();
        assert_eq!(changes.events.len(), 1);
        assert_eq!(
            changes.events[0].event,
            Transition::AuthorizationDecided {
                attempt,
                allow: false
            }
        );
        let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
        step_until(&mut n, |n| first(n).contact.is_none());
        assert_eq!(first(&n).wh, 0.);
        assert!(
            !n.events_since(0)
                .unwrap()
                .events
                .iter()
                .any(|e| matches!(e.event, Transition::ChargingStarted { .. }))
        );
        assert!(n.accounts.postings.is_empty());
    }
}

#[test]
fn unlock_after_approval_does_not_decide_admission_twice() {
    let mut n = network(true);
    let Contact { visit, attempt, .. } = waiting(&mut n);
    assert_eq!(
        issue(&mut n, Operation::Start { attempt, visit }).status,
        Pending
    );
    let cursor = n.event_cursor();
    assert_eq!(issue(&mut n, Operation::Unlock { attempt }).status, Pending);
    assert_eq!(n.event_cursor(), cursor);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    step_until(&mut n, |n| first(n).contact.is_none());
    assert_eq!(first(&n).wh, 0.);
    assert!(n.accounts.postings.is_empty());
}

#[test]
fn reservation_changes_real_bay_selection_and_survives_restore() {
    for (visit, expected) in [("fleet-booking", 0), ("someone-else", 1)] {
        let mut n = Network::new(vec![Config {
            arrivals_until: 0,
            ..Config::accelerated(1, Layout::Express)
        }])
        .unwrap();
        n.step();
        let charger = first(&n).charger_id;
        let reservation = Reservation {
            id: "book".into(),
            visit: visit.into(),
            until: 100 * HZ,
        };
        assert_eq!(
            issue(
                &mut n,
                Operation::Reserve {
                    charger,
                    reservation: reservation.clone()
                }
            )
            .status,
            Applied
        );
        assert_eq!(first(&n).status, ChargerStatus::Reserved);
        assert_eq!(
            issue(
                &mut n,
                Operation::CancelReservation {
                    charger,
                    id: "other".into()
                }
            )
            .status,
            Rejected
        );
        let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
        n.apply(&Command::Fleet {
            id: "booking".into(),
            eligible: vec![1],
            due: n.tick,
            kwh: 0.35,
            price: 0.45,
        })
        .unwrap();
        step_until(&mut n, |n| {
            n.sites[&1]
                .observations()
                .outlets
                .iter()
                .any(|o| o.charging)
        });
        let outlets = &n.sites[&1].observations().outlets;
        assert!(
            outlets[expected].charging,
            "{visit}: {:?}",
            outlets.iter().map(|o| &o.contact).collect::<Vec<_>>()
        );
        if expected == 1 {
            assert_eq!(
                issue(
                    &mut n,
                    Operation::CancelReservation {
                        charger,
                        id: "book".into()
                    }
                )
                .status,
                Applied
            );
        }
        assert!(first(&n).reservation.is_none());
    }
}

#[test]
fn journal_is_ordered_filtered_and_bounded_across_restore() {
    let mut n = Network::new(
        Layout::ALL
            .iter()
            .enumerate()
            .map(|(i, &layout)| Config::accelerated(i as u32 + 1, layout))
            .collect(),
    )
    .unwrap();
    let mut ids = BTreeSet::new();
    let observed: Vec<_> = n
        .locations()
        .flat_map(|location| {
            assert!(
                location
                    .outlets
                    .iter()
                    .all(|o| o.charger_id.location == location.id)
            );
            location.outlets.iter().map(Outlet::equipment)
        })
        .collect();
    assert_eq!(observed, n.equipment().collect::<Vec<_>>());
    for unit in n.equipment() {
        assert!(ids.insert(unit.id));
        assert!(unit.connectors.iter().all(|(id, _)| id.evse == unit.evse));
    }
    let installed = n.events_for(0, |id| id == 1).unwrap();
    assert_eq!(installed.events.len(), 2);
    assert_eq!(installed.through, n.event_cursor());
    n.step();
    let charger = first(&n).charger_id;
    let cursor = n.event_cursor();
    for i in 0..=EVENT_HISTORY {
        let cap = Operation::Limit {
            charger,
            kw: Some((i % 2 + 1) as f32),
            until: None,
        };
        assert_eq!(issue(&mut n, cap).status, Applied);
    }
    let error = n.events_since(cursor).unwrap_err();
    assert_eq!(error.oldest_available, cursor + 1);
    assert!(n.events_since(error.current + 1).is_err());
    let n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    let batch = n.events_since(error.oldest_available).unwrap();
    assert_eq!(batch.events.len(), EVENT_HISTORY);
    assert!(batch.events.iter().all(|e| e.tick == 1));
    assert!(n.events_since(batch.through).unwrap().events.is_empty());
}

#[test]
fn breakers_interrupt_once_and_preserve_branch_and_operator_settings() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).wh > 10.);
    let charger = first(&n).charger_id;
    let second = n.equipment().nth(1).unwrap().id;
    let branch = |open| Operation::Breaker { charger, open };
    let main = |open| Operation::MainBreaker {
        location: charger.location,
        open,
    };
    assert_eq!(
        issue(
            &mut n,
            Operation::Limit {
                charger,
                kw: Some(42.),
                until: None
            }
        )
        .status,
        Applied
    );
    let before = first(&n).clone();
    let cursor = n.event_cursor();
    assert_eq!(issue(&mut n, branch(true)).status, Applied);
    let cut = n.event_cursor();
    assert_eq!(issue(&mut n, branch(true)).status, Applied);
    assert_eq!(n.event_cursor(), cut);
    assert!(first(&n).breaker_open && first(&n).isolated);
    assert_eq!((first(&n).kw, first(&n).requested_kw), (0., 0.));
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    assert_eq!(first(&n).engaged, before.engaged);
    assert!(!n.outlet(second).unwrap().isolated);
    assert_eq!(
        issue(
            &mut n,
            Operation::Availability {
                charger,
                enabled: true
            }
        )
        .status,
        Rejected
    );
    assert_eq!(
        issue(
            &mut n,
            Operation::PowerCycle {
                charger,
                mode: ResetMode::Immediate
            }
        )
        .status,
        Rejected
    );
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(
        issue(
            &mut n,
            Operation::Availability {
                charger: second,
                enabled: false
            }
        )
        .status,
        Applied
    );
    assert_eq!(issue(&mut n, main(true)).status, Applied);
    assert!(n.outlet(second).unwrap().isolated);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, main(false)).status, Applied);
    assert!(first(&n).isolated);
    let other = n.outlet(second).unwrap();
    assert!(!other.isolated && other.disabled && other.withdrawing);
    // Even a reclose at exactly the same tick must not resume the old sale.
    assert_eq!(issue(&mut n, branch(false)).status, Applied);
    step_until(&mut n, |n| first(n).engaged.is_none());
    let o = first(&n);
    assert_eq!(o.wh, before.wh);
    assert_eq!(o.receipts, before.receipts + 1);
    assert_eq!(o.limit, Some(42.));
    assert_eq!(o.status, ChargerStatus::Available);
    let events = n.events_since(cursor).unwrap().events;
    let stops = events
        .iter()
        .filter(|e| {
            matches!(
                e.event,
                Transition::ChargingStopped {
                    interrupted: true,
                    remote: false,
                    ..
                }
            )
        })
        .count();
    assert_eq!(stops, 1);
    let edges = events
        .iter()
        .filter_map(|e| match e.event {
            Transition::ChargerPowerChanged {
                charger: c,
                powered,
                ..
            } if c == charger => Some(powered),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(edges, [false, true]);
}

#[test]
fn main_breaker_covers_refits_and_pending_admission_cannot_survive_a_cut() {
    let mut n = network(true);
    let contact = waiting(&mut n);
    let charger = contact.attempt.charger();
    let main = |open| Operation::MainBreaker {
        location: charger.location,
        open,
    };
    let other = n.equipment().nth(1).unwrap();
    let mut grid = n.sites[&1].site().grid.clone();
    grid.remove_equipment(other.pad.0, other.pad.1).unwrap();
    n.refit(1, grid).unwrap();
    assert_eq!(issue(&mut n, main(true)).status, Applied);
    assert!(!first(&n).awaiting_admission);
    let mut grid = n.sites[&1].site().grid.clone();
    grid.install_at_pad(other.pad, kwt_engine::grid::ChargerPadType::DCFC50)
        .unwrap();
    n.refit(1, grid).unwrap();
    let new = n.equipment().nth(1).unwrap().id;
    assert_ne!(other.id, new);
    assert!(n.outlet(new).unwrap().isolated);
    assert_eq!(
        issue(
            &mut n,
            Operation::Breaker {
                charger: other.id,
                open: false
            }
        )
        .status,
        Rejected
    );
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, main(false)).status, Applied);
    assert!(!n.outlet(new).unwrap().isolated);
    let start = Operation::Start {
        attempt: contact.attempt,
        visit: contact.visit,
    };
    assert_eq!(issue(&mut n, start).status, Rejected);
    step_until(&mut n, |n| first(n).engaged.is_none());
    assert_eq!(first(&n).wh, 0.);
}

#[test]
fn breaker_holds_override_a_timed_power_cycle_and_other_sites_stay_live() {
    let mut n = Network::new(vec![
        Config::new(1, Layout::Express),
        Config::new(2, Layout::Express),
    ])
    .unwrap();
    let charger = first(&n).charger_id;
    n.step();
    let cursor = n.event_cursor();
    let mode = ResetMode::Immediate;
    let cycle = Operation::PowerCycle { charger, mode };
    assert_eq!(issue(&mut n, cycle.clone()).status, Applied);
    assert_eq!(issue(&mut n, cycle).status, Rejected);
    assert_eq!(
        issue(
            &mut n,
            Operation::MainBreaker {
                location: charger.location,
                open: true
            }
        )
        .status,
        Applied
    );
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    for _ in 0..RESTART_TICKS + 1 {
        n.step();
    }
    assert!(first(&n).isolated);
    assert!(first(&n).restart.is_none());
    let events = n.events_since(cursor).unwrap().events;
    let cuts = events.iter().filter_map(|e| match e.event {
        Transition::ChargerPowerChanged {
            charger: c,
            powered,
            reset,
        } if c == charger => Some((powered, reset)),
        _ => None,
    });
    assert!(cuts.eq([(false, Some(mode)), (false, None)]));
    assert!(
        n.sites[&2]
            .observations()
            .outlets
            .iter()
            .all(|o| !o.isolated)
    );
}

#[test]
fn a_service_hold_blocks_main_closure_and_a_timed_return_to_power() {
    let mut n = network(false);
    n.step();
    let charger = n.equipment().nth(1).unwrap().id;
    let set_hold = |n: &mut Network, hold| {
        let station = n.sites.get_mut(&1).unwrap();
        let entity = station.entity(1).unwrap();
        station
            .world_mut()
            .get_mut::<Charger>(entity)
            .unwrap()
            .connectors
            .service = hold;
    };
    let main = |open| Operation::MainBreaker {
        location: charger.location,
        open,
    };
    assert_eq!(issue(&mut n, main(true)).status, Applied);
    set_hold(&mut n, true);
    let cursor = n.event_cursor();
    assert_eq!(issue(&mut n, main(false)).status, Rejected);
    assert_eq!(n.event_cursor(), cursor);
    assert!(first(&n).isolated && n.outlet(charger).unwrap().isolated);
    set_hold(&mut n, false);
    assert_eq!(issue(&mut n, main(false)).status, Applied);
    let reset = Operation::PowerCycle {
        charger,
        mode: ResetMode::Immediate,
    };
    assert_eq!(issue(&mut n, reset).status, Applied);
    set_hold(&mut n, true);
    for _ in 0..RESTART_TICKS {
        n.step();
    }
    assert!(n.outlet(charger).unwrap().isolated);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    set_hold(&mut n, false);
    n.step();
    assert!(!n.outlet(charger).unwrap().isolated);
}

#[test]
fn a_reset_recovers_a_remote_fault_once_and_obeys_the_physical_cooldown() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    let cursor = n.event_cursor();
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    let fault = FaultType::CommunicationError;
    station
        .world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .inject_fault(fault, 0.);
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Faulted);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Applied);
    // The charger is down for a soft restart of one game minute.
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    assert!(first(&n).isolated);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Rejected);
    for _ in 1..ResetMode::Soft.ticks() {
        n.step();
    }
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    let unit = |n: &Network| n.sites[&1].world().get::<Charger>(id).unwrap().clone();
    assert!(unit(&n).is_restarting());
    n.step();
    assert!(!unit(&n).is_restarting());
    assert_eq!(first(&n).status, ChargerStatus::Available);
    let events = n.events_since(cursor).unwrap().events;
    let mode = Some(ResetMode::Soft);
    assert_eq!(
        events
            .iter()
            .map(|e| e.event.clone())
            .filter(|e| e.charger() == Some(charger))
            .filter(|e| !matches!(e, Transition::FaultDetected { .. }))
            .collect::<Vec<_>>(),
        vec![
            Transition::FaultRaised { charger, fault },
            Transition::ChargerStatusChanged {
                charger,
                status: ChargerStatus::Faulted
            },
            Transition::ChargerPowerChanged {
                charger,
                powered: false,
                reset: mode
            },
            Transition::ChargerStatusChanged {
                charger,
                status: ChargerStatus::Unavailable
            },
            Transition::ChargerPowerChanged {
                charger,
                powered: true,
                reset: mode
            },
            // Monitoring found the fault during the minute.
            Transition::FaultCleared {
                charger,
                fault,
                reported: true,
                automatic: false
            },
            Transition::ChargerStatusChanged {
                charger,
                status: ChargerStatus::Available
            },
        ]
    );
    n.apply(&Command::Site {
        site: 1,
        input: Input::Fault { outlet: 0 },
    })
    .unwrap();
    assert_eq!(
        issue(&mut n, Operation::Reset { charger })
            .reason
            .as_deref(),
        Some("technician required")
    );
}

#[test]
fn a_firmware_fault_takes_the_three_minute_restart() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    station
        .world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .inject_fault(FaultType::FirmwareFault, 0.);
    n.step();
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Applied);
    assert_eq!(
        first(&n).restart,
        Some(Restart::Cycling {
            mode: ResetMode::Immediate,
            until: n.tick + ResetMode::Immediate.ticks(),
        })
    );
    for _ in 0..ResetMode::Soft.ticks() {
        n.step();
    }
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    // The engine shows the same countdown as the supply.
    let left = n.sites[&1]
        .world()
        .get::<Charger>(id)
        .unwrap()
        .restart
        .unwrap();
    assert!((left.remaining_secs - 120.).abs() < 0.1, "{left:?}");
    step_until(&mut n, |n| first(n).restart.is_none());
    assert_eq!(first(&n).status, ChargerStatus::Available);
    assert!(first(&n).active_fault.is_none());
}

#[test]
fn a_reset_during_a_charge_bills_it_and_takes_no_car_until_it_ends() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 20.);
    let charger = first(&n).charger_id;
    let wh = first(&n).wh;
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Applied);
    step_until(&mut n, |n| !first(n).charging);
    assert_eq!(first(&n).receipts, 1);
    assert!(first(&n).revenue > 0. && first(&n).wh >= wh);
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    let station = &n.sites[&1];
    let id = station.entity(0).unwrap();
    assert!(
        !station
            .world()
            .get::<Charger>(id)
            .unwrap()
            .can_accept_driver()
    );
}

#[test]
fn opening_the_breaker_ends_a_restart() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Applied);
    let breaker = |open| Operation::Breaker { charger, open };
    assert_eq!(issue(&mut n, breaker(true)).status, Applied);
    let station = &n.sites[&1];
    let id = station.entity(0).unwrap();
    assert!(!station.world().get::<Charger>(id).unwrap().is_restarting());
    assert_eq!(issue(&mut n, breaker(false)).status, Applied);
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Available);
}

#[test]
fn a_payment_fault_lets_the_car_finish_and_keeps_token_service_available() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 20.);
    let charger = first(&n).charger_id;
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    station
        .world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .inject_fault(FaultType::PaymentError, 0.);
    n.step();
    assert_eq!(first(&n).active_fault, Some(FaultType::PaymentError));
    assert_eq!(first(&n).status, ChargerStatus::Charging);
    step_until(&mut n, |n| first(n).contact.is_none());
    assert_eq!(first(&n).receipts, 1);
    assert_eq!(first(&n).status, ChargerStatus::Available);
    assert_eq!(
        n.outlet(charger).unwrap().active_fault,
        Some(FaultType::PaymentError)
    );
}

#[test]
fn an_offline_charger_rejects_every_reset_until_its_link_returns() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 60.);
    let charger = first(&n).charger_id;
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    let mut unit = station.world_mut().get_mut::<Charger>(id).unwrap();
    unit.link = kwt_engine::rf::LinkState::Offline;
    use ResetMode::*;
    for mode in [Immediate, Soft, OnIdle, EvseImmediate, EvseOnIdle] {
        let outcome = issue(&mut n, Operation::PowerCycle { charger, mode });
        assert_eq!(outcome.reason.as_deref(), Some("charger offline"));
    }
    assert!(first(&n).kw > 60.);
    // The next scan finds a clear signal again.
    n.step();
    let reset = Operation::PowerCycle {
        charger,
        mode: OnIdle,
    };
    assert_eq!(issue(&mut n, reset).status, Pending);
}

/// Take the first charger's signal away, or give it back.
fn signal(n: &mut Network, clear: bool) {
    let station = n.sites.get_mut(&1).unwrap();
    let amenities = &mut station.engine.site_mut().grid.amenities;
    amenities.clear();
    if !clear {
        let lounge = (0, 5, kwt_engine::grid::AmenityType::LoungeSnacks);
        amenities.extend([lounge; 100]);
    }
    n.step();
    assert_eq!(first(n).offline, !clear);
}

#[test]
fn a_new_charger_does_not_inherit_the_link_of_the_one_sold_before_it() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.step();
    signal(&mut n, false);
    let sold = first(&n).charger_id;
    let pad = first(&n).pad;
    let mut grid = n.sites[&1].site().grid.clone();
    let model = grid.get_tile(pad.0, pad.1).unwrap().charger_type.unwrap();
    grid.remove_equipment(pad.0, pad.1).unwrap();
    n.refit(1, grid.clone()).unwrap();
    grid.install_at_pad(pad, model).unwrap();
    n.refit(1, grid).unwrap();
    // A host can save here, before the radio is measured again.
    let mut resumed = Network::restore(&n.checkpoint().unwrap()).unwrap();
    for n in [&mut n, &mut resumed] {
        let unit = |n: &Network| {
            let outlets = &n.sites[&1].observations().outlets;
            outlets.iter().find(|o| o.pad == pad).unwrap().clone()
        };
        assert!(unit(n).charger_id != sold && !unit(n).offline);
        n.step();
        assert!(unit(n).offline);
    }
}

#[test]
fn a_lost_link_is_an_event_and_outlasts_a_restart() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 60.);
    let charger = first(&n).charger_id;
    let cursor = n.event_cursor();
    signal(&mut n, false);
    assert!(first(&n).charging && first(&n).controller_powered());
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    step_until(&mut n, |n| first(n).contact.is_none());
    assert_eq!(first(&n).receipts, 1);
    signal(&mut n, true);
    let links: Vec<_> = n
        .events_since(cursor)
        .unwrap()
        .events
        .into_iter()
        .filter_map(|e| match e.event {
            Transition::ChargerLinkChanged { charger: c, online } if c == charger => Some(online),
            _ => None,
        })
        .collect();
    assert_eq!(links, [false, true]);
}

#[test]
fn availability_waits_for_departure_and_limits_expire_without_a_client() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 60.);
    let charger = first(&n).charger_id;
    let cursor = n.event_cursor();
    let availability = |enabled| Operation::Availability { charger, enabled };
    assert_eq!(issue(&mut n, availability(false)).status, Pending);
    assert!(first(&n).withdrawing && !first(&n).disabled);
    let until = n.tick + 2;
    let cap = |kw, until| Operation::Limit { charger, kw, until };
    assert_eq!(issue(&mut n, cap(Some(42.), Some(until))).status, Applied);
    n.step();
    assert_eq!(first(&n).kw, 42.);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    n.step();
    assert_eq!(first(&n).kw, 42.);
    n.step();
    assert!(first(&n).kw > 60.);
    assert_eq!(first(&n).limit, None);
    assert_eq!(issue(&mut n, cap(Some(15.), None)).status, Applied);
    assert_eq!(issue(&mut n, cap(None, None)).status, Applied);
    step_until(&mut n, |n| first(n).disabled);
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    assert_eq!(first(&n).receipts, 1);
    assert!(first(&n).contact.is_none());
    assert_eq!(issue(&mut n, availability(true)).status, Applied);
    assert_eq!(first(&n).status, ChargerStatus::Available);
    let events = n.events_since(cursor).unwrap().events;
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e.event, Transition::LimitChanged { kw: None, .. }))
            .count(),
        2
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e.event, Transition::AvailabilityChanged { .. }))
            .count(),
        2
    );
}

#[test]
fn tariffs_are_validated_before_commit_and_survive_restore() {
    let mut n = network(false);
    let cursor = n.event_cursor();
    let mut tariff = n.sites[&1].site().pricing.clone();
    let price = |tariff| Operation::SetTariff {
        location: LocationId(1),
        tariff,
    };
    for (floor, ceiling) in [(0.90, 0.40), (0., 1.), (0.30, 5.)] {
        let mut invalid = tariff.clone();
        invalid.cost_plus.floor = floor;
        invalid.cost_plus.ceiling = ceiling;
        assert_eq!(issue(&mut n, price(invalid)).status, Rejected);
    }
    let mut invalid = tariff.clone();
    invalid.hacker_price_override = Some(0.4);
    assert_eq!(issue(&mut n, price(invalid)).status, Rejected);
    assert_eq!(n.event_cursor(), cursor);
    assert_eq!(n.sites[&1].site().pricing, tariff);
    tariff.flat.price_kwh = 0.65;
    for _ in 0..2 {
        assert_eq!(issue(&mut n, price(tariff.clone())).status, Applied);
    }
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    let events = n.events_since(cursor).unwrap().events;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event, Transition::TariffChanged(tariff.clone()));
    assert_eq!(n.sites[&1].site().pricing, tariff);
    step_until(&mut n, |n| first(n).receipts == 1);
    assert!((first(&n).revenue - 0.65 * 0.35).abs() < 0.0001);
}

#[test]
fn reservation_expiry_and_retries_have_one_effect() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    n.step();
    let cursor = n.event_cursor();
    let charger = first(&n).charger_id;
    let reservation = Reservation {
        id: "hold".into(),
        visit: "future".into(),
        until: n.tick + 2,
    };
    let reserve = |charger| Operation::Reserve {
        charger,
        reservation: reservation.clone(),
    };
    let other = n.equipment().nth(1).unwrap().id;
    for _ in 0..2 {
        assert_eq!(issue(&mut n, reserve(charger)).status, Applied);
    }
    assert_eq!(issue(&mut n, reserve(other)).status, Rejected);
    assert_eq!(
        issue(
            &mut n,
            Operation::Availability {
                charger,
                enabled: false
            }
        )
        .status,
        Rejected
    );
    let mut grid = n.sites[&1].site().grid.clone();
    let (x, y) = first(&n).pad;
    grid.remove_equipment(x, y).unwrap();
    assert!(n.refit(1, grid).is_err());
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    for _ in 0..3 {
        n.step();
    }
    assert_eq!(first(&n).status, ChargerStatus::Available);
    assert_eq!(issue(&mut n, reserve(charger)).status, Rejected);
    let events = n.events_since(cursor).unwrap().events;
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e.event, Transition::ReservationCreated { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(
                e.event,
                Transition::ReservationEnded {
                    reason: ReservationEnd::Expired,
                    ..
                }
            ))
            .count(),
        1
    );
}

#[test]
fn monitoring_runs_one_real_cycle_and_survives_restore() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    let cursor = n.event_cursor();
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    let monitoring = &mut station.engine.site_mut().monitoring;
    monitoring.delay_secs = Some(0.);
    monitoring.remote_recovery = Some(1.);
    let fault = FaultType::CommunicationError;
    station
        .world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .inject_fault(fault, 0.);
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Unavailable);
    assert_eq!(first(&n).active_fault, Some(fault));
    assert!(first(&n).fault_reported);
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, Operation::Reset { charger }).status, Rejected);
    for _ in 1..ResetMode::Soft.ticks() {
        n.step();
    }
    assert!(first(&n).isolated);
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Available);
    assert_eq!(first(&n).active_fault, None);
    let events = n.events_since(cursor).unwrap().events;
    let raised = events
        .iter()
        .find(|e| e.event == Transition::FaultRaised { charger, fault })
        .unwrap();
    let cleared: Vec<_> = events
        .iter()
        .filter(|e| {
            e.event
                == Transition::FaultCleared {
                    charger,
                    fault,
                    reported: true,
                    automatic: true,
                }
        })
        .collect();
    assert_eq!(cleared.len(), 1);
    assert_eq!(cleared[0].tick - raised.tick, ResetMode::Soft.ticks());
}

#[test]
fn a_sub_tick_energy_request_has_one_start_reading_and_stop() {
    let mut n = network(true);
    let Contact { visit, attempt, .. } = waiting(&mut n);
    // A 0.5 Wh top-up fits inside one physical interval at 60 kW.
    let w = n.sites.get_mut(&1).unwrap().world_mut();
    w.query::<&mut Driver>()
        .iter_mut(w)
        .find(|d| d.id == visit)
        .unwrap()
        .charge_needed_kwh = 0.0005;
    assert_eq!(
        issue(&mut n, Operation::Start { attempt, visit }).status,
        Pending
    );
    let after = n.event_cursor();
    n.step();
    let mut restored = Network::restore(&n.checkpoint().unwrap()).unwrap();
    let batch = restored.events_since(after).unwrap();
    let events: Vec<_> = batch
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.event,
                Transition::ChargingStarted { .. }
                    | Transition::MeterUpdated(_)
                    | Transition::ChargingStopped { .. }
            )
        })
        .collect();
    assert_eq!(events.len(), 3, "{:?}", batch.events);
    assert!(events.iter().all(|e| e.tick == n.tick));
    let Transition::ChargingStarted { session, .. } = events[0].event else {
        panic!("missing session opening")
    };
    let Transition::MeterUpdated(reading) = events[1].event else {
        panic!("missing meter update")
    };
    let Transition::ChargingStopped {
        reading: end,
        interrupted,
        ..
    } = events[2].event
    else {
        panic!("missing session close")
    };
    assert_eq!(session, reading.session);
    assert_eq!(session, end.session);
    assert_eq!(attempt, reading.attempt);
    assert_eq!(reading.energy_wh, end.energy_wh);
    assert!((reading.energy_wh - 0.5).abs() < 0.0001);
    assert!(!interrupted);
    assert!(!first(&restored).charging);
    step_until(&mut restored, |n| first(n).contact.is_none());
    assert_eq!(first(&restored).receipts, 1);
    assert_eq!(restored.accounts.postings.len(), 1);
}

#[test]
fn releasing_one_source_cannot_raise_the_other_sources_power_limit() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    let policy = |source: &str, kw, until| Operation::Constraint {
        charger,
        source: source.into(),
        kw,
        until,
    };
    let limit = |kw| Operation::Limit {
        charger,
        kw,
        until: None,
    };
    for op in [
        limit(Some(80.)),
        policy("station", Some(30.), None),
        policy("roaming", Some(55.), Some(3)),
    ] {
        assert_eq!(issue(&mut n, op).status, Applied);
    }
    assert_eq!(first(&n).limit, Some(30.));
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(issue(&mut n, policy("station", None, None)).status, Applied);
    assert_eq!(first(&n).limit, Some(55.));
    for _ in 0..3 {
        n.step();
    }
    assert_eq!(first(&n).limit, Some(80.));
    assert_eq!(issue(&mut n, limit(None)).status, Applied);
    assert_eq!(first(&n).limit, None);
}

#[test]
fn an_expired_secondary_cap_disappears_while_the_primary_remains_active() {
    let mut n = network(false);
    let charger = first(&n).charger_id;
    for (source, kw, until) in [("ocpp", 40., None), ("ocpi", 55., Some(2))] {
        assert_eq!(
            issue(
                &mut n,
                Operation::Constraint {
                    charger,
                    source: source.into(),
                    kw: Some(kw),
                    until
                }
            )
            .status,
            Applied
        );
    }
    n.step();
    n.step();
    let n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(first(&n).limit, Some(40.));
    assert!(!first(&n).constraints.contains_key("ocpi"));
}

#[test]
fn subscriptions_and_replacement_never_erase_lifetime_meter_readings() {
    let mut n = Network::new(vec![Config {
        arrivals_until: 1,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    for _ in 0..120 * HZ {
        n.step();
    }
    let charger = n.equipment().next().unwrap();
    let wh = n.outlet(charger.id).unwrap().wh;
    assert!((wh - 350.).abs() < 0.01);
    assert_eq!(wh, n.delivered_wh());
    assert_eq!(n.snapshot_for(|_| false)["delivered_wh"].as_f64(), Some(wh));
    let mut grid = n.sites[&1].site().grid.clone();
    grid.remove_equipment(charger.pad.0, charger.pad.1).unwrap();
    n.refit(1, grid).unwrap();
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    let mut grid = n.sites[&1].site().grid.clone();
    grid.install_at_pad(charger.pad, kwt_engine::grid::ChargerPadType::DCFC50)
        .unwrap();
    n.refit(1, grid).unwrap();
    assert_eq!(n.delivered_wh(), wh);
    assert!(
        n.sites[&1]
            .observations()
            .outlets
            .iter()
            .all(|o| o.wh == 0.)
    );
}

#[test]
fn a_bad_card_reader_allows_a_new_token_but_still_requires_approval() {
    let mut n = network(true);
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    station
        .world_mut()
        .get_mut::<Charger>(id)
        .unwrap()
        .inject_fault(FaultType::PaymentError, 0.);
    let Contact { visit, attempt, .. } = waiting(&mut n);
    assert_eq!(first(&n).wh, 0.);
    assert_eq!(
        issue(&mut n, Operation::Start { attempt, visit }).status,
        Pending
    );
    step_until(&mut n, |n| first(n).kw > 0.);
    assert_eq!(first(&n).active_fault, Some(FaultType::PaymentError));
    step_until(&mut n, |n| first(n).contact.is_none());
    assert_eq!(first(&n).receipts, 1);
    assert_eq!(first(&n).status, ChargerStatus::Available);
}

fn outlet_unit(n: &mut Network) -> Mut<'_, Charger> {
    let station = n.sites.get_mut(&1).unwrap();
    let id = station.entity(0).unwrap();
    station.world_mut().get_mut::<Charger>(id).unwrap()
}

#[test]
fn a_technician_frees_a_car_jammed_behind_a_hardware_fault() {
    let mut n = network(false);
    step_until(&mut n, |n| first(n).kw > 20.);
    let mut unit = outlet_unit(&mut n);
    unit.connectors.jammed = true;
    unit.inject_fault(FaultType::GroundFault, 0.);
    step_until(&mut n, |n| {
        let visit = &first(n).contact.as_ref().unwrap().visit;
        n.sites[&1].observations().active[visit].stage == "stuck"
    });
    let charger = first(&n).charger_id;
    let incident = n.sites[&1].incident(0).unwrap();
    assert_eq!(n.dispatch_repair(charger, incident, 1).unwrap(), Pending);
    let end = n.tick + 4 * 3600 * HZ;
    while first(&n).contact.is_some() && n.tick < end {
        n.step();
    }
    let o = first(&n);
    assert!(o.contact.is_none() && !o.jammed && o.active_fault.is_none());
    assert_eq!(o.receipts, 1);
}

#[test]
fn stopping_a_charge_during_a_payment_fault_sends_the_driver_home() {
    for breaker in [false, true] {
        let mut n = network(false);
        step_until(&mut n, |n| first(n).kw > 20.);
        outlet_unit(&mut n).inject_fault(FaultType::PaymentError, 0.);
        let charger = first(&n).charger_id;
        let session = first(&n).contact.as_ref().unwrap().session.unwrap();
        let visit = first(&n).contact.as_ref().unwrap().visit.clone();
        let operation = if breaker {
            Operation::Breaker {
                charger,
                open: true,
            }
        } else {
            Operation::Stop { session }
        };
        assert_ne!(issue(&mut n, operation).status, Rejected);
        step_until(&mut n, |n| {
            !n.sites[&1].observations().active.contains_key(&visit)
        });
        let receipts: u64 = n.sites[&1]
            .observations()
            .outlets
            .iter()
            .map(|o| o.receipts)
            .sum();
        assert_eq!(receipts, 1, "breaker {breaker}");
    }
}

#[test]
fn a_charger_without_power_modules_says_why_it_is_faulted() {
    let mut n = network(false);
    for module in &mut outlet_unit(&mut n).rack.modules {
        module.tripped = true;
    }
    n.step();
    assert_eq!(first(&n).status, ChargerStatus::Faulted);
    assert_eq!(first(&n).active_fault, None);
    let only = |n: &Network| {
        let faults: Vec<_> = n.faults().collect();
        assert_eq!(faults.len(), 1);
        (faults[0].fault, faults[0].hardware)
    };
    let reason = Some(HardwareReason::PowerModulesOff);
    assert_eq!(only(&n), (None, reason));
    let mut n = Network::restore(&n.checkpoint().unwrap()).unwrap();
    assert_eq!(only(&n), (None, reason));
    // A fault kind shows beside the reason. Neither hides the other.
    outlet_unit(&mut n).inject_fault(FaultType::PaymentError, 0.);
    n.step();
    assert_eq!(only(&n), (Some(FaultType::PaymentError), reason));
    outlet_unit(&mut n).rack.modules = default();
    n.step();
    assert_eq!(only(&n), (Some(FaultType::PaymentError), None));
}
