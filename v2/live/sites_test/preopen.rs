//! Reproduce the second morning at the marina with just $99 in the bank.
//! Use the inspector and the actual operator, probe, job and ledger.
use super::*;
use crate::live::{
    garage,
    host::{Order, Patrol},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::FaultType,
    ui::{RadialMenuAction, RadialMenuButton},
};

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        exercise
            .after(drive)
            .before(garage::control)
            .before(crate::live::photo::toggle)
            .run_if(in_state(AppState::Playing)),
    );
}

#[derive(Default)]
struct Trial {
    frame: u32,
    approved: bool,
    working: bool,
    done: Option<u32>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn exercise(
    mut run: Local<Trial>,
    mut campaign: ResMut<Campaign>,
    mut commands: Commands,
    (sites, build, profile): (Res<MultiSiteManager>, Res<BuildState>, Res<PlayerProfile>),
    mut clock: ResMut<GameClock>,
    mut game: ResMut<GameState>,
    mut selected: ResMut<SelectedChargerEntity>,
    (mut hero, patrol, contact, tech): (
        ResMut<HeroAssignment>,
        Res<Patrol>,
        Res<ServiceContact>,
        Res<TechnicianState>,
    ),
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut units: Query<(Entity, &mut Charger, &BelongsToSite)>,
    mut buttons: Query<
        (
            &mut Interaction,
            &ComputedNode,
            Option<&Order>,
            Option<&RadialMenuButton>,
        ),
        With<Button>,
    >,
    labels: Query<&Text>,
    mut exit: MessageWriter<AppExit>,
) {
    if campaign.frame + 2 != campaign.opening_frame() {
        return;
    }
    run.frame += 1;
    let frame = run.frame;
    let site = sites.active_site().unwrap();
    assert_eq!(site.archetype, SiteArchetype::Marina);
    let worker = profile.character.unwrap();
    let (id, mut c, _) = units
        .iter_mut()
        .find(|(_, c, b)| {
            b.site_id == site.id
                && c.id
                    .strip_prefix("chg_")
                    .and_then(|s| s.parse::<usize>().ok())
                    == Some(2)
        })
        .expect("marina bay 02");
    let has = |needle: &str| labels.iter().any(|label| label.0.contains(needle));
    let mut press = |dispatch: bool| {
        let (mut i, ..) = buttons
            .iter_mut()
            .find(|(_, node, order, button)| {
                !node.is_empty()
                    && if dispatch {
                        button.is_some_and(|b| b.action == RadialMenuAction::Dispatch)
                    } else {
                        order.copied() == Some(Order::Unit)
                    }
            })
            .expect("visible repair control");
        *i = Interaction::Pressed;
    };
    let fault = |c: &mut Charger, when| {
        c.current_fault = Some(FaultType::GroundFault);
        c.fault_occurred_at = Some(when);
        c.fault_discovered = true;
        c.fault_is_detected = true;
    };
    assert!(
        frame < 820,
        "repair stalled at {:?}, balance {}, panel {:?}",
        hero.activity,
        game.cash,
        contact.panel
    );
    assert!(!build.is_open && clock.game_time == 0.);
    match frame {
        1 => {
            clock.day = 2;
            clock.speed = GameSpeed::Fast;
            game.reset_with_cash(99.);
            selected.0 = Some(id);
            hero.assign(site.id, id);
            fault(&mut c, 0.);
            assert_eq!(HeroAssignment::quote(site, &c), Some(200.));
        }
        3 => keys.press(KeyCode::KeyZ),
        4 => keys.release(KeyCode::KeyZ),
        6 => {
            assert!(has("$101.00 short for parts"));
            assert!(has("Start day to earn"));
            assert!(has("$225/h"));
            snap(&mut commands, &mut campaign, "preopen-parts");
            press(false);
        }
        8 => keys.press(KeyCode::KeyH),
        9 => keys.release(KeyCode::KeyH),
        10..=13 => {
            assert!(
                !patrol.walking_to(id)
                    && hero.guards(site.id, id)
                    && hero.activity == HeroActivity::Guarding
            );
            assert_eq!(game.cash, 99.);
            if frame == 13 {
                game.add_charging_revenue(101.);
            }
        }
        17 => {
            assert_eq!(game.cash, 200.);
            assert!(
                !patrol.walking_to(id)
                    && hero.guards(site.id, id)
                    && hero.activity == HeroActivity::Guarding
            );
            assert!(has("Bring cart") && !site.parts_cart.at(c.grid_position));
            press(false);
        }
        18.. if !run.approved => {
            assert_eq!(game.cash, 200.);
            assert!(site.parts_cart.full() && hero.target().is_none());
            if site.parts_cart.at(c.grid_position)
                && has(&format!("Repair with {}", worker.call_sign()))
            {
                assert!(!patrol.walking_to(id));
                run.approved = true;
                press(false);
            }
        }
        18.. if c.current_fault.is_none() && run.done.is_none() => {
            assert!(run.working && hero.guards(site.id, id));
            assert!(!site.parts_cart.has(kilowatt_tycoon::resources::Spare::Kit));
            assert_eq!(c.last_hero_service, Some(worker));
            assert_eq!(c.total_repair_opex, 200.);
            assert_eq!(game.cash, 0.);
            game.ledger.verify_cash(game.cash).unwrap();
            run.done = Some(frame);
        }
        _ if let Some(done) = run.done => {
            assert_eq!(game.cash, 0.);
            match frame - done {
                12 => {
                    fault(&mut c, 1.);
                }
                16 => {
                    assert!(has("Book tech"));
                    press(true);
                }
                // A successful booking closes the inspector. Reopen it.
                20 => selected.0 = Some(id),
                24.. if campaign.written == campaign.shots => {
                    assert!(tech.is_charger_queued(id) && tech.active_charger().is_none());
                    assert!(has("Booked for opening") && has("Start day to send"));
                    println!(
                        "Verified {} at Marina bay 02. $99 blocks both controls, cart delivery is free, $200 buys one repair after approval and probe contact, day stays closed, technician booked for opening.",
                        worker.call_sign()
                    );
                    exit.write(AppExit::Success);
                }
                _ => {}
            }
        }
        _ if hero.activity == HeroActivity::Repairing => {
            assert!(hero.guards(site.id, id) && contact.panel == Some(id));
            assert_eq!(game.cash, 200.);
            if !run.working {
                run.working = true;
                snap(&mut commands, &mut campaign, "preopen-working");
            }
        }
        _ => {}
    }
}
