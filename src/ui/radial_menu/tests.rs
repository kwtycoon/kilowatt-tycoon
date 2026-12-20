//! Button interactions belong to the inspector the player was looking at.
use super::*;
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
