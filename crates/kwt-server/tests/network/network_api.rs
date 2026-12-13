//! A library consumer that only knows the public kwt-server interface.
use kwt_server::{
    Command, CommandStatus, Config, HZ, Layout, Network, NetworkId, Operation, Transition,
};

#[test]
fn a_long_pause_settles_once_across_restore() {
    let mut network = Network::new(vec![Config {
        arrivals_until: 1,
        ..Config::accelerated(7, Layout::Express)
    }])
    .unwrap();
    let id = network.equipment().next().unwrap().id;
    for _ in 0..90 * HZ {
        network.step();
        if network.outlet(id).unwrap().wh > 100. {
            break;
        }
    }
    let outlet = network.outlet(id).unwrap();
    let wh = outlet.wh;
    assert!(wh > 100.);
    let session = outlet.contact.as_ref().unwrap().session.unwrap();
    let command = Command::Operate {
        network_id: network.id().clone(),
        operation: Operation::SetSuspended {
            session,
            suspended: true,
        },
    };
    assert_eq!(network.execute(&command).status, CommandStatus::Applied);
    let cursor = network.event_cursor();
    let cash = network.accounts.cash_cents;
    for _ in 0..119 * HZ {
        network.step();
    }
    assert!(network.accounts.postings.is_empty());
    network = Network::restore(&network.checkpoint().unwrap()).unwrap();
    for _ in 0..2 * HZ {
        network.step();
    }
    let outlet = network.outlet(id).unwrap();
    assert_eq!((outlet.wh, outlet.receipts), (wh, 1));
    assert_eq!(outlet.paused_session, None);
    assert!(outlet.revenue > 0.);
    let revenue = outlet.revenue;
    network = Network::restore(&network.checkpoint().unwrap()).unwrap();
    for _ in 0..20 * HZ {
        network.step();
    }
    let stops: Vec<_> = network
        .events_since(cursor)
        .unwrap()
        .events
        .into_iter()
        .filter_map(|event| match event.event {
            Transition::ChargingStopped {
                reading,
                interrupted,
                revenue,
                ..
            } => Some((reading.session, reading.energy_wh, interrupted, revenue)),
            _ => None,
        })
        .collect();
    assert_eq!(stops, [(session, wh, true, Some(revenue))]);
    assert_eq!(network.accounts.postings.len(), 1);
    assert_eq!(
        network.accounts.cash_cents - cash,
        (100. * revenue).round() as i64
    );
}

#[test]
fn previous_session_commands_cannot_affect_a_later_customer_after_restore() {
    let network_id = NetworkId::new("driver-change").unwrap();
    let mut network = Network::with_id(
        network_id.clone(),
        vec![Config {
            arrivals_until: 91 * HZ,
            ..Config::accelerated(7, Layout::Express)
        }],
    )
    .unwrap();
    let cabinet = network.equipment().next().unwrap();
    let mut cursor = 0;
    let mut previous = None;
    // No graphical snapshots or access to the ECS. Observe only after batches.
    for _ in 0..160 {
        for _ in 0..HZ {
            network.step();
        }
        let batch = network.events_for(cursor, |site| site == 7).unwrap();
        assert_eq!(batch.network_id, network_id);
        cursor = batch.through;
        for entry in batch.events {
            let Transition::ChargingStarted {
                session, attempt, ..
            } = entry.event
            else {
                continue;
            };
            if session.charger != cabinet.id {
                continue;
            }
            assert_eq!(attempt.connector.evse, cabinet.evse);
            let Some((old_session, old_attempt)) = previous else {
                previous = Some((session, attempt));
                let bytes = network.checkpoint().unwrap();
                drop(network);
                network = Network::restore(&bytes).unwrap();
                assert_eq!(network.event_cursor(), cursor);
                continue;
            };
            assert_ne!(session, old_session);
            assert_ne!(attempt, old_attempt);
            let wh = network.outlet(cabinet.id).unwrap().wh;
            for operation in [
                Operation::Stop {
                    session: old_session,
                },
                Operation::SetSuspended {
                    session: old_session,
                    suspended: true,
                },
                Operation::Unlock {
                    attempt: old_attempt,
                },
            ] {
                let result = network.execute(&Command::Operate {
                    network_id: network_id.clone(),
                    operation,
                });
                assert_eq!(result.status, CommandStatus::Rejected);
                assert_eq!(result.event_cursor, cursor);
                assert!(result.reason.is_some());
            }
            network.step();
            let outlet = network.outlet(cabinet.id).unwrap();
            assert_eq!(outlet.contact.as_ref().unwrap().session, Some(session));
            assert!(outlet.wh > wh);
            return;
        }
    }
    panic!("second customer did not start");
}
