//! End-to-end checks during a four-site campaign. No posed stand-ins. The
//! optional close-up pass follows each visit, with the same controller as F.
use super::*;
use crate::live::{
    charger,
    handling::{Handling, VisitStep},
};
use kilowatt_tycoon::components::{ConnectorOperation, LeadWear, PlugPhase};

#[derive(Default)]
pub(super) struct Trace {
    order: Vec<VisitStep>,
    frames: usize,
    before: Option<(Entity, usize, [LeadWear; 2])>,
    last: Option<(Transform, Transform)>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn check(
    mut commands: Commands,
    mut test: ResMut<Campaign>,
    mut recording: ResMut<Recording>,
    mut trace: Local<HashMap<Entity, Trace>>,
    state: Res<State<AppState>>,
    mode: Res<ViewMode>,
    people: Res<Actors>,
    work: Res<Handling>,
    chargers: Query<&Charger>,
    drivers: Query<(
        Entity,
        &Driver,
        &VehicleMovement,
        Option<&ConnectorOperation>,
    )>,
) {
    use VisitStep::*;
    if *state.get() != AppState::Playing
        || test.day == 0
        || test.day > ROUTE.len()
        || test.frame <= test.opening_frame()
    {
        return;
    }
    for (e, d, m, operation) in &drivers {
        let Some(op) = operation else {
            assert_ne!(
                d.state,
                DriverState::Charging,
                "unconnected driver receiving energy"
            );
            if let Some(summary) = trace.remove(&e) {
                let (id, side, before) = summary.before.expect("no initial wear reading");
                let hardware = chargers.get(id).unwrap();
                let heads = hardware.connectors.heads;
                assert_eq!(hardware.connectors.engaged, None);
                assert_eq!(heads[1 - side], before[1 - side], "spare lead changed");
                assert_eq!(
                    heads[side].cycles,
                    before[side].cycles + 1,
                    "one visit must age the lead once"
                );
                let energy = heads[side].delivered_kwh - before[side].delivered_kwh;
                assert!(
                    (energy - d.charge_received_kwh as f64).abs() < 0.0001,
                    "contact load and delivered power disagree"
                );
                for i in 0..7 {
                    let used = charger::used_pins(crate::live::equipment::model_for(hardware))
                        .contains(&i);
                    assert_eq!(heads[side].contacts[i] > before[side].contacts[i], used);
                }
                if test.study {
                    test.watched += 1;
                    assert_eq!(
                        summary.order,
                        [
                            Exit, Approach, Lift, Carry, OpenCover, Insert, StepAway, Waiting,
                            Retrieve, Extract, CloseCover, ReturnLead, Dock, BackToDoor, Board
                        ]
                    );
                }
                assert!(summary.order.contains(&ReturnLead) && summary.order.contains(&Board));
            }
            continue;
        };
        assert_eq!(
            m.phase,
            MovementPhase::Parked,
            "vehicle moved before stowing connector"
        );
        let frame = work.get(e).expect("missing live handling pose");
        let key = op.charger;
        let (driver, active) = work.deployment(key).expect("missing lead deployment");
        assert_eq!(driver, e);
        assert_eq!(active.plug, frame.plug);
        let body = frame.body;
        let plug = frame.plug;
        let socket = body.mul_transform(traffic::access::inlet(
            d.vehicle_type,
            traffic::passenger(d.vehicle_type, e),
        ));
        let seen = trace.entry(e).or_default();
        if let Some((last, held)) = seen.last {
            assert_eq!(body, last, "vehicle shifted while driver on foot");
            if work.delta == 0. {
                assert_eq!(held, plug, "cable moved while paused");
            }
        }
        seen.last = Some((body, plug));
        if seen.order.last() != Some(&frame.step) {
            seen.order.push(frame.step);
            seen.frames = 0;
        }
        seen.frames += 1;
        let hardware = chargers.get(key).unwrap();
        let side = usize::from(frame.side < 0.);
        if op.phase == PlugPhase::Fitting {
            assert_eq!(d.charge_received_kwh, 0.);
            assert_eq!(hardware.connectors.engaged, None);
            seen.before
                .get_or_insert((key, side, hardware.connectors.heads));
        }
        if op.phase == PlugPhase::Seated {
            assert_eq!(hardware.connectors.engaged, Some(side));
            let (_, index, before) = seen.before.unwrap();
            assert_eq!(index, side);
            assert_eq!(
                hardware.connectors.heads[side].cycles,
                before[side].cycles + 1
            );
            let delta = hardware.connectors.heads[side].delivered_kwh - before[side].delivered_kwh;
            assert!((delta - d.charge_received_kwh as f64).abs() < 0.0001);
        }
        if d.state == DriverState::Charging {
            assert_eq!(op.phase, PlugPhase::Seated);
            let expected = charger::seated(socket);
            assert!(plug.translation.distance(expected.translation) < 0.0001);
            assert!(plug.rotation.dot(expected.rotation).abs() > 0.99999);
            assert_eq!(frame.lid, 1.);
            assert!(people.exterior.contains_key(&e));
        }
        if frame.board.is_some() {
            assert_eq!(frame.lid, 0.);
            assert!(frame.action.grip.is_none());
        }
        if !test.study {
            continue;
        }
        assert_eq!(
            mode.follow.target,
            Some(e),
            "two overlapping visits in the close-up pass"
        );
        let label = format!("{:?}-{:?}", d.vehicle_type, frame.step).to_lowercase();
        let f = seen.frames;
        if recording.active() {
            // Keep one continuous action per type for the multi-site film.
            let clip = match d.vehicle_type {
                VehicleType::Compact => matches!(frame.step, Exit | Approach | Lift),
                VehicleType::Sedan => matches!(frame.step, Carry | OpenCover | Insert),
                VehicleType::Suv => matches!(frame.step, Extract | CloseCover | ReturnLead | Dock),
                VehicleType::Crossover => matches!(frame.step, Lift | Carry | OpenCover | Insert),
                VehicleType::Pickup => matches!(frame.step, Retrieve | Extract),
                VehicleType::Semi => matches!(frame.step, Exit | Approach),
                VehicleType::Bus => matches!(frame.step, Exit),
                VehicleType::Tractor => matches!(frame.step, Insert | StepAway),
                VehicleType::Firetruck => matches!(frame.step, BackToDoor | Board),
                VehicleType::Scooter => {
                    matches!(
                        frame.step,
                        Exit | Approach | Lift | Carry | OpenCover | Insert
                    )
                }
                VehicleType::Motorcycle => matches!(
                    frame.step,
                    Retrieve | Extract | CloseCover | ReturnLead | Dock | BackToDoor | Board
                ),
            };
            if clip {
                if f == 1 {
                    println!("At frame {} {label}", recording.frames());
                }
                recording.frame(&mut commands);
            }
        } else {
            let take = match frame.step {
                Exit => matches!(f, 16 | 29 | 39 | 51 | 65),
                Board => matches!(f, 21 | 34),
                OpenCover | CloseCover => matches!(f, 10 | 18 | 26 | 32),
                Lift | Dock | Insert | Extract => matches!(f, 3 | 8 | 12),
                Carry | ReturnLead => matches!(f, 17 | 43 | 77),
                StepAway => matches!(f, 4 | 22),
                Waiting => f == 1,
                _ => false,
            };
            if take {
                snap(&mut commands, &mut test, &format!("{label}-{f:02}"));
            }
        }
    }
}
