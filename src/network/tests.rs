use super::*;
use crate::{
    components::{Charger, Driver},
    resources::*,
};
use kwt_server::{Config, Input, Network};

fn fixture() -> Network {
    Network::new(
        Layout::ALL
            .iter()
            .copied()
            .enumerate()
            .map(|(i, layout)| Config::accelerated(i as u32 + 1, layout))
            .collect(),
    )
    .unwrap()
}

fn frame(network: &mut Network) -> Snapshot {
    serde_json::from_value(network.snapshot_for(|_| true)).unwrap()
}

pub(super) fn client(initial: Snapshot) -> App {
    let mut session = Session::default();
    session.resync(initial).unwrap();
    let mut app = App::new();
    app.insert_resource(session)
        .init_resource::<MultiSiteManager>()
        .init_resource::<GameClock>()
        .init_resource::<GameState>()
        .init_resource::<BuildState>()
        .init_resource::<SelectedChargerEntity>()
        .add_systems(Update, projection::sync);
    app.update();
    app
}

fn grant(revision: u32, yours: bool) -> Control {
    Control {
        revision,
        owner: Some("Operator".into()),
        yours,
        requested_by: None,
        waiting: false,
    }
}

fn limit(site: u32, kw: f32) -> Command {
    Command::Site {
        site,
        input: Input::Limit {
            outlet: 0,
            kw: Some(kw),
            until: None,
        },
    }
}

fn deliver(app: &mut App, network: &mut Network, expected: u32) {
    let (revision, intents) = app
        .world_mut()
        .resource_mut::<Session>()
        .take_intents()
        .unwrap();
    assert_eq!(revision, expected);
    let [Intent::Command(c)] = intents.as_slice() else {
        panic!("expected one command")
    };
    network.apply(c).unwrap();
}

fn reading(app: &App) -> (u64, f32, f64, f64) {
    let world = app.world();
    let site = &world.resource::<Displayed>().0;
    let mut query = world.try_query::<(&Charger, &Cabinet)>().unwrap();
    let charger = query.iter(world).find(|(_, b)| b.0 == 0).unwrap().0;
    assert_eq!(site.outlets[0].kw, charger.current_power_kw);
    (
        site.tick,
        charger.current_power_kw,
        site.outlets[0].wh,
        site.energy.vehicle,
    )
}

#[test]
fn two_games_follow_one_network_through_control_transfer_and_restore() {
    let mut network = fixture();
    for _ in 0..720 {
        network.step();
    }
    let initial = frame(&mut network);
    let mut a = client(initial.clone());
    let mut b = client(initial);
    let start = reading(&a);
    assert_eq!(start, reading(&b));
    assert!(start.1 > 60.);
    for (game, yours) in [(&mut a, true), (&mut b, false)] {
        let mut s = game.world_mut().resource_mut::<Session>();
        s.set_control(grant(1, yours)).unwrap();
        assert_eq!(s.submit(limit(1, 60.)).is_ok(), yours);
    }
    assert_eq!(start, reading(&a));
    deliver(&mut a, &mut network, 1);
    for _ in 0..3 {
        network.step();
    }
    let confirmed = frame(&mut network);
    for game in [&mut a, &mut b] {
        game.world_mut()
            .resource_mut::<Session>()
            .push(confirmed.clone())
            .unwrap();
        game.update();
        let (tick, power, wh, energy) = reading(game);
        assert_eq!((tick, power), (723, 60.));
        assert!(wh > start.2 && energy > start.3);
    }
    assert_eq!(reading(&a), reading(&b));
    let paused = reading(&a);
    for _ in 0..6 {
        a.update();
    }
    assert_eq!(paused, reading(&a));
    assert_eq!(a.world().resource::<GameClock>().speed, GameSpeed::RealTime);

    let mut next = b.world_mut().resource_mut::<Session>();
    next.request(ControlRequest::Request).unwrap();
    assert!(matches!(
        next.take_intents().unwrap().1.as_slice(),
        [Intent::Control(ControlRequest::Request)]
    ));
    next.select(3).unwrap();
    b.update();
    assert_eq!(b.world().resource::<Displayed>().0.id, 3);
    assert_eq!(a.world().resource::<Displayed>().0.id, 1);
    let mut old = a.world_mut().resource_mut::<Session>();
    old.set_control(Control {
        requested_by: Some("Other tab".into()),
        ..grant(2, true)
    })
    .unwrap();
    old.request(ControlRequest::Handoff).unwrap();
    assert!(matches!(
        old.take_intents().unwrap().1.as_slice(),
        [Intent::Control(ControlRequest::Handoff)]
    ));
    old.submit(limit(2, 85.)).unwrap();
    old.set_control(grant(3, false)).unwrap();
    assert!(old.take_intents().is_none());
    assert!(old.set_control(grant(2, true)).is_err());
    assert!(old.submit(limit(3, 85.)).is_err());
    let mut next = b.world_mut().resource_mut::<Session>();
    next.set_control(grant(3, true)).unwrap();
    next.select(1).unwrap();
    next.submit(limit(1, 48.)).unwrap();
    deliver(&mut b, &mut network, 3);
    network.step();
    let checkpoint = network.checkpoint().unwrap();
    drop(network);
    let mut restored = Network::restore(&checkpoint).unwrap();
    restored.step();
    let confirmed = frame(&mut restored);
    for game in [&mut a, &mut b] {
        let mut s = game.world_mut().resource_mut::<Session>();
        s.disconnect();
        assert!(s.push(confirmed.clone()).is_err());
        s.resync(confirmed.clone()).unwrap();
        assert!(!s.can_operate());
        game.update();
        assert_eq!(reading(game).1, 48.);
        let w = game.world_mut();
        assert_eq!(
            w.query::<&Driver>().iter(w).count(),
            confirmed.sites[0].visits.len()
        );
        assert_eq!(w.query::<&Charger>().iter(w).count(), 2);
    }
    assert_eq!(reading(&a), reading(&b));
}

#[test]
fn all_installations_are_valid_at_tick_zero_and_switch_without_leaking_entities() {
    let mut network = fixture();
    let initial = frame(&mut network);
    let mut game = client(initial);
    for (i, count) in [2, 2, 3, 8, 2].into_iter().enumerate() {
        let id = (i % 4) as u32 + 1;
        game.world_mut()
            .resource_mut::<Session>()
            .select(id)
            .unwrap();
        game.update();
        let w = game.world_mut();
        assert_eq!(w.resource::<Displayed>().0.id, id);
        assert_eq!(w.query::<&Charger>().iter(w).count(), count);
        assert_eq!(w.query::<&kwt_engine::site::SiteRoot>().iter(w).count(), 1);
    }
}

#[test]
fn interpolation_is_bounded_and_never_blends_meter_or_attempts() {
    let mut network = fixture();
    for _ in 0..30 {
        network.step();
    }
    let mut first = frame(&mut network);
    let name = first.sites[0].visits.keys().next().unwrap().clone();
    first.sites[0].visits.get_mut(&name).unwrap().heading = 3.13;
    first.sites[0].people.insert(
        "walker".into(),
        Person {
            position: Vec2::ZERO,
            heading: 3.13,
            metres: 0.,
            look: 2,
        },
    );
    for _ in 0..15 {
        network.step();
    }
    let mut second = frame(&mut network);
    second.sites[0].visits.get_mut(&name).unwrap().heading = -3.13;
    second.sites[0].people.insert(
        "walker".into(),
        Person {
            position: vec2(20., 10.),
            heading: -3.13,
            metres: 1.,
            look: 2,
        },
    );
    let mut s = Session::default();
    s.resync(first.clone()).unwrap();
    s.push(second.clone()).unwrap();
    assert!(s.push(second.clone()).is_err());
    s.present(37.5);
    let mid = s.sample().unwrap();
    assert_eq!(mid.tick, 30);
    assert_eq!(mid.outlets, first.sites[0].outlets);
    assert_eq!(mid.people["walker"].position, vec2(10., 5.));
    assert_eq!(mid.people["walker"].metres, 0.5);
    let a = Vec2::from_array(first.sites[0].visits[&name].position);
    let b = Vec2::from_array(second.sites[0].visits[&name].position);
    assert_ne!(a, b);
    assert_eq!(mid.visits[&name].position, a.lerp(b, 0.5).to_array());
    assert!(mid.visits[&name].heading.abs() > 3.);
    s.present(300.);
    assert_eq!(s.sample().unwrap().tick, 45);
    s.resync(first).unwrap();
    s.present(37.);
    assert_eq!(s.sample().unwrap().tick, 30);
}

#[test]
fn malformed_or_mismatched_frames_leave_the_last_valid_world_intact() {
    let mut network = fixture();
    let mut s = Session::default();
    s.resync(frame(&mut network)).unwrap();
    network.step();
    let next = frame(&mut network);
    for i in 0..7 {
        let mut bad = next.clone();
        match i {
            0 => bad.sites[0].layout_revision[6] ^= 1,
            1 => bad.sites[0].outlets[0].engaged = Some(9),
            2 => bad.sites[1].outlets[0].leads.clear(),
            3 => bad.sites[0].tick += 1,
            4 => bad.sites[0].outlets[0].pad = (100, 99),
            5 => {
                let o = &mut bad.sites[0].outlets[0];
                o.paused_session = Some(kwt_server::SessionId {
                    charger: o.charger_id,
                    serial: 1,
                });
            }
            _ => bad.sites[0].outlets.clear(),
        }
        assert!(s.push(bad).is_err());
        assert_eq!(s.latest().unwrap().tick, 0);
    }
    s.push(next).unwrap();
    s.set_control(grant(2, true)).unwrap();
    s.submit(limit(1, 60.)).unwrap();
    s.disconnect();
    assert!(s.take_intents().is_none());
    assert!(s.set_control(grant(3, true)).is_err());
    assert!(s.submit(limit(1, 60.)).is_err());
}

#[test]
fn a_transient_fault_reaches_both_activity_logs_once_even_between_frames() {
    use crate::ui::{ToastContainer, ToastNotification};
    use kwt_engine::charger::FaultType;

    let mut host = Network::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    host.step();
    let initial = frame(&mut host);
    let after = initial.event_cursor;
    let charger = initial.sites[0].outlets[0].charger_id;
    let mut a = client(initial.clone());
    let mut b = client(initial);
    let station = host.sites.get_mut(&1).unwrap();
    let entity = station.entity(0).unwrap();
    station
        .world_mut()
        .resource_mut::<kwt_engine::headless::StationSite>()
        .monitoring
        .delay_secs = Some(0.);
    station
        .world_mut()
        .get_mut::<kwt_engine::charger::Charger>(entity)
        .unwrap()
        .inject_fault(FaultType::CommunicationError, 0.);
    host.step();
    host.apply(&Command::Operate {
        network_id: host.id().clone(),
        operation: Operation::Reset { charger },
    })
    .unwrap();
    host.step();
    let next: Snapshot =
        serde_json::from_value(host.snapshot_since(after, |_| true).unwrap()).unwrap();
    assert!(next.sites[0].outlets[0].fault.is_none());
    for app in [&mut a, &mut b] {
        app.world_mut().spawn(ToastContainer);
        app.add_systems(Update, post_notices.after(projection::sync));
        let mut session = app.world_mut().resource_mut::<Session>();
        let mut bad = next.clone();
        bad.transitions.as_mut().unwrap().after += 1;
        assert!(session.push(bad).is_err());
        let mut bad = next.clone();
        bad.transitions.as_mut().unwrap().events.reverse();
        assert!(session.push(bad).is_err());
        let mut bad = next.clone();
        bad.network_id = NetworkId::new("other").unwrap();
        assert!(session.push(bad).is_err());
        let mut bad = next.clone();
        bad.sites[0].outlets[0].charger_id.serial += 10;
        assert!(session.push(bad).is_err());
        assert_eq!(session.latest().unwrap().event_cursor, after);
        assert!(session.notices.is_empty());
        session.push(next.clone()).unwrap();
        assert_eq!(session.notices.len(), 2);
        assert!(session.push(next.clone()).is_err());
        app.update();
        app.update();
        // Joining with the complete frame starts at its cursor.
        app.world_mut()
            .resource_mut::<Session>()
            .resync(next.clone())
            .unwrap();
        app.update();
        let w = app.world_mut();
        assert_eq!(w.query::<&ToastNotification>().iter(w).count(), 2);
    }
}

#[test]
fn the_game_rejects_incompatible_company_interfaces_before_projection() {
    let mut n = fixture();
    n.step();
    let mut snapshot = frame(&mut n);
    let info = Company::compatibility().unwrap();
    assert_eq!(info["game"], env!("CARGO_PKG_VERSION"));
    assert_eq!(info["interface"], Company::INTERFACE_VERSION);
    for site in &snapshot.sites {
        let name = format!("{:?}", site.layout);
        assert_eq!(
            info["layout_revisions"][name],
            serde_json::json!(site.layout_revision)
        );
    }
    let mut client = Session::default();
    snapshot.interface_version = Some(Company::INTERFACE_VERSION + 1);
    let error = client.resync(snapshot.clone()).unwrap_err();
    assert!(error.contains(&format!("expected {}", Company::INTERFACE_VERSION)));
    assert!(client.latest().is_none());
    snapshot.interface_version = Some(Company::INTERFACE_VERSION);
    client.resync(snapshot).unwrap();
    let before = client.latest().unwrap().tick;
    n.step();
    let mut update = frame(&mut n);
    update.interface_version = Some(Company::INTERFACE_VERSION + 1);
    assert!(client.push(update.clone()).is_err());
    assert_eq!(client.latest().unwrap().tick, before);
    update.interface_version = Some(Company::INTERFACE_VERSION);
    client.push(update).unwrap();
}

#[test]
fn a_company_cannot_bypass_compatibility_by_omitting_the_version() {
    let mut company = Company::new(vec![Config::new(1, Layout::Express)]).unwrap();
    company.step();
    let initial: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
    let mut client = Session::default();
    client.resync(initial).unwrap();
    company.step();
    let mut next: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
    next.interface_version = None;
    assert!(
        client
            .resync(next)
            .unwrap_err()
            .contains("missing company interface version")
    );
    assert_eq!(client.latest().unwrap().tick, 1);
}

#[test]
fn command_results_are_local_correlated_and_invalidated_on_handoff() {
    use crate::ui::feedback::Phase;
    use kwt_server::{CommandOutcome, CommandStatus as Status};
    let mut n = fixture();
    n.step();
    let mut s = Session::default();
    s.resync(frame(&mut n)).unwrap();
    s.set_control(grant(4, true)).unwrap();
    s.submit(limit(1, 60.)).unwrap();
    s.submit(limit(2, 40.)).unwrap();
    let batch = s.take_batch().unwrap();
    assert_eq!((batch.revision, batch.requests.len()), (4, 2));
    assert_ne!(batch.requests[0], batch.requests[1]);
    assert_eq!(s.feedback.pop().unwrap().phase, Phase::Waiting);
    s.feedback.pop();
    let refusal = CommandOutcome {
        tick: n.tick,
        event_cursor: n.event_cursor(),
        status: Status::Rejected,
        reason: Some("Permission changed".into()),
    };
    assert!(s.outcome(batch.requests[1], refusal.clone()));
    let reply = s.feedback.pop().unwrap();
    assert_eq!(
        (reply.site, reply.phase),
        (Some(SiteId(2)), Phase::Rejected)
    );
    assert_eq!(reply.detail, "Permission changed");
    assert!(!s.outcome(batch.requests[1], refusal.clone()));
    s.set_control(grant(5, false)).unwrap();
    assert!(!s.outcome(batch.requests[0], refusal.clone()));
    assert!(s.feedback.pop().is_none());
    s.set_control(grant(6, true)).unwrap();
    s.submit(limit(1, 60.)).unwrap();
    let id = s.take_batch().unwrap().requests[0];
    s.resync(frame(&mut n)).unwrap();
    s.set_control(grant(6, true)).unwrap();
    assert!(!s.outcome(id, refusal));
    assert_eq!(s.latest().unwrap().sites[0].outlets[0].limit, None);
}

#[test]
fn a_connected_clock_keeps_counting_past_the_solo_month_boundary() {
    let mut network = Network::with_epoch(
        kwt_server::NetworkId::default(),
        "2028-01-30T23:00:00Z".parse().unwrap(),
        vec![Config {
            utc_offset_seconds: Some(19800),
            arrivals_until: 0,
            ..Config::new(1, Layout::FirstStreet)
        }],
    )
    .unwrap();
    network.step();
    let mut view = frame(&mut network);
    // Project a late join without having to simulate 78 million steps.
    view.tick += 30 * kwt_engine::period::DAY;
    view.sites[0].tick = view.tick;
    view.clock = kwt_server::NetworkClock::at(view.clock.epoch, view.tick);
    let mut app = client(view);
    let mut clock = app.world_mut().resource_mut::<GameClock>();
    assert_eq!(clock.day, 31);
    assert_eq!(clock.ledger_date().to_string(), "2028-02-29");
    assert_eq!(clock.formatted_date(), "2028-02-29");
    assert_eq!(clock.time_of_day(), "04:30");
    let boundary = (clock.day, clock.game_time, clock.total_game_time);
    clock.tick(1.);
    clock.start_new_day();
    assert_eq!(
        (clock.day, clock.game_time, clock.total_game_time),
        boundary
    );
    clock.reset();
    assert_eq!(clock.ledger_date(), kwt_engine::clock::LEDGER_EPOCH);
}

#[test]
fn a_client_rejects_skewed_local_time_utc_or_a_different_epoch() {
    let mut network = fixture();
    network.step();
    let initial = frame(&mut network);
    let mut session = Session::default();
    session.resync(initial).unwrap();
    network.step();
    let current = frame(&mut network);
    let mut invalid = current.clone();
    invalid.sites[0].local_seconds += 3600.;
    assert!(session.push(invalid).is_err());
    let mut invalid = current.clone();
    invalid.clock.utc += chrono::TimeDelta::seconds(1);
    assert!(session.push(invalid).is_err());
    let mut invalid = current.clone();
    invalid.clock = kwt_server::NetworkClock::at(
        invalid.clock.epoch + chrono::TimeDelta::days(1),
        invalid.tick,
    );
    assert!(session.push(invalid).is_err());
    session.push(current).unwrap();
}
