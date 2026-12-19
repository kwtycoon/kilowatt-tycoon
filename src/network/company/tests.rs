use super::*;
use crate::network::{Control, Session, Snapshot};

fn station(id: u32, layout: kwt_server::Layout) -> Config {
    Config {
        arrivals_until: 0,
        ..Config::new(id, layout)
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
    let station = &host.network.sites[&site];
    let command = GameCommand::bind(
        host.network.id().clone(),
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
    let cash = host.campaign.game.cash;
    let upgrade = Action::Upgrade {
        id: UpgradeId::DynamicPricing,
    };
    assert!(viewer.act(1, upgrade.clone()).is_err());
    client.act(1, upgrade.clone()).unwrap();
    assert_eq!(host.campaign.game.cash, cash);
    let (revision, intents) = client.take_intents().unwrap();
    assert_eq!(revision, 9);
    let intent = serde_json::to_value(&intents[0]).unwrap();
    host.apply_json(&intent["command"].to_string()).unwrap();
    assert!(host.apply_json(&intent["command"].to_string()).is_err());
    assert_eq!(
        host.campaign.game.cash,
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
            network_id: host.network.id().clone(),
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
    assert!(
        latest.sites[0]
            .property
            .as_ref()
            .unwrap()
            .upgrades
            .has_dynamic_pricing
    );
    assert_eq!(latest.sites[1].installation, 0);
    for session in [client, viewer] {
        let mut session = session;
        session.push(latest.clone()).unwrap();
        let game = &session.latest().unwrap().company.as_ref().unwrap().game;
        assert!(game.ledger.is_balanced());
        assert_eq!(accounts::balance(game), latest.cash_cents);
        assert_eq!(game.cash, resumed.campaign.game.cash);
    }
}

#[test]
fn heroes_travel_and_complete_an_authorized_repair_across_restore() {
    let mut host = quiet();
    let begin = host.campaign.heroes[&1].position;
    host.apply(&Command::Site {
        site: 1,
        input: Input::Fault { outlet: 0 },
    })
    .unwrap();
    host.step();
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Cart { outlet: 0 },
        },
    );
    play(
        &mut host,
        2,
        Action::Hero {
            order: Order::Guard { outlet: 0 },
        },
    );
    for _ in 0..60 {
        host.step();
    }
    assert_ne!(host.campaign.heroes[&1].position, begin);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..1500 {
        host.step();
        twin.step();
    }
    assert_eq!(
        host.campaign.heroes[&1].position,
        twin.campaign.heroes[&1].position
    );
    assert_eq!(
        host.campaign.heroes[&2].assignment.activity,
        HeroActivity::Guarding
    );
    assert_eq!(
        host.campaign.sites.owned_sites[&SiteId(1)].parts_cart.stop,
        CartStop::Bay((2, 1))
    );
    let incident = host.network.sites[&1].incident(0).unwrap();
    let before = host.campaign.game.cash;
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Repair {
                outlet: 0,
                incident,
                price: before,
            },
        },
    );
    for _ in 0..600 {
        host.step();
        if host.campaign.heroes[&1].assignment.activity == HeroActivity::Repairing {
            break;
        }
    }
    assert_eq!(
        host.campaign.heroes[&1].assignment.activity,
        HeroActivity::Repairing
    );
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let cursor = host.network.event_cursor();
    let mut repaired_at = None;
    for _ in 0..900 {
        host.step();
        resumed.step();
        if repaired_at.is_none() && host.network.sites[&1].incident(0).is_none() {
            repaired_at = Some(host.tick());
            // The repair is visible to subscribers and a checkpoint before
            // any further engine step.
            let data = resumed.checkpoint().unwrap();
            resumed = Company::restore(&data).unwrap();
        }
    }
    let repairs = host.network.events_since(cursor).unwrap();
    assert_eq!(repairs, resumed.network.events_since(cursor).unwrap());
    let cleared: Vec<_> = repairs
        .events
        .iter()
        .filter_map(|e| {
            matches!(e.event, kwt_server::Transition::FaultCleared { .. }).then_some(e.tick)
        })
        .collect();
    assert_eq!(cleared, vec![repaired_at.unwrap()]);
    assert_eq!(host.network.sites[&1].incident(0), None);
    assert!(host.campaign.game.cash < before);
    assert_eq!(resumed.campaign.game.cash, host.campaign.game.cash);
    assert_eq!(
        host.network.accounts.postings,
        resumed.network.accounts.postings
    );
    assert_eq!(
        host.campaign.heroes[&2].assignment.activity,
        HeroActivity::Guarding
    );
}

#[test]
fn new_day_continues_occupied_visit_and_posts_each_sale_once() {
    let mut host = Company::new(vec![Config {
        start: 86372,
        utc_start: 86372,
        arrivals_until: HZ,
        ..Config::new(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..720 {
        host.step();
    }
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..1800 {
        host.step();
        twin.step();
    }
    assert_eq!(host.campaign.day, 2);
    assert_eq!(host.campaign.game.daily_history.records.len(), 1);
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert_eq!(
        host.campaign.game.sessions_completed,
        twin.campaign.game.sessions_completed
    );
    assert_eq!(host.campaign.game.cash, twin.campaign.game.cash);
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
    assert_eq!(
        host.network.sites[&1].observations(),
        twin.network.sites[&1].observations()
    );
}

#[test]
fn cost_plus_controls_can_meet_but_never_invert_the_price_bounds() {
    use StrategyControl::{CostPlusCeiling, CostPlusFloor, PricingMode};

    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::DynamicPricing,
        },
    );
    let adjust = |host: &mut Company, control, decrease| {
        host.play(&GameCommand {
            network_id: host.network.id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: Action::Strategy { control, decrease },
        })
    };
    for _ in 0..2 {
        adjust(&mut host, PricingMode, false).unwrap();
    }
    for _ in 0..6 {
        adjust(&mut host, CostPlusFloor, false).unwrap();
    }
    for _ in 0..5 {
        adjust(&mut host, CostPlusCeiling, true).unwrap();
    }
    assert!(adjust(&mut host, CostPlusCeiling, true).is_err());
    assert!(adjust(&mut host, CostPlusFloor, false).is_err());
    host.step();
    let site = host.network.sites[&1].site();
    assert_eq!(site.pricing.flat.price_kwh, 0.45);
    assert_eq!(site.pricing.effective_price(0., &site.tariff, 0.), 0.50);
}

#[test]
fn player_commands_cannot_issue_server_or_scenario_operations() {
    let mut host = quiet();
    for command in [
        Command::Drain,
        Command::Site {
            site: 1,
            input: Input::Fault { outlet: 0 },
        },
    ] {
        assert!(
            host.apply_json(&serde_json::to_string(&command).unwrap())
                .is_err()
        );
    }
    for input in [
        Input::Fault { outlet: 0 },
        Input::Jam { outlet: 0 },
        Input::Price { price: 2. },
        Input::ZoneChange { seconds: 1 },
    ] {
        let value = GameCommand {
            network_id: host.network.id().clone(),
            charger_id: None,
            site: 1,
            installation: 0,
            action: Action::Operate { input },
        };
        assert!(
            host.apply_json(&serde_json::to_string(&value).unwrap())
                .is_err()
        );
    }
    assert!(!host.network.draining);
}

#[test]
fn hud_and_trusted_commands_share_one_physical_history() {
    use kwt_server::{CommandStatus::*, Transition};

    let id = NetworkId::new("fleet-west").unwrap();
    let mut host = Company::with_id(
        id.clone(),
        vec![Config {
            arrivals_until: HZ,
            ..Config::new(1, kwt_server::Layout::Express)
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
    let (_, intents) = player.take_intents().unwrap();
    let wire = serde_json::to_value(&intents[0]).unwrap()["command"].clone();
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
    let changes = host.network.events_since(after).unwrap();
    assert_eq!(changes, twin.network.events_since(after).unwrap());
    assert!(changes.events.iter().any(|e| matches!(e.event, Transition::MeterUpdated(m) if m.session == session && m.power_kw == 60.)));
    let update = host.snapshot_since(after, |_| true).unwrap();
    player
        .push(serde_json::from_value(update).unwrap())
        .unwrap();
    assert_eq!(player.latest().unwrap().event_cursor, changes.through);
    assert_eq!(player.latest().unwrap().sites[0].outlets[0].kw, 60.);

    // A trusted tariff change must appear in the game and the next HUD
    // adjustment must start from that same price.
    let mut tariff = host.network.sites[&1].site().pricing.clone();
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
    let site = &restored.campaign.sites.owned_sites[&SiteId(1)];
    assert_eq!(site.service_strategy.pricing, tariff);
    play(
        &mut restored,
        1,
        Action::Strategy {
            control: StrategyControl::EnergyPrice,
            decrease: true,
        },
    );
    let history = restored.network.events_since(changes.through).unwrap();
    assert_eq!(history.events.len(), 2);
    assert_eq!(history.events[0].event, Transition::TariffChanged(tariff));
    assert!(
        matches!(&history.events[1].event, Transition::TariffChanged(t) if (t.flat.price_kwh - 0.75).abs()<1e-5)
    );
    assert_eq!(
        restored
            .network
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
fn a_rebuilt_cabinet_has_its_own_heads_and_never_inherits_a_hero_order() {
    use kwt_server::{ConnectorStandard, Transition};
    let mut host = quiet();
    let station = &host.network.sites[&1];
    let outlets = &station.observations().outlets;
    let old = outlets[1].equipment();
    let order = GameCommand::bind(
        host.network.id().clone(),
        1,
        0,
        outlets,
        Action::Hero {
            order: Order::Guard { outlet: 1 },
        },
    )
    .unwrap();
    host.play(&order).unwrap();
    let cursor = host.network.event_cursor();
    let before = host.tick();
    play(
        &mut host,
        1,
        Action::Build {
            tool: BuildTool::Sell,
            tile: old.pad,
            kit: Kit::default(),
        },
    );
    play(
        &mut host,
        1,
        Action::Build {
            tool: BuildTool::ChargerDCFC150,
            tile: old.pad,
            kit: Kit {
                wiring: Wiring::Mixed,
                finish: 2,
                swivel: true,
            },
        },
    );
    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.tick(), before);
    let session = join(&mut restored);
    let site = &session.latest().unwrap().sites[0];
    let outlet = &site.outlets[1];
    assert_eq!(outlet.finish, 2);
    assert_eq!(
        outlet.leads,
        [ConnectorStandard::Ccs1, ConnectorStandard::Nacs]
    );
    assert_ne!(outlet.charger_id, old.id);
    assert_ne!(outlet.connector_id(1), Some(old.connectors[1].0));
    let events = restored.network.events_since(cursor).unwrap().events;
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[1].event,
        Transition::ChargerInstalled(outlet.equipment())
    );
    let mut stale = order;
    stale.installation = site.installation;
    assert_eq!(
        restored.execute_game(&stale).status,
        CommandStatus::Rejected
    );
    for _ in 0..600 {
        restored.step();
    }
    assert_eq!(
        restored.campaign.heroes[&1].assignment.activity,
        HeroActivity::Idle
    );
}

#[test]
fn game_and_host_dispatch_use_the_same_calendar_and_charge_one_repair() {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut game = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = game.network.equipment().next().unwrap().id;
    game.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 1,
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
    game.step();
    let incident = game.network.sites[&1].incident(0).unwrap();
    let mut host = Company::restore(&game.checkpoint().unwrap()).unwrap();
    let command = GameCommand::bind(
        game.network.id().clone(),
        1,
        0,
        &game.network.sites[&1].observations().outlets,
        Action::Dispatch {
            outlet: 0,
            incident,
        },
    )
    .unwrap();
    assert_eq!(game.execute_game(&command).status, CommandStatus::Pending);
    assert_eq!(
        host.dispatch_repair(charger, incident, 1).status,
        CommandStatus::Pending
    );
    assert!(game.play(&command).is_err());
    assert_eq!(
        game.network.calendar.orders.values().next().unwrap().status,
        Status::Approved
    );
    for tick in 1..120 * HZ {
        game.step();
        host.step();
        if tick == 10 * HZ {
            host = Company::restore(&host.checkpoint().unwrap()).unwrap();
        }
    }
    assert_eq!(
        game.network.calendar.orders.values().next().unwrap().status,
        Status::Resolved
    );
    let metrics = game.business_report();
    assert_eq!(metrics, host.business_report());
    assert_eq!(game.campaign.game.daily_history.current_day.dispatches, 1);
    assert_eq!(metrics.technician.travel_ticks, 3 * HZ);
    assert_eq!(metrics.repair_cost_cents, 20025);
    assert_eq!(
        game.network.accounts.postings,
        host.network.accounts.postings
    );
    let cash = game.network.accounts.cash_cents;
    assert_eq!(metrics, game.business_report());
    assert_eq!(cash, game.network.accounts.cash_cents);
}
