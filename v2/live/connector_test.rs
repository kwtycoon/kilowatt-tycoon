//! End-to-end checks during a five-site campaign. No posed stand-ins. The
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
    last: Option<(Transform, Transform, f32)>,
    stroke: Option<(f32, f32)>,
    pressed: bool,
    freed: bool,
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
    reels: Res<crate::live::equipment::lead::Leads>,
    work: Res<Handling>,
    workshop: Query<&crate::live::workshop::Workshop>,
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
                let flex = heads[side].flex - before[side].flex;
                if d.vehicle_type == VehicleType::Speedboat {
                    assert!(flex > 0., "boat did not flex its active cable");
                    let (lo, hi) = summary.stroke.unwrap();
                    if test.study {
                        assert!(hi - lo > 0.045, "seated plug remained still at {lo}..{hi}");
                    }
                    println!(
                        "Seated inlet travelled {:.1} cm peak-to-peak, added {:.2}% cable flex wear",
                        (hi - lo) * 100.,
                        flex * 100.
                    );
                } else {
                    assert_eq!(flex, 0., "land installation received wave wear");
                }
                assert!(
                    (energy - d.charge_received_kwh as f64).abs() < 0.0001,
                    "contact load and delivered power disagree"
                );
                for i in 0..7 {
                    let used = charger::used_pins(crate::live::equipment::model_for(hardware))
                        .contains(&i);
                    assert_eq!(heads[side].contacts[i] > before[side].contacts[i], used);
                }
                assert!(summary.order.contains(&ReturnLead) && summary.order.contains(&Board));
                if test.study {
                    test.watched += 1;
                    let mut order = summary.order;
                    if test.rescue {
                        assert!(
                            summary.pressed && summary.freed,
                            "driver left without a handover"
                        );
                        let call = order.iter().position(|s| *s == Stuck).unwrap();
                        assert_eq!(&order[call - 1..=call + 1], &[Extract, Stuck, Extract]);
                        order.drain(call..=call + 1);
                    }
                    assert_eq!(
                        order,
                        [
                            Exit, Approach, Lift, Carry, OpenCover, Insert, Check, StepAway,
                            Waiting, Retrieve, Extract, CloseCover, ReturnLead, Dock, BackToDoor,
                            Board
                        ]
                    );
                }
            }
            if test.marina
                && !test.rescue
                && recording.active()
                && d.vehicle_type == VehicleType::Speedboat
                && mode.follow.target == Some(e)
                && test.frame > test.opening_frame() + 7
                && m.phase != MovementPhase::Exited
            {
                recording.frame(&mut commands);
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
        let hardware = chargers.get(key).unwrap();
        let side = usize::from(frame.side < 0.);
        let flex = hardware.connectors.heads[side].flex;
        if let Some((last, held, last_flex)) = seen.last {
            if d.vehicle_type == VehicleType::Speedboat {
                assert!(body.translation.distance(last.translation) < 0.06);
                assert!(body.rotation.angle_between(last.rotation) < 0.015);
            } else {
                assert_eq!(body, last, "vehicle shifted while driver on foot");
            }
            if work.delta == 0. {
                assert_eq!(body, last, "vehicle moved while paused");
                assert_eq!(held, plug, "cable moved while paused");
                assert_eq!(flex, last_flex, "waves aged a paused lead");
            }
        }
        seen.last = Some((body, plug, flex));
        if seen.order.last() != Some(&frame.step) {
            seen.order.push(frame.step);
            seen.frames = 0;
        }
        seen.frames += 1;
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
            let (low, high) = seen
                .stroke
                .get_or_insert((plug.translation.y, plug.translation.y));
            *low = low.min(plug.translation.y);
            *high = high.max(plug.translation.y);
            assert_eq!(op.phase, PlugPhase::Seated);
            let expected = charger::seated(socket);
            assert!(plug.translation.distance(expected.translation) < 0.0001);
            assert!(plug.rotation.dot(expected.rotation).abs() > 0.99999);
            let boot = expected.transform_point(charger::tail(frame.action.model));
            let wire = reels
                .endpoint(key, frame.side)
                .expect("no cable at active inlet");
            assert!(wire.distance(boot) < 0.0001, "jacket separated from grip");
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
        if test.rescue && frame.step == Stuck {
            assert_eq!(op.phase, PlugPhase::Stuck);
            assert_eq!(hardware.current_power_kw, 0.);
            assert_eq!(hardware.connectors.engaged, Some(side));
            let boot = plug.transform_point(charger::tail(frame.action.model));
            assert!(reels.endpoint(key, frame.side).unwrap().distance(boot) < 0.0001);
            let travel = socket.rotation.inverse()
                * (plug.translation - charger::seated(socket).translation);
            assert!(travel.xy().length() < 0.0001 && travel.z.abs() < 0.0101);
            if f == 33 {
                test.request_help = true;
                println!(
                    "Called the operator to the {:?} at frame {}",
                    d.vehicle_type, test.frame
                );
            }
            if let Some(r) = frame.rescue {
                assert_eq!(r.helper, crate::live::handling::Helper::Operator);
                if r.engaged() && !seen.pressed {
                    assert!(hardware.connectors.jammed && frame.action.grip.is_none());
                    seen.pressed = true;
                    if recording.active() {
                        println!("At frame {} {label}-press", recording.frames());
                    } else {
                        snap(&mut commands, &mut test, &format!("rescue-{label}-press"));
                    }
                }
                if !seen.freed && r.released.is_some_and(|s| s > 0.22) {
                    assert!(seen.pressed && !hardware.connectors.jammed);
                    assert!((travel.z - 0.010).abs() < 0.0001);
                    seen.freed = true;
                    if recording.active() {
                        println!("At frame {} {label}-free", recording.frames());
                    } else {
                        snap(&mut commands, &mut test, &format!("rescue-{label}-free"));
                    }
                }
            }
            assert!(
                f < 680,
                "stranded {:?} at {:?}, worker {:?}",
                d.vehicle_type,
                plug.translation,
                frame.rescue
            );
        }
        if recording.active() {
            // Keep one continuous action per type for the multi-site film.
            let clip = match d.vehicle_type {
                _ if test.rescue => matches!(
                    frame.step,
                    Retrieve | Extract | Stuck | CloseCover | ReturnLead | Dock
                ),
                VehicleType::CamperVan => matches!(
                    frame.step,
                    Exit | Approach | Lift | Carry | OpenCover | Insert
                ),
                VehicleType::HaulTruck
                | VehicleType::Excavator
                | VehicleType::WheelLoader
                | VehicleType::Bulldozer => matches!(frame.step, Lift | Carry | OpenCover | Insert),
                VehicleType::Snowmobile | VehicleType::Speedboat => true,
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
            if test.marina
                && !test.rescue
                && d.vehicle_type == VehicleType::Speedboat
                && frame.step == Waiting
            {
                if f == 70 {
                    test.wave_inspection = 1;
                }
                if test.wave_inspection == 14 {
                    let panel = workshop.single().unwrap();
                    assert_eq!((panel.unit, panel.head), (op.charger, side));
                    assert!(panel.lead(hardware).flex > 0.);
                }
            }
            if test.marina && frame.step == Waiting && matches!(f, 21 | 43 | 65 | 90 | 124 | 145) {
                let name = if d.vehicle_type == VehicleType::Speedboat {
                    "berth"
                } else {
                    "camper"
                };
                snap(&mut commands, &mut test, &format!("{name}-{f:02}"));
            }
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
