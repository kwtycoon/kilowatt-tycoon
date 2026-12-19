//! Drag on the live map, verify both arrival gates, approve one field
//! repair, then use the locker. No direct edits to cart, guard or stock.
use super::*;
use crate::live::host::{Order, Patrol};
use kilowatt_tycoon::components::FaultType;
use kilowatt_tycoon::ui::input::Interaction;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Start,
    Select,
    DragToBay,
    Deliver,
    Stopped,
    Repair,
    DragToLocker,
    Restock,
    Done,
}

#[derive(Resource, Default)]
struct Trial {
    stage: Stage,
    t: u32,
    frames: usize,
    start: Vec2,
    target: Vec2,
    pending: Option<&'static str>,
    shots: usize,
    repairing: bool,
    stopped: Option<CartStop>,
}

impl Trial {
    fn enter(&mut self, stage: Stage) {
        self.stage = stage;
        self.t = 0;
        println!("Parts cart {stage:?} at frame {}", self.frames);
    }
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 20.,
    )))
    .init_resource::<Trial>()
    .add_systems(
        Update,
        play.after(drive)
            .before(crate::live::garage::control)
            .before(crate::live::photo::toggle)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, check);
}

#[allow(clippy::too_many_arguments)]
fn play(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    mut sites: ResMut<MultiSiteManager>,
    patrol: Res<Patrol>,
    hero: Res<HeroAssignment>,
    projection: WorldProjection,
    mut selection: ResMut<SelectedChargerEntity>,
    mut units: Query<(Entity, &mut Charger)>,
    mut window: Single<&mut Window>,
    mut pointer: ResMut<GamePointer>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut clock: ResMut<GameClock>,
    mut build: ResMut<BuildState>,
    mut game: ResMut<GameState>,
    mut controls: Query<(&Order, &mut Interaction)>,
) {
    if run.frame < PLAN.len() + 44 {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    let cart = site.parts_cart;
    let pad = (6, 9);
    let (id, mut unit) = units
        .iter_mut()
        .find(|(_, c)| c.grid_position == Some(pad))
        .unwrap();
    let mut point = |at, down| {
        window.set_cursor_position(Some(at));
        if down {
            mouse.press(MouseButton::Left);
        } else {
            mouse.release(MouseButton::Left);
        }
        *pointer = GamePointer {
            screen_position: Some(at),
            pressed: down,
            just_pressed: mouse.just_pressed(MouseButton::Left),
            just_released: mouse.just_released(MouseButton::Left),
            ..default()
        };
    };
    keys.release(KeyCode::KeyH);
    trial.t += 1;
    let t = trial.t;
    match trial.stage {
        Stage::Start => {
            assert_eq!(cart, PartsCart::default());
            selection.0 = None;
            keys.press(KeyCode::KeyH);
            trial.enter(Stage::Select);
        }
        Stage::Select => {
            assert!(patrol.choosing);
            if t == 12 {
                trial.pending = Some("map");
                trial.start = patrol.cart.tag.expect("drag handle").center();
                let pos = site.world_offset() + SiteGrid::grid_to_world(pad.0, pad.1);
                trial.target = projection
                    .active()
                    .unwrap()
                    .screen(pos.extend(0.), 1.)
                    .unwrap();
                trial.enter(Stage::DragToBay);
            }
        }
        Stage::DragToBay | Stage::DragToLocker => {
            let deliver = trial.stage == Stage::DragToBay;
            let at = trial
                .start
                .lerp(trial.target, ((t - 1) as f32 / 9.).min(1.));
            point(at, t < 13);
            if deliver {
                assert_eq!(cart.stop, trial.stopped.unwrap_or_default());
                assert!(cart.full());
                assert!(hero.target().is_none());
            } else {
                assert!(!cart.has(Spare::Kit));
            }
            if t == 12 {
                trial.pending = Some(if deliver { "drag" } else { "return" });
            }
            if t == 13 {
                trial.enter(if deliver {
                    Stage::Deliver
                } else {
                    Stage::Restock
                });
            }
        }
        Stage::Deliver => {
            assert!(hero.target().is_none() && cart.full());
            assert!(selection.0.is_none());
            if trial.stopped.is_none() && t >= 18 {
                assert!(matches!(cart.stop, CartStop::Parked { .. }));
                let (_, mut button) = controls
                    .iter_mut()
                    .find(|(action, _)| **action == Order::Stop)
                    .expect("stop the moving cart");
                *button = Interaction::Pressed;
                trial.stopped = Some(cart.stop);
                trial.enter(Stage::Stopped);
                return;
            }
            if !cart.at(Some(pad)) {
                assert!(patrol.walking_to(id));
                return;
            }
            trial.pending = Some("parked");
            build.start_day();
            game.first_technician_fault_injected = true;
            site.demand_state.enabled = false;
            site.driver_schedule = default();
            clock.set_speed(GameSpeed::Normal);
            unit.current_fault = Some(FaultType::GroundFault);
            unit.fault_occurred_at = Some(clock.total_game_time);
            unit.fault_discovered = true;
            unit.fault_is_detected = true;
            selection.0 = Some(id);
            trial.enter(Stage::Repair);
        }
        Stage::Repair => {
            assert!(cart.at(Some(pad)));
            if t == 8 {
                assert!(hero.target().is_none() && cart.full());
                trial.pending = Some("quote");
            }
            if t == 9 {
                keys.press(KeyCode::KeyH);
            }
            if hero.activity == HeroActivity::Repairing {
                assert!(cart.full());
                trial.repairing = true;
            }
            if unit.current_fault.is_none() {
                assert!(trial.repairing && !cart.has(Spare::Kit) && cart.has(Spare::Cable));
                assert!(hero.guards(site.id, id));
                if selection.0.take().is_some() || !patrol.choosing {
                    keys.press(KeyCode::KeyH);
                    return;
                }
                trial.start = patrol.cart.tag.expect("parked cart").center();
                trial.target = patrol.cart.locker.expect("locker").center();
                trial.enter(Stage::DragToLocker);
            }
        }
        Stage::Restock => {
            if !cart.full() {
                assert!(patrol.restocking());
                return;
            }
            assert_eq!(cart.stop, CartStop::Locker);
            assert!(hero.target().is_none());
            game.ledger.verify_cash(game.cash).unwrap();
            trial.pending = Some("restocked");
            trial.enter(Stage::Done);
        }
        Stage::Stopped => {
            assert_eq!(Some(cart.stop), trial.stopped);
            assert!(!patrol.walking_to(id) && cart.full() && hero.target().is_none());
            if t == 8 {
                trial.pending = Some("stopped");
                keys.press(KeyCode::KeyH);
                trial.enter(Stage::Select);
            }
        }
        Stage::Done => {}
    }
}

fn check(
    mut trial: ResMut<Trial>,
    mut commands: Commands,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut exit: MessageWriter<AppExit>,
) {
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    trial.frames += 1;
    assert!(trial.frames < 1800, "cart stalled at {:?}", trial.stage);
    if let Some(name) = trial.pending.take() {
        trial.shots += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(super::save_still("cart", format!("{name}.png")))
            .observe(|_: On<ScreenshotCaptured>, mut trial: ResMut<Trial>| trial.shots -= 1);
    }
    if trial.stage == Stage::Done && trial.shots == 0 {
        println!(
            "Verified map cart drag, stop and pickup, free parking, separate repair approval, one repair kit and return to the locker."
        );
        exit.write(AppExit::Success);
    }
}
