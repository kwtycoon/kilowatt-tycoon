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
const VERIFY: &[Action] = &[Switch, Lock, Tag, Go(Bay), Check];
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
    unit.inject_fault(FaultType::CableTheft, 0.);
    unit
}

fn ticket() -> Work {
    let c = stolen();
    Work::new(
        &c,
        Quote::new(&c, &site(), 1, false),
        false,
        Board::new(2, 2, 0),
    )
}

#[test]
fn adding_solar_cover_does_not_erase_a_fault_or_discount_its_repair() {
    use crate::resources::{ChargerPadType, TileContent};

    let mut site = site();
    site.grid
        .set_tile_content(4, 2, TileContent::ParkingBaySouth);
    site.grid.set_tile_content(4, 3, TileContent::Lot);
    site.grid
        .place_charger(4, 2, ChargerPadType::DCFC150)
        .unwrap();
    let c = stolen();
    let before = Quote::new(&c, &site, 1, false);
    site.grid.place_photovoltaic_canopy(4, 3).unwrap();
    let covered = Quote::new(&c, &site, 1, false);
    assert_eq!(covered.fault, Some(FaultType::CableTheft));
    assert_eq!(covered.target, 0);
    assert_eq!(covered.net, before.net);
    assert_eq!(covered.hourly_rate(), before.hourly_rate());
    assert!(covered.net > 0.);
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
    play(&mut w, &[Directory], no_risk);
    blocked(&mut w, Check);
    play(&mut w, &[Directory, Go(Bay)], no_risk);
    assert!(!w.verified);
    play(&mut w, &[Check], no_risk);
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
    play(&mut w, &[Tag, Go(Bay), Check, Door, Shield], no_risk);
    assert!(w.verified && !w.powered() && w.circuit == Circuit::Bay);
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
fn wrong_branch_cannot_pass_verification_and_the_main_covers_every_bay() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, &[SelectCircuit(Circuit::Branch(1))], no_risk);
    play(&mut w, VERIFY, no_risk);
    assert!(w.powered() && w.off && w.board.feeds(w.circuit, 1) && !w.verified);
    play(&mut w, &[Door], no_risk);
    assert_eq!(w.status, Status::Warning);
    assert!(!w.door);
    blocked(&mut w, Door);
    play(&mut w, &[Back, Go(Panel)], no_risk);
    blocked(&mut w, SelectCircuit(Circuit::Bay));
    play(
        &mut w,
        &[Tag, Lock, Switch, SelectCircuit(Circuit::Main)],
        no_risk,
    );
    play(&mut w, VERIFY, no_risk);
    assert!(!w.powered() && w.off && w.board.feeds(w.circuit, 1) && w.verified);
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
                &[Back, Door, Go(Panel), Directory, Lock, Tag, Go(Bay), Check],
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
    let mut w = Work::new(
        &c,
        Quote::new(&c, &site(), 1, false),
        false,
        Board::default(),
    );
    w.arrive(Bay);
    blocked(&mut w, Select(1));
    play(&mut w, SECURE, no_risk);
    blocked(&mut w, SelectCircuit(Circuit::Row(0)));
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
        Self::with_unit(stolen(), tech, warranty)
    }

    fn with_unit(charger: Charger, tech: bool, warranty: WarrantyTier) -> Self {
        let mut world = World::new();
        let mut sites = MultiSiteManager::default();
        let mut station = site();
        station.service_strategy.warranty_tier = warranty;
        if !tech {
            station.parts_cart.stop = crate::resources::CartStop::Bay((4, 3));
        }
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
        let severed = charger.current_fault.is_some_and(FaultType::is_theft);
        let unit = world.spawn((charger, BelongsToSite::new(SITE))).id();
        if severed {
            world.entity_mut(unit).insert(SeveredCable);
        }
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
        let mut desk = state.get_mut(&mut world).unwrap();
        let mut order = desk.start(unit, 1, tech).unwrap();
        assert_eq!(order.breakers().nth(1), Some((other, Circuit::Branch(1))));
        assert!(desk.start(unit, 0, false).is_err());
        order.work.arrive(Bay);
        Self {
            world,
            order,
            other,
        }
    }

    fn park_cart(&mut self) {
        if !self.order.work.tech {
            let pad = self.unit().grid_position.unwrap();
            self.world
                .resource_mut::<MultiSiteManager>()
                .active_site_mut()
                .unwrap()
                .parts_cart
                .stop = crate::resources::CartStop::Bay(pad);
        }
    }

    fn restock(&mut self) {
        assert!(!self.order.work.door);
        let mut sites = self.world.resource_mut::<MultiSiteManager>();
        let cart = &mut sites.active_site_mut().unwrap().parts_cart;
        assert!(!cart.full());
        for part in crate::resources::Spare::ALL {
            assert!(!cart.restock(part), "cannot refill at the bay");
        }
        cart.stop = crate::resources::CartStop::Locker;
        for part in crate::resources::Spare::ALL {
            assert_eq!(!cart.has(part), cart.restock(part));
        }
        assert!(cart.full());
        self.park_cart();
    }

    fn unit(&self) -> &Charger {
        self.world.get(self.order.unit).unwrap()
    }

    fn game(&self) -> &GameState {
        self.world.resource()
    }

    fn try_action(&mut self, action: Action, roll: fn() -> f32) -> Result<(), &'static str> {
        let mut state = SystemState::<(Desk, Commands)>::new(&mut self.world);
        let (mut desk, mut commands) = state.get_mut(&mut self.world).unwrap();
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
fn a_hero_needs_the_cart_at_this_bay_and_failed_gestures_leave_it_stocked() {
    use crate::resources::CartStop;
    let mut job = Job::new(false, WarrantyTier::None);
    let initial = job.game().cash;
    job.play(SECURE);
    job.play(&[Switch, Lock, Tag, Go(Bay)]);
    for away in [CartStop::Entrance, CartStop::Locker, CartStop::Bay((6, 3))] {
        job.world
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .parts_cart
            .stop = away;
        for action in [Check, Door, Fit] {
            assert!(
                job.try_action(action, no_risk)
                    .unwrap_err()
                    .contains("cart")
            );
        }
        assert!(!job.order.work.verified && !job.order.work.door);
        assert_eq!(job.game().cash, initial);
    }
    job.park_cart();
    assert!(job.try_action(Fit, no_risk).is_err());
    job.play(&[Check]);
    job.play(ACCESS);
    job.world.resource_mut::<GameState>().reset_with_cash(0.);
    assert!(job.try_action(Fit, no_risk).is_err());
    assert!(
        job.world
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .parts_cart
            .full()
    );
    job.world
        .resource_mut::<GameState>()
        .reset_with_cash(initial);
    job.play(&[Fit]);
    assert!(
        !job.world
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap()
            .parts_cart
            .has(Spare::Cable)
    );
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
fn urgent_cable_work_precedes_module_wear_but_not_a_missing_power_stage() {
    let mut unit = Charger::default();
    unit.rack.modules[1].wear = 0.83;
    unit.connectors.heads[1].latch = LeadWear::URGENT;
    let ticket = |unit: &Charger, lead| {
        Work::new(
            unit,
            Quote::new(unit, &site(), lead, false),
            false,
            Board::default(),
        )
    };
    assert_eq!(ticket(&unit, 0).power.task, ServiceTask::Power);
    let urgent = ticket(&unit, 1);
    assert_eq!(urgent.power.task, ServiceTask::Cable);
    assert_eq!(urgent.head, 1);
    unit.rack.modules[1].tripped = true;
    assert_eq!(ticket(&unit, 1).power.task, ServiceTask::Power);
}

#[test]
fn preventive_work_charges_for_the_chosen_head_without_creating_a_fault_or_claim() {
    let mut job = Job::new(false, WarrantyTier::Premium);
    job.play(&[Cancel]);
    let mut state = SystemState::<Desk>::new(&mut job.world);
    job.order = state
        .get_mut(&mut job.world)
        .unwrap()
        .start(job.other, 1, false)
        .unwrap();
    job.order.work.arrive(Bay);
    job.park_cart();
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
    job.play(&[Select(0), Finish(2), Upgrade, Retainer, Guide, Remove]);
    assert_eq!(job.try_action(Fit, no_risk), Err(Spare::Cable.missing()));
    assert_eq!(job.game().cash, cash - spare_price);
    job.play(&[Refit]);
    job.play(CLOSE);
    job.restock();
    job.play(ACCESS);
    job.play(&[Fit]);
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
    assert_eq!(charges.cable_theft_cost, job.order.work.quote.hardware + 2.);
    assert_eq!(charges.repair_labor, 0.);
    assert_eq!(
        charges.warranty_recovery,
        job.order.work.quote.hardware + 1.6
    );
    assert!((job.unit().total_repair_opex - GUIDE_PRICE - 0.4).abs() < 0.00001);
    assert_eq!(job.game().daily_history.current_day.dispatches, 1);
    assert!(job.world.resource::<TechnicianState>().is_available());
}

#[test]
fn a_damaged_cable_is_a_repair_not_a_theft() {
    let mut unit = Charger {
        id: "chg_04".into(),
        grid_position: Some((4, 3)),
        ..default()
    };
    unit.inject_fault(FaultType::CableDamage, 0.);
    let mut job = Job::with_unit(unit, true, WarrantyTier::None);
    job.play(SECURE);
    job.play(VERIFY);
    job.play(ACCESS);
    job.play(&[Fit]);
    job.play(CLOSE);
    job.play(RESTORE);
    job.play(&[LoadTest, Barriers, HandBack]);
    let ledger = &job.game().ledger;
    let charges = ledger.daily_totals(ledger.current_date);
    assert!(job.order.work.labour() > 0.);
    assert!((charges.repair_labor - job.order.work.labour()).abs() < 0.01);
    assert_eq!(charges.repair_parts, job.order.work.quote.hardware);
    assert_eq!(charges.cable_theft_cost, 0.);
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
    job.play(&[SelectCircuit(Circuit::Main)]);
    assert!(job.try_action(Switch, no_risk).is_err());
    job.play(&[
        SelectCircuit(Circuit::Branch(1)),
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
    assert!(job.try_action(Cancel, no_risk).is_err());
    assert!(job.unit().isolated && !job.order.work.verified);
    job.play(&[
        Secure,
        Go(Panel),
        Tag,
        Lock,
        Switch,
        Directory,
        Go(Bay),
        Barriers,
        Cancel,
    ]);
    assert_eq!(job.order.work.status, Status::Cancelled);
    assert!(!job.unit().connectors.service && !job.unit().is_disabled && !job.unit().isolated);
    assert_eq!(job.unit().fault_occurred_at, Some(91.));
    assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
    assert!(
        job.world
            .resource::<Messages<RepairCompleteEvent>>()
            .is_empty()
    );
}

#[test]
fn superseded_shared_work_requires_the_original_owner_to_release_each_hold_once() {
    for was_disabled in [false, true] {
        let mut job = Job::new(true, WarrantyTier::None);
        job.play(SECURE);
        job.world.get_mut::<Charger>(job.other).unwrap().is_disabled = was_disabled;
        job.play(&[SelectCircuit(Circuit::Main)]);
        assert_eq!(
            job.world.get::<Charger>(job.other).unwrap().is_disabled,
            was_disabled
        );
        job.play(VERIFY);
        job.play(ACCESS);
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
        let mut desk = state.get_mut(&mut job.world).unwrap();
        assert!(!desk.cancel_if_stale(&mut job.order));
        assert!(!desk.cancel_if_stale(&mut job.order));
        assert!(!desk.tech.is_available());
        assert!(job.order.work.recovery && job.order.work.lock && job.order.work.tag);
        assert!(desk.units.get(job.other).unwrap().1.isolated);
        for action in [Switch, Cancel, Tag, Fit, LoadTest, HandBack] {
            assert!(job.try_action(action, no_risk).is_err());
        }
        job.play(&[Secure, Go(Panel), Tag, Lock]);
        assert!(job.world.get::<Charger>(job.other).unwrap().isolated);
        job.play(&[Switch, Directory, Go(Bay), Barriers, Cancel]);
        let expected = job.order.work.labour();
        let mut desk = state.get_mut(&mut job.world).unwrap();
        assert!(!desk.cancel_if_stale(&mut job.order));
        assert!(desk.tech.is_available());
        assert!(!desk.units.get(job.other).unwrap().1.isolated);
        assert_eq!(
            desk.units.get(job.other).unwrap().1.is_disabled,
            was_disabled
        );
        let ledger = &desk.game.ledger;
        let totals = ledger.daily_totals(ledger.current_date);
        assert!((totals.cable_theft_cost - expected).abs() < 0.01);
        assert_eq!(totals.repair_labor, 0.);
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
    job.order = state
        .get_mut(&mut job.world)
        .unwrap()
        .start(id, 0, false)
        .unwrap();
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
    job.play(&[SelectCircuit(Circuit::Branch(1)), Switch]);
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

fn full_panel() -> (Job, Entity) {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(&[Cancel]);
    let mut extra = vec![];
    for n in (6..=39).rev() {
        extra.push(
            job.world
                .spawn((
                    Charger {
                        id: format!("chg_{n:02}"),
                        grid_position: Some((n, 3)),
                        ..default()
                    },
                    BelongsToSite::new(SITE),
                ))
                .id(),
        );
    }
    let remote = job
        .world
        .spawn((
            Charger {
                id: "chg_05".into(),
                grid_position: Some((7, 4)),
                ..default()
            },
            BelongsToSite::new(SiteId(2)),
        ))
        .id();
    let mut state = SystemState::<Desk>::new(&mut job.world);
    job.order = state
        .get_mut(&mut job.world)
        .unwrap()
        .start(job.order.unit, 0, false)
        .unwrap();
    job.order.work.arrive(Bay);
    let branches = job.order.breakers().collect::<Vec<_>>();
    assert_eq!(branches.len(), 36);
    assert_eq!(branches[0], (job.order.unit, Circuit::Bay));
    assert_eq!(branches[1], (job.other, Circuit::Branch(1)));
    assert_eq!(branches[35].0, extra[0]);
    (job, remote)
}

#[test]
fn leaving_from_the_closed_panel_takes_real_time_and_keeps_the_fault() {
    for circuit in [Circuit::Bay, Circuit::Row(0), Circuit::Main] {
        let (mut job, _) = full_panel();
        let before = job.game().cash;
        let other = job.other;
        job.world.get_mut::<Charger>(other).unwrap().is_disabled = true;
        job.play(SECURE);
        job.play(&[
            SelectCircuit(circuit),
            Switch,
            Lock,
            Tag,
            Directory,
            Go(Bay),
            Check,
            Go(Panel),
        ]);
        let w = &job.order.work;
        assert!(w.verified && w.barriers && w.off && !w.directory);
        let time = w.elapsed;
        let request = w.quote.request.unwrap();
        let cleanup = [
            Directory,
            Tag,
            Lock,
            Switch,
            Directory,
            Go(Bay),
            Barriers,
            Cancel,
        ];
        for action in cleanup {
            assert_eq!(job.order.work.exit_step(), Some(action));
            assert!(job.unit().connectors.service && job.unit().is_disabled);
            job.play(&[action]);
        }
        let w = &job.order.work;
        assert_eq!(w.status, Status::Cancelled);
        assert!(w.exit_step().is_none());
        assert!(!w.verified && !w.lock && !w.tag && !w.off && !w.barriers && !w.directory);
        assert!(w.elapsed - time >= 6.);
        assert_eq!(job.game().cash, before);
        assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
        assert_eq!(job.unit().last_hero_service, None);
        assert_eq!(job.unit().connectors.revision, [4, 7]);
        assert_eq!(
            job.world
                .resource::<RepairRequestRegistry>()
                .active_for_charger(job.order.unit)
                .unwrap()
                .id,
            request
        );
        for (id, _) in job.order.breakers() {
            let c = job.world.get::<Charger>(id).unwrap();
            assert!(!c.connectors.service);
            assert_eq!(c.is_disabled, id == other);
        }
        assert!(job.try_action(Cancel, no_risk).is_err());
        assert!(
            job.world
                .resource::<Messages<RepairCompleteEvent>>()
                .is_empty()
        );
    }
}

#[test]
fn leaving_never_opens_the_cabinet_or_discards_a_bought_lead() {
    let mut job = Job::new(false, WarrantyTier::None);
    assert_eq!(job.order.work.exit_step(), Some(Cancel));
    job.play(&[Door]);
    assert_eq!(job.order.work.status, Status::Warning);
    assert!(job.order.work.exit_step().is_none());
    job.play(&[Back]);
    job.play(SECURE);
    job.play(VERIFY);
    for &action in ACCESS.iter().chain(&[Fit]).chain(CLOSE) {
        job.play(&[action]);
        assert!(job.order.work.exit_step().is_none());
    }
    let paid = job.game().cash;
    job.play(ACCESS);
    job.play(&[Refit]);
    job.play(CLOSE);
    for action in [
        Go(Panel),
        Tag,
        Lock,
        Switch,
        Directory,
        Go(Bay),
        Barriers,
        Cancel,
    ] {
        assert_eq!(job.order.work.exit_step(), Some(action));
        job.play(&[action]);
    }
    assert_eq!(job.game().cash, paid);
    assert_eq!(job.unit().connectors.revision, [4, 7]);
    assert_eq!(job.unit().current_fault, Some(FaultType::CableTheft));
}

#[test]
fn a_row_only_interrupts_that_strip_and_the_main_preserves_individual_holds() {
    let (mut job, remote) = full_panel();
    let ids = job.order.breakers().map(|(id, _)| id).collect::<Vec<_>>();
    for id in [ids[1], ids[9], ids[17], ids[18], remote] {
        let mut c = job.world.get_mut::<Charger>(id).unwrap();
        c.is_charging = true;
        c.current_power_kw = 40.;
        c.allocated_power_kw = 41.;
        c.requested_power_kw = 55.;
    }
    job.world.get_mut::<Charger>(ids[12]).unwrap().is_disabled = true;
    job.play(SECURE);
    assert!(
        job.try_action(SelectCircuit(Circuit::Row(4)), no_risk)
            .is_err()
    );
    job.play(&[SelectCircuit(Circuit::Row(1))]);
    assert!(job.order.affected().eq(ids[9..18].iter().copied()));
    job.play(VERIFY);
    assert_eq!(job.order.work.interrupted, 2);
    assert!(!job.order.work.verified && job.order.work.powered());
    for (i, &id) in ids.iter().enumerate() {
        let c = job.world.get::<Charger>(id).unwrap();
        assert_eq!(c.is_disabled, i == 0 || (9..18).contains(&i));
        assert_eq!(c.connectors.interrupted, [9, 17].contains(&i));
        if c.connectors.interrupted {
            assert_eq!(
                (
                    c.current_power_kw,
                    c.allocated_power_kw,
                    c.requested_power_kw
                ),
                (0., 0., 0.)
            );
        }
    }
    job.play(&[Go(Panel), Tag, Lock, Switch, SelectCircuit(Circuit::Row(0))]);
    job.play(VERIFY);
    assert!(job.order.work.verified && !job.order.work.powered());
    assert_eq!(job.order.work.interrupted, 3);
    job.play(&[Go(Panel), Tag, Lock, Switch, SelectCircuit(Circuit::Main)]);
    job.play(VERIFY);
    assert!(job.order.work.verified && !job.order.work.powered());
    assert_eq!(
        job.order.work.interrupted, 4,
        "second cutoff cannot double count a visit"
    );
    assert!(
        ids.iter()
            .all(|&id| job.world.get::<Charger>(id).unwrap().is_disabled)
    );
    let outside = job.world.get::<Charger>(remote).unwrap();
    assert!(!outside.is_disabled && !outside.connectors.interrupted);
    assert_eq!(outside.current_power_kw, 40.);
    job.play(&[Go(Panel), Tag, Lock, Switch, Go(Bay), Barriers, Cancel]);
    for (i, &id) in ids.iter().enumerate() {
        assert_eq!(job.world.get::<Charger>(id).unwrap().is_disabled, i == 12);
    }
}

#[test]
fn a_stale_row_only_releases_original_members() {
    let (mut job, _) = full_panel();
    let ids = job.order.breakers().map(|(id, _)| id).collect::<Vec<_>>();
    job.play(SECURE);
    job.play(&[SelectCircuit(Circuit::Row(2)), Switch]);
    job.world.get_mut::<Charger>(ids[23]).unwrap().id = "replacement".into();
    assert!(job.try_action(Switch, no_risk).is_err());
    let mut state = SystemState::<Desk>::new(&mut job.world);
    assert!(
        !state
            .get_mut(&mut job.world)
            .unwrap()
            .cancel_if_stale(&mut job.order)
    );
    assert!(job.order.work.recovery && job.order.work.off);
    job.play(&[Switch, Directory, Go(Bay), Barriers, Cancel]);
    for (i, &id) in ids.iter().enumerate() {
        assert_eq!(job.world.get::<Charger>(id).unwrap().is_disabled, i == 23);
    }
}

#[test]
fn all_installed_bays_have_independent_breakers_and_only_the_ticket_can_pass() {
    let (mut job, _) = full_panel();
    let (last, selector) = job.order.breakers().nth(35).unwrap();
    job.play(SECURE);
    for i in [0, 36, usize::MAX] {
        assert!(
            job.try_action(SelectCircuit(Circuit::Branch(i)), no_risk)
                .is_err()
        );
    }
    for entity in [job.other, last] {
        let mut unit = job.world.get_mut::<Charger>(entity).unwrap();
        unit.is_charging = true;
        unit.current_power_kw = 40.;
    }
    job.play(&[SelectCircuit(selector), Switch, Lock, Tag]);
    assert!(job.try_action(Check, no_risk).is_err());
    job.play(&[Go(Bay), Check]);
    assert!(!job.order.work.verified && job.order.work.powered());
    assert_eq!(job.order.work.interrupted, 1);
    let wrong = job.world.get::<Charger>(last).unwrap();
    assert!(wrong.is_disabled && wrong.connectors.interrupted);
    assert_eq!(wrong.current_power_kw, 0.);
    assert_eq!(
        job.world
            .get::<Charger>(job.other)
            .unwrap()
            .current_power_kw,
        40.
    );
    job.play(&[Go(Panel), Tag, Lock, Switch, SelectCircuit(Circuit::Bay)]);
    assert!(!job.world.get::<Charger>(last).unwrap().is_disabled);
    job.play(VERIFY);
    assert!(job.order.work.verified);
    assert_eq!(job.order.work.interrupted, 1);
    assert_eq!(
        job.world
            .get::<Charger>(job.other)
            .unwrap()
            .current_power_kw,
        40.
    );
}

#[test]
fn a_local_trip_preserves_the_other_branch_lock_and_cannot_prove_isolation() {
    let mut w = ticket();
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, &[SelectCircuit(Circuit::Branch(1))], no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, &[Door], no_risk);
    play(&mut w, &[ContinueLive], || 0.08);
    assert_eq!(w.status, Status::Incident(Incident::Trip));
    assert!(!w.powered() && w.off && w.board.feeds(w.circuit, 1) && w.lock && w.tag);
    play(&mut w, &[Back, Door, Check, Go(Panel)], no_risk);
    assert!(!w.verified);
    play(&mut w, &[Tag, Lock, Switch], no_risk);
    assert!(w.circuit == Circuit::Bay && !w.powered());
    play(&mut w, &[Lock, Tag, Go(Bay), Check], no_risk);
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
    let (mut desk, mut commands) = state.get_mut(&mut job.world).unwrap();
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
fn holding_the_next_opening_preserves_the_guest_meter_and_the_requested_lead() {
    use crate::components::{Driver, DriverState};
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(&[Cancel]);
    let unit = job.other;
    let mut c = job.world.get_mut::<Charger>(unit).unwrap();
    c.rated_power_kw = 150.;
    c.charger_type = crate::components::ChargerType::DcFast;
    c.mate_connector(0, 10.);
    c.is_charging = true;
    c.current_power_kw = 24.;
    let car = job
        .world
        .spawn((
            Driver {
                assigned_charger: Some(unit),
                state: DriverState::Charging,
                charge_received_kwh: 5.,
                ..default()
            },
            BelongsToSite::new(SITE),
        ))
        .id();
    let mut state = SystemState::<(Desk, Commands)>::new(&mut job.world);
    let (mut desk, mut commands) = state.get_mut(&mut job.world).unwrap();
    let before = (desk.game.reputation, desk.game.cash);
    let mut order = desk.start(unit, 1, false).unwrap();
    order.work.walking = None;
    assert_eq!(order.work.power.task, ServiceTask::Cable);
    desk.act(
        &mut order,
        Plan(ServiceTask::Filter),
        &mut commands,
        no_risk,
    )
    .unwrap();
    desk.after_visit(&mut order, &mut commands).unwrap();
    assert!(desk.after_visit(&mut order, &mut commands).is_err());
    assert_eq!(order.work.status, Status::Cancelled);
    assert_eq!((desk.game.reputation, desk.game.cash), before);
    assert_eq!(desk.drivers.get(car).unwrap().charge_received_kwh, 5.);
    assert!(desk.tech.is_available());
    let mut unit_ref = desk.units.get_mut(unit).unwrap().1;
    assert!(unit_ref.is_operational() && !unit_ref.connectors.service);
    assert_eq!(unit_ref.connectors.engaged, Some(0));
    assert_eq!(unit_ref.current_power_kw, 24.);
    let held = Some(ServiceHold {
        head: 1,
        task: ServiceTask::Filter,
    });
    assert_eq!(unit_ref.connectors.after_visit, held);
    assert_eq!(unit_ref.total_repair_opex, 0.);
    // Unplugging frees the hardware, but does not sell the next booking.
    crate::systems::release_connector(&mut unit_ref, 10.);
    unit_ref.is_charging = false;
    assert!(unit_ref.can_accept_driver() && !unit_ref.can_book());
    assert!(desk.start(unit, 1, true).is_err());
    assert_eq!(desk.units.get(unit).unwrap().1.connectors.after_visit, held);
    desk.drivers.get_mut(car).unwrap().state = DriverState::Complete;
    let mut resumed = desk.start(unit, 1, false).unwrap();
    assert_eq!(resumed.work.head, 1);
    assert_eq!(resumed.work.power.task, ServiceTask::Filter);
    assert_eq!(desk.units.get(unit).unwrap().1.connectors.after_visit, None);
    resumed.work.walking = None;
    assert!(desk.after_visit(&mut resumed, &mut commands).is_err());
    desk.act(&mut resumed, Cancel, &mut commands, no_risk)
        .unwrap();
    assert!(desk.units.get(unit).unwrap().1.can_book());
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
    let (mut desk, mut commands) = state.get_mut(&mut job.world).unwrap();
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
    assert!(state.get_mut(&mut job.world).unwrap().0.busy(unit));
    job.world.entity_mut(car).remove::<ConnectorOperation>();
    let (desk, _) = state.get_mut(&mut job.world).unwrap();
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
    assert_eq!(
        job.try_action(ReplaceModule(1), no_risk),
        Err(Spare::Module.missing())
    );
    assert_eq!(job.order.work.parts, 220.);
    job.play(&[Drawer(1), Door]);
    job.restock();
    job.play(&[Door, Drawer(1), ReplaceModule(1), Drawer(1)]);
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

#[test]
fn sweeping_cleans_only_the_filter_and_never_completes_a_cable_ticket() {
    let mut job = Job::new(false, WarrantyTier::None);
    let id = job.order.unit;
    let mut c = job.world.get_mut::<Charger>(id).unwrap();
    c.rack.filter.zones = [0.94; 3];
    c.rack.modules[1].wear = 0.79;
    c.rack.modules[1].tripped = true;
    let before = c.rack;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Door]);
    assert!(job.try_action(CleanFilter, no_risk).is_err());
    job.play(&[Filter]);
    for a in [Shield, Door, RearDoor, Drawer(0)] {
        assert!(job.try_action(a, no_risk).is_err());
    }
    job.play(&[Filter]);
    assert_eq!(job.unit().rack.filter, before.filter);
    job.play(&[Filter, CleanFilter]);
    assert!(job.try_action(CleanFilter, no_risk).is_err());
    assert_eq!(job.unit().rack.filter.loading(), 0.);
    assert_eq!(job.unit().rack.modules[1].wear, before.modules[1].wear);
    assert!(job.unit().rack.modules[1].tripped);
    assert!(!job.order.work.serviced());
    assert!(job.unit().current_fault.is_some());
    assert_eq!(job.order.work.parts, 0.);
    job.play(&[Filter, Door]);
    assert!(!job.order.work.power.filter_out);
}

#[test]
fn both_faces_share_one_power_rack_and_a_saved_open_guard_is_recoverable() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Door, RearDoor]);
    let capacity = job.unit().get_derated_power();
    for a in [
        Filter,
        Drawer(0),
        Shield,
        Door,
        ModuleSwitch(0),
        ReplaceModule(0),
    ] {
        assert!(job.try_action(a, no_risk).is_err());
    }
    job.play(&[BranchGuard, ModuleSwitch(0)]);
    assert!(job.unit().rack.modules[0].isolated);
    assert!(job.unit().get_derated_power() < capacity);
    assert!(job.try_action(RearDoor, no_risk).is_err());
    assert!(job.try_action(ModuleSwitch(9), no_risk).is_err());
    let doc = serde_json::to_vec(&job.order.work).unwrap();
    let mut resumed: Work = serde_json::from_slice(&doc).unwrap();
    assert!(resumed.power.rear_open && resumed.power.guard_up);
    assert!(resumed.power.valid(job.unit()));
    play(
        &mut resumed,
        &[
            BranchGuard,
            RearDoor,
            Drawer(0),
            ModuleSwitch(0),
            Drawer(0),
            Door,
        ],
        no_risk,
    );
    assert!(!resumed.power.rack.modules[0].isolated);
    job.play(&[BranchGuard, RearDoor, Drawer(0), ModuleSwitch(0)]);
    assert_eq!(job.unit().get_derated_power(), capacity);
    assert!(!job.order.work.serviced());
    assert_eq!(job.order.work.parts, 0.);
}

#[test]
fn a_filter_only_job_needs_no_part_purchase_and_ac_has_no_dc_service_actions() {
    let mut c = Charger::default();
    c.rack.filter.zones = [0.86; 3];
    let mut w = Work::new(
        &c,
        Quote::new(&c, &site(), 0, false),
        false,
        Board::new(2, 2, 0),
    );
    assert_eq!(w.power.task, ServiceTask::Filter);
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, &[Door, Filter, CleanFilter, Filter, Door], no_risk);
    assert!(w.serviced());
    play(&mut w, RESTORE, no_risk);
    assert_eq!(w.test, Test::Startup);
    assert_eq!(w.parts, 0.);
    let ac = Charger {
        charger_type: crate::components::ChargerType::AcLevel2,
        ..default()
    };
    let mut w = Work::new(
        &ac,
        Quote::new(&ac, &site(), 0, false),
        false,
        Board::new(2, 2, 0),
    );
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, VERIFY, no_risk);
    play(&mut w, &[Door], no_risk);
    for a in [
        Filter,
        KnockFilter(0),
        ReplaceFilter,
        CleanFilter,
        Drawer(0),
        RearDoor,
        BranchGuard,
        ModuleSwitch(0),
    ] {
        blocked(&mut w, a);
    }
}

#[test]
fn taps_clear_only_the_hit_section_and_the_optional_replacement_is_billed_once() {
    let mut job = Job::new(false, WarrantyTier::None);
    let id = job.order.unit;
    let mut c = job.world.get_mut::<Charger>(id).unwrap();
    c.rack.filter.zones = [0.90, 0.76, 0.88];
    c.rack.filter.embedded = 0.18;
    let before = c.rack;
    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Door]);
    assert!(job.try_action(KnockFilter(0), no_risk).is_err());
    job.play(&[Filter]);
    let cash = job.game().cash;
    assert!(job.try_action(KnockFilter(3), no_risk).is_err());
    job.play(&[KnockFilter(1)]);
    let hit = job.unit().rack;
    assert_eq!(hit.filter.zones[0], 0.90);
    assert!(hit.filter.zones[1] < 0.76);
    assert_eq!(hit.filter.zones[2], 0.88);
    assert!(hit.airflow() > before.airflow());
    assert_eq!(job.order.work.parts, 0.);
    let mut held = job.order.work.clone();
    let cost = held.power.spec.filter_price();
    assert!(held.act(ReplaceFilter, cost - 1., no_risk).is_err());
    assert_eq!(held.power.rack, hit);
    job.play(&[Filter, Filter, KnockFilter(1), CleanFilter]);
    assert_eq!(job.game().cash, cash);
    assert_eq!(job.unit().rack.filter.zones, [0.18; 3]);
    assert!(job.try_action(KnockFilter(1), no_risk).is_err());
    job.play(&[ReplaceFilter]);
    assert_eq!(job.game().cash, cash - cost);
    assert_eq!(job.order.work.parts, cost);
    assert_eq!(job.unit().rack.filter.revision, 1);
    assert!(job.order.work.power.valid(job.unit()));
    assert_eq!(job.unit().rack.filter.loading(), 0.);
    assert!(job.try_action(ReplaceFilter, no_risk).is_err());
    assert_eq!(job.game().cash, cash - cost);
    assert_eq!(job.unit().rack.modules, before.modules);
    job.game().ledger.verify_cash(job.game().cash).unwrap();
}

#[test]
fn a_stale_gesture_cannot_charge_for_a_filter_someone_else_already_replaced() {
    let mut job = Job::new(false, WarrantyTier::None);
    let id = job.order.unit;
    job.world.get_mut::<Charger>(id).unwrap().rack.filter.zones = [0.78; 3];
    job.play(SECURE);
    job.play(VERIFY);
    job.play(&[Door, Filter]);
    let balance = job.game().cash;
    let mut c = job.world.get_mut::<Charger>(id).unwrap();
    c.rack.filter.revision += 1;
    c.rack.filter.zones = [0.03; 3];
    for action in [KnockFilter(0), CleanFilter, ReplaceFilter] {
        assert!(job.try_action(action, no_risk).is_err());
    }
    assert_eq!(job.game().cash, balance);
    assert_eq!(job.unit().rack.filter.zones, [0.03; 3]);
    assert_eq!(job.order.work.power.rack.filter.revision, 0);
}

#[test]
fn a_walk_up_cleaning_can_end_without_buying_a_cable_but_never_clears_an_urgent_lead() {
    for urgent in [false, true] {
        let mut c = Charger::default();
        c.rack.filter.zones = [0.37; 3];
        if urgent {
            c.connectors.heads[0].latch = LeadWear::URGENT;
        }
        let mut w = Work::new(
            &c,
            Quote::new(&c, &site(), 0, false),
            false,
            Board::new(2, 2, 0),
        );
        w.arrive(Bay);
        play(&mut w, SECURE, no_risk);
        play(&mut w, VERIFY, no_risk);
        play(
            &mut w,
            &[Door, Filter, KnockFilter(1), Filter, Door],
            no_risk,
        );
        assert_eq!(w.serviced(), !urgent);
        assert_eq!(w.parts, 0.);
    }
}

#[test]
fn a_planned_filter_visit_handles_fresh_or_embedded_dirt_without_purchasing_anything() {
    for dust in [0., 0.46, 0.79] {
        let mut c = Charger::default();
        c.rack.filter.zones = [dust; 3];
        c.rack.filter.embedded = dust;
        let mut w = Work::new(
            &c,
            Quote::new(&c, &site(), 0, false),
            false,
            Board::new(2, 2, 0),
        );
        w.arrive(Bay);
        play(
            &mut w,
            &[
                Plan(ServiceTask::Cable),
                Plan(ServiceTask::Power),
                Plan(ServiceTask::Filter),
            ],
            no_risk,
        );
        assert_eq!(w.power.task, ServiceTask::Filter);
        assert_eq!(w.elapsed, 0.);
        play(&mut w, SECURE, no_risk);
        play(&mut w, VERIFY, no_risk);
        play(&mut w, &[Door], no_risk);
        blocked(&mut w, Plan(ServiceTask::Cable));
        assert!(!w.serviced());
        play(&mut w, &[Filter, Filter, Door], no_risk);
        play(&mut w, RESTORE, no_risk);
        assert_eq!(w.test, Test::Startup);
        assert!(w.serviced() && !w.power.filter_cleaned && !w.power.filter_replaced);
        assert_eq!(w.power.rack, c.rack);
        assert_eq!(w.parts, 0.);
    }
}

#[test]
fn free_cleaning_forecast_uses_embedded_dirt_and_preserves_the_actual_before_reading() {
    let mut c = Charger::default();
    c.rack.filter.zones = [0.78, 0.96, 0.89];
    c.rack.filter.embedded = 0.41;
    let before = c.rack.airflow();
    let forecast = c.rack.airflow_after_sweep();
    assert!(forecast > before && forecast < 1.);
    let mut w = Work::new(
        &c,
        Quote::new(&c, &site(), 0, false),
        false,
        Board::new(2, 2, 0),
    );
    w.arrive(Bay);
    play(&mut w, SECURE, no_risk);
    play(&mut w, VERIFY, no_risk);
    play(
        &mut w,
        &[
            Door,
            Filter,
            KnockFilter(0),
            Filter,
            Filter,
            CleanFilter,
            Filter,
        ],
        no_risk,
    );
    assert_eq!(w.power.initial_airflow, Some(before));
    assert_eq!(w.power.rack.airflow(), forecast);
    assert_eq!(w.power.rack.filter.revision, 0);
    assert_eq!(w.parts, 0.);
    let mut faulty = ticket();
    faulty.arrive(Bay);
    blocked(&mut faulty, Plan(ServiceTask::Filter));
    blocked(&mut faulty, Plan(ServiceTask::Power));
}

#[test]
fn saved_rack_requires_an_explicit_service_task() {
    let mut json = serde_json::to_value(RackJob::default()).unwrap();
    json.as_object_mut().unwrap().remove("task");
    assert!(serde_json::from_value::<RackJob>(json).is_err());
}

mod callouts;
mod isolation;
