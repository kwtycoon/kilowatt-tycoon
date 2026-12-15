//! Drive the same accepted gestures as the on-site UI. A risk draw on a
//! verified route, an invalid click or a replay is a test failure.
use super::*;
use crate::{
    components::{BelongsToSite, ChargerType, ConnectorOperation, PlugPhase, SeveredCable},
    events::{ChargerFaultResolvedEvent, RepairCompleteEvent},
    resources::{
        GameClock, GameSpeed, HeroAssignment, MultiSiteManager, RepairRequestRegistry,
        RepairRequestStatus, SiteArchetype, SiteId, TechnicianState,
    },
};
use Action::*;
use Location::{Bay, Panel};
use bevy::{
    ecs::system::SystemState,
    prelude::{Commands, Entity, Messages, World, default},
};

const SITE: SiteId = SiteId(1);
const SECURE: &[Action] = &[Suspend, Barriers, Go(Panel), Directory];
const VERIFY: &[Action] = &[Switch, Lock, Tag, Check, Go(Bay)];
const ACCESS: &[Action] = &[Door, Shield, Retainer, Guide, Remove];
const CLOSE: &[Action] = &[Guide, Retainer, Shield, Door];
const RESTORE: &[Action] = &[Go(Panel), Tag, Lock, Switch, Go(Bay), Startup];

fn site() -> SiteState {
    SiteState::new(
        SITE,
        SiteArchetype::ParkingLot,
        "First Street".into(),
        500.,
        1.,
        1,
        (8, 8),
    )
}

fn stolen() -> Charger {
    let mut unit = Charger {
        id: "chg_04".into(),
        grid_position: Some((4, 3)),
        ..default()
    };
    // B was used last, but A was cut. Neither the last head nor the
    // inspection default (the lead with greater wear) identifies this fault.
    unit.mate_connector(1, 10.);
    crate::systems::release_connector(&mut unit, 0.);
    unit.connectors.heads[1].latch = 0.43;
    unit.connectors.revision = [4, 7];
    crate::systems::charger::inject_fault(&mut unit, FaultType::CableTheft, 0.);
    unit
}

fn ticket() -> Work {
    let c = stolen();
    Work::new(&c, Quote::new(&c, &site(), 1, false), false, true)
}

fn no_risk() -> f32 {
    panic!("Unexpected exposure draw")
}

fn finish_motion(w: &mut Work) {
    w.tick(w.remaining);
    if let Some(target) = w.walking {
        w.arrive(target);
    }
}

#[track_caller]
fn play(w: &mut Work, actions: &[Action], roll: fn() -> f32) {
    for &action in actions {
        if let Err(reason) = w.act(action, 10_000., roll) {
            panic!("{action:?} failed in {w:?}: {reason}");
        }
        finish_motion(w);
    }
}

#[track_caller]
fn blocked(w: &mut Work, action: Action) {
    let before = (w.ticket_step, w.parts, w.exposures, w.adjustments, w.slots);
    assert!(w.act(action, 10_000., no_risk).is_err(), "{action:?}");
    assert_eq!(
        (w.ticket_step, w.parts, w.exposures, w.adjustments, w.slots),
        before
    );
}

#[test]
fn incomplete_seating_and_tool_slips_are_physical_contacts_only_when_accepted() {
    let mut w = ticket();
    w.arrive(Bay);
    blocked(&mut w, Seat);
    blocked(&mut w, Slip);
    play(&mut w, &[Door], no_risk);
    play(&mut w, &[ContinueLive, Shield], || 0.99);
    blocked(&mut w, Slip);
    play(&mut w, &[Retainer, Guide, Remove], || 0.99);
    blocked(&mut w, Slip);
    assert!(w.act(FitProud, 0., no_risk).is_err());
    assert!(w.act(FitProud, f32::NAN, no_risk).is_err());
    assert_eq!((w.parts, w.adjustments), (0., 0));
    assert_eq!(FitProud.duration(), Fit.duration());
    for action in [FitProud, Slip, Seat] {
        let before = w.exposures;
        let mut incident = w.clone();
        play(&mut incident, &[action], || 0.);
        assert_eq!(incident.status, Status::Incident(Incident::Fatal));
        assert_eq!(incident.exposures, before + 1);
        assert_eq!(incident.remaining, 0.);
        blocked(&mut incident, action);

        w.act(action, 10_000., || 0.99).unwrap();
        assert_eq!(w.remaining, action.duration());
        blocked(&mut w, action);
        finish_motion(&mut w);
        assert_eq!(w.exposures, before + 1);
        assert_eq!(w.status, Status::Working);
        assert!(w.slots[0].loose && w.slots[0].free);
        assert_eq!(w.slots[0].proud, action != Seat);
        assert_eq!(w.parts, w.quote.net);
    }
    assert_eq!(w.adjustments, 2);
    blocked(&mut w, Seat);
}

#[test]
fn cable_feedback_identifies_the_unfinished_head_even_after_switching_sides() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, ACCESS, no_risk);
    let empty = w.act(Shield, 10_000., no_risk).unwrap_err();
    assert!(empty.contains("Slot A"));
    play(
        &mut w,
        &[Fit, Guide, Retainer, Select(1), Retainer],
        no_risk,
    );
    assert!(w.facts.contains("still clipped"));
    play(&mut w, &[Select(0)], no_risk);
    let loose = w.act(Shield, 10_000., no_risk).unwrap_err();
    assert!(loose.contains("retainer") && loose.contains("cable B"));
    // A loose guide can escape a visual check but fails under load.
    play(
        &mut w,
        &[Select(1), Retainer, Guide, Select(0), Shield, Door],
        no_risk,
    );
    play(&mut w, RESTORE, no_risk);
    assert_eq!(w.test, Test::Startup);
    play(&mut w, &[LoadTest], no_risk);
    assert!(matches!(w.test, Test::Failed(reason) if reason.contains("cable B")));
    assert_eq!(w.parts, w.quote.net);
}

#[test]
fn startup_identifies_the_unseated_spare_even_when_the_ticket_lead_is_selected() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, ACCESS, no_risk);
    play(
        &mut w,
        &[
            Fit,
            Guide,
            Retainer,
            Select(1),
            Retainer,
            Guide,
            Remove,
            FitProud,
        ],
        no_risk,
    );
    play(&mut w, &[Guide, Retainer, Select(0), Shield, Door], no_risk);
    play(&mut w, RESTORE, no_risk);
    assert!(matches!(w.test, Test::Failed(reason) if reason.contains("Lead B")));
    blocked(&mut w, LoadTest);
    play(&mut w, &[Go(Panel)], no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, &[Select(1)], no_risk);
    play(&mut w, ACCESS, no_risk);
    assert!(!w.slots[1].proud && w.slots[1].purchased);
    let spent = w.parts;
    play(&mut w, &[Refit, Remove, FitProud, Remove, Fit], no_risk);
    assert_eq!(w.parts, spent);
    assert!(!w.slots[1].proud);
    play(&mut w, CLOSE, no_risk);
    play(&mut w, RESTORE, no_risk);
    assert_eq!(w.test, Test::Startup);
}

#[test]
fn the_panel_door_is_independent_of_the_switch_lock_tag_and_test() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    blocked(&mut w, Check);
    play(
        &mut w,
        &[SelectCircuit(Circuit::Bay), Switch, Lock],
        no_risk,
    );
    blocked(&mut w, Check);
    play(&mut w, &[Tag, Directory], no_risk);
    assert!(!w.directory && w.lock && w.tag && !w.verified);
    for action in [Check, Tag, Lock, Switch] {
        blocked(&mut w, action);
    }
    play(&mut w, &[Directory, Check, Directory, Go(Bay)], no_risk);
    assert!(w.verified && !w.directory && w.off && !w.powered());
    play(
        &mut w,
        &[Go(Panel), Directory, Tag, Lock, Switch, Directory],
        no_risk,
    );
    assert!(!w.verified && !w.directory && !w.off && w.powered());
}

#[test]
fn verified_replacement_requires_travel_access_and_a_passing_test() {
    let mut w = ticket();
    assert_eq!(w.head, 0);
    w.arrive(Panel);
    blocked(&mut w, Suspend);
    w.arrive(Bay);
    w.act(Suspend, 0., no_risk).unwrap();
    blocked(&mut w, Barriers);
    finish_motion(&mut w);
    assert!(w.blocked() && w.powered());
    blocked(&mut w, Switch);
    play(&mut w, &[Barriers, Go(Panel)], no_risk);
    blocked(&mut w, Switch);
    play(
        &mut w,
        &[Directory, SelectCircuit(Circuit::Bay), Switch, Lock],
        no_risk,
    );
    blocked(&mut w, Switch);
    blocked(&mut w, Check);
    play(&mut w, &[Tag, Check, Go(Bay), Door, Shield], no_risk);
    assert!(w.verified && !w.powered() && !w.neighbour_off());
    blocked(&mut w, Go(Panel));
    blocked(&mut w, Remove);
    play(&mut w, &[Retainer], no_risk);
    blocked(&mut w, Remove);
    play(&mut w, &[Guide, Remove], no_risk);
    assert_eq!(w.slots[0].assembly, Assembly::Empty);
    blocked(&mut w, Shield);
    assert!(w.act(Fit, 0., no_risk).is_err());
    assert!(w.act(Fit, f32::NAN, no_risk).is_err());
    assert_eq!(w.parts, 0.);
    play(&mut w, &[Fit], no_risk);
    blocked(&mut w, Fit);
    blocked(&mut w, Door);
    play(&mut w, CLOSE, no_risk);
    blocked(&mut w, Startup);
    play(&mut w, RESTORE, no_risk);
    assert!(w.powered() && !w.verified);
    assert_eq!(w.test, Test::Startup);
    blocked(&mut w, HandBack);
    play(&mut w, &[LoadTest, Barriers, HandBack], no_risk);
    assert_eq!((w.test, w.status), (Test::Loaded, Status::HandedBack));
    assert_eq!(w.parts, w.quote.net);
    assert!(!w.skipped_zone && !w.skipped_check());
    assert_eq!(w.exposures, 0);
    let elapsed = w.elapsed;
    w.tick(500.);
    assert_eq!(w.elapsed, elapsed);
    blocked(&mut w, HandBack);
}

#[test]
fn wrong_branch_cannot_pass_verification_and_the_common_feed_affects_both() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, &[SelectCircuit(Circuit::Neighbour)], no_risk);
    play(&mut w, VERIFY, no_risk);
    assert!(w.powered() && w.neighbour_off() && !w.verified);
    play(&mut w, &[Door], no_risk);
    assert_eq!(w.status, Status::Warning);
    assert!(!w.door);
    blocked(&mut w, Door);
    play(&mut w, &[Back, Go(Panel)], no_risk);
    blocked(&mut w, SelectCircuit(Circuit::Bay));
    play(
        &mut w,
        &[Tag, Lock, Switch, SelectCircuit(Circuit::Both)],
        no_risk,
    );
    play(&mut w, VERIFY, no_risk);
    assert!(!w.powered() && w.neighbour_off() && w.verified);
}

#[test]
fn live_warning_requires_a_separate_decision_and_survival_can_reach_handback() {
    let mut w = ticket();
    w.arrive(Bay);
    blocked(&mut w, ContinueLive);
    play(&mut w, &[Door], no_risk);
    assert_eq!(w.status, Status::Warning);
    assert_eq!(w.exposures, 0);
    let mut withdrawn = w.clone();
    play(&mut withdrawn, &[Cancel], no_risk);
    assert_eq!(withdrawn.status, Status::Cancelled);
    assert!(!withdrawn.blocked() && !withdrawn.door);
    blocked(&mut w, Shield);
    play(
        &mut w,
        &[ContinueLive, Shield, Retainer, Guide, Remove, Fit],
        || 0.99,
    );
    play(&mut w, CLOSE, || 0.99);
    play(&mut w, &[Startup, LoadTest, HandBack], no_risk);
    assert_eq!(w.status, Status::HandedBack);
    assert_eq!(w.exposures, 9);
    assert!(w.skipped_check() && w.skipped_zone && w.powered());
}

#[test]
fn a_trip_requires_recovery_and_fatal_exposure_cannot_be_replayed() {
    for (roll, incident) in [
        (0.08, Incident::Trip),
        (0.05, Incident::Damage),
        (0.03, Incident::Injury),
        (0., Incident::Fatal),
    ] {
        let mut w = ticket();
        w.arrive(Bay);
        play(&mut w, &[Suspend, Barriers, Door], no_risk);
        w.act(ContinueLive, 0., || roll).unwrap();
        assert_eq!(w.remaining, 0., "incidents must interrupt the gesture");
        w.tick(60.);
        assert_eq!(w.status, Status::Incident(incident));
        assert_eq!((w.trips, w.exposures), (1, 1));
        assert!(!w.powered());
        blocked(&mut w, ContinueLive);
        if incident == Incident::Fatal {
            assert!(w.complete());
            blocked(&mut w, Back);
            blocked(&mut w, HandBack);
        } else {
            blocked(&mut w, Shield);
            play(
                &mut w,
                &[Back, Door, Go(Panel), Directory, Lock, Tag, Check, Go(Bay)],
                no_risk,
            );
            play(&mut w, ACCESS, no_risk);
            play(&mut w, &[Fit], no_risk);
            play(&mut w, CLOSE, no_risk);
            play(&mut w, RESTORE, no_risk);
            play(&mut w, &[Barriers, HandBack], no_risk);
            assert_eq!(w.status, Status::HandedBack);
            assert!(w.skipped_check());
        }
    }
}

#[test]
fn a_missing_tag_does_not_energize_a_locked_branch_but_an_unsecured_one_can_return() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(
        &mut w,
        &[Switch, Lock, Go(Bay), Door, ContinueLive],
        no_risk,
    );
    assert!(w.skipped_check() && !w.powered());
    assert_eq!(w.exposures, 0);
    play(&mut w, &[Door, Go(Panel), Lock, Go(Bay), Door], no_risk);
    play(&mut w, &[ContinueLive], || 0.);
    assert_eq!(w.status, Status::Incident(Incident::Fatal));
}

#[test]
fn a_missing_support_fails_the_loaded_test_and_a_single_lead_has_no_b_slot() {
    let c = Charger {
        charger_type: ChargerType::AcLevel2,
        ..default()
    };
    let mut w = Work::new(&c, Quote::new(&c, &site(), 1, false), false, false);
    w.arrive(Bay);
    blocked(&mut w, Select(1));
    play(&mut w, SECURE, no_risk);
    blocked(&mut w, SelectCircuit(Circuit::Both));
    play(&mut w, VERIFY, no_risk);
    play(&mut w, ACCESS, no_risk);
    play(&mut w, &[Fit, Retainer, Shield, Door], no_risk);
    play(&mut w, RESTORE, no_risk);
    play(&mut w, &[LoadTest], no_risk);
    assert!(matches!(w.test, Test::Failed(_)));
    blocked(&mut w, Startup);
    play(&mut w, &[Barriers], no_risk);
    blocked(&mut w, HandBack);
}

/// Keep the registry, ledger, charger history and physical tear-down in the
/// same ECS world. No graphics or wall-clock sleeps are needed here.
struct Job {
    world: World,
    order: Order,
    other: Entity,
}

impl Job {
    fn new(tech: bool, warranty: WarrantyTier) -> Self {
        let mut world = World::new();
        let mut sites = MultiSiteManager::default();
        let mut station = site();
        station.service_strategy.warranty_tier = warranty;
        sites.owned_sites.insert(SITE, station);
        sites.switch_to_site(SITE).unwrap();
        world.insert_resource(sites);
        world.init_resource::<GameState>();
        world.init_resource::<GameClock>();
        world
            .resource_mut::<GameClock>()
            .set_speed(GameSpeed::Service);
        world.init_resource::<TechnicianState>();
        world.init_resource::<HeroAssignment>();
        world.init_resource::<RepairRequestRegistry>();
        world.init_resource::<Messages<ChargerFaultResolvedEvent>>();
        world.init_resource::<Messages<RepairCompleteEvent>>();
        let unit = world
            .spawn((stolen(), BelongsToSite::new(SITE), SeveredCable))
            .id();
        let other = world
            .spawn((
                Charger {
                    id: "chg_05".into(),
                    grid_position: Some((6, 3)),
                    ..default()
                },
                BelongsToSite::new(SITE),
            ))
            .id();
        let mut state = SystemState::<Desk>::new(&mut world);
        let mut desk = state.get_mut(&mut world);
        let mut order = desk.start(unit, 1, tech).unwrap();
        assert_eq!(order.adjacent, Some(other));
        assert!(desk.start(unit, 0, false).is_err());
        order.work.arrive(Bay);
        Self {
            world,
            order,
            other,
        }
    }

    fn unit(&self) -> &Charger {
        self.world.get(self.order.unit).unwrap()
    }

    fn game(&self) -> &GameState {
        self.world.resource()
    }

    fn try_action(&mut self, action: Action, roll: fn() -> f32) -> Result<(), &'static str> {
        let mut state = SystemState::<(Desk, Commands)>::new(&mut self.world);
        let (mut desk, mut commands) = state.get_mut(&mut self.world);
        let result = desk.act(&mut self.order, action, &mut commands, roll);
        if result.is_ok() {
            let work = &mut self.order.work;
            desk.clock.tick(work.remaining);
            finish_motion(work);
        }
        state.apply(&mut self.world);
        result
    }

    #[track_caller]
    fn play(&mut self, actions: &[Action]) {
        for &action in actions {
            if let Err(error) = self.try_action(action, no_risk) {
                panic!("{action:?} failed: {error}");
            }
        }
    }
}

#[test]
fn correcting_a_short_fit_preserves_the_invoice_serial_and_pending_ticket() {
    let mut job = Job::new(false, WarrantyTier::Premium);
    let initial = job.game().cash;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Upgrade, FitProud, Slip]);
    let paid = job.game().ledger.transaction_count();
    assert_eq!(job.game().cash, initial - GUIDE_PRICE);
    assert_eq!(job.unit().connectors.revision, [5, 7]);
    assert_eq!(job.unit().connectors.reinforced_guide, [true, false]);
    assert!(job.order.work.verified && job.order.work.slots[0].proud);
    assert!(job.try_action(Shield, no_risk).is_err());
    job.play(CLOSE);
    job.play(RESTORE);
    assert!(matches!(job.order.work.test, Test::Failed(reason) if reason.contains("Lead A")));
    assert_eq!(job.order.work.status, Status::Working);
    assert!(!job.order.work.verified);
    job.play(&[Barriers]);
    assert!(job.try_action(HandBack, no_risk).is_err());
    assert!(job.unit().is_disabled && job.unit().connectors.service);
    assert!(
        job.world
            .resource::<RepairRequestRegistry>()
            .active_for_charger(job.order.unit)
            .is_some()
    );
    assert!(
        job.world
            .resource::<Messages<RepairCompleteEvent>>()
            .is_empty()
    );

    job.play(&[Barriers, Go(Panel)]);
    job.play(VERIFY);
    job.play(&[Door, Shield, Guide]);
    assert_eq!(job.order.work.test, Test::Pending);
    assert!(
        job.try_action(Seat, no_risk).is_err(),
        "retainer still fastened"
    );
    job.play(&[Guide, Retainer]);
    assert!(
        job.try_action(Seat, no_risk).is_err(),
        "guide still fastened"
    );
    job.play(&[Guide, Seat]);
    assert!(job.order.work.verified && !job.order.work.slots[0].proud);
    assert_eq!(job.order.work.adjustments, 2);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    assert_eq!(job.order.work.status, Status::HandedBack);
    assert_eq!(job.game().ledger.transaction_count(), paid);
    assert_eq!(job.unit().connectors.revision, [5, 7]);
    assert_eq!(job.unit().total_repair_opex, GUIDE_PRICE);
    assert_eq!(
        job.world.resource::<Messages<RepairCompleteEvent>>().len(),
        1
    );
    let ledger = &job.game().ledger;
    let invoice = ledger.daily_totals(ledger.current_date);
    assert_eq!(invoice.repair_parts, GUIDE_PRICE);
    assert_eq!(invoice.cable_theft_cost, job.order.work.quote.hardware);
    assert_eq!(invoice.warranty_recovery, invoice.cable_theft_cost);
}

#[test]
fn preventive_work_charges_for_the_chosen_head_without_creating_a_fault_or_claim() {
    let mut job = Job::new(false, WarrantyTier::Premium);
    job.play(&[Cancel]);
    let mut state = SystemState::<Desk>::new(&mut job.world);
    job.order = state
        .get_mut(&mut job.world)
        .start(job.other, 1, false)
        .unwrap();
    job.order.work.arrive(Bay);
    assert!(job.order.work.quote.request.is_none());
    let before = job.game().reputation;
    job.play(&[Finish(1), Upgrade]);
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Fit]);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    let ledger = &job.game().ledger;
    let charges = ledger.daily_totals(ledger.current_date);
    assert_eq!(
        charges.repair_parts,
        job.order.work.quote.connector + GUIDE_PRICE
    );
    assert_eq!(charges.warranty_recovery, 0.);
    assert_eq!(job.unit().connectors.revision, [0, 1]);
    assert_eq!(job.unit().connectors.reinforced_guide, [false, true]);
    assert_eq!(job.unit().connectors.finish, 1);
    assert!(job.unit().can_accept_driver());
    assert_eq!(job.game().reputation, before);
    assert!(
        job.world
            .resource::<Messages<RepairCompleteEvent>>()
            .is_empty()
    );
    assert!(
        job.world
            .resource::<RepairRequestRegistry>()
            .active_for_charger(job.order.unit)
            .is_none()
    );
}

#[test]
fn wrong_head_consumes_stock_and_refitting_it_restores_its_actual_history() {
    let mut job = Job::new(false, WarrantyTier::None);
    let request = job.order.work.quote.request.unwrap();
    let spare = job.unit().connectors.heads[1];
    let cash = job.game().cash;
    let reputation = job.game().reputation;

    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Select(1)]);
    job.play(ACCESS);
    job.play(&[Fit]);
    let spare_price = job.order.work.quote.connector;
    assert_eq!(job.game().cash, cash - spare_price);
    job.play(CLOSE);
    job.play(RESTORE);
    assert!(matches!(job.order.work.test, Test::Failed(_)));
    assert!(job.try_action(HandBack, no_risk).is_err());
    assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
    assert_eq!(job.game().reputation, reputation);

    job.play(&[Go(Panel)]);
    job.play(VERIFY);
    job.play(ACCESS);
    // Fitting a cassette already purchased on this order costs nothing.
    job.play(&[Fit, Remove, Refit, Guide, Retainer]);
    assert_eq!(job.game().cash, cash - spare_price);
    assert_eq!(job.unit().connectors.heads[1], spare);
    assert_eq!(job.unit().connectors.revision, [4, 7]);
    job.play(&[Select(0), Finish(2), Upgrade, Retainer, Guide, Remove, Fit]);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    let price = job.order.work.quote.hardware + spare_price + GUIDE_PRICE;
    assert!(job.try_action(HandBack, no_risk).is_err());
    assert_eq!(job.game().cash, cash - price);
    assert_eq!(job.game().reputation, reputation + 1);
    assert_eq!(job.unit().total_repair_opex, price);
    assert_eq!(job.unit().connectors.heads, [LeadWear::default(), spare]);
    assert_eq!(job.unit().connectors.revision, [5, 7]);
    assert_eq!(job.unit().connectors.reinforced_guide, [true, false]);
    assert_eq!(job.unit().connectors.finish, 2);
    assert!(job.unit().can_accept_driver() && !job.unit().connectors.service);
    assert!(job.world.get::<SeveredCable>(job.order.unit).is_none());
    let registry = job.world.resource::<RepairRequestRegistry>();
    assert_eq!(
        registry.get(request).unwrap().status,
        RepairRequestStatus::Resolved
    );
    assert!(registry.active_for_charger(job.order.unit).is_none());
    let payments = job.world.resource::<Messages<RepairCompleteEvent>>();
    assert_eq!(payments.len(), 1);
    assert_eq!(
        payments
            .iter_current_update_messages()
            .next()
            .unwrap()
            .repair_cost,
        price
    );
    assert_eq!(
        job.world
            .resource::<Messages<ChargerFaultResolvedEvent>>()
            .len(),
        1
    );
}

#[test]
fn the_technician_gets_one_real_time_invoice_and_the_ticket_keeps_its_quoted_warranty() {
    let mut job = Job::new(true, WarrantyTier::Premium);
    assert_eq!(
        job.world.resource::<TechnicianState>().manual,
        Some(job.order.unit)
    );
    job.world
        .resource_mut::<MultiSiteManager>()
        .active_site_mut()
        .unwrap()
        .service_strategy
        .warranty_tier = WarrantyTier::None;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Upgrade, Fit]);
    assert_eq!(job.order.work.parts, GUIDE_PRICE);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers]);
    let remaining = 48. - job.order.work.elapsed;
    assert!(remaining > 0.);
    job.order.work.tick(remaining);
    job.play(&[HandBack]);
    let ledger = &job.game().ledger;
    let charges = ledger.daily_totals(ledger.current_date);
    assert_eq!(charges.repair_parts, GUIDE_PRICE);
    assert_eq!(charges.cable_theft_cost, job.order.work.quote.hardware);
    assert_eq!(charges.repair_labor, 2.);
    assert_eq!(
        charges.warranty_recovery,
        job.order.work.quote.hardware + 1.6
    );
    assert!((job.unit().total_repair_opex - GUIDE_PRICE - 0.4).abs() < 0.00001);
    assert_eq!(job.game().daily_history.current_day.dispatches, 1);
    assert!(job.world.resource::<TechnicianState>().is_available());
}

#[test]
fn physical_occupancy_pausing_and_a_superseding_ticket_stop_a_stale_order() {
    let mut job = Job::new(false, WarrantyTier::None);
    let unit = job.order.unit;
    let driver = job
        .world
        .spawn(ConnectorOperation {
            charger: unit,
            phase: PlugPhase::Returning,
        })
        .id();
    assert!(job.try_action(Suspend, no_risk).is_err());
    assert!(job.try_action(Barriers, no_risk).is_err());
    assert!(job.try_action(Door, no_risk).is_err());
    job.play(&[Go(Panel), Directory]);
    assert!(job.try_action(Switch, no_risk).is_err());
    job.play(&[SelectCircuit(Circuit::Both)]);
    assert!(job.try_action(Switch, no_risk).is_err());
    job.play(&[
        SelectCircuit(Circuit::Neighbour),
        Switch,
        Switch,
        SelectCircuit(Circuit::Bay),
        Go(Bay),
    ]);
    assert!(job.order.work.powered() && !job.unit().is_disabled);
    job.world.despawn(driver);
    job.world.resource_mut::<GameClock>().pause();
    assert!(job.try_action(Suspend, no_risk).is_err());
    job.world.resource_mut::<GameClock>().resume();
    job.play(&[Suspend, Barriers, Go(Panel)]);
    job.play(VERIFY);
    job.play(ACCESS);
    let cash = job.game().cash;
    job.world
        .get_mut::<Charger>(unit)
        .unwrap()
        .fault_occurred_at = Some(91.);
    assert!(job.try_action(Fit, no_risk).is_err());
    assert_eq!(job.game().cash, cash);
    assert_eq!(job.unit().connectors.revision, [4, 7]);
    job.play(&[Cancel]);
    assert_eq!(job.order.work.status, Status::Cancelled);
    assert!(!job.unit().connectors.service && !job.unit().is_disabled);
    assert_eq!(job.unit().fault_occurred_at, Some(91.));
    assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
    assert!(
        job.world
            .resource::<Messages<RepairCompleteEvent>>()
            .is_empty()
    );
}

#[test]
fn superseded_shared_work_releases_its_worker_and_only_its_own_holds_once() {
    for was_disabled in [false, true] {
        let mut job = Job::new(true, WarrantyTier::None);
        job.play(SECURE);
        job.world.get_mut::<Charger>(job.other).unwrap().is_disabled = was_disabled;
        job.play(&[SelectCircuit(Circuit::Both)]);
        assert_eq!(
            job.world.get::<Charger>(job.other).unwrap().is_disabled,
            was_disabled
        );
        job.play(VERIFY);
        job.play(ACCESS);
        let expected = job.order.work.labour();
        let id = job.order.unit;
        if was_disabled {
            job.world.despawn(id);
        } else {
            job.world
                .get_mut::<Charger>(id)
                .unwrap()
                .connectors
                .revision[0] = 9;
        }
        let mut state = SystemState::<Desk>::new(&mut job.world);
        let mut desk = state.get_mut(&mut job.world);
        assert!(desk.cancel_if_stale(&mut job.order));
        assert!(!desk.cancel_if_stale(&mut job.order));
        assert!(desk.tech.is_available());
        assert_eq!(
            desk.units.get(job.other).unwrap().1.is_disabled,
            was_disabled
        );
        let ledger = &desk.game.ledger;
        assert!((ledger.daily_totals(ledger.current_date).repair_labor - expected).abs() < 0.01);
        if !was_disabled {
            assert_eq!(job.unit().connectors.revision, [9, 7]);
            assert!(!job.unit().is_disabled && !job.unit().connectors.service);
        }
    }
}

#[test]
fn disabling_the_station_cannot_move_a_prepaid_invoice_to_a_later_fault() {
    let mut job = Job::new(false, WarrantyTier::None);
    let original = job.order.work.quote.request.unwrap();
    job.play(&[Cancel]);
    job.world
        .resource_mut::<RepairRequestRegistry>()
        .mark_dispatch_costs_recorded(original);
    let id = job.order.unit;
    let mut unit = job.world.get_mut::<Charger>(id).unwrap();
    unit.fault_occurred_at = Some(899.);
    unit.is_disabled = true;
    let mut state = SystemState::<Desk>::new(&mut job.world);
    job.order = state.get_mut(&mut job.world).start(id, 0, false).unwrap();
    job.order.work.arrive(Bay);
    assert_ne!(job.order.work.quote.request, Some(original));
    assert!(!job.order.work.quote.prepaid);
    let before = job.game().cash;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Fit]);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    assert_eq!(job.game().cash, before - job.order.work.quote.hardware);
    assert!(job.unit().is_disabled && !job.unit().connectors.service);
    assert_eq!(
        job.world
            .resource::<RepairRequestRegistry>()
            .get(original)
            .unwrap()
            .status,
        RepairRequestStatus::Cancelled
    );
}

#[test]
fn wrong_branch_marks_only_the_neighbour_for_partial_settlement() {
    let mut job = Job::new(false, WarrantyTier::None);
    {
        let mut other = job.world.get_mut::<Charger>(job.other).unwrap();
        other.is_charging = true;
        other.allocated_power_kw = 80.;
        other.current_power_kw = 80.;
    }
    job.play(SECURE);
    job.play(&[SelectCircuit(Circuit::Neighbour), Switch]);
    assert_eq!(job.order.work.interrupted, 1);
    assert!(job.order.work.powered());
    assert!(!job.unit().connectors.interrupted);
    let peer = job.world.get::<Charger>(job.other).unwrap();
    assert!(peer.is_disabled && peer.connectors.interrupted);
    assert_eq!(peer.current_power_kw, 0.);
    assert_eq!(peer.allocated_power_kw, 0.);
    job.play(&[Switch, Go(Bay), Barriers, Cancel]);
    assert!(!job.world.get::<Charger>(job.other).unwrap().is_disabled);
    assert_eq!(job.order.work.status, Status::Cancelled);
    assert!(!job.unit().connectors.service);
    assert!(
        job.world
            .resource::<RepairRequestRegistry>()
            .active_for_charger(job.order.unit)
            .is_some()
    );
}

#[test]
fn a_covered_part_still_records_one_invoice_and_one_recovery() {
    let mut job = Job::new(false, WarrantyTier::Comprehensive);
    let initial = job.game().cash;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Fit, Remove, Refit, Remove, Fit]);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    let invoice = job.order.work.quote.hardware;
    let ledger = &job.game().ledger;
    let totals = ledger.daily_totals(ledger.current_date);
    assert_eq!(totals.cable_theft_cost, invoice);
    assert_eq!(totals.warranty_recovery, invoice);
    assert_eq!(job.order.work.parts, 0.);
    assert_eq!(job.game().cash, initial);
    assert_eq!(job.unit().connectors.revision, [5, 7]);
}

#[test]
fn live_closeout_bills_for_an_unmarked_bay_and_a_skipped_test_has_a_physical_cost() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(&[Door]);
    let spare = job.unit().connectors.heads[1];
    for action in [
        ContinueLive,
        Shield,
        Guide,
        Retainer,
        Remove,
        Fit,
        Retainer,
        Shield,
        Door,
    ] {
        job.try_action(action, || 0.99).unwrap();
    }
    job.play(&[Startup, HandBack]);
    assert_eq!(job.order.work.status, Status::HandedBack);
    assert!(job.order.work.skipped_check() && job.order.work.skipped_zone);
    assert_eq!(job.order.work.fees, 40.);
    assert_eq!(job.unit().connectors.heads[0].flex, 0.35);
    assert_eq!(job.unit().connectors.heads[1], spare);
    assert!(job.unit().can_accept_driver());
}

#[test]
fn fatality_leaves_the_machine_unavailable_and_never_resolves_the_request() {
    let mut job = Job::new(true, WarrantyTier::None);
    job.play(&[Suspend, Barriers, Door]);
    job.try_action(ContinueLive, || 0.).unwrap();
    assert_eq!(job.order.work.status, Status::Incident(Incident::Fatal));
    assert!(job.try_action(Back, no_risk).is_err());
    assert!(job.try_action(Cancel, no_risk).is_err());
    assert!(job.unit().is_disabled && job.unit().connectors.service);
    assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
    assert!(
        job.world
            .resource::<Messages<RepairCompleteEvent>>()
            .is_empty()
    );
    assert!(
        job.world
            .resource::<RepairRequestRegistry>()
            .active_for_charger(job.order.unit)
            .is_some()
    );
}

#[test]
fn a_local_trip_preserves_the_other_branch_lock_and_cannot_prove_isolation() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, &[SelectCircuit(Circuit::Neighbour)], no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, &[Door], no_risk);
    play(&mut w, &[ContinueLive], || 0.08);
    assert_eq!(w.status, Status::Incident(Incident::Trip));
    assert!(!w.powered() && w.neighbour_off() && w.lock && w.tag);
    play(&mut w, &[Back, Door, Go(Panel), Check], no_risk);
    assert!(!w.verified);
    play(&mut w, &[Tag, Lock, Switch], no_risk);
    assert!(!w.neighbour_off() && !w.powered());
    play(&mut w, &[Lock, Tag, Check], no_risk);
    assert!(w.verified);
}

#[test]
fn a_blocked_cable_job_can_send_away_only_its_own_driver_once() {
    use crate::{
        components::{Driver, DriverState},
        events::DriverLeftEvent,
        resources::TileContent,
    };
    use bevy::prelude::UVec3;
    use bevy_northstar::prelude::AgentPos;

    let mut job = Job::new(false, WarrantyTier::None);
    job.world.init_resource::<Messages<DriverLeftEvent>>();
    let unit = job.order.unit;
    let mut sites = job.world.resource_mut::<MultiSiteManager>();
    let grid = &mut sites.active_site_mut().unwrap().grid;
    grid.set_tile_content(4, 2, TileContent::ParkingBaySouth);
    grid.set_tile_content(4, 3, TileContent::Lot);
    grid.place_charger(4, 2, ChargerPadType::DCFC50).unwrap();
    let visitor = Driver {
        id: "Approaching".into(),
        assigned_bay: Some((4, 2)),
        ..default()
    };
    let elsewhere = job
        .world
        .spawn((visitor.clone(), BelongsToSite::new(SiteId(2))))
        .id();
    let car = job
        .world
        .spawn((
            visitor,
            BelongsToSite::new(SITE),
            AgentPos(UVec3::new(4, 2, 0)),
        ))
        .id();
    let rep = job.game().reputation;
    let cash = job.game().cash;
    let mut state = SystemState::<(Desk, Commands)>::new(&mut job.world);
    let (mut desk, mut commands) = state.get_mut(&mut job.world);
    // Reservations exist before a charger entity is assigned.
    assert_eq!(
        desk.bay_status(unit),
        BayStatus::Occupied(car, DriverState::Arriving)
    );
    assert!(
        desk.send_away(&mut job.order, elsewhere, &mut commands)
            .is_err()
    );
    let mut driver = desk.drivers.get_mut(car).unwrap();
    driver.assigned_charger = Some(unit);
    driver.state = DriverState::Frustrated;
    desk.clock.pause();
    assert!(desk.send_away(&mut job.order, car, &mut commands).is_err());
    desk.clock.resume();
    assert_eq!(desk.game.reputation, rep);
    desk.send_away(&mut job.order, car, &mut commands).unwrap();
    assert!(desk.send_away(&mut job.order, car, &mut commands).is_err());
    assert_eq!(desk.bay_status(unit), BayStatus::Clearing);
    state.apply(&mut job.world);
    assert_eq!(job.game().reputation, rep - 3);
    assert_eq!(job.game().sessions_failed, 1);
    assert_eq!(job.game().cash, cash);
    assert_eq!(job.order.work.interrupted, 1);
    assert_eq!(job.world.resource::<Messages<DriverLeftEvent>>().len(), 1);
    assert_eq!(
        job.world.get::<Driver>(car).unwrap().state,
        DriverState::LeftAngry
    );
    assert_eq!(
        job.world.get::<Driver>(elsewhere).unwrap().state,
        DriverState::Arriving
    );
    assert!(job.try_action(Suspend, no_risk).is_err());
    job.world.get_mut::<AgentPos>(car).unwrap().0.x += 1;
    job.play(&[Suspend, Barriers]);
}

#[test]
fn opening_an_occupied_work_order_preserves_the_meter_until_explicit_dismissal() {
    use crate::{
        components::{Driver, DriverState},
        events::DriverLeftEvent,
        resources::PricingMode,
    };

    let mut job = Job::new(false, WarrantyTier::None);
    job.play(&[Cancel]);
    let unit = job.other;
    job.world.init_resource::<Messages<DriverLeftEvent>>();
    let mut sites = job.world.resource_mut::<MultiSiteManager>();
    let pricing = &mut sites.active_site_mut().unwrap().service_strategy.pricing;
    pricing.mode = PricingMode::Flat;
    pricing.flat.price_kwh = 0.5;
    let mut c = job.world.get_mut::<Charger>(unit).unwrap();
    c.mate_connector(0, 10.);
    c.is_charging = true;
    c.current_power_kw = 24.;
    let car = job
        .world
        .spawn((
            Driver {
                id: "Paying customer".into(),
                state: DriverState::Charging,
                charge_received_kwh: 5.,
                assigned_charger: Some(unit),
                ..default()
            },
            BelongsToSite::new(SITE),
            ConnectorOperation {
                charger: unit,
                phase: PlugPhase::Seated,
            },
        ))
        .id();
    let rep = job.game().reputation;
    let cash = job.game().cash;
    let mut state = SystemState::<(Desk, Commands)>::new(&mut job.world);
    let (mut desk, mut commands) = state.get_mut(&mut job.world);
    assert!(desk.start(unit, 0, true).is_err());
    let mut order = desk.start(unit, 0, false).unwrap();
    assert_eq!(
        desk.bay_status(unit),
        BayStatus::Occupied(car, DriverState::Charging)
    );
    assert_eq!(desk.units.get(unit).unwrap().1.current_power_kw, 24.);
    assert_eq!(desk.game.reputation, rep);
    assert_eq!(desk.game.cash, cash);
    desk.send_away(&mut order, car, &mut commands).unwrap();
    assert!(desk.send_away(&mut order, car, &mut commands).is_err());
    assert_eq!(desk.bay_status(unit), BayStatus::Clearing);
    state.apply(&mut job.world);
    let event = job
        .world
        .resource::<Messages<DriverLeftEvent>>()
        .iter_current_update_messages()
        .next()
        .unwrap();
    assert!(event.angry && event.revenue == 2.5 && event.driver_entity == car);
    assert_eq!(job.game().cash, cash + 2.5);
    assert_eq!(job.game().reputation, rep - 3);
    assert_eq!(job.game().sessions_failed, 1);
    assert_eq!(job.game().sessions_completed, 0);
    let mut c = job.world.get_mut::<Charger>(unit).unwrap();
    assert_eq!(c.connectors.engaged, Some(0));
    assert!(!c.connectors.interrupted && !c.is_charging);
    assert_eq!(c.total_energy_delivered_kwh, 5.);
    assert_eq!(c.total_revenue, 2.5);
    assert_eq!(c.session_count, 0);
    crate::systems::release_connector(&mut c, 10.);
    assert!(state.get_mut(&mut job.world).0.busy(unit));
    job.world.entity_mut(car).remove::<ConnectorOperation>();
    let (desk, _) = state.get_mut(&mut job.world);
    assert_eq!(desk.bay_status(unit), BayStatus::Free);
    assert!(!desk.units.get(unit).unwrap().1.can_book());
    desk.game.ledger.verify_cash(desk.game.cash).unwrap();
}

#[test]
fn a_free_reset_recovers_only_the_remaining_capacity_and_a_wrong_swap_costs_money() {
    let mut job = Job::new(false, WarrantyTier::None);
    let unit = job.order.unit;
    let mut c = job.world.get_mut::<Charger>(unit).unwrap();
    c.rack.modules[1].tripped = true;
    c.rack.modules[1].wear = 0.83;
    let cash = job.game().cash;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Door, Drawer(0)]);
    assert_eq!(job.order.work.power.next_drawer(), Some(1));
    assert!(job.try_action(Shield, no_risk).is_err());
    assert!(job.try_action(Door, no_risk).is_err());
    assert!(job.try_action(ReplaceModule(1), no_risk).is_err());
    let reduced = job.unit().get_derated_power();
    assert_eq!(reduced, 23.);
    job.play(&[ReplaceModule(0)]);
    assert!((job.game().cash - cash + 220.).abs() < 0.01);
    assert!(job.try_action(ReplaceModule(0), no_risk).is_err());
    assert_eq!(job.unit().get_derated_power(), reduced);
    job.play(&[Drawer(0), Drawer(1), ModuleSwitch(1)]);
    assert!(job.unit().get_derated_power() > reduced && job.unit().get_derated_power() < 46.);
    assert_eq!(job.unit().rack.modules[1].wear, 0.83);
    assert_eq!(job.order.work.parts, 220.);
    job.play(&[ReplaceModule(1), Drawer(1)]);
    assert_eq!(job.unit().get_derated_power(), 46.);
    job.play(&[Door]);
    job.play(RESTORE);
    assert!(matches!(job.order.work.test, Test::Failed(_)));
    assert!(
        job.unit().current_fault.is_some(),
        "a rack swap cannot repair the stolen cable"
    );
    assert_eq!(job.unit().connectors.revision, [4, 7]);
    assert_eq!(job.unit().total_repair_opex, 440.);
    job.game().ledger.verify_cash(job.game().cash).unwrap();
}
