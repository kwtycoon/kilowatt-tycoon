//! Button interactions belong to the inspector the player was looking at.
use super::*;
use crate::components::FaultType;
use crate::ui::input::Interaction;

fn menu() -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<GameState>()
        .init_resource::<RepairRequestRegistry>()
        .init_resource::<TechnicianState>()
        .init_resource::<crate::systems::gameplay_tips::GameplayTipsState>()
        .add_message::<RemoteActionRequestEvent>()
        .add_message::<TechnicianDispatchEvent>()
        .add_systems(Update, handle_radial_menu_buttons);
    let charger = app.world_mut().spawn(Charger::default()).id();
    app.insert_resource(SelectedChargerEntity(Some(charger)));
    app.world_mut().spawn(RadialMenu {
        charger_entity: charger,
    });
    (app, charger)
}

#[test]
fn an_offline_charger_cannot_be_rebooted_from_the_menu() {
    let mut charger = Charger {
        current_fault: Some(crate::components::FaultType::PaymentError),
        fault_is_detected: true,
        ..default()
    };
    let (unit, techs) = (Entity::PLACEHOLDER, TechnicianState::default());
    let enabled = |c: &Charger| is_action_enabled(RadialMenuAction::Reboot, c, unit, &techs, None);
    assert!(enabled(&charger) && is_action_recommended(RadialMenuAction::Reboot, &charger));
    charger.link = LinkState::Offline;
    assert!(!enabled(&charger) && !is_action_recommended(RadialMenuAction::Reboot, &charger));
    // The hero can still restart it at the cabinet.
    let hero =
        |c: &Charger| is_action_enabled(RadialMenuAction::HeroRestart, c, unit, &techs, None);
    assert!(hero(&charger));
    assert_eq!(
        restart_button(&charger, "Mallard"),
        (RadialMenuAction::HeroRestart, "Send Mallard".to_owned())
    );
    charger.current_fault = Some(crate::components::FaultType::GroundFault);
    assert!(!hero(&charger));
    assert_eq!(restart_button(&charger, "Mallard").1, "No connection");
}

#[test]
fn a_restart_shows_its_progress_and_cannot_be_repeated() {
    let mut charger = Charger {
        current_fault: Some(crate::components::FaultType::FirmwareFault),
        fault_is_detected: true,
        fault_discovered: true,
        ..default()
    };
    assert_eq!(status(&charger, false).0, "Firmware Fault");
    charger.restart = Some(kwt_engine::faults::Restart {
        action: crate::components::charger::RemoteAction::HardReboot,
        remaining_secs: 1.5,
        total_secs: 2.,
        clears: true,
        automatic: false,
    });
    let (unit, techs) = (Entity::PLACEHOLDER, TechnicianState::default());
    assert!(!is_action_enabled(
        RadialMenuAction::Reboot,
        &charger,
        unit,
        &techs,
        None
    ));
    assert_eq!(status(&charger, false).0, "Restarting... 2 s");
    assert_eq!(restart_button(&charger, "Ant").1, "Restarting... 2 s");
    charger.restart = None;
    charger.link = LinkState::Offline;
    assert_eq!(status(&charger, false).0, "Firmware Fault · No connection");
}

#[test]
fn sending_the_hero_restarts_a_stranded_charger_on_site() {
    let (mut app, charger) = menu();
    app.init_resource::<HeroAssignment>();
    let site = crate::resources::SiteId(1);
    {
        let mut e = app.world_mut().entity_mut(charger);
        e.insert(crate::components::BelongsToSite::new(site));
        let mut c = e.get_mut::<Charger>().unwrap();
        c.current_fault = Some(crate::components::FaultType::CommunicationError);
        c.link = LinkState::Offline;
    }
    app.world_mut().spawn((
        Interaction::Pressed,
        RadialMenuButton {
            action: RadialMenuAction::HeroRestart,
        },
        BackgroundColor::default(),
    ));
    app.update();
    let hero = app.world().resource::<HeroAssignment>();
    assert!(hero.guards(site, charger) && hero.requested);
    assert_eq!(app.world().resource::<SelectedChargerEntity>().0, None);
}

fn press(app: &mut App) {
    app.world_mut().spawn((
        Interaction::Pressed,
        RadialMenuButton {
            action: RadialMenuAction::UpgradeAntiTheft,
        },
        BackgroundColor::default(),
    ));
}

#[test]
#[cfg(feature = "v2")]
fn send_again_targets_the_displayed_incident_and_requires_control() {
    use crate::network::{Action, Company, Control, Displayed, Intent, Session, Snapshot};
    use kwt_server::{CommandStatus, Config, Layout, Scenario, ScheduledFault, operations::Status};

    let station = |id| Config {
        arrivals_until: 0,
        ..Config::accelerated(id, Layout::Express)
    };
    let mut host = Company::new(vec![station(1), station(2)]).unwrap();
    let charger = host.network().equipment().next().unwrap().id;
    host.configure_scenario(Scenario {
        faults: [ScheduledFault {
            tick: 1,
            charger,
            fault: FaultType::GroundFault,
        }]
        .into(),
        ..default()
    })
    .unwrap();
    host.step();
    let incident = host.network().sites[&1].incident(0).unwrap();
    assert_eq!(
        host.dispatch_repair(charger, incident, 1).status,
        CommandStatus::Pending
    );
    let mut frame: Snapshot = serde_json::from_value(host.snapshot_for(|_| true)).unwrap();
    let pad = Some(frame.sites[0].outlets[0].pad);
    let mut session = Session::default();
    session.resync(frame.clone()).unwrap();
    assert!(!session.awaiting_repair_approval(pad));
    // The Company test exercises failure and billing. Present the failed
    // order here so the real inspector input path sees a return visit.
    let job = frame.calendar.orders.values_mut().next().unwrap();
    job.status = Status::NeedsRetry;
    let visit = crate::network::ReturnVisit {
        incident,
        revision: job.revision,
        estimated_cents: 1969,
    };
    frame.sites[0].property.return_visits.push(visit);
    session.resync(frame.clone()).unwrap();
    assert!(session.awaiting_repair_approval(pad));
    assert!(!session.awaiting_repair_approval(Some(frame.sites[0].outlets[1].pad)));
    session.select(2).unwrap();
    assert!(!session.awaiting_repair_approval(pad));
    session.select(1).unwrap();
    let (mut app, unit) = menu();
    crate::ui::station_input::install(&mut app);
    app.insert_resource(session)
        .insert_resource(Displayed(frame.sites[0].clone()));
    {
        let mut c = app.world_mut().get_mut::<Charger>(unit).unwrap();
        c.grid_position = pad;
        c.current_fault = Some(FaultType::GroundFault);
    }
    let button = app
        .world_mut()
        .spawn((
            Interaction::None,
            RadialMenuButton {
                action: RadialMenuAction::Dispatch,
            },
            BackgroundColor::default(),
        ))
        .id();
    for (revision, yours) in [(1, false), (2, true)] {
        app.world_mut()
            .resource_mut::<Session>()
            .set_control(Control {
                revision,
                yours,
                owner: Some("Operator".into()),
                requested_by: None,
                waiting: false,
            })
            .unwrap();
        *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::None;
        app.update();
        *app.world_mut().get_mut::<Interaction>(button).unwrap() = Interaction::Pressed;
        app.update();
        let batch = app.world_mut().resource_mut::<Session>().take_batch();
        if !yours {
            assert!(batch.is_none());
            continue;
        }
        let batch = batch.unwrap();
        assert_eq!(batch.requests.len(), 1);
        let Intent::Command(command) = &batch.requests[0].intent else {
            panic!()
        };
        assert_eq!(command.charger_id, Some(charger));
        assert!(
            matches!(command.action, Action::Retry { outlet: 0, visit: sent } if sent == visit)
        );
    }
    frame.sites[0].property.return_visits.clear();
    frame.sites[0].incidents[0] = Some(incident + 1);
    let mut session = app.world_mut().resource_mut::<Session>();
    session.resync(frame).unwrap();
    assert!(!session.awaiting_repair_approval(pad));
}

#[test]
fn switching_targets_disarms_a_press_from_the_old_inspector() {
    let (mut app, old) = menu();
    press(&mut app);
    let new = app.world_mut().spawn(Charger::default()).id();
    app.world_mut().resource_mut::<SelectedChargerEntity>().0 = Some(new);
    let before = app.world().resource::<GameState>().cash;
    app.update();
    let world = app.world();
    assert_eq!(world.resource::<SelectedChargerEntity>().0, Some(new));
    assert!(!world.get::<Charger>(old).unwrap().anti_theft_cable);
    assert!(!world.get::<Charger>(new).unwrap().anti_theft_cable);
    assert_eq!(world.resource::<GameState>().cash, before);
}

#[test]
fn two_inputs_in_one_frame_cannot_buy_then_sell_a_cable() {
    let (mut app, charger) = menu();
    let game = app.world().resource::<GameState>();
    let before = game.cash;
    let entries = game.ledger.transaction_count();
    let price = app
        .world()
        .get::<Charger>(charger)
        .unwrap()
        .anti_theft_cable_price();
    press(&mut app);
    press(&mut app);
    app.update();
    let world = app.world();
    assert!(world.get::<Charger>(charger).unwrap().anti_theft_cable);
    let game = world.resource::<GameState>();
    assert_eq!(game.cash, before - price as f32);
    assert_eq!(game.ledger.transaction_count(), entries + 1);
    game.ledger.verify_cash(game.cash).unwrap();
}

#[test]
fn protection_quote_matches_the_payment_and_refund_for_every_model() {
    for &tool in BuildTool::all_placeables() {
        let Some(model) = tool.charger_model() else {
            continue;
        };
        let (mut app, charger) = menu();
        let mut unit = app.world_mut().get_mut::<Charger>(charger).unwrap();
        unit.charger_type = model.to_charger_type();
        unit.rated_power_kw = model.power_kw();
        let price = unit.anti_theft_cable_price();
        let refund = unit.anti_theft_cable_refund();
        assert_eq!(
            anti_theft_button_label(&unit),
            format!("Anti-theft ({})", crate::ui::whole_dollars(price as f32))
        );
        app.world_mut()
            .resource_mut::<GameState>()
            .reset_with_cash((price - 1) as f32);
        press(&mut app);
        app.update();
        assert_eq!(
            app.world().resource::<SelectedChargerEntity>().0,
            Some(charger)
        );
        assert!(
            !app.world()
                .get::<Charger>(charger)
                .unwrap()
                .anti_theft_cable
        );
        app.world_mut()
            .resource_mut::<GameState>()
            .add_charging_revenue(1.);
        press(&mut app);
        app.update();
        let installed = app.world().get::<Charger>(charger).unwrap();
        assert!(installed.anti_theft_cable);
        assert_eq!(
            anti_theft_button_label(installed),
            format!(
                "Sell Protection ({})",
                crate::ui::whole_dollars(refund as f32)
            )
        );
        assert_eq!(app.world().resource::<GameState>().cash, 0.);
        app.world_mut().resource_mut::<SelectedChargerEntity>().0 = Some(charger);
        press(&mut app);
        app.update();
        assert!(
            !app.world()
                .get::<Charger>(charger)
                .unwrap()
                .anti_theft_cable
        );
        let game = app.world().resource::<GameState>();
        assert_eq!(game.cash, price as f32 / 2.);
        game.ledger.verify_cash(game.cash).unwrap();
    }
}
