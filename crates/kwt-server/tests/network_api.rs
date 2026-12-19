//! A library consumer that only knows the public kwt-server interface.
use kwt_server::{
    Command, CommandStatus, Config, HZ, Layout, Network, NetworkId, Operation, Transition,
};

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
