//! Navigate the 3D game with real UI hit testing, then restart during a
//! running shift. All mouse events are scoped to the hidden Bevy window.
use super::super::{
    Orbit, ViewMode,
    deck::Action,
    hud::kit::Pick,
    management::EnergyView,
    menu::{Choice, Page},
    view_bar::Lens,
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::ui::input::Button;
use kilowatt_tycoon::{
    audio::SoundEnabled,
    components::{Charger, Driver, SiteRoot},
    helpers::WorldProjection,
    resources::*,
    states::{self, AppState, SetupStep},
    ui::{self, SecondaryNav as Tab},
};
use std::time::Duration;

pub(super) fn install(app: &mut App) {
    app.init_resource::<Probe>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 24.,
        )))
        // Only the first launch skips the picker. Restart must recreate it.
        .add_systems(Startup, super::profile)
        .add_systems(PreUpdate, click.before(InputSystems))
        .add_systems(Last, check);
}

#[derive(Resource, Default)]
struct Probe {
    frame: usize,
    ticks: usize,
    mouse_down: bool,
    shots: usize,
    pending: usize,
    paused_at: f32,
    price: f32,
    cash: f32,
    sound: bool,
    units: UnitPreference,
    camera: Option<Orbit>,
    finished: bool,
}

fn capture(commands: &mut Commands, test: &mut Probe, name: &str) {
    test.shots += 1;
    test.pending += 1;
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still("", format!("menu-{name}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Probe>| test.pending -= 1);
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn click(
    mut test: ResMut<Probe>,
    state: Res<State<AppState>>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut keys: MessageWriter<KeyboardInput>,
    mut wheel: MessageWriter<MouseWheel>,
    help: Query<&ui::AmenityInfoButton>,
    kit: Query<&Pick>,
    guide: Res<ui::PlacementGuide>,
    layout: Query<
        (
            Entity,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&ui::PrimaryNavButton>,
        ),
        With<Button>,
    >,
    controls: Query<(
        Option<&Action>,
        Option<&Lens>,
        Option<&Choice>,
        Option<&ui::BuildToolButton>,
        Option<&ui::StrategyControl>,
        Has<ui::PlusButton>,
        Has<ui::LeaderboardCloseButton>,
        Has<ui::AchievementCloseButton>,
        Has<ui::LedgerCloseButton>,
        Option<&states::CharacterCard>,
        Has<states::NextButton>,
        Has<states::StartButton>,
        Has<ui::TutorialSkipButton>,
        Option<&ui::SecondaryTabButton>,
        Option<&states::GameOverButton>,
    )>,
    figure: Query<(&ComputedNode, &UiGlobalTransform), With<super::super::operators::FullLength>>,
    projection: WorldProjection,
    sites: Res<MultiSiteManager>,
) {
    test.ticks += 1;
    assert!(
        test.ticks < 850,
        "menu navigation stalled at {}",
        test.frame
    );
    let (id, mut window) = window.into_inner();
    let up = std::mem::take(&mut test.mouse_down);
    if up {
        mouse.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window: id,
        });
    }
    if *state.get() == AppState::Loading {
        return;
    }
    test.frame += 1;
    let frame = test.frame;
    if up {
        return;
    }
    if matches!(frame, 137 | 149) {
        let (node, pose) = figure.single().expect("pause turntable");
        let pos = (pose.translation + node.size() * vec2(0., 0.488)) / window.scale_factor();
        window
            .bypass_change_detection()
            .set_cursor_position(Some(pos));
        wheel.write(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            window: id,
            unit: MouseScrollUnit::Line,
            x: 0.,
            y: if frame == 137 { 7. } else { -7. },
        });
        return;
    }
    if frame == 188 {
        let center = window.size() * 0.5;
        window
            .bypass_change_detection()
            .set_cursor_position(Some(center));
        wheel.write(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            window: id,
            unit: MouseScrollUnit::Line,
            x: 0.,
            y: 4.,
        });
    }
    let mut send_key = |key_code: KeyCode, logical_key: Key, down: bool| {
        keys.write(KeyboardInput {
            key_code,
            logical_key,
            repeat: false,
            state: if down {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            window: id,
            text: None,
        });
    };
    if matches!(frame, 188 | 189) {
        for (code, key) in [
            (KeyCode::KeyW, Key::Character("w".into())),
            (KeyCode::KeyE, Key::Character("e".into())),
            (KeyCode::KeyF, Key::Character("f".into())),
            (KeyCode::KeyO, Key::Character("o".into())),
            (KeyCode::KeyV, Key::Character("v".into())),
            (KeyCode::KeyC, Key::Character("c".into())),
            (KeyCode::F8, Key::F8),
        ] {
            send_key(code, key, frame == 188);
        }
        return;
    }
    if matches!(frame, 400 | 401 | 414 | 415) {
        send_key(KeyCode::F6, Key::F6, frame == 400 || frame == 414);
        return;
    }
    if matches!(frame, 354 | 355) {
        send_key(KeyCode::Home, Key::Home, frame == 354);
        return;
    }
    for start in [
        27, 64, 102, 126, 153, 171, 175, 213, 227, 300, 322, 325, 366, 376, 390, 392,
    ] {
        if frame == start || frame == start + 1 {
            send_key(KeyCode::Escape, Key::Escape, frame == start);
            return;
        }
    }
    for (start, code, key) in [
        (304, KeyCode::Digit3, "3"),
        (308, KeyCode::Digit5, "5"),
        (320, KeyCode::KeyX, "x"),
        (402, KeyCode::Digit7, "7"),
        (410, KeyCode::KeyU, "u"),
    ] {
        if frame == start || frame == start + 1 {
            send_key(code, Key::Character(key.into()), frame == start);
            return;
        }
    }
    let point = if matches!(frame, 310 | 318 | 384) {
        let site = sites.active_site().unwrap();
        let tool = if frame != 310 {
            BuildTool::AmenityWifiRestrooms
        } else {
            BuildTool::Transformer500kVA
        };
        let view = projection.active().unwrap();
        let center = window.size() * vec2(0.62, 0.68);
        let pos = guide
            .anchors(site, tool)
            .iter()
            .filter_map(|&(x, y)| {
                let point = SiteGrid::grid_to_world(x, y) + site.world_offset();
                view.screen(point.extend(0.), 0.)
            })
            .min_by(|a, b| {
                a.distance_squared(center)
                    .total_cmp(&b.distance_squared(center))
            })
            .expect("buildable frontage");
        if frame != 384 {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(pos));
            return;
        }
        pos
    } else if frame == 25 {
        let site = sites.active_site().unwrap();
        let pos = SiteGrid::grid_to_world(8, 5) + site.world_offset();
        projection
            .active()
            .unwrap()
            .screen(pos.extend(0.), 0.)
            .expect("build pad")
    } else {
        let mut target = None;
        for (entity, node, pose, visible, primary) in &layout {
            if !visible.get() || node.size().min_element() <= 0. {
                continue;
            }
            let (
                action,
                lens,
                choice,
                tool,
                pricing,
                plus,
                board_x,
                achievement_x,
                ledger_x,
                card,
                next,
                start,
                skip,
                tab,
                replay,
            ) = controls.get(entity).unwrap();
            let matches = match frame {
                8 | 180 => action == Some(&Action::Start),
                13 => tool.is_some_and(|b| b.tool == BuildTool::ChargerL2),
                17 | 23 => kit.get(entity).ok() == Some(&Pick::Customize),
                19 => kit.get(entity).ok() == Some(&Pick::Finish(2)),
                21 => kit.get(entity).ok() == Some(&Pick::Swivel),
                15 => {
                    kit.get(entity).ok()
                        == Some(&Pick::Wiring(
                            kilowatt_tycoon::systems::garage::Wiring::Nacs,
                        ))
                }
                306 => {
                    kit.get(entity).ok()
                        == Some(&Pick::Wiring(
                            kilowatt_tycoon::systems::garage::Wiring::Mixed,
                        ))
                }
                30 | 55 | 207 => action == Some(&Action::Close),
                33 | 45 | 50 | 194 | 224 | 358 | 374 | 394 => action == Some(&Action::Manage),
                35 => action == Some(&Action::Open(Tab::StrategyPricing)),
                40 => plus && pricing == Some(&ui::StrategyControl::EnergyPrice),
                47 => action == Some(&Action::Open(Tab::StatsOperations)),
                52 | 196 | 368 => action == Some(&Action::Open(Tab::StatsSummary)),
                360 | 396 => action == Some(&Action::Open(Tab::StrategyOpex)),
                362 => action == Some(&Action::BackToManage),
                364 => action == Some(&Action::Open(Tab::StrategyPower)),
                370 => tab.is_some_and(|b| b.tab == Tab::StatsPower),
                60 | 372 => action == Some(&Action::Demand),
                70 | 91 | 108 | 329 | 398 => lens == Some(&Lens::Camera),
                333 => lens == Some(&Lens::Row),
                76 => lens == Some(&Lens::Right),
                81 => lens == Some(&Lens::Closer),
                86 => lens == Some(&Lens::Fit),
                96 => lens == Some(&Lens::Photo),
                112 => lens == Some(&Lens::Toggle),
                412 => primary.is_some_and(|b| b.nav == ui::PrimaryNav::Strategy),
                114 => primary.is_some_and(|b| b.nav == ui::PrimaryNav::Upgrades),
                117 => lens == Some(&Lens::Return),
                122 | 294 => action == Some(&Action::Sites),
                132 | 230 => lens == Some(&Lens::Menu),
                138 => choice == Some(&Choice::Sound),
                142 => choice == Some(&Choice::Units),
                147 => choice == Some(&Choice::Controls),
                158 | 235 => choice == Some(&Choice::Restart),
                162 => choice == Some(&Choice::Cancel),
                167 => choice == Some(&Choice::Resume),
                185 => action == Some(&Action::Cash),
                191 => ledger_x,
                200 => action == Some(&Action::Leaders),
                204 => board_x,
                210 | 216 => action == Some(&Action::Rating),
                221 => achievement_x,
                240 => choice == Some(&Choice::Confirm),
                258 => card.is_some_and(|c| c.kind == CharacterKind::Ant),
                264 => next,
                270 => start,
                277 => skip,
                281 | 378 => action == Some(&Action::Open(Tab::BuildChargers)),
                285 => tab.is_some_and(|b| b.tab == Tab::BuildInfra),
                288 => tab.is_some_and(|b| b.tab == Tab::BuildSecurity),
                290 => tool.is_some_and(|b| b.tool == BuildTool::RfBooster),
                292 => tool.is_some_and(|b| b.tool == BuildTool::SecuritySystem),
                312 | 380 | 405 => tab.is_some_and(|b| b.tab == Tab::BuildAmenities),
                316 | 382 => tool.is_some_and(|b| b.tool == BuildTool::AmenityWifiRestrooms),
                314 => help
                    .get(entity)
                    .is_ok_and(|b| b.tool == BuildTool::AmenityWifiRestrooms),
                407 => tool.is_some_and(|b| b.tool == BuildTool::AmenityRestaurant),
                431 => matches!(replay, Some(states::GameOverButton::PlayAgain)),
                _ => return,
            };
            if matches {
                assert!(target.is_none(), "ambiguous menu button at {frame}");
                target = Some(pose.translation / window.scale_factor());
            }
        }
        target.unwrap_or_else(|| panic!("missing visible control at {frame} in {:?}", state.get()))
    };
    assert!(
        Rect::from_corners(Vec2::ZERO, window.size()).contains(point),
        "menu button off screen at {frame}"
    );
    window
        .bypass_change_detection()
        .set_cursor_position(Some(point));
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: id,
    });
    test.mouse_down = true;
}

fn check_catalogue(sites: &MultiSiteManager) {
    let offers = sites.available_sites_list();
    let kinds = SiteArchetype::all_variants();
    assert_eq!(offers.len(), kinds.len());
    for kind in kinds {
        assert!(
            offers.iter().any(|site| site.archetype == *kind),
            "missing station {kind:?}"
        );
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn check(
    mut commands: Commands,
    mut test: ResMut<Probe>,
    state: Res<State<AppState>>,
    (mode, page, energy): (Res<ViewMode>, Res<Page>, Res<EnergyView>),
    (mut game, build, clock): (ResMut<GameState>, Res<BuildState>, Res<GameClock>),
    camera: Single<&Orbit>,
    studio: Query<&Transform, With<super::super::operators::StudioLens>>,
    (legacy, toolbar, sections): (
        Query<(), With<ui::OverlayRoot>>,
        Query<(&Action, &ComputedNode, &InheritedVisibility), With<Button>>,
        Query<(&ui::SecondaryTabButton, &ComputedNode, &InheritedVisibility)>,
    ),
    sites: Res<MultiSiteManager>,
    nav: Res<ui::NavigationState>,
    structures: Query<(&super::super::input::DisplayStructure, &Visibility)>,
    (sound, units): (Res<SoundEnabled>, Res<UnitSystem>),
    (ledger, achievements, board): (
        Res<ui::LedgerModalState>,
        Res<ui::AchievementModalState>,
        Res<ui::LeaderboardModalState>,
    ),
    (setup, profile): (Option<Res<SetupStep>>, Res<PlayerProfile>),
    (chargers, roots, drivers): (
        Query<&Charger>,
        Query<Entity, With<SiteRoot>>,
        Query<Entity, With<Driver>>,
    ),
    mut exit: MessageWriter<AppExit>,
) {
    if *state.get() == AppState::Loading || test.frame == 0 {
        return;
    }
    let site = sites
        .active_site()
        .expect("station lost during menu transition");
    let frame = test.frame;
    let in_pause = matches!(frame,134..=167|173..=175|232..=240);
    if in_pause {
        assert_eq!(*state.get(), AppState::Paused, "pause frame {frame}");
    }
    if mode.compact {
        let shown = [
            mode.drawer,
            mode.manage,
            mode.locations,
            mode.view_controls,
            energy.open,
        ];
        assert!(
            shown.iter().filter(|&&open| open).count() <= 1,
            "overlapping menus at {frame}: {shown:?}"
        );
    }
    let expected: Option<&[Tab]> = match frame {
        44 | 49 | 115 | 361 | 365 | 411 => Some(&[]),
        413 => Some(Tab::tabs_for_primary(ui::PrimaryNav::Strategy)),
        54 | 371 => Some(&[Tab::StatsSummary, Tab::StatsPower]),
        287 | 291 | 315 | 404 | 408 => Some(Tab::tabs_for_primary(ui::PrimaryNav::Build)),
        _ => None,
    };
    if let Some(expected) = expected {
        let visible: Vec<_> = sections
            .iter()
            .filter_map(|(button, node, vis)| {
                (vis.get() && node.size().min_element() > 0.).then_some(button.tab)
            })
            .collect();
        assert_eq!(
            visible.len(),
            expected.len(),
            "extra tabs at {frame}: {visible:?}"
        );
        assert!(
            expected.iter().all(|tab| visible.contains(tab)),
            "wrong tabs at {frame}: {visible:?}"
        );
    }
    // Check the actual laid-out choices before and after Escape, and after
    // each selection. A hidden popup can still have mounted Button entities.
    if matches!(frame, 44 | 49 | 54 | 226 | 229) {
        for tab in [
            Tab::StrategyPricing,
            Tab::StrategyPower,
            Tab::StrategyOpex,
            Tab::StatsOperations,
            Tab::StatsSummary,
        ] {
            let visible = toolbar
                .iter()
                .filter(|(action, node, vis)| {
                    **action == Action::Open(tab) && vis.get() && node.size().min_element() > 0.
                })
                .count();
            assert_eq!(
                visible,
                usize::from(frame == 226),
                "Manage {tab:?} at {frame}"
            );
        }
    }
    match frame {
        6 => {
            test.price = site.service_strategy.pricing.flat.price_kwh;
            test.sound = sound.0;
            test.units = units.0;
            assert!(mode.compact && !mode.drawer);
        }
        11 => assert!(mode.drawer && !build.is_open),
        16 => capture(&mut commands, &mut test, "connectors"),
        22 => capture(&mut commands, &mut test, "customize"),
        24 => {
            assert_eq!(build.selected_tool, BuildTool::ChargerL2);
            test.cash = game.cash;
            capture(&mut commands, &mut test, "build");
        }
        27 => {
            assert_eq!(site.grid.get_charger_bays().len(), 1);
            assert!(site.grid.validate_for_open().can_open);
            let installed = chargers.single().expect("customized charger");
            assert_eq!(installed.connectors.finish, 2);
            assert_eq!(installed.connector_name(), "NACS");
            assert_eq!(installed.connectors.reinforced_guide, [true, false]);
            assert_eq!(
                test.cash - game.cash,
                (BuildTool::ChargerL2.cost() + 85 + 125) as f32
            );
            game.ledger.verify_cash(game.cash).unwrap();
            test.cash = game.cash;
        }
        29 => {
            assert!(mode.drawer, "Escape should put down the tool first");
            assert_eq!(build.selected_tool, BuildTool::Select);
        }
        32 => assert!(!mode.drawer),
        44 => {
            assert!(mode.drawer && nav.secondary == Tab::StrategyPricing);
            assert!(site.service_strategy.pricing.flat.price_kwh > test.price);
            capture(&mut commands, &mut test, "pricing");
        }
        49 => {
            assert!(mode.drawer && nav.secondary == Tab::StatsOperations);
            capture(&mut commands, &mut test, "operations");
        }
        54 => {
            assert!(mode.drawer && nav.secondary == Tab::StatsSummary);
            capture(&mut commands, &mut test, "reports");
        }
        62 => assert!(energy.open),
        67 => assert!(!energy.open),
        74 => {
            assert!(mode.view_controls);
            capture(&mut commands, &mut test, "camera");
        }
        88 => assert!(!mode.view_controls),
        100 => {
            assert!(mode.photo.is_some());
            capture(&mut commands, &mut test, "photo");
        }
        105 => assert!(mode.photo.is_none()),
        115 => {
            assert!(mode.flat);
            assert_eq!(nav.secondary, Tab::Upgrades);
            capture(&mut commands, &mut test, "classic-upgrades");
        }
        120 => assert!(mode.compact && !mode.flat),
        124 => assert!(mode.locations),
        129 => assert!(!mode.locations),
        136 => {
            assert!(!mode.compact);
            assert_eq!(game.cash, test.cash);
            capture(&mut commands, &mut test, "pause");
        }
        145 => {
            let eye = studio.single().expect("pause lens").translation;
            assert!(eye.z < 1.7 && eye.y < 0.72, "could not inspect boots");
            capture(&mut commands, &mut test, "boots");
            assert_ne!(test.units, units.0);
            assert_ne!(test.sound, sound.0);
        }
        151 => {
            assert!(*page == Page::Controls);
            capture(&mut commands, &mut test, "controls");
        }
        156 => {
            assert!(*page == Page::Main);
            assert!(studio.single().unwrap().translation.z > 5.48);
        }
        160 => {
            assert!(*page == Page::Restart);
            capture(&mut commands, &mut test, "restart");
        }
        165 => assert!(*page == Page::Main),
        170 | 178 => {
            assert!(mode.compact && !build.is_open);
            assert_eq!(game.cash, test.cash);
            assert_eq!(site.grid.get_charger_bays().len(), 1);
            assert!(site.service_strategy.pricing.flat.price_kwh > test.price);
        }
        183 => assert!(build.is_open),
        187 => test.camera = Some(**camera),
        189 => {
            assert!(ledger.is_open);
            let before = test.camera.unwrap();
            assert_eq!(
                camera.focus, before.focus,
                "camera panned behind the ledger"
            );
            assert_eq!(camera.yaw, before.yaw, "camera rotated behind the ledger");
            assert_eq!(
                camera.distance, before.distance,
                "camera zoomed behind the ledger"
            );
            assert!(!mode.follow.enabled && mode.photo.is_none());
            capture(&mut commands, &mut test, "ledger");
        }
        194 => assert!(!ledger.is_open),
        202 => {
            assert!(board.is_open);
            capture(&mut commands, &mut test, "leaderboard");
        }
        206 => assert!(!board.is_open),
        215 => assert!(!achievements.is_open && mode.compact),
        219 => {
            assert!(achievements.is_open);
            capture(&mut commands, &mut test, "achievements");
        }
        226 => assert!(!achievements.is_open),
        229 => {
            assert_eq!(
                *state.get(),
                AppState::Playing,
                "Escape paused behind Manage"
            );
            assert!(mode.compact && !mode.drawer);
        }
        233 => test.paused_at = clock.game_time,
        238 => {
            assert!(test.paused_at > 0.);
            assert_eq!(test.paused_at, clock.game_time);
        }
        255 => {
            assert_eq!(setup.as_deref(), Some(&SetupStep::CharacterSelection));
            assert_eq!(sites.owned_sites.len(), 1);
            check_catalogue(&sites);
            assert_eq!(roots.iter().count(), 1);
            assert_eq!(clock.day, 1);
            assert_eq!(clock.game_time, 0.);
            assert!(!build.is_open && drivers.is_empty() && chargers.is_empty());
            assert_eq!(site.grid.get_parking_bays().len(), 8);
            assert!(site.grid.get_charger_bays().is_empty());
            assert_eq!(site.service_strategy.pricing.flat.price_kwh, test.price);
            assert_eq!(game.cash, LotTemplate::Large.starting_budget() as f32);
            assert_ne!(test.units, units.0);
            assert_ne!(test.sound, sound.0);
            game.ledger.verify_cash(game.cash).unwrap();
            capture(&mut commands, &mut test, "new-game");
        }
        262 => assert_eq!(profile.character, Some(CharacterKind::Ant)),
        279 => assert!(mode.compact && setup.is_none()),
        287 => assert_eq!(nav.secondary, Tab::BuildInfra),
        289 => assert_eq!(nav.secondary, Tab::BuildSecurity),
        291 => {
            assert_eq!(build.selected_tool, BuildTool::RfBooster);
            capture(&mut commands, &mut test, "security");
        }
        293 => assert_eq!(build.selected_tool, BuildTool::SecuritySystem),
        296 => {
            assert_eq!(build.selected_tool, BuildTool::Select);
            assert!(mode.locations && !mode.drawer);
            capture(&mut commands, &mut test, "fresh-sites");
        }
        303 | 327 => assert!(!mode.drawer && !mode.locations),
        306 => {
            assert!(mode.drawer);
            assert_eq!(nav.secondary, Tab::BuildChargers);
            assert_eq!(build.selected_tool, BuildTool::ChargerDCFC150);
        }
        307 => capture(&mut commands, &mut test, "mixed"),
        311 => {
            assert_eq!(nav.secondary, Tab::BuildInfra);
            assert_eq!(build.selected_tool, BuildTool::Transformer500kVA);
            assert!(
                structures
                    .iter()
                    .any(|(sample, shown)| sample.0 == build.selected_tool
                        && *shown != Visibility::Hidden)
            );
            capture(&mut commands, &mut test, "power");
        }
        314 => {
            assert_eq!(nav.secondary, Tab::BuildAmenities);
            assert_eq!(build.selected_tool, BuildTool::Select);
            assert!(!build.is_dragging && build.last_placed_tile.is_none());
        }
        315 => capture(&mut commands, &mut test, "amenities"),
        319 => {
            assert_eq!(build.selected_tool, BuildTool::AmenityWifiRestrooms);
            assert!(
                structures
                    .iter()
                    .any(|(sample, shown)| sample.0 == build.selected_tool
                        && *shown != Visibility::Hidden)
            );
            capture(&mut commands, &mut test, "amenity-preview");
        }
        321 => {
            assert_eq!(nav.secondary, Tab::BuildChargers);
            assert_eq!(build.selected_tool, BuildTool::Sell);
        }
        324 => {
            assert!(mode.drawer);
            assert_eq!(build.selected_tool, BuildTool::Select);
        }
        350 => {
            assert!(!mode.view_controls && camera.distance < camera.fit * 0.55);
            capture(&mut commands, &mut test, "empty-row");
        }
        357 => assert!((camera.distance - camera.fit).abs() < 0.01),
        359 | 363 | 367 | 375 => assert!(mode.manage),
        361 => {
            assert_eq!(nav.secondary, Tab::StrategyOpex);
            capture(&mut commands, &mut test, "running-costs");
        }
        365 => assert_eq!(nav.secondary, Tab::StrategyPower),
        369 => assert_eq!(nav.secondary, Tab::StatsSummary),
        371 => {
            assert_eq!(nav.secondary, Tab::StatsPower);
            capture(&mut commands, &mut test, "grid-report");
        }
        373 => assert!(energy.open),
        377 => assert!(!mode.manage),
        383 => {
            assert!(site.grid.amenities.is_empty());
            test.cash = game.cash;
        }
        388 => {
            assert_eq!(site.grid.amenities.len(), 1);
            assert_eq!(site.grid.amenities[0].2, AmenityType::WifiRestrooms);
            assert_eq!(
                test.cash - game.cash,
                BuildTool::AmenityWifiRestrooms.cost() as f32
            );
            capture(&mut commands, &mut test, "amenity-built");
        }
        397 => {
            assert_eq!(nav.secondary, Tab::StrategyOpex);
            assert_eq!(site.service_strategy.amenity_cost_per_hour(), 5.);
            capture(&mut commands, &mut test, "costs-built");
        }
        399 => assert!(mode.view_controls && !mode.drawer),
        404 => {
            assert!(mode.flat && nav.secondary == Tab::BuildInfra);
            assert_eq!(build.selected_tool, BuildTool::Transformer2500kVA);
            capture(&mut commands, &mut test, "classic-power");
        }
        408 => {
            assert!(mode.flat && nav.secondary == Tab::BuildAmenities);
            assert_eq!(build.selected_tool, BuildTool::AmenityRestaurant);
            capture(&mut commands, &mut test, "classic-amenities");
        }
        411 => {
            assert!(mode.flat && nav.secondary == Tab::Upgrades);
            assert_eq!(build.selected_tool, BuildTool::Select);
        }
        413 => {
            assert!(mode.flat && nav.secondary == Tab::StrategyPricing);
            capture(&mut commands, &mut test, "classic-manage");
        }
        417 => assert!(mode.compact && !mode.drawer),
        // The shared simulation is open-ended. Inject an end condition only
        // here, letting the normal transition and replay button handle it.
        419 => game.result = GameResult::LostReputation,
        427 => {
            assert_eq!(*state.get(), AppState::GameOver);
            assert!(legacy.is_empty(), "two end-of-run screens were spawned");
            capture(&mut commands, &mut test, "end");
        }
        444.. if test.pending == 0 && !test.finished => {
            assert_eq!(setup.as_deref(), Some(&SetupStep::CharacterSelection));
            assert_eq!(*state.get(), AppState::Playing);
            assert_eq!(game.result, GameResult::InProgress);
            assert_eq!(sites.owned_sites.len(), 1);
            check_catalogue(&sites);
            assert_eq!(roots.iter().count(), 1);
            assert_eq!(clock.day, 1);
            test.finished = true;
            println!(
                "Verified station menus, shortcuts, records, camera, pause, restart and replay with {} maps and {} captures.",
                sites.available_sites_list().len(),
                test.shots
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
