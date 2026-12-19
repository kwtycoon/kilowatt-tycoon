use super::*;
use crate::Snapshot;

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

fn frame(host: &mut Company) -> Snapshot {
    serde_json::from_str(&host.snapshot_for(|_| true).to_string()).unwrap()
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
        ..Config::accelerated(1, kwt_server::Layout::Express)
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
    let session = frame(&mut restored);
    let site = &session.sites[0];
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
fn reboot_cannot_clear_a_later_fault_without_a_technician_ticket() {
    use kwt_server::{FaultType, Scenario, ScheduledFault};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    let fault = |tick, fault| ScheduledFault {
        tick,
        charger,
        fault,
    };
    host.configure_scenario(Scenario {
        faults: [
            fault(1, FaultType::CommunicationError),
            fault(3, FaultType::CommunicationError),
            fault(32 * HZ, FaultType::FirmwareFault),
        ]
        .into(),
        ..Default::default()
    })
    .unwrap();
    let reboot = |host: &Company| {
        let s = &host.network.sites[&1];
        let outlets = &s.observations().outlets;
        assert_eq!(s.incident(0), None);
        GameCommand::bind(
            host.network.id().clone(),
            1,
            s.site().installation,
            outlets,
            Action::Reboot {
                outlet: 0,
                fault_revision: outlets[0].fault_revision,
            },
        )
        .unwrap()
    };

    host.step();
    let first = reboot(&host);
    assert_eq!(host.execute_game(&first).status, CommandStatus::Applied);
    host.step();
    host.step();
    let second = reboot(&host);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(
        host.execute_game(&second).reason.as_deref(),
        Some("reset on cooldown")
    );
    for _ in 0..31 * HZ {
        host.step();
    }
    assert_eq!(
        host.execute_game(&first).reason.as_deref(),
        Some("fault changed")
    );
    assert_eq!(host.execute_game(&second).status, CommandStatus::Applied);
    for _ in 0..HZ {
        host.step();
    }
    assert_eq!(
        host.execute_game(&second).reason.as_deref(),
        Some("fault changed")
    );
    let hard = reboot(&host);
    assert_eq!(host.execute_game(&hard).status, CommandStatus::Applied);
    let s = &host.network.sites[&1];
    let c = s.world().get::<Charger>(s.entity(0).unwrap()).unwrap();
    assert_eq!(c.current_fault, None);
    use kwt_engine::charger::RemoteAction;
    assert!(c.is_on_cooldown(RemoteAction::HardReboot));
    assert!(c.is_on_cooldown(RemoteAction::SoftReboot));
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
    for company in [&mut game, &mut host] {
        let restored = Company::restore(&company.checkpoint().unwrap()).unwrap();
        let job = restored.network.calendar.orders.values().next().unwrap();
        assert_eq!(job.charger_id, charger);
        assert_eq!(job.invoice_cents, Some(metrics.repair_cost_cents));
    }
    let ledger = &game.campaign.game.ledger;
    let totals = ledger.daily_totals(ledger.current_date);
    assert_eq!(
        (
            totals.repair_parts,
            totals.repair_labor,
            totals.warranty_recovery
        ),
        (200., 0.25, 0.)
    );
    assert_eq!(
        game.network.accounts.postings,
        host.network.accounts.postings
    );
    let cash = game.network.accounts.cash_cents;
    assert_eq!(metrics, game.business_report());
    assert_eq!(cash, game.network.accounts.cash_cents);
}

#[test]
fn each_visit_rounds_its_own_invoice_across_restarts() {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    let interval = 80 * HZ;
    host.configure_scenario(Scenario {
        faults: (0..3)
            .map(|index| ScheduledFault {
                tick: 1 + index * interval,
                charger,
                fault: FaultType::GroundFault,
            })
            .collect(),
        technician: Some(TechnicianPlan {
            available_from: 1,
            available_until: 4 * interval,
            travel_ticks: 0,
            repair_ticks: HZ as u32,
        }),
        ..Default::default()
    })
    .unwrap();
    let opening = accounts::balance(&host.campaign.game);
    for visit in 1..=3 {
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        play(
            &mut host,
            1,
            Action::Dispatch {
                outlet: 0,
                incident,
            },
        );
        for _ in 1..interval {
            host.step();
        }
        let job = host
            .network
            .calendar
            .orders
            .values()
            .find(|order| order.incident == incident)
            .unwrap();
        assert_eq!(job.status, Status::Resolved);
        // Each second costs $150/3600. Three independent invoices are 12 cents,
        // even though rounding their cumulative labour would give 13 cents.
        assert_eq!(job.invoice_cents, Some(20_004), "visit {visit}");
        let expected = visit * 20_004;
        assert_eq!(host.business_report().repair_cost_cents, expected);
        assert_eq!(accounts::balance(&host.campaign.game), opening - expected);
        assert_eq!(host.network.accounts.cash_cents, opening - expected);
        host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    }
}

#[test]
fn idle_charge_uses_the_completed_visits_rate_once_across_restore() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..3600 {
        host.step();
        if host.network.sites[&1].observations().outlets[0]
            .sale
            .is_some()
        {
            break;
        }
    }
    let read = |c: &Company| {
        let station = &c.network.sites[&1];
        let unit = station
            .world()
            .get::<Charger>(station.entity(0).unwrap())
            .unwrap();
        (
            unit.idle.unwrap(),
            unit.total_revenue,
            unit.total_energy_delivered_kwh,
        )
    };
    let (open, revenue, kwh) = read(&host);
    assert_eq!(open.end, None);
    assert_eq!(open.per_minute, 0.50);
    let cash = accounts::balance(&host.campaign.game);
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::IdleFee,
            decrease: false,
        },
    );
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..600 {
        host.step();
        twin.step();
    }
    let (closed, total, last_kwh) = read(&host);
    let seconds = closed.end.unwrap() - open.start;
    let cents = (seconds * 50. / 60.).round() as i64;
    assert!(cents > 0);
    assert_eq!(accounts::balance(&host.campaign.game), cash + cents);
    assert_eq!(total, revenue + cents as f32 / 100.);
    assert_eq!(
        host.network.sites[&1].observations().outlets[0].revenue,
        total
    );
    let history = frame(&mut host);
    let fees: Vec<_> = history
        .company
        .as_ref()
        .unwrap()
        .activity
        .iter()
        .filter_map(|a| {
            if let Fact::IdleFee { fee, .. } = a.event {
                Some(fee)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(fees, vec![cents as f32 / 100.]);
    assert_eq!(kwh, last_kwh);
    assert_eq!(read(&host), read(&twin));
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert_eq!(host.network.sites[&1].observations().outlets[0].receipts, 1);
    let mut rejoin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    rejoin.step();
    assert_eq!(accounts::balance(&rejoin.campaign.game), cash + cents);
}

#[test]
fn utc_midnight_attributes_one_open_charge_across_site_clocks_and_restore() {
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-12-31T23:59:32Z".parse().unwrap(),
        vec![
            Config {
                utc_offset_seconds: Some(-18000),
                arrivals_until: HZ,
                ..Config::accelerated(1, kwt_server::Layout::Express)
            },
            Config {
                utc_offset_seconds: Some(19800),
                ..station(2, kwt_server::Layout::FirstStreet)
            },
        ],
    )
    .unwrap();
    for _ in 0..28 * HZ - 1 {
        host.step();
    }
    assert_eq!(host.campaign.day, 1);
    let ledger = &host.campaign.game.ledger;
    assert_eq!(ledger.current_date.to_string(), "2027-12-31");
    assert_eq!(ledger.date_label(ledger.journal[0].date), "12/31");
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    host.step();
    resumed.step();
    assert_eq!(host.network.clock().utc_day, 2);
    assert_eq!(host.campaign.day, 2);
    assert_eq!(
        host.campaign.game.ledger.current_date.to_string(),
        "2028-01-01"
    );
    let record = &host.campaign.game.daily_history.records[0];
    assert_eq!((record.year, record.month, record.day), (2027, 12, 31));
    let energy = record.energy;
    assert!(
        energy.open > 0. && (energy.vehicle - energy.open).abs() < 1e-4,
        "{energy:?}"
    );
    assert!((energy.seconds - 56.).abs() < 1e-4);
    assert_eq!(
        energy,
        resumed.campaign.game.daily_history.records[0].energy
    );
    assert!(
        host.network
            .sites
            .values()
            .all(|s| s.closed_periods().is_empty())
    );
    resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..60 * HZ {
        host.step();
        resumed.step();
    }
    let settled = host.campaign.game.daily_history.records[0].energy;
    assert_eq!(
        settled,
        resumed.campaign.game.daily_history.records[0].energy
    );
    assert_eq!(settled.vehicle, energy.vehicle);
    assert!(
        settled.open < 1e-4 && (settled.vehicle - settled.settled).abs() < 1e-4,
        "{settled:?}"
    );
    assert_eq!(resumed.campaign.game.sessions_completed, 1);
}

#[test]
fn game_traffic_setting_survives_restore_and_changes_only_future_arrivals() {
    use kwt_server::{Layout, TrafficProfile, TrafficSettings};
    let config = Config {
        traffic_profile: TrafficProfile::Custom(TrafficSettings {
            arrivals_per_day: Some(86400.),
            hourly_weights: [1.; 24],
            ..Default::default()
        }),
        ..Config::new(1, Layout::Express)
    };
    let mut host = Company::new(vec![config]).unwrap();
    host.step();
    assert_eq!(host.network.sites[&1].observations().arrivals, 1);
    play(&mut host, 1, Action::Traffic);
    let mut host = Company::restore(&host.checkpoint().unwrap()).unwrap();
    assert_eq!(
        host.network.sites[&1].config.traffic_level,
        TrafficLevel::Off
    );
    for _ in 0..2 * HZ {
        host.step();
    }
    assert_eq!(host.network.sites[&1].observations().arrivals, 1);
    for _ in 0..3 {
        play(&mut host, 1, Action::Traffic);
    }
    for _ in 0..HZ {
        host.step();
    }
    assert_eq!(host.network.sites[&1].observations().arrivals, 2);
}

#[test]
fn an_hour_of_ac_delivery_agrees_with_the_company_meter_through_restore() {
    let mut host = Company::with_epoch(
        NetworkId::default(),
        "2027-02-28T23:30:00Z".parse().unwrap(),
        vec![Config {
            arrivals_until: 1,
            utc_offset_seconds: Some(19800),
            traffic_profile: kwt_server::TrafficProfile::Custom(kwt_server::TrafficSettings {
                arrivals_per_day: Some(86400.),
                hourly_weights: [1.; 24],
                ac_kwh: [10.; 2],
                ac_minutes: [60.; 2],
                ..Default::default()
            }),
            ..Config::new(1, kwt_server::Layout::FirstStreet)
        }],
    )
    .unwrap();
    for second in 1..=3720 {
        for _ in 0..HZ {
            host.step();
        }
        if second == 1800 {
            host = Company::restore(&host.checkpoint().unwrap()).unwrap();
            assert_eq!(
                host.campaign.game.ledger.current_date.to_string(),
                "2027-03-01"
            );
        }
        if second % 120 == 0 {
            let wh: f64 = host.network.sites[&1]
                .observations()
                .outlets
                .iter()
                .map(|o| o.wh)
                .sum();
            assert_eq!(wh, host.network.delivered_wh());
            assert_eq!(
                host.campaign.game.total_energy_delivered_kwh,
                (wh / 1000.) as f32
            );
        }
    }
    assert_eq!(host.campaign.game.sessions_completed, 1);
    assert!((host.campaign.game.total_energy_delivered_kwh - 10.).abs() < 0.00002);
}

#[test]
fn a_covered_repair_keeps_its_parts_credit_when_restored_during_service() {
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
    let charger = host.network.equipment().next().unwrap().id;
    host.configure_scenario(Scenario {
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
    host.step();
    let incident = host.network.sites[&1].incident(0).unwrap();
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::WarrantyTier,
            decrease: false,
        },
    );
    let opening = accounts::balance(&host.campaign.game);
    play(
        &mut host,
        1,
        Action::Dispatch {
            outlet: 0,
            incident,
        },
    );
    for _ in 0..60 * HZ {
        host.step();
        if !host.network.sites[&1]
            .site()
            .repair_bill
            .expenses()
            .is_empty()
        {
            break;
        }
    }
    let bill = &host.network.sites[&1].site().repair_bill;
    assert_eq!(
        bill.expenses(),
        &[(kwt_engine::technician::Expense::Parts, 200., 200.)]
    );
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for game in [&mut host, &mut twin] {
        for _ in 0..120 * HZ {
            game.step()
        }
        let ledger = &game.campaign.game.ledger;
        let totals = ledger.daily_totals(ledger.current_date);
        assert_eq!(
            game.network.calendar.orders.values().next().unwrap().status,
            Status::Resolved
        );
        assert_eq!(
            (
                totals.repair_parts,
                totals.repair_labor,
                totals.warranty_recovery
            ),
            (200., 0.25, 200.)
        );
        assert_eq!(accounts::balance(&game.campaign.game), opening - 25);
        assert_eq!(game.business_report().repair_cost_cents, 25);
        assert!(
            game.campaign
                .sites
                .get_site(SiteId(1))
                .unwrap()
                .pending_warranty
                > 0.
        );
        assert!(ledger.is_balanced());
    }
    assert_eq!(
        host.network.accounts.postings,
        twin.network.accounts.postings
    );
}

#[test]
fn company_rejects_foreign_versions_and_skewed_reporting() {
    let mut host = quiet();
    let (mut network, extra) = Network::restore_with(&host.checkpoint().unwrap()).unwrap();
    let mut data = extra.unwrap();
    let mut future = data.clone();
    future["version"] = json!(Company::CHECKPOINT_VERSION + 1);
    let saved = network.checkpoint_with(Some(future)).unwrap();
    let error = Company::restore(&saved).err().expect("future format");
    assert!(error.contains(&format!("expected {}", Company::CHECKPOINT_VERSION)));
    let mut skewed = data.clone();
    skewed["day"] = json!(9);
    assert!(Company::restore(&network.checkpoint_with(Some(skewed)).unwrap()).is_err());
    let mut skewed = data.clone();
    skewed["reporting"]["1"]["carry"] = json!({"visit": [[99, 1.0]]});
    assert!(Company::restore(&network.checkpoint_with(Some(skewed)).unwrap()).is_err());

    data.as_object_mut().unwrap().remove("reporting");
    assert!(Company::restore(&network.checkpoint_with(Some(data.clone())).unwrap()).is_err());
    data["version"] = json!(1);
    let error = Company::restore(&network.checkpoint_with(Some(data)).unwrap())
        .err()
        .unwrap();
    assert!(error.contains("incompatible company checkpoint version 1"));
    assert_eq!(
        Company::restore(&host.checkpoint().unwrap())
            .unwrap()
            .clock(),
        host.clock()
    );
}

fn alert_sequence(host: &mut Company, site: u32, fact: Fact) -> u64 {
    host.record(Some(site), fact);
    frame(host)
        .company
        .as_ref()
        .unwrap()
        .activity
        .last()
        .unwrap()
        .sequence
}

#[test]
fn a_power_shortcut_is_bound_to_the_original_site_occurrence_and_unlock() {
    let mut host = quiet();
    let event = GridEventType::RecordDemand;
    let original = alert_sequence(
        &mut host,
        1,
        Fact::Grid {
            event,
            active: true,
        },
    );
    let answer = |game: &mut Company, site, sequence| {
        game.play(&GameCommand {
            network_id: game.network.id().clone(),
            charger_id: None,
            site,
            installation: 0,
            action: Action::PowerOffer { sequence },
        })
    };
    assert!(answer(&mut host, 1, original).is_err());
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    assert!(answer(&mut host, 1, original).is_err(), "no longer active");
    host.campaign
        .sites
        .get_site_mut(SiteId(1))
        .unwrap()
        .grid_events
        .active_event = Some(event);
    let next = alert_sequence(
        &mut host,
        1,
        Fact::Grid {
            event,
            active: true,
        },
    );
    assert!(
        answer(&mut host, 1, original).is_err(),
        "same event, different occurrence"
    );
    assert!(answer(&mut host, 2, next).is_err());
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    answer(&mut resumed, 1, next).unwrap();
    let source = resumed.network.sites[&1].site();
    assert_eq!(source.solar_policy, SolarExportPolicy::MaxExport);
    assert_eq!(source.battery.mode, BessMode::GridExport);
    play(
        &mut resumed,
        1,
        Action::Strategy {
            control: StrategyControl::BessMode,
            decrease: false,
        },
    );
    assert!(
        answer(&mut resumed, 1, next).is_err(),
        "an accepted shortcut cannot be replayed"
    );
    assert_ne!(
        resumed.network.sites[&1].site().battery.mode,
        BessMode::GridExport
    );
}

#[test]
fn the_power_drawer_and_late_join_report_measured_output_demand_and_radio() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    for _ in 0..3000 {
        host.step();
        if host.network.sites[&1].observations().outlets[0].kw > 10. {
            break;
        }
    }
    let rated = host.network.sites[&1].observations().outlets[0].kw;
    assert!(rated > 10.);
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    let sequence = alert_sequence(
        &mut host,
        1,
        Fact::Demand {
            cost: 700.,
            peak: 140.,
        },
    );
    play(&mut host, 1, Action::PowerOffer { sequence });
    for _ in 0..4 {
        host.step();
    }
    let low = host.network.sites[&1].observations().outlets[0].kw;
    assert!(low > 0. && low < rated, "{low} vs {rated}");
    let saved = host.checkpoint().unwrap();
    let mut control = Company::restore(&saved).unwrap();
    let lot = host.campaign.sites.get_site_mut(SiteId(1)).unwrap();
    lot.challenge_level = 3;
    lot.grid_events.active_event = Some(GridEventType::Brownout);
    lot.grid_events.event_end_time = 86_400.;
    for _ in 0..HZ {
        host.step();
        control.step();
    }
    let source = host.network.sites[&1].site().clone();
    let standard = control.network.sites[&1].site();
    assert_eq!(source.policy.capacity_reduction, 0.4);
    assert!(source.meter.total_energy_cost > standard.meter.total_energy_cost);
    assert!(source.event_surcharge > 0.);
    let mut restored = Company::restore(&host.checkpoint().unwrap()).unwrap();
    let frame = frame(&mut restored).clone();
    let p = frame.sites[0].property.as_ref().unwrap();
    assert_eq!(p.grid_events.active_event, Some(GridEventType::Brownout));
    assert!(p.grid_events.event_import_surcharge_today > 0.);
    assert_eq!(p.radio.coverage(), source.radio.coverage());
    assert!(p.radio.coverage().total > 0);
    assert_eq!(p.connector_demand.arrivals.iter().sum::<u32>(), 1);
    assert!(p.power_history.readings().len() > 1);
    assert_eq!(
        p.power_history.readings().back().unwrap().1,
        source.meter.current_avg_kw
    );
}

#[test]
fn ads_require_delivered_power_and_post_once_per_sale_across_restore() {
    let mut host = Company::new(vec![Config {
        arrivals_until: HZ,
        random_faults: false,
        ..Config::accelerated(1, kwt_server::Layout::Express)
    }])
    .unwrap();
    host.step();
    let entity = host.network.sites[&1].entity(0).unwrap();
    host.network
        .sites
        .get_mut(&1)
        .unwrap()
        .world_mut()
        .get_mut::<Charger>(entity)
        .unwrap()
        .video_ad_enabled = true;
    play(
        &mut host,
        1,
        Action::Strategy {
            control: StrategyControl::VideoAdPrice,
            decrease: false,
        },
    );
    let unit = |game: &Company| {
        let s = &game.network.sites[&1];
        let c = s.world().get::<Charger>(s.entity(0).unwrap()).unwrap();
        (c.total_ad_revenue, c.pending_ad_revenue)
    };
    for _ in 0..3600 {
        host.step();
        if unit(&host).0 > 0.005 {
            break;
        }
    }
    let pending = unit(&host);
    assert!(pending.0 > 0.005 && pending.0 == pending.1);
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..3000 {
        host.step();
        twin.step();
        if host.campaign.game.sessions_completed > 0 {
            break;
        }
    }
    let ledger = &twin.campaign.game.ledger;
    let ad = ledger.daily_totals(ledger.current_date).ad_revenue;
    let (earned, open) = unit(&twin);
    assert_eq!(open, 0.);
    assert!((earned - ad).abs() <= 0.005 && ad > 0.);
    assert_eq!(unit(&host), unit(&twin));
    for _ in 0..100 {
        twin.step();
    }
    assert_eq!(unit(&twin), (earned, 0.));
    assert_eq!(twin.campaign.game.daily_history.current_day.sessions, 1);
}

#[test]
fn thermal_alerts_follow_real_banks_and_expire_on_cooling_across_restore() {
    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Upgrade {
            id: UpgradeId::AdvancedPowerManagement,
        },
    );
    fn set_temperature(game: &mut Company, temp: f32) {
        let station = game.network.sites.get_mut(&1).unwrap();
        let bank = station.site().grid.transformers[0].entity.unwrap();
        station
            .world_mut()
            .get_mut::<Transformer>(bank)
            .unwrap()
            .current_temp_c = temp;
        game.record_demand();
    }
    fn warnings(game: &mut Company) -> Vec<u64> {
        let client = frame(game);
        client
            .company
            .as_ref()
            .unwrap()
            .activity
            .iter()
            .filter_map(|a| {
                matches!(a.event, Fact::Overload { active: true }).then_some(a.sequence)
            })
            .collect()
    }
    set_temperature(&mut host, 91.);
    set_temperature(&mut host, 92.);
    let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
    set_temperature(&mut resumed, 93.);
    let events = warnings(&mut resumed);
    assert_eq!(events.len(), 1);
    let first = events[0];
    set_temperature(&mut resumed, 79.);
    set_temperature(&mut resumed, 90.);
    let events = warnings(&mut resumed);
    assert_eq!(events.len(), 2);
    let command = GameCommand {
        network_id: resumed.network.id().clone(),
        charger_id: None,
        site: 1,
        installation: 0,
        action: Action::PowerOffer { sequence: first },
    };
    assert!(resumed.play(&command).is_err());
    play(
        &mut resumed,
        1,
        Action::PowerOffer {
            sequence: events[1],
        },
    );
    assert_eq!(
        resumed.network.sites[&1].site().policy.power_density,
        PowerOffer::OVERLOAD
    );
    assert_eq!(resumed.network.sites[&2].site().policy.power_density, 1.);
}

#[test]
fn technician_rate_locks_at_booking_before_coverage_including_automatic_dispatch() {
    use kwt_engine::technician::Expense;
    use kwt_server::{FaultType, Scenario, ScheduledFault, TechnicianPlan, operations::Status};
    for (prior, watched, automatic, expected) in [
        (false, false, true, 0.25),
        (false, true, false, 0.375),
        (true, true, true, 0.50),
    ] {
        let mut host = Company::new(vec![station(1, kwt_server::Layout::Express)]).unwrap();
        let charger = host.network.equipment().next().unwrap().id;
        host.configure_scenario(Scenario {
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
        host.step();
        let incident = host.network.sites[&1].incident(0).unwrap();
        let entity = host.network.sites[&1].entity(0).unwrap();
        let hero = host.campaign.heroes.get_mut(&1).unwrap();
        if prior {
            hero.serviced.insert(charger.serial);
        }
        if watched {
            hero.assignment.assign(SiteId(1), entity);
        }
        if automatic {
            for id in [UpgradeId::OemDetect, UpgradeId::OemOptimize] {
                play(&mut host, 1, Action::Upgrade { id });
            }
            assert!(host.network.sites[&1].observations().outlets[0].fault_reported);
            host.automatic_service();
            host.automatic_service();
        } else {
            play(
                &mut host,
                1,
                Action::Dispatch {
                    outlet: 0,
                    incident,
                },
            );
        }
        assert_eq!(host.network.calendar.orders.len(), 1);
        host.campaign.heroes.get_mut(&1).unwrap().assignment.clear();
        let mut resumed = Company::restore(&host.checkpoint().unwrap()).unwrap();
        for _ in 0..120 * HZ {
            resumed.step();
            if resumed
                .network
                .calendar
                .orders
                .values()
                .next()
                .unwrap()
                .status
                == Status::Resolved
            {
                break;
            }
        }
        let job = resumed.network.calendar.orders.values().next().unwrap();
        assert_eq!((job.status, job.attempt), (Status::Resolved, 1));
        let bill = resumed.network.sites[&1].site().repair_bill.expenses();
        assert_eq!(
            bill.iter()
                .find(|(kind, ..)| *kind == Expense::Parts)
                .unwrap()
                .1,
            200.
        );
        let paid = bill
            .iter()
            .find(|(kind, ..)| *kind == Expense::Labour)
            .unwrap()
            .1;
        assert!((paid - expected).abs() < 0.0001, "{paid} vs {expected}");
        assert_eq!(
            resumed.campaign.game.daily_history.current_day.dispatches,
            1
        );
        assert!(resumed.campaign.game.ledger.is_balanced());
    }
}

/// A host commits a whole purchase in one command. Pending scene work belongs
/// only to a solo save. An invalid kit must never cost a cabinet or a payment.
#[test]
fn an_uncommitted_kit_cannot_partially_sell_a_cabinet_or_survive_restore() {
    use crate::systems::garage::Purchase;

    let mut host = quiet();
    play(
        &mut host,
        1,
        Action::Hero {
            order: Order::Guard { outlet: 1 },
        },
    );
    let station = &host.network.sites[&1];
    let sale = GameCommand::bind(
        host.network.id().clone(),
        1,
        station.site().installation,
        &station.observations().outlets,
        Action::Build {
            tool: BuildTool::Sell,
            tile: station.site().pads[1],
            kit: Kit::default(),
        },
    )
    .unwrap();
    host.campaign
        .sites
        .get_site_mut(SiteId(1))
        .unwrap()
        .pending_charger_kits
        .push(Purchase {
            pad: (-1, -1),
            model: ChargerPadType::L2,
            kit: Kit::default(),
        });
    let invalid = host.checkpoint().unwrap();
    let before = host.snapshot_for(|_| true);
    let cursor = host.network.event_cursor();
    let equipment = host.network.equipment().collect::<Vec<_>>();
    assert_eq!(host.execute_game(&sale).status, CommandStatus::Rejected);
    assert_eq!(host.network.event_cursor(), cursor);
    assert_eq!(host.network.equipment().collect::<Vec<_>>(), equipment);
    assert!(
        host.snapshot_for(|_| true) == before,
        "failed sale changed the company"
    );
    assert!(Company::restore(&invalid).is_err());
}

#[test]
fn a_rejected_refit_keeps_the_meter_ledger_and_active_visit() {
    let mut host = Company::new(vec![Config::accelerated(1, kwt_server::Layout::Express)]).unwrap();
    for _ in 0..720 {
        host.step();
    }
    let station = &host.network.sites[&1];
    let outlet = station
        .observations()
        .outlets
        .iter()
        .find(|o| o.charging && o.wh > 0.)
        .unwrap();
    let pad = outlet.pad;
    let session = outlet.contact.as_ref().unwrap().session;
    let before = host.snapshot_for(|_| true);
    for (tile, finish) in [((-1, -1), 0), (pad, 3), (pad, 0)] {
        let station = &host.network.sites[&1];
        let command = GameCommand::bind(
            host.network.id().clone(),
            1,
            station.site().installation,
            &station.observations().outlets,
            Action::Build {
                tool: BuildTool::Sell,
                tile,
                kit: Kit {
                    finish,
                    ..Kit::default()
                },
            },
        )
        .unwrap();
        assert_eq!(host.execute_game(&command).status, CommandStatus::Rejected);
        assert!(
            host.snapshot_for(|_| true) == before,
            "a rejected refit changed the live station"
        );
    }
    let mut twin = Company::restore(&host.checkpoint().unwrap()).unwrap();
    for _ in 0..HZ {
        host.step();
        twin.step();
    }
    let outlet = twin.network.sites[&1]
        .observations()
        .outlets
        .iter()
        .find(|o| o.pad == pad)
        .unwrap();
    assert_eq!(outlet.contact.as_ref().unwrap().session, session);
    assert_eq!(host.business_report(), twin.business_report());
}
