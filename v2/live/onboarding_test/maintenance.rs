//! Take the optional service job without installing equipment or manipulating
//! the simulated driver. Exercise the same lot buttons a player would tap.
use super::*;
use garage::flow::{Choice, ServiceFlow};
use kilowatt_tycoon::systems::garage::{BayStatus, ServiceTask, Status, Test};

#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    mut commands: Commands,
    mut t: ResMut<Visit>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut dwell: Local<u8>,
    garage: Res<garage::Garage>,
    flow: Res<ServiceFlow>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    tech: Res<TechnicianState>,
    registry: Res<RepairRequestRegistry>,
    controls: Controls,
    mut selected: ResMut<kilowatt_tycoon::resources::SelectedChargerEntity>,
    units: Query<(Entity, &Charger)>,
) {
    if t.frame < 62 || t.exited.is_some() {
        return;
    }
    for key in [KeyCode::KeyG, KeyCode::Enter, KeyCode::KeyJ] {
        keys.release(key);
    }
    let Some((id, c)) = units.iter().find(|(_, c)| c.grid_position == Some((8, 9))) else {
        return;
    };
    if garage
        .active
        .as_ref()
        .is_some_and(|s| s.travelling() || s.work().remaining > 0.)
    {
        *dwell = 0;
        return;
    }
    *dwell += 1;
    if *dwell < 5 {
        return;
    }
    *dwell = 0;
    let session = garage.active.as_ref();
    let notice = flow.notice.as_ref();
    if t.frame.is_multiple_of(120) {
        eprintln!(
            "Maintenance step {} · {:?} · {:?}",
            t.step,
            session.map(|s| s.primary()),
            notice.map(|n| n.title.as_str())
        );
    }
    match t.step {
        0 if session.is_some() => {
            assert!(session.unwrap().work().quote.fault.is_some());
            controls.click(&mut t, "Back to station");
        }
        1 if notice.is_some_and(|n| n.urgent) => {
            assert_eq!(notice.unwrap().bay, 4);
            controls.click(&mut t, "Service later");
        }
        2 if c.is_charging && notice.is_some_and(|n| n.primary == Some(Choice::Open(id))) => {
            assert!(c.is_charging && c.rack.filter_due());
            assert_eq!(notice.unwrap().bay, 3);
            capture(&mut commands, &mut t, "station");
            controls.click(&mut t, "Open service job");
        }
        3 if session.is_some() => {
            let s = session.unwrap();
            assert!(s.briefing && matches!(s.occupancy, BayStatus::Occupied(..)));
            assert_eq!(s.work().power.task, ServiceTask::Filter);
            capture(&mut commands, &mut t, "occupied");
            if t.booked {
                controls.click(&mut t, "Book technician");
                t.step = 20;
                return;
            }
            controls.click(&mut t, "Service after visit");
        }
        20 if session.is_none() && notice.is_some_and(|n| n.title == "Booked after visit") => {
            assert_eq!(clock.speed, GameSpeed::Normal);
            assert!(c.is_charging && !c.can_book() && !tech.is_charger_queued(id));
            let request = registry.get(c.connectors.callout.unwrap()).unwrap();
            assert_eq!(request.status, RepairRequestStatus::WaitingForBay);
            let quote = request.service.unwrap();
            assert_eq!(quote.travel_cost(), 75.);
            assert_eq!(quote.total(), 150.);
            assert_eq!(c.total_repair_opex, 0.);
            capture(&mut commands, &mut t, "waiting");
            controls.click(&mut t, "Hide technician progress");
        }
        21 if !notice.is_some_and(|n| matches!(n.secondary, Choice::Hide(..))) => {
            assert!(c.connectors.callout.is_some() && !c.can_book());
            selected.0 = Some(id);
        }
        22 if selected.0 == Some(id) => {
            capture(&mut commands, &mut t, "inspector");
            controls.click(&mut t, "Garage · work on site");
        }
        23 if selected.0.is_none()
            && notice.is_some_and(|n| matches!(n.secondary, Choice::Hide(..))) =>
        {
            assert!(session.is_none());
            assert_eq!(
                notice.unwrap().secondary,
                Choice::Hide(id, c.connectors.callout.unwrap())
            );
            assert_eq!(c.total_repair_opex, 0.);
            assert_eq!(
                registry
                    .iter()
                    .filter(|r| r.charger_entity == id && r.service.is_some())
                    .count(),
                1
            );
            capture(&mut commands, &mut t, "reopened");
        }
        24 if tech.is_charger_queued(id) => {
            assert!(!c.is_charging && !c.can_book() && c.connectors.engaged.is_none());
            assert_eq!(c.session_count, 1);
            assert!(c.total_revenue >= 7.19 && c.total_energy_delivered_kwh >= 15.99);
            capture(&mut commands, &mut t, "onsite");
        }
        25 if notice.is_some_and(|n| n.title == "Technician finished") => {
            assert_eq!(c.total_repair_opex, 150.);
            assert!(notice.unwrap().detail.contains("$150.00 paid"));
            assert!(!c.reserved_for_service() && !c.rack.filter_due());
            assert_eq!(c.rack.filter.revision, 0);
            assert_eq!(c.connectors.revision, [0, 0]);
            capture(&mut commands, &mut t, "paid");
            t.exited = Some(t.frame);
        }
        4 if session.is_none() && notice.is_some() => {
            assert_eq!(clock.speed, GameSpeed::Normal);
            assert!(c.is_charging && !c.can_book());
            assert_eq!(c.connectors.after_visit.unwrap().task, ServiceTask::Filter);
            assert_eq!(notice.unwrap().secondary, Choice::Release(id));
            capture(&mut commands, &mut t, "held");
        }
        5 if !c.is_charging && notice.is_some_and(|n| n.title == "Driver leaving") => {
            assert!(!c.can_book(), "the plug or car still occupies the bay");
            if !t.checked_lot {
                capture(&mut commands, &mut t, "leaving");
                t.checked_lot = true;
            }
            return;
        }
        5 if notice.is_some_and(|n| n.title == "Ready for service") => {
            assert!(t.checked_lot);
            assert!(c.can_accept_driver() && !c.can_book());
            assert!(c.connectors.engaged.is_none());
            assert_eq!(c.session_count, 1);
            assert!((c.total_energy_delivered_kwh - 16.).abs() < 0.01);
            let price = sites
                .active_site()
                .unwrap()
                .service_strategy
                .pricing
                .flat
                .price_kwh;
            assert!((c.total_revenue - 16. * price).abs() < 0.01);
            capture(&mut commands, &mut t, "ready");
            controls.click(&mut t, "Locate bay 03");
        }
        6 if session.is_some() => {
            assert_eq!(session.unwrap().work().power.task, ServiceTask::Filter);
            capture(&mut commands, &mut t, "quote");
            controls.click(&mut t, "Power rack");
        }
        7 => {
            assert_eq!(session.unwrap().work().power.task, ServiceTask::Power);
            controls.click(&mut t, "Air filter");
        }
        8 => {
            let s = session.unwrap();
            assert_eq!(s.work().power.task, ServiceTask::Filter);
            assert_eq!(s.work().parts, 0.);
            keys.press(KeyCode::KeyG);
        }
        9 => {
            let s = session.unwrap();
            assert!(s.guided);
            let w = s.work();
            assert_eq!(s.unit(), id);
            assert_eq!(w.parts + w.labour() + w.fees, 0.);
            assert!(!w.power.inspected.contains(&true));
            if w.complete() {
                assert_eq!(w.status, Status::HandedBack);
                assert_eq!(w.test, Test::Loaded);
                assert!(w.pulse.is_some_and(|m| m.peak_kw > 0.));
                assert!(w.power.filter_cleaned && !w.power.filter_replaced);
                assert!(w.power.initial_airflow.unwrap() < w.power.rack.airflow());
                capture(&mut commands, &mut t, "receipt");
                controls.click(&mut t, "Return to station");
            } else {
                if w.power.filter_out && !w.power.filter_cleaned {
                    capture(&mut commands, &mut t, "tray");
                    controls.click(&mut t, "Knock left");
                } else if w.power.filter_out && w.power.rack.filter.dirtiest().is_some() {
                    assert!(w.power.rack.filter.zones[0] < 0.50);
                    controls.click(&mut t, "Sweep filter");
                } else {
                    keys.press(KeyCode::Enter);
                }
                return;
            }
        }
        10 if session.is_none() && notice.is_some() => {
            assert!(!clock.in_service() && !c.reserved_for_service());
            assert!(c.can_deliver_power() && !c.rack.filter_due());
            assert_eq!(c.total_repair_opex, 0.);
            assert_eq!(c.connectors.revision, [0, 0]);
            let n = notice.unwrap();
            assert!(
                n.bay == 3 && n.detail.contains("Airflow") && n.detail.contains("100%"),
                "{}",
                n.detail
            );
            capture(&mut commands, &mut t, "returned");
            controls.click(&mut t, "Dismiss service update");
        }
        11 if notice.is_none() => {
            // Deferral quiets the cable reminder while leaving the job
            // available from the regular Garage shortcut.
            keys.press(KeyCode::KeyJ);
        }
        12 if session.is_some() => {
            assert!(session.unwrap().work().quote.fault.is_some());
            assert_eq!(
                session.unwrap().occupancy,
                BayStatus::Free,
                "routed a new arrival to the damaged cable"
            );
            capture(&mut commands, &mut t, "next");
            controls.click(&mut t, "Back to station");
        }
        13 if session.is_none() => {
            assert!(!clock.in_service() && !clock.is_paused());
            t.exited = Some(t.frame);
        }
        _ => return,
    }
    t.step += 1;
}
