//! --verify-3d --verify-onboarding. Exercise a fresh profile through the
//! ordinary input pipeline. No preselected operator, scheduled drivers,
//! changes to cash, clock, tutorial or equipment, or injected faults.
//! Add --guided to finish the walkthrough and repair its scripted fault.
use super::super::{
    ViewMode,
    deck::Action,
    garage::{self, shift},
    traffic::Ports,
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::MouseButtonInput,
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, DriverState, MovementPhase, VehicleMovement},
    helpers::WorldProjection,
    resources::*,
    states::{AppState, CharacterCard, NameInputText, NextButton, SetupStep},
    systems::garage::Action as Repair,
    ui::{self, SecondaryNav as Tab},
};
use std::{path::PathBuf, time::Duration};

pub(super) fn install(app: &mut App) {
    let shift = std::env::args().any(|arg| arg == "--verify-shift");
    if shift {
        app.add_systems(
            Update,
            play_shift
                .before(garage::control)
                .run_if(in_state(AppState::Playing)),
        );
    }
    app.insert_resource(Visit {
        shift,
        guided: std::env::args().any(|arg| arg == "--guided"),
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        if shift { 1. / 12. } else { 1. / 24. },
    )))
    .add_systems(
        PreUpdate,
        input
            .before(InputSystems)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, observe);
}

#[derive(Resource, Default)]
struct Visit {
    guided: bool,
    shift: bool,
    step: u8,
    exited: Option<usize>,
    concurrent_kwh: f32,
    tag: Option<(garage::ButtonAction, Vec2)>,
    part_clicks: Vec<Repair>,
    elapsed: usize,
    frame: usize,
    pressed: bool,
    shots: usize,
    saved: usize,
    arrivals: Vec<Entity>,
    charging: Option<Entity>,
}

const OPEN: usize = 120;
const NAME: &str = "Alex Wells";

fn capture(commands: &mut Commands, visit: &mut Visit, name: &str) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures");
    std::fs::create_dir_all(&dir).unwrap();
    visit.shots += 1;
    let flow = if visit.shift {
        "shift"
    } else if visit.guided {
        "guided"
    } else {
        "onboarding"
    };
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(dir.join(format!("{flow}-{name}.png"))))
        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Visit>| test.saved += 1);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    mut test: ResMut<Visit>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut keyboard: MessageWriter<KeyboardInput>,
    mut mouse: MessageWriter<MouseButtonInput>,
    buttons: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&CharacterCard>,
            Has<NextButton>,
            Has<ui::TutorialNextButton>,
            Has<shift::ServiceShift>,
            Has<ui::TutorialSkipButton>,
            Has<ui::TutorialDoneButton>,
            Option<&ui::RadialMenuButton>,
            Option<&Action>,
            Option<&ui::SecondaryTabButton>,
            Option<&ui::BuildToolButton>,
        ),
        With<Button>,
    >,
    labels: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &garage::ButtonAction,
        ),
        With<garage::Callout>,
    >,
    projection: WorldProjection,
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    guide: Res<ui::PlacementGuide>,
    fault: Res<ui::TutorialFaultInjected>,
    chargers: Query<&Charger>,
) {
    test.frame += 1;
    let frame = test.frame;
    let (window_id, mut window) = window.into_inner();
    if std::mem::take(&mut test.pressed) {
        mouse.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window: window_id,
        });
        return;
    }
    if test.shift && frame > 59 {
        let Some((action, ring)) = test.tag.take() else {
            return;
        };
        let (node, pos, _, _) = labels
            .iter()
            .find(|(_, _, visible, a)| visible.get() && **a == action)
            .unwrap_or_else(|| panic!("missing part label for {action:?}"));
        let center = pos.translation / window.scale_factor();
        let half = node.size() * 0.5 / window.scale_factor();
        let area = Rect::from_center_half_size(center, half);
        assert!(
            half.min_element() > 8.
                && area.min.min_element() >= 0.
                && area.max.cmple(window.size()).all()
        );
        // The spare's button must be directly above or below it, never over
        // the other cable. Click the label alone, outside the part's hit area.
        if matches!(action, garage::ButtonAction::Do(Repair::Fit)) {
            assert!(
                (center.x - ring.x).abs() <= half.x,
                "spare at {ring}, label at {center}"
            );
        }
        assert!(!area.contains(ring) && ring.distance(center) > 25.);
        window
            .bypass_change_detection()
            .set_cursor_position(Some(center));
        mouse.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
            window: window_id,
        });
        test.pressed = true;
        return;
    }
    // Exercise wraparound, then return to the same operator with Back.
    // Neither Enter press may accidentally submit the next screen.
    if (3..=8).contains(&frame) || (23..=50).contains(&frame) {
        use KeyCode::*;
        let code = match frame {
            3..=8 => ArrowLeft,
            23..=44 => [
                Backspace, KeyA, KeyL, KeyE, KeyX, Space, KeyW, KeyE, KeyL, KeyL, KeyS,
            ][(frame - 23) / 2],
            45..=46 => Escape,
            _ => Enter,
        };
        let letter = frame
            .checked_sub(25)
            .and_then(|n| NAME.chars().nth(n / 2))
            .map(|c| c.to_string());
        let logical_key = match code {
            ArrowLeft => Key::ArrowLeft,
            Escape => Key::Escape,
            Backspace => Key::Backspace,
            Enter => Key::Enter,
            Space => Key::Space,
            _ => Key::Character(letter.as_deref().unwrap().to_lowercase().into()),
        };
        let down = frame % 2 == 1;
        keyboard.write(KeyboardInput {
            key_code: code,
            logical_key,
            text: letter.filter(|_| down).map(Into::into),
            repeat: false,
            state: if down {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            window: window_id,
        });
        return;
    }
    let tile = match frame {
        // These same legal targets sit behind the name and welcome dialogs.
        // Clicking an empty part of either dialog must not spend any cash.
        21 | 51 => Some((BuildTool::ChargerL2, 8, 5)),
        76..=82 => Some((BuildTool::ChargerDCFC150, 8, 5)),
        84..=85 => Some((BuildTool::ChargerDCFC150, 8, 9)),
        91..=92 => Some((BuildTool::ChargerL2, 10, 5)),
        105 => Some((BuildTool::Transformer500kVA, 13, 1)),
        _ => None,
    };
    let point = if let Some((tool, x, y)) = tile {
        let site = sites.active_site().unwrap();
        assert_eq!(build.selected_tool, tool);
        assert!(guide.anchors(site, tool).contains(&(x, y)));
        let view = projection.active().unwrap();
        assert!(view.site.is_some());
        // Use the outer end of the paint, beyond the actual bay cell.
        // Leave the AC purchase on the original plus sign.
        let world = if (76..=85).contains(&frame) {
            let (_, by) = site.grid.charger_bay_for_pad(x, y).unwrap();
            SiteGrid::grid_to_world(x, by) + vec2(1.36, (by - y) as f32 * 2.39) * (TILE_SIZE / 4.)
        } else {
            SiteGrid::grid_to_world(x, y)
        } + site.world_offset();
        let point = view
            .screen(world.extend(0.), 0.)
            .expect("project build tile");
        assert!(view.world_at(point).unwrap().distance(world) < 0.1);
        point
    } else if test.guided && frame == 128 {
        let charger = chargers
            .get(fault.target.expect("tutorial charger"))
            .unwrap();
        assert!(charger.current_fault.is_some());
        let (x, y) = charger.grid_position.unwrap();
        let site = sites.active_site().unwrap();
        let world = SiteGrid::grid_to_world(x, y) + site.world_offset();
        projection
            .active()
            .unwrap()
            .screen(world.extend(0.), 1.2)
            .unwrap()
    } else {
        let mut target = None;
        for (node, pos, visible, card, next, start, shift, skip, done, repair, action, tab, tool) in
            &buttons
        {
            let wanted = match frame {
                12 => card.is_some_and(|card| card.kind == CharacterKind::Mallard),
                19 => next,
                59 if test.shift => shift,
                59 => start,
                64 if !test.guided => skip,
                68 | 113 => action == Some(&Action::Open(Tab::BuildChargers)),
                73 => tool.is_some_and(|b| b.tool == BuildTool::ChargerDCFC150),
                89 => tool.is_some_and(|b| b.tool == BuildTool::ChargerL2),
                96 => tab.is_some_and(|t| t.tab == Tab::BuildInfra),
                100 => tool.is_some_and(|b| b.tool == BuildTool::Transformer500kVA),
                OPEN => action == Some(&Action::Start),
                136 if test.guided => {
                    repair.is_some_and(|b| b.action == ui::RadialMenuAction::Reboot)
                }
                150 if test.guided => done,
                _ => return,
            };
            if wanted && visible.get() && node.size().min_element() > 0. {
                assert!(target.is_none(), "duplicate visible button at {frame}");
                target = Some(pos.translation / window.scale_factor());
            }
        }
        target.unwrap_or_else(|| panic!("no visible control at {frame}"))
    };
    assert!(Rect::from_corners(Vec2::ZERO, window.size()).contains(point));
    // Only supply cursor coordinates to the hidden test window inside Bevy.
    // Don't tell the OS to reposition the user's mouse.
    window
        .bypass_change_detection()
        .set_cursor_position(Some(point));
    if matches!(frame, 76..=81 | 84 | 91) {
        return;
    }
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: window_id,
    });
    test.pressed = true;
}

#[allow(clippy::too_many_arguments)]
fn observe(
    mut commands: Commands,
    mut test: ResMut<Visit>,
    state: Res<State<AppState>>,
    (profile, setup, tutorial): (
        Res<PlayerProfile>,
        Option<Res<SetupStep>>,
        Res<TutorialState>,
    ),
    (mode, ledger): (Res<ViewMode>, Res<ui::LedgerModalState>),
    (game, build, clock): (Res<GameState>, Res<BuildState>, Res<GameClock>),
    sites: Res<MultiSiteManager>,
    name: Query<&Text, With<NameInputText>>,
    drivers: Query<(Entity, &Driver, &VehicleMovement, &BelongsToSite)>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    ports: Res<Ports>,
    display: Query<(&super::super::input::DisplayUnit, &Transform, &Visibility)>,
    mut exit: MessageWriter<AppExit>,
) {
    test.elapsed += 1;
    let frame = test.frame;
    assert!(
        test.elapsed < if test.shift { 4400 } else { 2100 },
        "onboarding timeout at {frame}, state {:?}, {} arrivals",
        state.get(),
        test.arrivals.len()
    );
    if frame == 0 {
        if test.elapsed == 3 && *state.get() == AppState::Loading {
            capture(&mut commands, &mut test, "launch");
        }
        return;
    }
    assert_eq!(*state.get(), AppState::Playing, "onboarding at {frame}");
    assert!(
        !ledger.is_open && !mode.flat,
        "shortcut escaped setup at {frame}"
    );
    let site = sites
        .active_site()
        .expect("automatically rented starter site");
    assert_eq!(sites.owned_sites.len(), 1);
    assert_eq!(site.archetype, SiteArchetype::ParkingLot);
    if test.shift && frame >= 59 {
        if frame >= 61 {
            assert!(tutorial.skipped && !tutorial.is_active());
            assert_eq!(site.grid.get_charger_bays().len(), 4);
            assert!(site.grid.validate_for_open().can_open);
            assert!(site.demand_state.enabled);
            assert_eq!(build.selected_tool, BuildTool::Select);
        }
        if frame == 61 {
            assert_eq!(
                game.cash,
                (LotTemplate::Large.starting_budget() - shift::price()) as f32
            );
        }
        if clock.in_service() {
            // A charger's lifetime counter settles when the customer leaves.
            // Read the in-flight driver's meter while the repair is running.
            if let Some(kwh) = drivers.iter().find_map(|(_, d, _, _)| {
                (d.id == "Opening pickup" && d.assigned_bay == Some((8, 8)))
                    .then_some(d.charge_received_kwh)
            }) {
                test.concurrent_kwh = test.concurrent_kwh.max(kwh);
            }
        }
        if let Some(at) = test.exited {
            assert!(build.is_open && !clock.in_service());
            let (target, _) = chargers
                .iter()
                .find(|(c, _)| c.grid_position == Some((10, 9)))
                .unwrap();
            assert!(target.current_fault.is_none() && !target.connectors.service);
            assert_eq!(target.connectors.revision, [1, 0]);
            assert!(target.rack.modules[1].online() && target.rack.modules[1].worn());
            assert!(
                test.concurrent_kwh > 0.,
                "No delivery on the neighbouring bay during repair"
            );
            game.ledger.verify_cash(game.cash).unwrap();
            if frame == at + 5 {
                capture(&mut commands, &mut test, "returned");
            }
            if frame > at + 12 && test.shots == test.saved {
                println!(
                    "Verified a real company service shift from operator selection, equipment purchase and guided reset through metered traffic and handback."
                );
                exit.write(AppExit::Success);
            }
        }
        return;
    }
    if frame < 82 {
        assert!(
            site.grid.get_charger_bays().is_empty(),
            "placed a charger through a dialog at {frame}"
        );
        assert_eq!(game.cash, LotTemplate::Large.starting_budget() as f32);
    }
    if matches!(frame, 80 | 84 | 91) {
        let (x, y, model) = match frame {
            80 => (8, 5, 3),
            84 => (8, 9, 3),
            _ => (10, 5, 1),
        };
        let (unit, pose, visible) = display.single().expect("one product preview");
        assert_eq!(unit.0, model);
        assert_ne!(*visible, Visibility::Hidden);
        let (_, by) = site.grid.charger_bay_for_pad(x, y).unwrap();
        assert!((pose.rotation * Vec3::Z).dot(Vec3::Z) * (y - by) as f32 > 0.999);
    } else if matches!(frame, 83 | 86 | 93 | 105) {
        assert!(display.iter().all(|(_, _, v)| *v == Visibility::Hidden));
    }
    if frame < OPEN {
        assert!(!build.is_open);
        assert_eq!(clock.game_time, 0.);
        assert!(!clock.is_paused(), "name entry toggled pause");
    }
    if frame >= 15 {
        assert_eq!(profile.character, Some(CharacterKind::Mallard));
    }
    if (23..=44).contains(&frame) {
        assert_eq!(setup.as_deref(), Some(&SetupStep::NameInput));
        assert_eq!(build.selected_tool, BuildTool::ChargerL2);
        assert!(!mode.compact);
    }
    match frame {
        4 => assert_eq!(profile.character, Some(CharacterKind::Mallard)),
        6 => assert_eq!(profile.character, Some(CharacterKind::Ant)),
        10 => {
            assert_eq!(setup.as_deref(), Some(&SetupStep::CharacterSelection));
            assert_eq!(profile.character, Some(CharacterKind::Raccoon));
            assert_eq!(site.grid.get_parking_bays().len(), 8);
            assert!(!site.grid.validate_for_open().can_open);
        }
        18 => capture(&mut commands, &mut test, "operator"),
        24 => assert!(profile.name.is_empty()),
        44 => {
            assert_eq!(profile.name, NAME);
            assert_eq!(name.single().unwrap().0, NAME);
            capture(&mut commands, &mut test, "name");
        }
        46 => assert_eq!(setup.as_deref(), Some(&SetupStep::CharacterSelection)),
        48 => {
            assert_eq!(setup.as_deref(), Some(&SetupStep::NameInput));
            assert_eq!(name.single().unwrap().0, NAME);
        }
        56 => {
            assert!(setup.is_none() && !mode.compact);
            assert_eq!(tutorial.current_step, Some(TutorialStep::Welcome));
            capture(&mut commands, &mut test, "welcome");
        }
        62 => {
            assert_eq!(tutorial.current_step, Some(TutorialStep::PlaceCharger));
            assert!(mode.compact && !mode.drawer);
            capture(&mut commands, &mut test, "guide");
        }
        66 => {
            assert_eq!(tutorial.skipped, !test.guided);
            assert_eq!(tutorial.is_active(), test.guided);
            assert!(mode.compact && !mode.drawer);
            assert_eq!(profile.name, NAME);
            assert_eq!(build.selected_tool, BuildTool::Select);
            capture(&mut commands, &mut test, "station");
        }
        80 => {
            assert!(mode.drawer);
            assert_eq!(build.selected_tool, BuildTool::ChargerDCFC150);
            capture(&mut commands, &mut test, "build");
        }
        95 => {
            if test.guided {
                assert_eq!(tutorial.current_step, Some(TutorialStep::PlaceTransformer));
            }
            assert_eq!(site.grid.get_charger_bays().len(), 3);
            assert!(!site.grid.validate_for_open().can_open);
        }
        104 => capture(&mut commands, &mut test, "infra"),
        118 => {
            if test.guided {
                assert_eq!(tutorial.current_step, Some(TutorialStep::StartDay));
                capture(&mut commands, &mut test, "open");
            }
            assert!(!mode.drawer);
            assert_eq!(site.grid.total_transformer_capacity(), 500.);
            assert!(site.grid.validate_for_open().can_open);
            let spent = BuildTool::Transformer500kVA.cost()
                + BuildTool::ChargerL2.cost()
                + 2 * BuildTool::ChargerDCFC150.cost();
            assert_eq!(
                game.cash,
                (LotTemplate::Large.starting_budget() - spent) as f32
            );
            assert!(site.driver_schedule.drivers.is_empty() && site.demand_state.enabled);
        }
        134 if test.guided => {
            assert_eq!(tutorial.current_step, Some(TutorialStep::FixCharger));
            capture(&mut commands, &mut test, "repair");
        }
        146 if test.guided => {
            assert_eq!(tutorial.current_step, Some(TutorialStep::SwitchSite));
            assert!(chargers.iter().all(|(c, _)| c.current_fault.is_none()));
            capture(&mut commands, &mut test, "finish");
        }
        154 if test.guided => assert!(tutorial.completed && !tutorial.skipped),
        _ => {}
    }
    if frame <= OPEN {
        return;
    }
    assert!(build.is_open && !clock.is_paused());
    if !(test.guided && (136..154).contains(&frame)) {
        assert!(mode.compact);
    }
    for (id, d, movement, owner) in &drivers {
        if !d.id.starts_with("proc_") {
            continue;
        }
        assert_eq!(owner.site_id, site.id);
        if d.state == DriverState::Arriving && !test.arrivals.contains(&id) {
            test.arrivals.push(id);
        }
        if test.charging.is_none()
            && test.arrivals.contains(&id)
            && movement.phase == MovementPhase::Parked
            && d.state == DriverState::Charging
            && d.charge_received_kwh > 0.
        {
            let (charger, owner) = chargers.get(d.assigned_charger.unwrap()).unwrap();
            assert_eq!(owner.site_id, site.id);
            assert!(
                charger.current_power_kw > 0. && charger.is_charging && ports.0.contains_key(&id)
            );
            println!(
                "{} charging at {:.1} kW on frame {frame}",
                d.id, charger.current_power_kw
            );
            test.charging = Some(id);
            capture(&mut commands, &mut test, "charging");
        }
    }
    if test.charging.is_some() && game.sessions_completed > 0 && test.saved == test.shots {
        assert!(site.total_revenue > 0. && site.energy_delivered_kwh_today > 0.);
        assert!(game.ledger.is_balanced() && game.ledger.verify_cash(game.cash).is_ok());
        println!(
            "Verified first play, name shortcuts, tutorial, starter rental, 3D placement, procedural charging and revenue in {frame} frames."
        );
        exit.write(AppExit::Success);
    }
}

// Use the keyboard for hints and precision tools, and click the moving
// cable labels through normal UI input. No edits to the player or the order.
fn play_shift(
    mut commands: Commands,
    mut test: ResMut<Visit>,
    garage: Res<garage::Garage>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut dwell: Local<u32>,
) {
    if test.frame < 60 || test.exited.is_some() {
        return;
    }
    keys.release(KeyCode::Enter);
    keys.release(KeyCode::KeyG);
    let Some(s) = garage.active.as_ref() else {
        if test.step == 3 {
            test.exited = Some(test.frame);
        }
        return;
    };
    let w = s.work();
    if s.tool_input(&mut keys) || w.remaining > 0. || s.travelling() {
        *dwell = 0;
        return;
    }
    *dwell += 1;
    if test.frame.is_multiple_of(240) {
        eprintln!(
            "Shift frame {} · {:?} · {}",
            test.frame,
            s.primary(),
            w.facts
        );
    }
    if *dwell < 5 {
        return;
    }
    *dwell = 0;
    match test.step {
        0 => {
            assert!(s.briefing && !s.guided);
            assert!(w.power.rack.modules[1].tripped);
            capture(&mut commands, &mut test, "order");
            keys.press(KeyCode::KeyG);
            test.step = 1;
        }
        1 => {
            assert!(s.guided);
            keys.press(KeyCode::Enter);
            test.step = 2;
        }
        2 if w.complete() => {
            let pulse = w.pulse.expect("the live shift should meter the load test");
            assert!(pulse.peak_kw > 0. && pulse.input_kwh > pulse.delivered_kwh);
            assert_eq!(w.parts, 350.);
            use Repair::*;
            assert_eq!(
                test.part_clicks,
                [
                    Check,
                    Directory,
                    Drawer(1),
                    Shield,
                    Guide,
                    Retainer,
                    Remove,
                    Fit,
                    Guide,
                    Retainer,
                    Shield,
                    Door,
                    Directory,
                    Startup,
                    LoadTest
                ]
            );
            capture(&mut commands, &mut test, "handback");
            test.step = 3;
        }
        _ => {
            use Repair::*;
            if s.primary() == Some(garage::ButtonAction::Do(Suspend)) {
                assert!(
                    w.elapsed < 5.,
                    "an opening shift starts beside the damaged charger"
                );
            }
            if let Some(a @ garage::ButtonAction::Do(part)) = s.primary()
                && match part {
                    Directory => w.directory,
                    Door => w.door,
                    Drawer(_) => w.power.drawer.is_some(),
                    Check | Shield | Guide | Retainer | Remove | Fit | Startup | LoadTest => true,
                    _ => false,
                }
            {
                let ring = s
                    .marker(a)
                    .unwrap_or_else(|| panic!("missing marker for {a:?}"));
                test.tag = Some((a, ring));
                test.part_clicks.push(part);
                let shot = match part {
                    Check => Some("verify"),
                    Directory if w.verified => Some("close"),
                    Fit => Some("cart"),
                    Shield if w.shield_out => Some("cover"),
                    Door => Some("latch"),
                    Startup => {
                        assert!(
                            !s.show_worker(),
                            "camera returned to panel search after repair"
                        );
                        Some("startup")
                    }
                    _ => None,
                };
                if let Some(label) = shot {
                    capture(&mut commands, &mut test, label);
                }
            } else {
                keys.press(KeyCode::Enter);
            }
        }
    }
}
