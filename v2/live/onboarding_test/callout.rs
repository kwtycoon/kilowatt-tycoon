//! Buy two visits from the live shift. The technician handles the entire
//! job. The operator must never be assigned or needed at either cabinet.
use super::*;
use garage::flow::{Choice, ServiceFlow};
use kilowatt_tycoon::{
    components::{SeveredCable, Technician},
    systems::garage::{BayStatus, ServiceTask},
};

#[derive(Default)]
pub(super) struct Check {
    walked: bool,
    invoice: Option<f32>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn play(
    mut commands: Commands,
    mut t: ResMut<Visit>,
    mut check: Local<Check>,
    controls: Controls,
    garage: Res<garage::Garage>,
    flow: Res<ServiceFlow>,
    tech: Res<TechnicianState>,
    hero: Res<HeroAssignment>,
    registry: Res<RepairRequestRegistry>,
    game: Res<GameState>,
    clock: Res<GameClock>,
    units: Query<(Entity, &Charger, Has<SeveredCable>)>,
    people: Query<&Technician>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if t.frame < 64 || t.exited.is_some() {
        return;
    }
    keys.release(KeyCode::KeyJ);
    let (id, c, cut) = units
        .iter()
        .find(|(_, c, _)| c.grid_position == Some((10, 9)))
        .unwrap();
    let (peer, filter, _) = units
        .iter()
        .find(|(_, c, _)| c.grid_position == Some((8, 9)))
        .unwrap();
    let session = garage.active.as_ref();
    let notice = flow.notice.as_ref();
    assert!(tech.manual.is_none());
    if !check.walked && tech.status() == TechStatus::WalkingOnSite && !people.is_empty() {
        check.walked = true;
        capture(&mut commands, &mut t, "walking");
    }
    assert!(
        hero.target().is_none(),
        "the host is free during a booked repair"
    );
    if t.frame.is_multiple_of(60) {
        eprintln!(
            "Service call {} · frame {} · {:?} · {:?} · {:?}",
            t.step,
            t.frame,
            tech.status(),
            hero.activity,
            notice.map(|n| (&n.title, &n.detail))
        );
    }
    if !t.frame.is_multiple_of(4) {
        return;
    }
    let dispatches = game.daily_history.current_day.dispatches;
    match t.step {
        0 if session.is_some() => {
            let s = session.unwrap();
            assert!(s.briefing && s.work().quote.fault.is_some() && cut);
            assert_eq!(s.primary(), Some(garage::ButtonAction::Hero));
            assert_eq!(dispatches, 0);
            capture(&mut commands, &mut t, "quote");
            controls.click(&mut t, "Call technician");
        }
        1 if session.is_none()
            && notice.is_some_and(|n| {
                matches!(n.secondary, Choice::Hide(..)) && n.primary.is_none()
            }) =>
        {
            assert_eq!(clock.speed, GameSpeed::Normal);
            assert_eq!(hero.target(), None);
            let r = registry.get(c.connectors.callout.unwrap()).unwrap();
            let quote = r.service.unwrap();
            assert_eq!(quote.parts, 350.);
            assert_eq!(quote.total(), 475.);
            assert_eq!(dispatches, 1);
            assert_eq!(c.total_repair_opex, 0.);
            assert!(r.status.is_open() && c.reserved_for_service() && !c.connectors.service);
            capture(&mut commands, &mut t, "booked");
        }
        2 if c.current_fault.is_none()
            && notice.is_some_and(|n| n.title == "Technician finished") =>
        {
            assert!(check.walked);
            let receipt = registry
                .iter()
                .find(|r| r.charger_entity == id && r.service.is_some())
                .unwrap();
            let paid = receipt.service.unwrap().paid.unwrap();
            assert_eq!(paid, 475.);
            assert_eq!(paid, c.total_repair_opex);
            assert!(notice.unwrap().detail.contains(&format!("${paid:.2}")));
            assert_eq!(dispatches, 1);
            assert!(!cut && !c.reserved_for_service() && !c.rack.modules[1].tripped);
            assert_eq!(c.connectors.revision, [1, 0]);
            assert_eq!(c.rack.modules[1].revision, 0);
            assert!(c.conversion().capacity_kw > 30.);
            check.invoice = Some(paid);
            capture(&mut commands, &mut t, "paid");
        }
        // A new arrival can replace the receipt's next-job shortcut with
        // Watch. Follow the visible controls until bay 03 actually opens.
        3 if session.is_none() => {
            let Some(n) = notice else { return };
            match (n.primary, n.secondary) {
                (Some(Choice::Next(unit, 3, ServiceTask::Filter)), _) if unit == peer => {
                    controls.click(&mut t, "Review next service job");
                }
                (Some(Choice::Open(unit)), _) if unit == peer => {
                    controls.click(&mut t, "Open service job");
                }
                (_, Choice::Dismiss(_)) => controls.click(&mut t, "Dismiss service update"),
                (_, Choice::Later(unit)) if unit != peer => controls.click(&mut t, "Service later"),
                _ => {}
            }
            return;
        }
        3 if session.is_some() => {
            let s = session.unwrap();
            assert_eq!(s.unit(), peer);
            assert_eq!(s.work().power.task, ServiceTask::Filter);
            capture(&mut commands, &mut t, "filter");
            let button = if s.occupancy == BayStatus::Free {
                if tech.is_available() {
                    "Call technician"
                } else {
                    "Queue technician"
                }
            } else {
                "Book technician"
            };
            controls.click(&mut t, button);
        }
        4 if filter.connectors.callout.is_some() && session.is_none() => {
            let r = registry.get(filter.connectors.callout.unwrap()).unwrap();
            let quote = r.service.unwrap();
            assert_eq!(r.fault_type, None);
            assert_eq!(quote.task, ServiceTask::Filter);
            assert_eq!(quote.travel, 0.);
            assert_eq!(quote.parts, 0.);
            assert_eq!(quote.work_seconds, 600.);
            assert_eq!(quote.total(), 75.);
            assert_eq!(dispatches, 2);
            assert!(filter.rack.filter_due() && !filter.can_book());
            capture(&mut commands, &mut t, "filter-booked");
        }
        5 if !filter.rack.filter_due()
            && notice.is_some_and(|n| n.bay == 3 && n.title == "Technician finished") =>
        {
            assert_eq!(filter.total_repair_opex, 75.);
            assert!(notice.unwrap().detail.contains("$75.00 paid"));
            assert!(registry.iter().any(|r| {
                r.charger_entity == peer
                    && r.service
                        .is_some_and(|s| s.task == ServiceTask::Filter && s.paid == Some(75.))
            }));
            assert!(filter.session_count >= 1 && filter.total_energy_delivered_kwh >= 15.99);
            assert!(filter.total_revenue >= 7.19);
            assert_eq!(filter.rack.filter.revision, 0);
            assert_eq!(filter.connectors.revision, [0, 0]);
            assert!(!filter.reserved_for_service());
            assert_eq!(dispatches, 2);
            assert_eq!(check.invoice, Some(c.total_repair_opex));
            capture(&mut commands, &mut t, "filter-paid");
            t.exited = Some(t.frame);
        }
        _ => return,
    }
    t.step += 1;
}
