use super::*;
use crate::{resources::*, systems::garage::Kit};
use kwt_company::company::Fact;
use kwt_server::{Command, CommandStatus, Config, HZ, Input, Network};
use serde_json::json;

fn station(id: u32, layout: kwt_server::Layout) -> Config {
    Config {
        arrivals_until: 0,
        ..Config::accelerated(id, layout)
    }
}

fn quiet() -> Company {
    let mut host = Company::new(vec![
        station(1, kwt_server::Layout::Express),
        station(2, kwt_server::Layout::FirstStreet),
    ])
    .unwrap();
    host.step();
    host
}

fn play(host: &mut Company, site: u32, action: Action) {
    let station = &host.network().sites[&site];
    let command = GameCommand::bind(
        host.network().id().clone(),
        site,
        station.site().installation,
        &station.observations().outlets,
        action,
    )
    .unwrap();
    host.apply_json(&serde_json::to_string(&command).unwrap())
        .unwrap();
}

fn join(host: &mut Company) -> Session {
    let snapshot = host.snapshot_for(|_| true);
    let frame: Snapshot = serde_json::from_str(&snapshot.to_string()).unwrap();
    let mut client = Session::default();
    client.resync(frame).unwrap();
    client
}

#[test]
fn one_controller_commits_the_actual_edited_property_and_ledger_on_both_clients() {
    let mut host = quiet();
    let mut client = join(&mut host);
    let mut viewer = join(&mut host);
    for (session, yours) in [(&mut client, true), (&mut viewer, false)] {
        session
            .set_control(Control {
                revision: 9,
                owner: Some("Alex".into()),
                yours,
                requested_by: None,
                waiting: false,
            })
            .unwrap();
    }
    let cash = host.game().cash;
    let upgrade = Action::Upgrade {
        id: UpgradeId::DynamicPricing,
    };
    assert!(viewer.act(1, upgrade.clone()).is_err());
    client.act(1, upgrade.clone()).unwrap();
    assert_eq!(host.game().cash, cash);
    let batch = client.take_batch().unwrap();
    assert_eq!(batch.revision, 9);
    let intent = serde_json::to_value(&batch.requests[0].intent).unwrap();
    host.apply_json(&intent["command"].to_string()).unwrap();
    assert!(host.apply_json(&intent["command"].to_string()).is_err());
    assert_eq!(
        host.game().cash,
        cash - SiteUpgrades::get_cost(UpgradeId::DynamicPricing)
    );
    let tile = (2, 1);
    let build = |tool| Action::Build {
        tool,
        tile,
        kit: Kit::default(),
    };
    play(&mut host, 1, build(BuildTool::Sell));
    assert!(
        host.play(&GameCommand {
            network_id: host.network().id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: build(BuildTool::Sell)
        })
        .is_err()
    );
    play(&mut host, 1, build(BuildTool::ChargerDCFC50));
    play(
        &mut host,
        1,
        Action::Operate {
            input: Input::Limit {
                outlet: 1,
                kw: Some(22.5),
                until: None,
            },
        },
    );
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::EnergyPrice,
            decrease: false,
        },
    );
    host.step();
    let saved = host.checkpoint().unwrap();
    assert!(Network::restore(&saved).is_err());
    drop(host);
    let mut resumed = Company::restore(&saved).unwrap();
    let late = join(&mut resumed);
    let latest = late.latest().unwrap();
    assert_eq!(latest.sites[0].installation, 2);
    assert_eq!(latest.sites[0].outlets[1].pad, tile);
    assert_eq!(latest.sites[0].outlets[1].rating, 50.);
    assert_eq!(latest.sites[0].outlets[1].limit, Some(22.5));
    assert!(latest.sites[0].property.upgrades.has_dynamic_pricing);
    assert_eq!(latest.sites[1].installation, 0);
    for session in [client, viewer] {
        let mut session = session;
        session.push(latest.clone()).unwrap();
        let game = &session.latest().unwrap().company.game;
        assert!(game.ledger.is_balanced());
        assert_eq!(
            (game.ledger.cash_balance() * rust_decimal::Decimal::from(100)).round(),
            latest.cash_cents.into()
        );
        assert_eq!(game.cash, resumed.game().cash);
    }
}

#[test]
fn hud_and_trusted_commands_share_one_physical_history() {
    use kwt_server::{CommandStatus::*, Transition};

    let id = NetworkId::new("fleet-west").unwrap();
    let mut host = Company::with_id(
        id.clone(),
        vec![Config {
            arrivals_until: HZ,
            ..Config::accelerated(1, kwt_server::Layout::Express)
        }],
    )
    .unwrap();
    for _ in 0..720 {
        host.step();
    }
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let mut player = join(&mut host);
    player
        .set_control(Control {
            revision: 1,
            owner: Some("Operator".into()),
            yours: true,
            requested_by: None,
            waiting: false,
        })
        .unwrap();
    let initial = player.latest().unwrap();
    let after = initial.event_cursor;
    let outlet = &initial.sites[0].outlets[0];
    let charger = outlet.charger_id;
    let session = outlet.contact.as_ref().unwrap().session.unwrap();
    assert!(outlet.kw > 60.);
    player
        .act(
            1,
            Action::Operate {
                input: Input::Limit {
                    outlet: 0,
                    kw: Some(60.),
                    until: None,
                },
            },
        )
        .unwrap();
    let batch = player.take_batch().unwrap();
    let wire = serde_json::to_value(&batch.requests[0].intent).unwrap()["command"].clone();
    assert_eq!(wire["network_id"], "fleet-west");
    assert_eq!(wire["charger_id"], json!(charger));
    for (field, bad) in [
        ("network_id", json!("another")),
        ("charger_id", json!(null)),
        ("charger_id", json!({"location":1, "serial":2})),
    ] {
        let mut wrong = wire.clone();
        wrong[field] = bad;
        let result = host.execute_json(&wrong.to_string()).unwrap();
        assert_eq!(result.status, Rejected);
        assert_eq!(result.event_cursor, after);
    }
    let from_game = host.execute_json(&wire.to_string()).unwrap();
    let from_api = twin.execute(&Command::Operate {
        network_id: id.clone(),
        operation: Operation::Limit {
            charger,
            kw: Some(60.),
            until: None,
        },
    });
    assert_eq!(from_game.status, Applied);
    assert_eq!(from_game, from_api);
    host.step();
    twin.step();
    let changes = host.network().events_since(after).unwrap();
    assert_eq!(changes, twin.network().events_since(after).unwrap());
    assert!(changes.events.iter().any(|e| matches!(e.event, Transition::MeterUpdated(m) if m.session == session && m.power_kw == 60.)));
    let update = host.snapshot_since(after, |_| true).unwrap();
    player
        .push(serde_json::from_value(update).unwrap())
        .unwrap();
    assert_eq!(player.latest().unwrap().event_cursor, changes.through);
    assert_eq!(player.latest().unwrap().sites[0].outlets[0].kw, 60.);

    // A trusted tariff change must appear in the game and the next HUD
    // adjustment must start from that same price.
    let mut tariff = host.network().sites[&1].site().pricing.clone();
    tariff.flat.price_kwh = 0.80;
    let price = Command::Operate {
        network_id: id,
        operation: Operation::SetTariff {
            location: SiteId(1),
            tariff: tariff.clone(),
        },
    };
    assert_eq!(host.execute(&price).status, Applied);
    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let rejoined = join(&mut restored);
    let site = &rejoined.latest().unwrap().sites[0].property;
    assert_eq!(site.strategy.pricing, tariff);
    play(
        &mut restored,
        1,
        Action::Strategy {
            control: StrategyControl::EnergyPrice,
            decrease: true,
        },
    );
    let history = restored.network().events_since(changes.through).unwrap();
    assert_eq!(history.events.len(), 2);
    assert_eq!(history.events[0].event, Transition::TariffChanged(tariff));
    assert!(
        matches!(&history.events[1].event, Transition::TariffChanged(t) if (t.flat.price_kwh - 0.75).abs()<1e-5)
    );
    assert_eq!(
        restored
            .network()
            .outlet(charger)
            .unwrap()
            .contact
            .as_ref()
            .unwrap()
            .session,
        Some(session)
    );
}

#[test]
fn admission_feedback_waits_for_the_exact_physical_contact_even_if_reply_is_late() {
    use crate::ui::feedback::Phase;
    let mut host = Company::new(vec![Config {
        supervised: true,
        random_faults: false,
        arrivals_until: HZ,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..1800 {
        host.step();
        if host.network().sites[&1].observations().outlets[0].awaiting_admission {
            break;
        }
    }
    let mut early = join(&mut host);
    let mut late = join(&mut host);
    let mut replaced = join(&mut host);
    let frame = early.latest().unwrap();
    let after = frame.event_cursor;
    let contact = frame.sites[0].outlets[0].contact.clone().unwrap();
    let mut command = None;
    for client in [&mut early, &mut late, &mut replaced] {
        client
            .set_control(Control {
                revision: 1,
                yours: true,
                owner: Some("Local".into()),
                requested_by: None,
                waiting: false,
            })
            .unwrap();
        client
            .act(
                1,
                Action::Operate {
                    input: Input::Admission {
                        visit: contact.visit.clone(),
                        attempt: contact.attempt.number,
                        outlet: 0,
                        allow: true,
                    },
                },
            )
            .unwrap();
        let mut batch = client.take_batch().unwrap();
        assert_eq!(batch.requests.len(), 1);
        assert_eq!(batch.requests[0].id, 1);
        assert_eq!(client.feedback.pop().unwrap().phase, Phase::Waiting);
        let super::Intent::Command(c) = batch.requests.pop().unwrap().intent else {
            panic!()
        };
        command = Some(c);
    }
    let outcome = host.execute_game(command.as_ref().unwrap());
    assert_eq!(outcome.status, CommandStatus::Pending);
    assert!(early.outcome(1, outcome.clone()));
    assert_eq!(early.feedback.pop().unwrap().phase, Phase::Pending);
    let mut different = contact.clone();
    different.attempt.number += 1;
    early.feedback.observe(
        after + 1,
        &kwt_server::Transition::VehicleDisconnected(different),
    );
    assert!(early.feedback.pop().is_none());
    for _ in 0..4 {
        host.step();
    }
    let next: Snapshot =
        serde_json::from_value(host.snapshot_since(after, |_| true).unwrap()).unwrap();
    early.push(next.clone()).unwrap();
    late.push(next.clone()).unwrap();
    replaced.push(next.clone()).unwrap();
    // The result was observed, but the original receipt is still in flight.
    let mut replacement = next;
    replacement.sites[0].outlets[0].attempt += 1;
    replaced.feedback.frame(&replacement);
    assert!(!replaced.outcome(1, outcome.clone()));
    assert!(replaced.feedback.pop().is_none());
    assert!(late.feedback.pop().is_none());
    assert!(late.outcome(1, outcome.clone()));
    for client in [&mut early, &mut late] {
        let done = client.feedback.pop().unwrap();
        assert_eq!(done.phase, Phase::Applied);
        assert_eq!(done.detail, "Charging started");
        assert!(!client.outcome(1, outcome.clone()));
    }
}

#[test]
fn a_restored_client_rejects_a_skewed_day_at_utc_midnight() {
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-12-31T23:59:59Z".parse().unwrap(),
        vec![station(1, kwt_server::Layout::Express)],
    )
    .unwrap();
    for _ in 0..HZ {
        host.step();
    }
    let frame = host.snapshot_for(|_| true);
    let mut client = Session::default();
    client
        .resync(serde_json::from_value(frame.clone()).unwrap())
        .unwrap();
    let mut skewed = frame;
    skewed["company"]["day"] = json!(1);
    assert!(
        client
            .resync(serde_json::from_value(skewed).unwrap())
            .is_err()
    );
}

/// Two tabs retain the same station facts. Read state and live controls
/// belong only to the local HUD, even when the host restores the company.
#[test]
fn activity_is_scoped_persistent_and_read_locally_without_card_replay() {
    use crate::network::{notices, projection, tests::client};
    use crate::ui::{NoticeHistory, ToastContainer, ToastNotification};
    use bevy::prelude::*;
    fn attach(frame: Snapshot) -> (App, Entity) {
        let mut app = client(frame);
        let root = app.world_mut().spawn(ToastContainer).id();
        app.add_systems(Update, notices::post_activity.after(projection::sync));
        app.update();
        (app, root)
    }
    fn cards(app: &mut App) -> usize {
        let w = app.world_mut();
        w.query::<&ToastNotification>().iter(w).count()
    }
    let mut host = quiet();
    let initial = join(&mut host).latest().unwrap().clone();
    let (mut a, root_a) = attach(initial.clone());
    let (mut b, root_b) = attach(initial.clone());
    play(&mut host, 1, Action::Traffic);
    play(&mut host, 2, Action::Traffic);
    host.step();
    let checkpoint = host.checkpoint().unwrap();
    let scoped: Snapshot = serde_json::from_value(host.snapshot_for(|s| s == 1)).unwrap();
    assert!(scoped.company.activity.iter().all(|i| i.site != Some(2)));
    let mut frame: Snapshot =
        serde_json::from_value(host.snapshot_since(initial.event_cursor, |_| true).unwrap())
            .unwrap();
    let mut restored = Company::restore(&checkpoint).unwrap();
    assert_eq!(
        host.snapshot_for(|_| true)["company"]["activity"],
        restored.snapshot_for(|_| true)["company"]["activity"]
    );
    // Present an active demand alert without mutating private host history.
    let facts = &mut frame.company.activity;
    let alert = facts
        .iter_mut()
        .find(|i| i.site == Some(1) && matches!(i.event, Fact::Traffic(_)))
        .expect("site one's new traffic action");
    alert.event = Fact::Demand {
        cost: 400.,
        peak: 190.,
    };
    let count = frame.company.activity.len();
    assert!(count >= 2);
    for (app, root) in [(&mut a, root_a), (&mut b, root_b)] {
        let mut session = app.world_mut().resource_mut::<Session>();
        let mut bad = frame.clone();
        bad.company.activity[0].site = Some(42);
        assert!(session.push(bad).is_err());
        let mut bad = frame.clone();
        bad.company.activity[1].sequence = 0;
        assert!(session.push(bad).is_err());
        session.push(frame.clone()).unwrap();
        app.update();
        app.update();
        assert_eq!(cards(app), 1);
        let log = app.world().get::<NoticeHistory>(root).unwrap();
        assert_eq!(log.recent().len(), count);
        assert_eq!(log.unread(), 1);
    }
    a.world_mut()
        .get_mut::<NoticeHistory>(root_a)
        .unwrap()
        .read_all();
    b.world_mut().resource_mut::<Session>().select(2).unwrap();
    b.update();
    assert_eq!(b.world().get::<NoticeHistory>(root_b).unwrap().unread(), 1);
    for (app, root, unread) in [(&mut a, root_a, 0), (&mut b, root_b, 1)] {
        app.world_mut()
            .resource_mut::<Session>()
            .resync(frame.clone())
            .unwrap();
        app.update();
        assert_eq!(cards(app), 0);
        let log = app.world().get::<NoticeHistory>(root).unwrap();
        assert_eq!(log.recent().len(), count);
        assert_eq!(log.unread(), unread);
    }
    let (mut late, root) = attach(frame);
    assert_eq!(cards(&mut late), 0);
    assert_eq!(late.world().get::<NoticeHistory>(root).unwrap().unread(), 0);
    assert_eq!(
        late.world()
            .get::<NoticeHistory>(root)
            .unwrap()
            .recent()
            .len(),
        count
    );
    assert_eq!(host.snapshot_for(|_| true), restored.snapshot_for(|_| true));
}

#[test]
fn a_late_join_projects_measured_power_demand_and_radio() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..3000 {
        host.step();
        if host.network().sites[&1].observations().outlets[0].kw > 10. {
            break;
        }
    }

    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let source = host.network().sites[&1].site().clone();
    let mut frame = join(&mut restored).latest().unwrap().clone();
    // The view takes each cabinet's link from the site's radio.
    frame.sites[0].property.radio.internet_down = true;
    let power_history = frame.sites[0].property.power_history.clone();
    let mut client = crate::network::tests::client(frame);
    let mut units = client.world_mut().query::<&crate::components::Charger>();
    let links: Vec<_> = units.iter(client.world()).map(|c| c.link).collect();
    assert_eq!(links, [kwt_engine::rf::LinkState::Offline; 2]);
    let view = client
        .world()
        .resource::<MultiSiteManager>()
        .active_site()
        .unwrap();
    assert_eq!(view.rf_environment.coverage(), source.radio.coverage());
    assert_eq!(view.power_history, power_history);
    assert_eq!(view.charger_utilization, source.utilization);
    assert_eq!(view.demand_state.connectors, source.connector_demand);
    assert_eq!(view.utility_meter.net_bill(), source.meter.net_bill());
}

#[test]
fn service_feedback_resolves_a_window_missed_before_departure() {
    use crate::ui::feedback::Phase;
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut game = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let mut units = game.network().equipment().map(|unit| unit.id);
    let (charger, urgent) = (units.next().unwrap(), units.next().unwrap());
    drop(units);
    game.configure_scenario(Scenario {
        faults: [charger, urgent]
            .map(|charger| ScheduledFault {
                tick: 1,
                charger,
                fault: FaultType::GroundFault,
            })
            .into(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 8 * HZ,
            travel_ticks: 3 * HZ,
            repair_ticks: 3 * HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    game.step();
    let incident = game.network().sites[&1].incident(0).unwrap();
    let mut session = join(&mut game);
    session
        .set_control(Control {
            revision: 1,
            owner: Some("Here".into()),
            yours: true,
            requested_by: None,
            waiting: false,
        })
        .unwrap();
    session
        .act(
            1,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
        )
        .unwrap();
    let mut batch = session.take_batch().unwrap();
    let id = batch.requests[0].id;
    let super::Intent::Command(c) = batch.requests.pop().unwrap().intent else {
        panic!()
    };
    assert_eq!(session.feedback.pop().unwrap().phase, Phase::Waiting);
    let outcome = game.execute_game(&c);
    assert_eq!(outcome.status, CommandStatus::Pending);
    assert!(session.outcome(id, outcome));
    assert_eq!(session.feedback.pop().unwrap().phase, Phase::Pending);
    // A more urgent host booking takes the rest of the shift.
    let ahead = game.network().sites[&1].incident(1).unwrap();
    let outcome = game.dispatch_repair(urgent, ahead, 200);
    assert_eq!(outcome.status, CommandStatus::Pending);
    game.step();
    let orders = &game.network().calendar.orders;
    let job = orders.values().find(|o| o.incident == incident).unwrap();
    assert_eq!((job.status, job.attempt), (Status::Reschedule, 0));
    let frame = join(&mut game).latest().unwrap().clone();
    session.push(frame).unwrap();
    let reply = session.feedback.pop().unwrap();
    assert_eq!(reply.phase, Phase::Rejected);
    assert!(reply.detail.contains("rescheduling"));
    assert!(session.feedback.pop().is_none());
}

#[test]
fn changing_an_unselected_station_refreshes_the_portfolio_and_site_perks() {
    let mut host = Company::new(vec![
        station(1, kwt_server::Layout::Express),
        station(2, kwt_server::Layout::Edison),
        station(3, kwt_server::Layout::FirstStreet),
    ])
    .unwrap();
    host.step();
    let frame = join(&mut host).latest().unwrap().clone();
    let mut client = super::tests::client(frame);
    play(
        &mut host,
        2,
        Action::Strategy {
            control: StrategyControl::IdleFee,
            decrease: false,
        },
    );
    play(
        &mut host,
        3,
        Action::Strategy {
            control: StrategyControl::Maintenance,
            decrease: false,
        },
    );
    host.step();
    let next = join(&mut host).latest().unwrap().clone();
    client
        .world_mut()
        .resource_mut::<Session>()
        .push(next)
        .unwrap();
    client.update();
    let sites = client.world().resource::<MultiSiteManager>();
    assert_eq!(sites.viewed_site_id, Some(SiteId(1)));
    assert_eq!(
        sites
            .get_site(SiteId(1))
            .unwrap()
            .service_strategy
            .idle_fee_min,
        0.5
    );
    assert_eq!(
        sites
            .get_site(SiteId(2))
            .unwrap()
            .service_strategy
            .idle_fee_min,
        0.55
    );
    assert_eq!(
        sites
            .get_site(SiteId(3))
            .unwrap()
            .service_strategy
            .maintenance_investment,
        15.
    );
    assert_eq!(
        host.network().sites[&2].site().policy.traffic_multiplier,
        CharacterKind::Mallard.walk_in_multiplier()
    );
    assert_eq!(
        host.network().sites[&3]
            .site()
            .policy
            .demand_charge_multiplier,
        CharacterKind::Raccoon.demand_charge_multiplier()
    );
}
