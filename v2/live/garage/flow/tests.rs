use super::*;
use bevy::ecs::system::SystemState;
use kilowatt_tycoon::{
    components::{BelongsToSite, Driver},
    events::{ChargerFaultResolvedEvent, RepairCompleteEvent},
    resources::{
        GameClock, GameState, HeroAssignment, MultiSiteManager, RepairRequestRegistry,
        SiteArchetype, SiteState, TechnicianState,
    },
};

fn station(check: impl FnOnce(&mut Desk, &mut ServiceFlow, &mut ViewMode, Entity, Entity)) {
    let mut world = World::new();
    let site = SiteId(1);
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(
        site,
        SiteState::new(
            site,
            SiteArchetype::ParkingLot,
            "First Street".into(),
            500.,
            1.,
            1,
            (8, 8),
        ),
    );
    sites.switch_to_site(site).unwrap();
    world.insert_resource(sites);
    world.init_resource::<GameState>();
    world.init_resource::<GameClock>();
    world.init_resource::<HeroAssignment>();
    world.init_resource::<TechnicianState>();
    world.init_resource::<RepairRequestRegistry>();
    world.init_resource::<Messages<ChargerFaultResolvedEvent>>();
    world.init_resource::<Messages<RepairCompleteEvent>>();
    // An unassigned visitor does not occupy either bay.
    world.spawn((Driver::default(), BelongsToSite::new(site)));
    let [a, b] = [1, 2].map(|bay| {
        world
            .spawn((
                Charger {
                    id: format!("chg_{bay:02}"),
                    grid_position: Some((2 * bay, 3)),
                    ..default()
                },
                BelongsToSite::new(site),
            ))
            .id()
    });
    let mut state = SystemState::<Desk>::new(&mut world);
    let mut desk = state.get_mut(&mut world).unwrap();
    desk.clock.set_speed(GameSpeed::Normal);
    let mut flow = ServiceFlow::default();
    let mut mode = ViewMode::default();
    flow.update(&mut desk, &mut mode, true, 0., None);
    assert!(flow.notice.is_none());
    check(&mut desk, &mut flow, &mut mode, a, b);
}

#[test]
fn a_clogged_inlet_offers_free_cleaning_without_displacing_an_outage() {
    station(|desk, flow, mode, a, b| {
        desk.units.get_mut(b).unwrap().1.rack.filter.zones = [0.87; 3];
        flow.update(desk, mode, true, 0., None);
        let notice = flow.notice.as_ref().unwrap();
        assert_eq!(notice.primary, Some(Choice::Open(b)));
        assert!(notice.detail.contains("free") && !notice.urgent);
        assert_eq!(flow.next_job(desk), Some(b));
        flow.update(desk, mode, true, 0., Some(Choice::Later(b)));
        assert!(flow.notice.is_none());
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.rack.modules[0].tripped = true;
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, Some(Choice::Open(a)));
        desk.units.get_mut(a).unwrap().1.rack.modules[0].tripped = false;
        flow.update(desk, mode, true, 0., None);
        assert!(flow.notice.is_none());
        desk.units.get_mut(b).unwrap().1.rack.filter.zones = [0.15; 3];
        flow.update(desk, mode, true, 0., None);
        assert!(flow.notice.is_none());
        assert!(flow.quiet.is_empty());
    });
}

#[test]
fn later_keeps_the_next_job_and_its_head_in_sync_with_the_keyboard() {
    station(|desk, flow, mode, a, b| {
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.current_fault = Some(FaultType::CableDamage);
        c.fault_is_detected = false;
        c.connectors.damaged_head = Some(0);
        let (_, mut c, _) = desk.units.get_mut(b).unwrap();
        c.connectors.heads[1].latch = LeadWear::URGENT;
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.next_job(desk), Some(b), "undiscovered fault");
        desk.units.get_mut(a).unwrap().1.fault_discovered = true;
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, Some(Choice::Open(a)));
        flow.update(desk, mode, true, 0., Some(Choice::Later(a)));
        assert_eq!(flow.next_job(desk), Some(b));
        assert_eq!(
            flow.update(desk, mode, true, 0., Some(Choice::Open(a))),
            None
        );
        assert_eq!(
            flow.update(desk, mode, true, 0., Some(Choice::Open(b))),
            Some(Request::Job(b, 1))
        );
        desk.units.get_mut(a).unwrap().1.current_fault = None;
        flow.update(desk, mode, true, 0., None);
        desk.units.get_mut(a).unwrap().1.current_fault = Some(FaultType::CableTheft);
        flow.update(desk, mode, true, 0., None);
        assert_eq!(
            flow.next_job(desk),
            Some(a),
            "a new fault deserves a fresh alert"
        );
    });
}

#[test]
fn releasing_or_leaving_the_lot_clears_holds_without_a_dispatch() {
    station(|desk, flow, mode, a, _| {
        let before = desk.game.cash;
        desk.units.get_mut(a).unwrap().1.connectors.after_visit = Some(ServiceHold {
            head: 1,
            task: ServiceTask::Cable,
        });
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().secondary, Choice::Release(a));
        flow.update(desk, mode, true, 0., Some(Choice::Release(a)));
        assert!(desk.units.get(a).unwrap().1.can_book());
        assert!(flow.notice.is_none());
        desk.units.get_mut(a).unwrap().1.connectors.after_visit = Some(ServiceHold {
            head: 1,
            task: ServiceTask::Cable,
        });
        mode.flat = true;
        flow.update(desk, mode, true, 0., None);
        assert!(desk.units.get(a).unwrap().1.can_book());
        mode.flat = false;
        desk.units.get_mut(a).unwrap().1.connectors.after_visit = Some(ServiceHold {
            head: 0,
            task: ServiceTask::Filter,
        });
        desk.sites.viewed_site_id = None;
        flow.update(desk, mode, true, 0., None);
        assert!(desk.units.get(a).unwrap().1.can_book());
        assert!(flow.notice.is_none());
        assert_eq!(desk.game.cash, before);
    });
}

#[test]
fn enabling_a_repaired_bay_requires_a_current_explicit_request() {
    station(|desk, flow, mode, id, _| {
        desk.units.get_mut(id).unwrap().1.is_disabled = true;
        flow.handback(id, desk, None);
        flow.update(desk, mode, false, 8., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, None);
        flow.update(desk, mode, true, 8., None);
        let click = Some(Choice::Enable(id));
        assert_eq!(flow.notice.as_ref().unwrap().primary, click);
        assert_eq!(
            flow.update(desk, mode, true, 0., click),
            Some(Request::Enable(id))
        );
        let (_, mut c, _) = desk.units.get_mut(id).unwrap();
        assert!(
            c.is_disabled,
            "only the normal remote action can change the unit"
        );
        c.start_cooldown(RemoteAction::Enable);
        flow.update(desk, mode, true, 1., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, None);
        desk.units.get_mut(id).unwrap().1.update_cooldowns(10.);
        flow.update(desk, mode, true, 1., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, click);
        desk.units.get_mut(id).unwrap().1.current_fault = Some(FaultType::CableDamage);
        assert_eq!(flow.update(desk, mode, true, 0., click), None);
        assert!(desk.units.get(id).unwrap().1.is_disabled);
    });
}

#[test]
fn an_immediate_booking_keeps_the_filter_result_until_the_first_sale() {
    station(|desk, flow, mode, id, _| {
        let mut filter = RackJob::default();
        filter.initial_airflow = Some(0.52);
        filter.filter_cleaned = true;
        flow.handback(id, desk, Some(filter));
        // Book before the very first frame back on the lot.
        desk.drivers.single_mut().unwrap().assigned_charger = Some(id);
        flow.update(desk, mode, true, 0.1, None);
        let arrival = flow.notice.as_ref().unwrap();
        assert_eq!(arrival.title, "Next driver");
        let Some(Choice::Watch(unit, driver)) = arrival.primary else {
            panic!("missing first driver");
        };
        assert_eq!(unit, id);
        assert_eq!(arrival.detail, "Airflow 52% → 100%");
        assert_eq!(arrival.secondary, Choice::Dismiss(id));
        desk.drivers.get_mut(driver).unwrap().state = DriverState::Charging;
        let (_, mut c, _) = desk.units.get_mut(id).unwrap();
        c.is_charging = true;
        c.current_power_kw = 41.;
        flow.update(desk, mode, true, 0.1, None);
        let charging = flow.notice.as_ref().unwrap();
        assert_eq!(charging.title, "Back in use");
        assert_eq!(charging.primary, Some(Choice::Watch(id, driver)));
        assert!(charging.detail.contains("Airflow 52% → 100%"));
        assert!(charging.detail.contains("41 kW"));
        let (_, mut c, _) = desk.units.get_mut(id).unwrap();
        c.session_count += 1;
        c.total_energy_delivered_kwh += 6.;
        c.total_revenue += 2.70;
        flow.update(desk, mode, true, 0.1, None);
        let receipt = flow.notice.as_ref().unwrap();
        assert_eq!(receipt.title, "First visit complete");
        assert!(receipt.detail.contains("6.0 kWh") && receipt.detail.contains("$2.70"));
        assert!(receipt.primary.is_none());
    });
}

#[test]
fn handback_shows_only_the_first_new_payment_and_never_invents_a_visit() {
    station(|desk, flow, mode, a, _| {
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.session_count = 17;
        c.total_revenue = 50.;
        c.total_energy_delivered_kwh = 120.;
        flow.handback(a, desk, None);
        flow.update(desk, mode, false, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().title, "Ready for opening");
        flow.update(desk, mode, true, 10., None);
        assert!(flow.notice.is_none());
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.session_count += 1;
        c.total_revenue += 1.44;
        c.total_energy_delivered_kwh += 3.;
        flow.update(desk, mode, true, 0., None);
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.session_count += 1;
        c.total_revenue += 9.;
        c.total_energy_delivered_kwh += 30.;
        desk.clock.pause();
        flow.update(desk, mode, true, 20., None);
        let receipt = flow.notice.as_ref().unwrap();
        assert!(receipt.detail.contains("3.0 kWh") && receipt.detail.contains("$1.44"));
        desk.clock.resume();
        flow.update(desk, mode, true, 7., None);
        assert!(flow.notice.is_none());
        flow.handback(a, desk, None);
        desk.units.get_mut(a).unwrap().1.total_energy_delivered_kwh += 1.;
        flow.update(desk, mode, true, 0., None);
        assert!(flow.notice.is_none(), "interrupted customer");
    });
}

#[test]
fn handback_links_to_the_next_quote_without_moving_the_marker_or_reserving_it() {
    station(|desk, flow, mode, a, b| {
        let cash = desk.game.cash;
        desk.units.get_mut(b).unwrap().1.rack.filter.zones = [0.8; 3];
        flow.handback(a, desk, None);
        flow.update(desk, mode, true, 0., None);
        let receipt = flow.notice.as_ref().unwrap();
        assert_eq!(receipt.bay, 1);
        assert_eq!(receipt.marker(), a);
        assert_eq!(receipt.secondary, Choice::Dismiss(a));
        let review = Some(Choice::Next(b, 2, ServiceTask::Filter));
        assert_eq!(receipt.primary, review);
        assert_eq!(flow.next_job(desk), Some(b));
        assert_eq!(
            flow.update(desk, mode, true, 0., review),
            Some(Request::Job(b, 0))
        );
        assert_eq!(desk.game.cash, cash);
        assert!(desk.units.get(b).unwrap().1.can_book());
        // The handback goes away after six visible seconds and the
        // deferred work gets its own marker and Later button.
        flow.update(desk, mode, true, 7., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, Some(Choice::Open(b)));
        flow.update(desk, mode, true, 0., Some(Choice::Later(b)));
        flow.handback(a, desk, None);
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, None);
    });
}

#[test]
fn an_old_filter_shortcut_cannot_dispatch_a_new_cable_fault() {
    station(|desk, flow, mode, a, b| {
        desk.units.get_mut(b).unwrap().1.rack.filter.zones = [0.8; 3];
        flow.handback(a, desk, None);
        flow.update(desk, mode, true, 0., None);
        let review = flow.notice.as_ref().unwrap().primary;
        let (_, mut c, _) = desk.units.get_mut(b).unwrap();
        c.current_fault = Some(FaultType::CableDamage);
        c.fault_is_detected = true;
        assert_eq!(flow.update(desk, mode, true, 0., review), None);
        flow.update(desk, mode, true, 0., None);
        assert!(flow.notice.as_ref().unwrap().urgent);
    });
}

#[test]
fn viewing_a_delegated_job_never_orders_the_hero_or_books_a_second_time() {
    station(|desk, flow, mode, a, b| {
        let profile = PlayerProfile::default();
        let before = desk.game.cash;
        desk.clock.set_speed(GameSpeed::Service);
        let mut order = desk.start(a, 0, false).unwrap();
        order.work.arrive(Location::Bay);
        let offer = desk.estimate(&order, &profile).unwrap();
        let first = desk.hire(&mut order, &profile, offer).unwrap();
        let mut other = desk.start(b, 0, false).unwrap();
        other.work.arrive(Location::Bay);
        let offer = desk.estimate(&other, &profile).unwrap();
        let second = desk.hire(&mut other, &profile, offer).unwrap();
        desk.clock.set_speed(GameSpeed::Normal);
        flow.update(desk, mode, true, 0., None);
        assert_eq!(
            flow.notice.as_ref().unwrap().secondary,
            Choice::Hide(a, first)
        );
        flow.update(desk, mode, true, 0., Some(Choice::Hide(a, first)));
        assert_eq!(flow.notice.as_ref().unwrap().primary, None);
        assert_eq!(
            flow.notice.as_ref().unwrap().secondary,
            Choice::Hide(b, second)
        );
        // A late click cannot hide the other technician's job.
        flow.update(desk, mode, true, 0., Some(Choice::Hide(a, first)));
        assert_eq!(
            flow.notice.as_ref().unwrap().secondary,
            Choice::Hide(b, second)
        );
        flow.handback(b, desk, None);
        flow.show_visit(a, first);
        assert!(flow.following.is_none());
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, None);
        assert_eq!(
            flow.notice.as_ref().unwrap().secondary,
            Choice::Hide(a, first)
        );
        assert!(desk.hero.target().is_none());
        assert_eq!(desk.game.cash, before);
        assert_eq!(desk.game.daily_history.current_day.dispatches, 2);
        assert_eq!(desk.tech.dispatch_queue.len(), 2);
    });
}

#[test]
fn a_second_outage_keeps_the_paid_receipt_visible_and_the_new_bay_actionable() {
    station(|desk, flow, mode, a, b| {
        desk.clock.set_speed(GameSpeed::Service);
        let mut order = desk.start(a, 0, false).unwrap();
        order.work.arrive(Location::Bay);
        let mut invoice = desk.estimate(&order, &PlayerProfile::default()).unwrap();
        invoice.paid = Some(475.);
        desk.units.get_mut(a).unwrap().1.connectors.service = false;
        desk.clock.set_speed(GameSpeed::Normal);
        flow.handback(a, desk, None);
        flow.following.as_mut().unwrap().invoice = Some(invoice);
        let (_, mut c, _) = desk.units.get_mut(b).unwrap();
        c.current_fault = Some(FaultType::CableDamage);
        c.fault_is_detected = true;
        let cash = desk.game.cash;
        flow.update(desk, mode, true, 0., None);
        let card = flow.notice.as_ref().unwrap();
        assert!(card.urgent);
        assert_eq!(card.bay, 2);
        assert_eq!(card.marker(), b);
        assert_eq!(card.primary, Some(Choice::Open(b)));
        assert_eq!(flow.next_job(desk), Some(b));
        assert_eq!(card.secondary, Choice::Dismiss(a));
        assert!(card.detail.contains("Bay 01") && card.detail.contains("$475.00"));
        flow.update(desk, mode, true, 0., Some(Choice::Dismiss(a)));
        let card = flow.notice.as_ref().unwrap();
        assert_eq!(card.primary, Some(Choice::Open(b)));
        assert_eq!(card.secondary, Choice::Later(b));
        assert!(!card.detail.contains("$475.00"));
        // A subsequent incident on the same bay must not imply that the
        // completed repair was free or the cabinet is still available.
        flow.handback(a, desk, None);
        flow.following.as_mut().unwrap().invoice = Some(invoice);
        desk.units.get_mut(b).unwrap().1.current_fault = None;
        let (_, mut c, _) = desk.units.get_mut(a).unwrap();
        c.current_fault = Some(FaultType::CableDamage);
        c.fault_is_detected = true;
        flow.update(desk, mode, true, 0., None);
        let card = flow.notice.as_ref().unwrap();
        assert_eq!(card.primary, Some(Choice::Open(a)));
        assert_eq!(card.secondary, Choice::Dismiss(a));
        assert!(card.detail.contains("$475.00") && card.urgent);
        flow.update(desk, mode, true, 7., None);
        let card = flow.notice.as_ref().unwrap();
        assert!(card.urgent);
        assert_eq!(card.secondary, Choice::Later(a));
        assert_eq!(cash, desk.game.cash);
    });
}

#[test]
fn a_cancelled_booking_reports_no_charge_and_yields_to_an_urgent_fault() {
    station(|desk, flow, mode, a, b| {
        let before = desk.game.cash;
        flow.handback(b, desk, None);
        flow.cancelled = Some((a, 6.));
        desk.units.get_mut(a).unwrap().1.current_fault = Some(FaultType::CableDamage);
        flow.update(desk, mode, true, 0., None);
        assert_eq!(flow.notice.as_ref().unwrap().primary, Some(Choice::Open(a)));
        desk.units.get_mut(a).unwrap().1.current_fault = None;
        flow.update(desk, mode, true, 10., None);
        let changed = flow.notice.as_ref().unwrap();
        assert_eq!(changed.title, "Visit cancelled");
        assert!(changed.detail.contains("No charge"));
        assert_eq!(changed.secondary, Choice::Dismiss(a));
        flow.update(desk, mode, true, 0., Some(Choice::Dismiss(a)));
        assert_eq!(flow.notice.as_ref().unwrap().secondary, Choice::Dismiss(b));
        assert_eq!(desk.game.cash, before);
        assert_eq!(desk.game.daily_history.current_day.dispatches, 0);
    });
}
