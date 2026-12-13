//! All campaign maps, both lock owners, every handle. Exercise the desk,
//! not a duplicate model of the switch logic.
use super::*;
use crate::{
    components::RemoteAction,
    resources::{CharacterKind, ChargerPadType::*, PlayerProfile},
    systems::{northstar_movement::queue_test::load_site, try_execute_action},
};

fn installed(kind: SiteArchetype) -> (Job, Vec<Entity>) {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(&[Cancel]);
    job.world.despawn(job.order.unit);
    job.world.despawn(job.other);
    job.world.insert_resource(PlayerProfile {
        character: Some(CharacterKind::Mallard),
        ..default()
    });
    let mut site = load_site(kind);
    let mut bays = site.grid.get_parking_bays();
    bays.sort();
    let mut ids = vec![];
    for (i, (x, y)) in bays.into_iter().enumerate() {
        let p = match kind {
            SiteArchetype::Dirtworks => [MCS1000, DCFC350Mixed, DCFC50][i % 3],
            SiteArchetype::Marina | SiteArchetype::Frostpeak => [DCFC100, DCFC150Mixed][i % 2],
            SiteArchetype::ScooterHub => [L2, L2Nacs][i % 2],
            _ => [DCFC350Nacs, DCFC50, DCFC100Nacs, DCFC150Mixed, MCS1000, L2][i % 6],
        };
        site.grid.place_charger(x, y, p).unwrap();
        let c = Charger {
            id: format!("chg_{}", i + 1),
            charger_type: p.to_charger_type(),
            leads: Some(p.lead_set()),
            grid_position: site.grid.get_tile(x, y).unwrap().linked_charger_pad,
            rated_power_kw: p.power_kw(),
            max_power_kw: p.power_kw(),
            tier: p.tier(),
            is_disabled: i % 5 == 1,
            ..default()
        };
        ids.push(job.world.spawn((c, BelongsToSite::new(SITE))).id());
    }
    job.world
        .resource_mut::<MultiSiteManager>()
        .owned_sites
        .insert(SITE, site);
    (job, ids)
}

#[test]
fn both_workers_test_every_disconnect_and_wrong_feed_on_all_properties() {
    for tech in [false, true] {
        let mut verified = 0;
        let mut wrong = 0;
        for &kind in SiteArchetype::all_variants() {
            let (mut job, ids) = installed(kind);
            let n = ids.len();
            let board = Board::new(n, n, 0);
            let cols = board.columns();
            for i in 0..board.switch_count() {
                let expected = |b: usize| i == n || i == b || (i > n && b / cols == i - n - 1);
                // Select a ticket inside the disconnect, then outside it
                // when possible. A single main has no wrong bay.
                for should_pass in [true, false] {
                    let Some(ticket) = (0..n).find(|&b| expected(b) == should_pass) else {
                        continue;
                    };
                    let mut state = SystemState::<Desk>::new(&mut job.world);
                    job.order = state
                        .get_mut(&mut job.world)
                        .unwrap()
                        .start(ids[ticket], 0, tech)
                        .unwrap();
                    job.order.work.arrive(Bay);
                    job.park_cart();
                    let w = &job.order.work;
                    assert_eq!(w.board.ticket, ticket);
                    let selection = w.board.switch(i);
                    job.play(SECURE);
                    job.play(&[SelectCircuit(selection), Switch, Lock, Tag]);
                    for action in [Switch, Lock, SelectCircuit(Circuit::Main), LoadTest, Cancel] {
                        assert!(job.try_action(action, no_risk).is_err());
                    }
                    job.play(&[Directory, Go(Bay), Check]);
                    assert_eq!(
                        job.order.work.verified, should_pass,
                        "{kind:?} {selection:?}"
                    );
                    assert_eq!(job.order.work.powered(), !should_pass);
                    assert!(job.order.work.lock && job.order.work.tag);
                    for (b, id) in ids.iter().enumerate() {
                        let mut c = job.world.get_mut::<Charger>(*id).unwrap();
                        assert_eq!(c.isolated, expected(b));
                        if c.isolated {
                            assert!(c.is_disabled && !c.can_book() && !c.can_deliver_power());
                            for action in [
                                RemoteAction::Enable,
                                RemoteAction::HardReboot,
                                RemoteAction::SoftReboot,
                            ] {
                                let result = try_execute_action(&mut c, action, 0.).unwrap();
                                assert!(!result.success && !c.is_on_cooldown(action));
                            }
                            assert!(c.isolated && c.is_disabled);
                        }
                    }
                    if should_pass {
                        verified += 1;
                    } else {
                        wrong += 1;
                    }
                    job.play(&[Go(Panel), Directory, Tag]);
                    assert!(!job.order.work.verified);
                    assert!(job.try_action(Switch, no_risk).is_err());
                    job.play(&[Lock, Switch, Directory, Go(Bay), Barriers, Cancel]);
                    for (b, id) in ids.iter().enumerate() {
                        let c = job.world.get::<Charger>(*id).unwrap();
                        assert!(!c.isolated && !c.connectors.service);
                        assert_eq!(c.is_disabled, b % 5 == 1);
                    }
                }
            }
        }
        assert_eq!((verified, wrong), (130, 122));
    }
}

#[test]
fn changing_the_operator_or_technician_never_transfers_a_personal_lock() {
    for tech in [false, true] {
        let (mut job, ids) = installed(SiteArchetype::Dirtworks);
        let mut state = SystemState::<Desk>::new(&mut job.world);
        job.order = state
            .get_mut(&mut job.world)
            .unwrap()
            .start(ids[0], 0, tech)
            .unwrap();
        job.order.work.arrive(Bay);
        job.park_cart();
        job.play(SECURE);
        job.play(&[SelectCircuit(Circuit::Main)]);
        job.play(VERIFY);
        job.play(&[Go(Panel)]);
        if tech {
            job.world.resource_mut::<TechnicianState>().manual = Some(ids[1]);
        } else {
            job.world.resource_mut::<PlayerProfile>().character = Some(CharacterKind::Ant);
        }
        assert!(job.try_action(Tag, no_risk).is_err());
        assert!(job.try_action(Tag, no_risk).is_err());
        assert!(job.order.work.lock && job.order.work.tag && !job.order.work.verified);
        assert!(
            ids.iter()
                .all(|id| job.world.get::<Charger>(*id).unwrap().isolated)
        );
        if tech {
            job.world.resource_mut::<TechnicianState>().manual = Some(ids[0]);
        } else {
            job.world.resource_mut::<PlayerProfile>().character = Some(CharacterKind::Mallard);
        }
        job.play(&[Tag, Lock, Switch, Directory, Go(Bay), Barriers, Cancel]);
        assert!(
            ids.iter()
                .all(|id| !job.world.get::<Charger>(*id).unwrap().isolated)
        );
    }
}

#[test]
fn restart_or_residual_power_fails_the_bay_check_even_with_the_right_tag() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(SECURE);
    job.play(&[Switch, Lock, Tag, Go(Bay)]);
    job.world
        .get_mut::<Charger>(job.order.unit)
        .unwrap()
        .flow
        .input_kva = 0.25;
    assert!(job.try_action(Check, no_risk).is_err());
    assert!(!job.order.work.verified);
    let mut c = job.world.get_mut::<Charger>(job.order.unit).unwrap();
    c.flow.input_kva = 0.;
    c.pulse.seconds_left = 1.;
    assert!(job.try_action(Check, no_risk).is_err());
    assert!(!job.order.work.verified);
    job.world.get_mut::<Charger>(job.order.unit).unwrap().pulse = default();
    job.play(&[Check]);
    assert!(job.order.work.verified);
}

#[test]
fn replacement_in_the_same_pad_is_never_automatically_energized() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(SECURE);
    job.play(&[SelectCircuit(Circuit::Main)]);
    job.play(VERIFY);
    job.world.despawn(job.other);
    let replacement = job
        .world
        .spawn((
            Charger {
                id: "chg_27".into(),
                grid_position: Some((6, 3)),
                rated_power_kw: 350.,
                ..default()
            },
            BelongsToSite::new(SITE),
        ))
        .id();
    let mut state = SystemState::<Desk>::new(&mut job.world);
    assert!(
        !state
            .get_mut(&mut job.world)
            .unwrap()
            .cancel_if_stale(&mut job.order)
    );
    assert!(!job.order.work.verified && job.order.work.tag);
    assert!(job.world.get::<Charger>(replacement).unwrap().isolated);
    job.play(&[
        Go(Panel),
        Tag,
        Lock,
        Switch,
        Directory,
        Go(Bay),
        Barriers,
        Cancel,
    ]);
    let c = job.world.get::<Charger>(replacement).unwrap();
    assert!(!c.isolated && c.is_disabled);
}

#[test]
fn a_verified_bay_with_new_output_is_secured_before_any_more_work() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(SECURE);
    job.play(VERIFY);
    assert!(job.order.work.verified);
    job.world
        .get_mut::<Charger>(job.order.unit)
        .unwrap()
        .flow
        .slot_kw[0] = 0.1;
    assert!(job.try_action(Door, no_risk).is_err());
    let w = &job.order.work;
    assert!(!w.door && !w.verified && w.recovery && w.tag && w.lock && w.off);
    assert_eq!(job.unit().flow.slot_kw[0], 0.);
    job.play(&[
        Go(Panel),
        Tag,
        Lock,
        Switch,
        Directory,
        Go(Bay),
        Barriers,
        Cancel,
    ]);
}

#[test]
fn release_after_a_superseded_wrong_feed_keeps_a_local_trip_open() {
    let mut job = Job::new(false, WarrantyTier::None);
    job.play(SECURE);
    job.play(&[SelectCircuit(Circuit::Branch(1))]);
    job.play(VERIFY);
    job.play(&[Door]);
    job.try_action(ContinueLive, || 0.08).unwrap();
    assert!(job.order.work.local_trip);
    job.play(&[Back, Door, Go(Panel)]);
    // A new cabinet on the wrong feed invalidates the previous ticket.
    job.world
        .get_mut::<Charger>(job.other)
        .unwrap()
        .rated_power_kw = 350.;
    assert!(job.try_action(Tag, no_risk).is_err());
    job.play(&[Tag, Lock, Switch]);
    let other = job.world.get::<Charger>(job.other).unwrap();
    assert!(!other.isolated && other.is_disabled);
    assert!(job.unit().isolated && job.order.work.off);
    assert_eq!(job.order.work.circuit, Circuit::Bay);
    job.play(&[Switch, Directory, Go(Bay), Barriers, Cancel]);
    assert!(!job.unit().isolated);
}

#[test]
fn no_access_until_the_probes_are_withdrawn_and_the_rear_hatch_is_latched() {
    use voltage::{Mode::*, Stage::*};
    for (model, converter) in [(ChargerType::AcLevel2, false), (ChargerType::DcFast, true)] {
        let c = Charger {
            charger_type: model,
            ..stolen()
        };
        let mut w = Work::new(
            &c,
            Quote::new(&c, &site(), 0, false),
            false,
            Board::default(),
        );
        w.arrive(Bay);
        play(&mut w, SECURE, no_risk);
        play(&mut w, &[Switch, Lock, Tag, Go(Bay)], no_risk);
        w.act(Check, 1000., no_risk).unwrap();
        let mut stages = vec![];
        let mut transitions = 0;
        while let Some(m) = w.measuring() {
            assert!(!w.verified && !w.door && w.lock && w.tag);
            blocked(&mut w, Door);
            blocked(&mut w, Check);
            if stages.last() != Some(&m.stage()) {
                assert!(!m.contact());
                stages.push(m.stage());
            }
            transitions += 1;
            if m.kit_out() {
                assert_eq!(m.hatch(), 1.);
            } else {
                assert!(!m.contact());
            }
            assert!(transitions < 500);
            w.tick(0.025);
        }
        assert_eq!(stages.first(), Some(&TryStart));
        assert_eq!(stages[if converter { 2 } else { 1 }], OpenHatch);
        assert_eq!(&stages[stages.len() - 2..], &[Withdraw, CloseHatch]);
        assert_eq!(
            stages[stages.len() - 3],
            if converter { Reprove(Dc) } else { Reprove(Ac) }
        );
        assert_eq!(stages.contains(&Discharge), converter);
        let n = |mode| {
            stages
                .iter()
                .filter(|s| matches!(s,Measure(m,..) if *m == mode))
                .count()
        };
        assert_eq!(n(Ac), if converter { 6 } else { 3 });
        assert_eq!(n(Dc), if converter { 3 } else { 0 });
        assert!(w.verified && !w.door);
        // A new measurement cannot borrow the previous success.
        w.act(Check, 1000., no_risk).unwrap();
        assert!(!w.verified);
        w.tick(w.remaining + 15.);
        assert!(w.verified);
    }
}

#[test]
fn an_interrupted_observation_never_turns_green_on_a_later_tick() {
    for elapsed in [0.12, 0.58, 0.96] {
        let mut job = Job::new(false, WarrantyTier::None);
        job.play(SECURE);
        job.play(&[Switch, Lock, Tag, Go(Bay)]);
        let mut state = SystemState::<(Desk, Commands)>::new(&mut job.world);
        let (mut desk, mut commands) = state.get_mut(&mut job.world).unwrap();
        desk.act(&mut job.order, Check, &mut commands, no_risk)
            .unwrap();
        let remaining = job.order.work.remaining;
        job.order.work.tick(remaining * elapsed);
        assert!(!job.order.work.verified && job.order.work.measuring().is_some());
        job.world
            .get_mut::<Charger>(job.order.unit)
            .unwrap()
            .flow
            .output_kw = 0.1;
        let (mut desk, _) = state.get_mut(&mut job.world).unwrap();
        assert!(!desk.cancel_if_stale(&mut job.order));
        let w = &mut job.order.work;
        w.tick(remaining);
        assert!(w.recovery && !w.verified && w.measuring().is_none() && w.lock && w.tag);
        assert!(job.unit().isolated);
        assert!(job.try_action(Door, no_risk).is_err());
        job.play(&[
            Go(Panel),
            Tag,
            Lock,
            Switch,
            Directory,
            Go(Bay),
            Barriers,
            Cancel,
        ]);
    }
}
