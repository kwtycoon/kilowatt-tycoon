use super::*;
use crate::{
    components::{Charger, Driver},
    resources::*,
};
use kwt_server::{CommandStatus, Config, Input, Network};

fn fixture() -> Company {
    Company::new(
        Layout::ALL
            .iter()
            .copied()
            .enumerate()
            .map(|(i, layout)| Config::accelerated(i as u32 + 1, layout))
            .collect(),
    )
    .unwrap()
}

fn frame(network: &mut Company) -> Snapshot {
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

fn limit(kw: f32) -> Action {
    Action::Operate {
        input: Input::Limit {
            outlet: 0,
            kw: Some(kw),
            until: None,
        },
    }
}

fn deliver(app: &mut App, network: &mut Company, expected: u32) {
    let batch = app
        .world_mut()
        .resource_mut::<Session>()
        .take_batch()
        .unwrap();
    // Deliver exactly the JSON a Rust embedding application receives.
    let batch: Batch = serde_json::from_str(&serde_json::to_string(&batch).unwrap()).unwrap();
    assert_eq!(batch.revision, expected);
    let [
        Submission {
            intent: Intent::Command(c),
            ..
        },
    ] = batch.requests.as_slice()
    else {
        panic!("expected one command")
    };
    network.play(c).unwrap();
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
        assert_eq!(s.act(1, limit(60.)).is_ok(), yours);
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
        next.take_batch().unwrap().requests.as_slice(),
        [Submission {
            intent: Intent::Control(ControlRequest::Request),
            ..
        }]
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
        old.take_batch().unwrap().requests.as_slice(),
        [Submission {
            intent: Intent::Control(ControlRequest::Handoff),
            ..
        }]
    ));
    old.act(2, limit(85.)).unwrap();
    old.set_control(grant(3, false)).unwrap();
    assert!(old.take_batch().is_none());
    assert!(old.set_control(grant(2, true)).is_err());
    assert!(old.act(3, limit(85.)).is_err());
    let mut next = b.world_mut().resource_mut::<Session>();
    next.set_control(grant(3, true)).unwrap();
    next.select(1).unwrap();
    next.act(1, limit(48.)).unwrap();
    deliver(&mut b, &mut network, 3);
    network.step();
    let checkpoint = network.checkpoint().unwrap();
    drop(network);
    let mut restored = Company::restore(&checkpoint).unwrap();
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
    for i in 0..8 {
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
            6 => bad.sites[0].weather.temperature_f = f32::NAN,
            _ => bad.sites[0].outlets.clear(),
        }
        assert!(s.push(bad).is_err());
        assert_eq!(s.latest().unwrap().tick, 0);
    }
    s.push(next).unwrap();
    s.set_control(grant(2, true)).unwrap();
    s.act(1, limit(60.)).unwrap();
    s.disconnect();
    assert!(s.take_batch().is_none());
    assert!(s.set_control(grant(3, true)).is_err());
    assert!(s.act(1, limit(60.)).is_err());
}

#[test]
fn a_fault_card_follows_its_cabinet_until_another_fault_or_replacement() {
    let mut snapshot = frame(&mut fixture());
    let site = &mut snapshot.sites[0];
    let outlet = &mut site.outlets[1];
    outlet.active_fault = Some(kwt_server::FaultType::GroundFault);
    outlet.fault_revision = 1;
    outlet.fault_reported = true;
    let link = StationLink::Fault(outlet.charger_id, outlet.fault_revision);
    assert_eq!(link.index(site), Some(1));
    site.outlets.remove(0);
    assert_eq!(link.index(site), Some(0));
    site.outlets[0].fault_revision += 1;
    assert_eq!(link.index(site), None);
    site.outlets[0].fault_revision = 1;
    site.outlets[0].charger_id.serial += 100;
    assert_eq!(link.index(site), None);
}

#[test]
fn a_fire_on_a_starter_lot_survives_rejoin_without_a_second_warning() {
    use crate::ui::{NoticeHistory, NoticeKind, ToastContainer};
    let mut host = fixture();
    host.step();
    let mut app = client(frame(&mut host));
    let root = app.world_mut().spawn(ToastContainer).id();
    app.add_systems(Update, notices::post_activity.after(projection::sync));
    app.update();
    host.step();
    let mut damage = frame(&mut host);
    let s = &mut damage.sites[0];
    assert!(s.lot.is_none());
    let bank = &mut s.property.transformers[0];
    bank.destroyed = true;
    let pad = bank.grid_pos;
    let sequence = damage.company.activity.last().map_or(1, |a| a.sequence + 1);
    damage.company.activity.push(company::Activity {
        sequence,
        tick: damage.tick,
        day: damage.company.day,
        seconds: 1,
        site: Some(s.id),
        installation: 0,
        period: 0,
        event: company::Fact::Overload {
            active: false,
            failed: vec![pad],
        },
    });
    app.world_mut()
        .resource_mut::<Session>()
        .push(damage.clone())
        .unwrap();
    for rejoin in [false, true] {
        if rejoin {
            app.world_mut()
                .resource_mut::<Session>()
                .resync(damage.clone())
                .unwrap();
        }
        app.update();
        app.update();
        let sites = app.world().resource::<MultiSiteManager>();
        let lot = sites.active_site().unwrap();
        assert!(lot.grid.transformer_outage());
        assert_eq!(lot.supply, SiteSupply::Off);
        assert_eq!(lot.supply_limit, SupplyLimit::Shutdown);
        let history = app.world().get::<NoticeHistory>(root).unwrap();
        let fires: Vec<_> = history
            .recent()
            .iter()
            .filter(|r| matches!(r.kind, NoticeKind::Fire))
            .collect();
        assert_eq!(fires.len(), 1);
        assert!(fires[0].detail.contains("Replace"));
        assert!(fires[0].station.is_some());
        assert!(
            !history
                .recent()
                .iter()
                .any(|r| r.title == "Transformer cooling")
        );
    }
}

#[test]
fn host_storage_is_scoped_ordered_and_independent_of_the_station_clock() {
    use crate::ui::{NoticeHistory, ToastContainer, ToastNotification};
    let mut host = fixture();
    host.step();
    let first = frame(&mut host);
    let mut app = client(first.clone());
    let root = app.world_mut().spawn(ToastContainer).id();
    app.add_systems(Update, notices::post_activity.after(projection::sync));
    app.update();

    let report = |app: &mut App, revision, state| {
        let accepted = app
            .world_mut()
            .resource_mut::<Session>()
            .report_save(SaveReport {
                network_id: first.network_id.clone(),
                revision,
                state,
            });
        app.update();
        accepted
    };
    let messages = |app: &App| {
        app.world()
            .get::<NoticeHistory>(root)
            .unwrap()
            .recent()
            .iter()
            .filter(|r| r.title.starts_with("Host "))
            .map(|r| r.title.clone())
            .collect::<Vec<_>>()
    };
    let cards = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&ToastNotification>().iter(world).count()
    };

    assert!(report(&mut app, 1, SaveState::Stored));
    assert!(messages(&app).is_empty());
    assert!(report(&mut app, 2, SaveState::Failed));
    assert!(!report(&mut app, 2, SaveState::Stored));
    assert!(!report(&mut app, 1, SaveState::Stored));
    assert!(report(&mut app, 3, SaveState::Failed));
    assert_eq!(messages(&app), ["Host save failed"]);
    assert_eq!(cards(&mut app), 1);
    assert!(report(&mut app, 4, SaveState::Retrying));
    assert_eq!(cards(&mut app), 1);
    app.world_mut()
        .get_mut::<NoticeHistory>(root)
        .unwrap()
        .read_all();
    app.world_mut().resource_mut::<Session>().disconnect();
    assert!(!report(&mut app, 5, SaveState::Stored));
    app.world_mut()
        .resource_mut::<Session>()
        .resync(first.clone())
        .unwrap();
    app.update();
    assert_eq!(cards(&mut app), 0);
    assert_eq!(app.world().get::<NoticeHistory>(root).unwrap().unread(), 0);
    assert_eq!(messages(&app), ["Host retrying save", "Host save failed"]);
    assert_eq!(
        app.world().get::<NoticeHistory>(root).unwrap().recent()[0].title,
        "Host retrying save",
        "a baseline must not move older station activity ahead of a private alert"
    );
    assert!(!report(&mut app, 3, SaveState::Failed));
    assert!(report(&mut app, 5, SaveState::Stored));
    assert!(report(&mut app, 6, SaveState::Stored));
    assert_eq!(
        messages(&app),
        [
            "Host save restored",
            "Host retrying save",
            "Host save failed"
        ]
    );
    assert_eq!(cards(&mut app), 1);
    let mut session = app.world_mut().resource_mut::<Session>();
    assert!(session.take_batch().is_none());
    assert_eq!(session.latest().unwrap().tick, first.tick);
    let mut other = Company::with_id(
        NetworkId::new("another").unwrap(),
        vec![Config::new(1, Layout::Express)],
    )
    .unwrap();
    session.resync(frame(&mut other)).unwrap();
    assert!(!report(&mut app, 7, SaveState::Failed));
    assert!(messages(&app).is_empty());
    for invalid in [
        r#"{"network_id":"another","revision":1,"state":"saved"}"#,
        r#"{"network_id":"another","revision":1,"state":"failed","error":"private"}"#,
    ] {
        assert!(serde_json::from_str::<SaveReport>(invalid).is_err());
    }
}

#[test]
fn a_transient_fault_reaches_both_activity_logs_once_even_between_frames() {
    use crate::ui::{NoticeHistory, ToastContainer};
    use kwt_server::{FaultType, HZ, Scenario, ScheduledFault, TechnicianPlan};

    let mut host = Company::new(vec![Config {
        arrivals_until: 0,
        ..Config::accelerated(1, Layout::Express)
    }])
    .unwrap();
    let charger = host.network().equipment().next().unwrap().id;
    host.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 2,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 300 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: 3 * HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    host.step();
    let upgrade = GameCommand::bind(
        host.network().id().clone(),
        1,
        0,
        &host.network().sites[&1].observations().outlets,
        Action::Upgrade {
            id: UpgradeId::OemDetect,
        },
    )
    .unwrap();
    host.play(&upgrade).unwrap();
    let initial = frame(&mut host);
    let after = initial.event_cursor;
    let mut a = client(initial.clone());
    let mut b = client(initial);
    for _ in 0..20 * HZ {
        host.step();
        if host.network().sites[&1].observations().outlets[0].fault_reported {
            break;
        }
    }
    assert!(host.network().sites[&1].observations().outlets[0].fault_reported);
    let incident = host.network().sites[&1].incident(0).unwrap();
    assert_eq!(
        host.dispatch_repair(charger, incident, 1).status,
        CommandStatus::Pending
    );
    for _ in 0..120 * HZ {
        host.step();
        if host.network().sites[&1].observations().outlets[0]
            .active_fault
            .is_none()
        {
            break;
        }
    }
    let next: Snapshot =
        serde_json::from_value(host.snapshot_since(after, |_| true).unwrap()).unwrap();
    assert!(next.sites[0].outlets[0].active_fault.is_none());
    for app in [&mut a, &mut b] {
        let root = app.world_mut().spawn(ToastContainer).id();
        app.add_systems(Update, notices::post_activity.after(projection::sync));
        app.update();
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
        session.push(next.clone()).unwrap();
        assert!(session.push(next.clone()).is_err());
        app.update();
        app.update();
        // Joining with the complete frame starts at its cursor.
        app.world_mut()
            .resource_mut::<Session>()
            .resync(next.clone())
            .unwrap();
        app.update();
        let history = app.world().get::<NoticeHistory>(root).unwrap();
        // A fault is named, never called offline.
        assert!(!history.recent().iter().any(|r| r.title.contains("offline")));
        for ending in [" · Ground Fault", "fault cleared"] {
            assert_eq!(
                history
                    .recent()
                    .iter()
                    .filter(|r| r.title.ends_with(ending))
                    .count(),
                1,
                "{ending}"
            );
        }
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
    snapshot.interface_version = Company::INTERFACE_VERSION + 1;
    let error = client.resync(snapshot.clone()).unwrap_err();
    assert!(error.contains(&format!("expected {}", Company::INTERFACE_VERSION)));
    assert!(client.latest().is_none());
    snapshot.interface_version = Company::INTERFACE_VERSION;
    let mut filtered: Snapshot = serde_json::from_value(n.snapshot_for(|id| id == 1)).unwrap();
    assert_eq!(filtered.sites.len(), 1);
    assert_eq!(filtered.company.station_count, snapshot.sites.len());
    client.resync(filtered.clone()).unwrap();
    let mut paid = filtered.clone();
    paid.sites[0].property.prepaid_parts.push(u64::MAX);
    assert!(client.resync(paid).is_err());
    filtered.company.station_count = 0;
    assert!(client.resync(filtered).is_err());
    client.resync(snapshot).unwrap();
    let before = client.latest().unwrap().tick;
    n.step();
    let mut update = frame(&mut n);
    update.interface_version = Company::INTERFACE_VERSION + 1;
    assert!(client.push(update.clone()).is_err());
    assert_eq!(client.latest().unwrap().tick, before);
    update.interface_version = Company::INTERFACE_VERSION;
    client.push(update).unwrap();
}

#[test]
fn a_company_frame_requires_the_version_and_complete_station_state() {
    let mut company = Company::new(vec![Config::new(1, Layout::Express)]).unwrap();
    company.step();
    let initial: Snapshot = serde_json::from_value(company.snapshot_for(|_| true)).unwrap();
    let mut client = Session::default();
    client.resync(initial).unwrap();
    company.step();
    let current = company.snapshot_for(|_| true);
    for (parent, field) in [
        ("", "interface_version"),
        ("", "company"),
        ("/company", "activity"),
        ("/sites/0", "installation"),
        ("/sites/0", "property"),
        ("/sites/0", "weather"),
        ("/sites/0/weather", "forecast"),
        ("/sites/0", "import_limits"),
        ("/sites/0", "period"),
        ("/sites/0", "phases"),
        ("/sites/0", "voltage"),
        ("/sites/0/property", "power_history"),
        ("/sites/0/property", "grid_events"),
        ("/sites/0/property", "tariff"),
        ("/sites/0/property", "radio"),
        ("/sites/0/property", "connector_demand"),
        ("/sites/0/property", "utilization"),
    ] {
        let mut invalid = current.clone();
        let obj = invalid
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap();
        assert!(obj.remove(field).is_some());
        let message = serde_json::from_value::<Snapshot>(invalid)
            .err()
            .unwrap()
            .to_string();
        assert!(message.contains(field), "{message}");
    }
    let mut station_only = Network::new(vec![Config::new(1, Layout::Express)]).unwrap();
    assert!(serde_json::from_value::<Snapshot>(station_only.snapshot_for(|_| true)).is_err());
    assert_eq!(client.latest().unwrap().tick, 1);
}

#[test]
fn reboot_refusal_can_arrive_with_the_new_fault_but_cannot_confirm_it() {
    use crate::ui::feedback::Phase;
    use kwt_server::{CommandOutcome, CommandStatus as Status};

    let mut company = fixture();
    let first = frame(&mut company);
    let revision = first.sites[0].outlets[0].fault_revision;
    let mut session = Session::default();
    session.resync(first).unwrap();
    session.set_control(grant(1, true)).unwrap();
    for _ in 0..5 {
        session
            .act(
                1,
                Action::Reboot {
                    outlet: 0,
                    fault_revision: revision,
                },
            )
            .unwrap();
    }
    let batch = session.take_batch().unwrap();
    let ids: Vec<_> = batch.requests.iter().map(|request| request.id).collect();
    for _ in &ids {
        assert_eq!(session.feedback.pop().unwrap().phase, Phase::Waiting);
    }

    company.step();
    let mut replacement = frame(&mut company);
    replacement.sites[0].outlets[0].fault_revision += 1;
    session.feedback.frame(&replacement);
    let mut reply = CommandOutcome {
        tick: replacement.tick,
        event_cursor: replacement.event_cursor,
        status: Status::Rejected,
        reason: Some("fault changed".into()),
        arrival: None,
    };
    assert!(session.outcome(ids[0], reply.clone()));
    let refusal = session.feedback.pop().unwrap();
    assert_eq!(refusal.phase, Phase::Rejected);
    assert_eq!(refusal.detail, "fault changed");
    assert!(!session.outcome(ids[0], reply.clone()));
    for (id, status) in [(ids[1], Status::Applied), (ids[2], Status::Pending)] {
        assert!(!session.outcome(
            id,
            CommandOutcome {
                status,
                ..reply.clone()
            }
        ));
    }
    reply.tick -= 1;
    assert!(!session.outcome(ids[3], reply.clone()));
    replacement.tick += 1;
    session.feedback.frame(&replacement);
    reply.tick = replacement.tick;
    assert!(!session.outcome(ids[4], reply));
    assert!(session.feedback.pop().is_none());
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
    s.act(1, limit(60.)).unwrap();
    s.act(2, limit(40.)).unwrap();
    let batch = s.take_batch().unwrap();
    assert_eq!((batch.revision, batch.requests.len()), (4, 2));
    assert_ne!(batch.requests[0].id, batch.requests[1].id);
    assert_eq!(s.feedback.pop().unwrap().phase, Phase::Waiting);
    s.feedback.pop();
    let refusal = CommandOutcome {
        tick: n.tick(),
        event_cursor: n.network().event_cursor(),
        status: Status::Rejected,
        reason: Some("Permission changed".into()),
        arrival: None,
    };
    assert!(s.outcome(batch.requests[1].id, refusal.clone()));
    let reply = s.feedback.pop().unwrap();
    assert_eq!(
        (reply.site, reply.phase),
        (Some(SiteId(2)), Phase::Rejected)
    );
    assert_eq!(reply.detail, "Permission changed");
    assert!(!s.outcome(batch.requests[1].id, refusal.clone()));
    s.set_control(grant(5, false)).unwrap();
    assert!(!s.outcome(batch.requests[0].id, refusal.clone()));
    assert!(s.feedback.pop().is_none());
    s.set_control(grant(6, true)).unwrap();
    s.act(1, limit(60.)).unwrap();
    let id = s.take_batch().unwrap().requests[0].id;
    s.resync(frame(&mut n)).unwrap();
    s.set_control(grant(6, true)).unwrap();
    assert!(!s.outcome(id, refusal));
    assert_eq!(s.latest().unwrap().sites[0].outlets[0].limit, None);
}

#[test]
fn a_connected_clock_keeps_counting_past_the_solo_month_boundary() {
    let mut network = Company::with_epoch(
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
    view.company.day = view.clock.utc_day as u32;
    view.company.game.ledger.current_date = view.clock.utc.date_naive();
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
