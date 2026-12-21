//! Exercise the shipped inspector and power dashboard using the real menu
//! buttons, keyboard shortcuts and shared UI systems, in a disposable game.
use super::super::{
    deck::Action as Deck,
    energy::EnergyPanel,
    inspect,
    management::{EnergyButton, EnergyView, PowerControls},
    meters::ChargerBadge,
    power_map,
    upgrades::{Control as Upgrade, Listing},
};
use super::{Run, drive};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{Charger, FaultType, RemoteAction},
    events::{RemoteActionRequestEvent, TechnicianDispatchEvent},
    helpers::{GamePointer, WorldProjection},
    resources::*,
    systems::GameSystemSet,
    ui::{self, RadialMenuAction as Action},
};

#[derive(Resource, Default)]
struct Probe {
    frame: usize,
    charger: Option<Entity>,
    faulty: Option<Entity>,
    before: f32,
    price: f32,
    booster: Option<(i32, i32)>,
    shots: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Probe>()
        .add_systems(Update, input.after(drive).before(GameSystemSet::Input))
        .add_systems(Last, (inspect_result, verify_readings));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    run: Res<Run>,
    mut test: ResMut<Probe>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut clock: ResMut<GameClock>,
    mut time: ResMut<TimeUpdateStrategy>,
    mut pointer: ResMut<GamePointer>,
    view: WorldProjection,
    sites: Res<MultiSiteManager>,
    guide: Res<ui::PlacementGuide>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut chargers: Query<(Entity, &mut Charger)>,
    mut buttons: Query<(
        &mut Interaction,
        (&ComputedNode, &InheritedVisibility),
        (Option<&inspect::Command>, Has<inspect::Details>),
        Option<&ui::RadialMenuButton>,
        Has<EnergyButton>,
        (Option<&Deck>, Option<&ui::BuildToolButton>),
        Option<&ui::SecondaryTabButton>,
        Option<&super::super::view_bar::Lens>,
        Option<&ChargerBadge>,
        Has<PowerControls>,
        Option<&ui::StrategyControl>,
        Has<ui::PlusButton>,
        Option<&Upgrade>,
        Has<Listing>,
        Option<&ui::FaultRow>,
    )>,
) {
    if !run.capture {
        return;
    }
    test.frame += 1;
    let frame = test.frame;
    assert!(frame < 170, "management acceptance stalled");
    let site = sites.active_site().unwrap();
    let pick = |x, y| {
        view.active()
            .unwrap()
            .screen(
                (SiteGrid::grid_to_world(x, y) + site.world_offset()).extend(0.),
                1.2,
            )
            .unwrap()
    };
    match frame {
        1 => {
            pointer.screen_position = Some(pick(8, 5));
            pointer.just_pressed = true;
            test.charger = chargers
                .iter()
                .find(|(_, c)| c.grid_position == Some((8, 5)))
                .map(|(id, _)| id);
        }
        13 => keys.press(KeyCode::KeyM),
        14 => keys.release(KeyCode::KeyM),
        16 => keys.press(KeyCode::KeyK),
        17 => keys.release(KeyCode::KeyK),
        22 | 26 => keys.press(KeyCode::F6),
        23 | 27 => keys.release(KeyCode::F6),
        34 => {
            // Select the same live unit via the exposed corner of its
            // parking space, outside both the cabinet and the vehicle.
            let point = site.world_offset()
                + SiteGrid::grid_to_world(8, 4)
                + vec2(-1.59, -1.77) * (TILE_SIZE / crate::live::bay::PITCH);
            pointer.screen_position = view.active().unwrap().screen(point.extend(0.), 0.);
            pointer.just_pressed = true;
        }
        56 => keys.press(KeyCode::KeyP),
        57 => keys.release(KeyCode::KeyP),
        65 => keys.press(KeyCode::Escape),
        66 => keys.release(KeyCode::Escape),
        // The long timestep is for paused camera transitions only. Restore
        // the live timestep before comparing dispatch with the next reading.
        122 => {
            *time = TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1. / 60.))
        }
        124 => clock.set_speed(GameSpeed::Normal),
        132 => {
            keys.press(KeyCode::Home);
            clock.set_speed(GameSpeed::Paused);
        }
        133 => keys.release(KeyCode::Home),
        142..=145 => {
            let map = view.active().unwrap();
            let project = |(x, y)| {
                map.screen(
                    (SiteGrid::grid_to_world(x, y) + site.world_offset()).extend(0.),
                    0.,
                )
            };
            let tile = test.booster.get_or_insert_with(|| {
                guide
                    .anchors(site, BuildTool::RfBooster)
                    .iter()
                    .copied()
                    .filter(|&tile| {
                        project(tile)
                            .is_some_and(|p| Rect::new(430., 110., 1520., 760.).contains(p))
                    })
                    .max_by(|&a, &b| {
                        let quality = |p| site.rf_environment.preview_booster(p).weakest.sinr_db();
                        quality(a).total_cmp(&quality(b))
                    })
                    .expect("an affordable booster location in the map viewport")
            });
            pointer.screen_position = project(*tile);
        }
        76 | 81 | 87 => {
            let (id, mut c) = chargers
                .iter_mut()
                .find(|(_, c)| c.grid_position == Some((4, 9)))
                .unwrap();
            c.current_fault = Some(match frame {
                76 => FaultType::CommunicationError,
                81 => FaultType::FirmwareFault,
                // Ground faults still use the ordinary dispatch queue.
                // A cable fault instead opens the on-site job in service_test.
                _ => FaultType::GroundFault,
            });
            c.fault_discovered = true;
            c.fault_is_detected = true;
            if frame == 87 {
                test.faulty = Some(id);
            } else {
                selected.0 = Some(id);
            }
        }
        // Each restart was shown under way. End it now, the soft reboot
        // working and the hard reboot failing, so both outcomes are seen.
        80 | 84 => {
            let (_, mut c) = chargers
                .iter_mut()
                .find(|(_, c)| c.grid_position == Some((4, 9)))
                .unwrap();
            let restart = c.restart.as_mut().expect("a restart under way");
            restart.remaining_secs = 0.;
            restart.clears = frame == 80;
        }
        _ => {}
    }
    use inspect::Command::*;
    let mut fired = 0;
    for (
        mut interaction,
        (node, visible),
        (command, details),
        action,
        energy,
        (primary, tool),
        secondary,
        lens,
        badge,
        controls,
        policy,
        plus,
        upgrade,
        listing,
        fault,
    ) in &mut buttons
    {
        let press = match frame {
            3 => command == Some(&Focus),
            5 => command == Some(&Meter),
            7 => command == Some(&Next),
            9 => command == Some(&Previous),
            87 => primary == Some(&Deck::Open(ui::SecondaryNav::StatsOperations)),
            89 => fault.is_some_and(|r| Some(r.0) == test.faulty),
            17 => command == Some(&Next),
            19 => command == Some(&Previous),
            20 => command == Some(&Cable),
            30 | 35 => details,
            78 | 83 => action.is_some_and(|a| a.action == Action::Reboot),
            101 => action.is_some_and(|a| a.action == Action::Dispatch),
            32 | 36 => action.is_some_and(|a| a.action == Action::UpgradeAntiTheft),
            38 | 69 | 105 => energy && lens.is_some(),
            72 => badge.is_some_and(|b| Some(b.0) == test.charger),
            57 | 85 => primary == Some(&Deck::Manage),
            58 => primary == Some(&Deck::Open(ui::SecondaryNav::StatsSummary)),
            61 => secondary.is_some_and(|p| p.tab == ui::SecondaryNav::StatsPower),
            132 => primary == Some(&Deck::Activity),
            137 => secondary.is_some_and(|p| p.tab == ui::SecondaryNav::BuildSecurity),
            139 => tool.is_some_and(|button| button.tool == BuildTool::RfBooster),
            68 | 112 | 135 => primary == Some(&Deck::Open(ui::SecondaryNav::BuildChargers)),
            74 => command == Some(&Close),
            107 => controls,
            110 | 123 => plus && policy == Some(&ui::StrategyControl::BessMode),
            114 => primary == Some(&Deck::Open(ui::SecondaryNav::Upgrades)),
            115 => upgrade == Some(&Upgrade::Expand(super::super::upgrades::Group::Power)),
            116 => {
                listing && upgrade == Some(&Upgrade::Preview(UpgradeId::AdvancedPowerManagement))
            }
            117 => upgrade == Some(&Upgrade::Install(UpgradeId::AdvancedPowerManagement)),
            120 => upgrade == Some(&Upgrade::Page(ui::SecondaryNav::StrategyPower)),
            128 => energy && lens.is_some(),
            130 => energy && lens.is_none(),
            _ => return,
        };
        if press && visible.get() && node.size().min_element() > 0. {
            *interaction = Interaction::Pressed;
            fired += 1;
        }
    }
    assert_eq!(fired, 1, "control at {frame}");
}

// Check the actual UI descendants, including layout, independently of the
// projection model. A mounted panel with stale or empty text must fail.
#[allow(clippy::too_many_arguments)]
fn verify_readings(
    test: Res<Probe>,
    sites: Res<MultiSiteManager>,
    chargers: Query<&Charger>,
    inspector: Query<Entity, With<ui::DockedInspector>>,
    dashboard: Single<Entity, With<EnergyPanel>>,
    children: Query<&Children>,
    fields: Query<(&Text, &ComputedNode)>,
    total: Single<&Text, With<ui::PowerTotalLabel>>,
    ticker: Single<&Text, With<ui::NewsTickerText>>,
    environment: Res<EnvironmentState>,
) {
    if !matches!(test.frame, 15 | 16 | 21 | 52 | 73 | 98 | 129) {
        return;
    }
    let site = sites.active_site().unwrap();
    let shows = |root, value: &str| {
        children.iter_descendants(root).any(|child| {
            fields.get(child).is_ok_and(|(text, layout)| {
                text.0.contains(value) && layout.size().min_element() > 0.
            })
        })
    };
    match test.frame {
        15 | 73 => {
            let c = chargers.get(test.charger.unwrap()).unwrap();
            let kw = format!("{:.1}", c.current_power_kw);
            let label = format!("{} / {:.0} kW", kw.trim_end_matches(".0"), c.rated_power_kw);
            assert!(shows(inspector.single().unwrap(), &label), "{label}");
        }
        16 => {
            let root = inspector.single().unwrap();
            assert!(shows(root, "Back [K]"));
            assert!(shows(root, " m  ·  Connected"));
        }
        21 => assert!(shows(inspector.single().unwrap(), "Cable [K]")),
        52 | 129 => {
            let meter = &site.utility_meter;
            let net = meter.net_bill();
            assert_eq!(total.0, format!("{:.0} kVA", site.phase_loads.total_load()));
            assert!(shows(
                *dashboard,
                &format!("{:.1}", site.grid_import.current_kw)
            ));
            assert!(shows(
                *dashboard,
                &format!("{:.1} kW", meter.closing_demand_kw())
            ));
            assert!(shows(*dashboard, &format!("${net:.2}")));
        }
        98 => {
            assert!(shows(
                inspector.single().unwrap(),
                FaultType::GroundFault.display_name()
            ));
            if let Some(news) = &environment.active_news {
                assert_eq!(&ticker.0, news);
            } else {
                assert!(ticker.0.contains("attention"), "{}", ticker.0);
            }
        }
        _ => unreachable!(),
    }
}

fn snap(commands: &mut Commands, name: &str) {
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still("", format!("{name}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Probe>| test.shots += 1);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn inspect_result(
    mut test: ResMut<Probe>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
    selected: Res<SelectedChargerEntity>,
    game: Res<GameState>,
    sites: Res<MultiSiteManager>,
    chargers: Query<&Charger>,
    menu: Query<(&ui::RadialMenu, Has<ui::DockedInspector>)>,
    actions: Query<&ui::RadialMenuButton>,
    (view, mode, orbit): (
        WorldProjection,
        Res<crate::live::ViewMode>,
        Single<&crate::live::Orbit>,
    ),
    energy: Res<EnergyView>,
    labels: Res<power_map::Readouts>,
    tabs: Res<ui::NavigationState>,
    mut remote: MessageReader<RemoteActionRequestEvent>,
    mut dispatch: MessageReader<TechnicianDispatchEvent>,
    (requests, texts): (
        Res<RepairRequestRegistry>,
        Query<(&Text, &ComputedNode, &InheritedVisibility)>,
    ),
) {
    if test.frame == 0 {
        return;
    }
    let id = test.charger.unwrap();
    let c = chargers.get(id).unwrap();
    let site = sites.active_site().unwrap();
    let frame = test.frame;
    let visible_text = |matches: &dyn Fn(&str) -> bool| {
        texts.iter().any(|(t, node, visible)| {
            visible.get() && node.size().min_element() > 0. && matches(&t.0)
        })
    };
    let hud_has_radio = || visible_text(&|t| t.starts_with("RF ") && t.ends_with(" dBm"));
    let reboots: Vec<_> = remote.read().collect();
    let jobs: Vec<_> = dispatch.read().collect();
    match frame {
        6 | 8 | 12 => {
            let detail = mode.detail.expect("reading the actual cabinet");
            assert_eq!(detail.view.button(), inspect::Command::Meter);
            let unit = detail.unit;
            assert_eq!(Some(unit), selected.0);
            assert_eq!(unit == id, frame != 8);
            assert!(orbit.distance < 1.4);
            if frame == 12 {
                snap(&mut commands, "inspector-meter");
            }
        }
        16..=19 => {
            let detail = mode.detail.expect("viewing the lead");
            assert_eq!(detail.view.button(), inspect::Command::Cable);
            assert_eq!(Some(detail.unit), selected.0);
            assert_eq!(detail.unit == id, matches!(frame, 16 | 19));
            assert!((detail.prior.distance - 11.4).abs() < 0.02);
            if frame == 16 {
                snap(&mut commands, "inspector-cable");
            }
        }
        2 | 15 | 21 | 28 | 35 | 73 => {
            assert!(!energy.open);
            let (m, docked) = menu.single().unwrap();
            assert_eq!(m.charger_entity, id);
            assert!(docked && c.is_charging && c.current_power_kw > 0.);
            assert_eq!(actions.iter().count(), 3);
            if matches!(frame, 15 | 21) {
                assert!(mode.detail.is_none() && (orbit.distance - 11.4).abs() < 0.02);
            }
            if frame == 15 {
                let camera = view.active().unwrap();
                let rect = camera.playable_rect().unwrap();
                let p = camera
                    .screen(
                        (site.world_offset() + SiteGrid::grid_to_world(8, 5)).extend(0.),
                        1.05,
                    )
                    .unwrap();
                assert!(
                    p.distance(rect.center()) < rect.height() * 0.25,
                    "focused cabinet {p} vs {rect:?}"
                );
                snap(&mut commands, "inspector");
            }
        }
        24 => {
            assert!(view.active().unwrap().site.is_none());
            let (m, docked) = menu.single().unwrap();
            assert!(!docked && m.charger_entity == id);
            assert_eq!(actions.iter().count(), 3, "original menu actions");
            assert!(!hud_has_radio(), "RF should only appear inside Operations");
            snap(&mut commands, "map-inspector");
        }
        30 | 31 => {
            assert!(!visible_text(
                &|s| s == "Soft reboot" || s == "Dispatch tech"
            ));
            if frame == 31 {
                assert!(visible_text(&|s| s == "Charging revenue"));
                snap(&mut commands, "inspector-details");
            }
            assert_eq!(selected.0, Some(id));
            assert!(reboots.is_empty() && jobs.is_empty());
            test.before = game.cash;
            test.price = c.anti_theft_cable_price() as f32;
        }
        33 => {
            assert!(selected.0.is_none() && c.anti_theft_cable);
            assert!((test.before - game.cash - test.price).abs() < 0.05);
        }
        37 => {
            assert!(!c.anti_theft_cable);
            assert!((test.before - game.cash - test.price * 0.5).abs() < 0.05);
        }
        52 => {
            assert!(energy.open && selected.0.is_none() && labels.0.len() >= 7);
            let g = &site.grid_import;
            assert!(g.bess_kw > 0. && g.solar_kw > 0. && g.current_kw > 0.);
            assert!(
                (g.current_kw + g.solar_kw + g.bess_kw - g.gross_load_kw - g.export_kw).abs()
                    < 0.05
            );
            snap(&mut commands, "energy");
        }
        57 | 67 => assert!(
            !energy.open && labels.0.is_empty(),
            "frame {frame} open {} labels {}",
            energy.open,
            labels.0.len()
        ),
        64 => {
            assert!(mode.drawer && !energy.open && labels.0.is_empty());
            assert_eq!(tabs.secondary, ui::SecondaryNav::StatsPower);
        }
        75 => assert!(selected.0.is_none() && menu.is_empty()),
        78 | 83 => {
            assert_eq!(reboots.len(), 1);
            let action = if frame == 78 {
                RemoteAction::SoftReboot
            } else {
                RemoteAction::HardReboot
            };
            assert_eq!(reboots[0].action, action);
        }
        79 => {
            let unit = chargers
                .iter()
                .find(|c| c.grid_position == Some((4, 9)))
                .unwrap();
            assert!(unit.is_restarting() && unit.current_fault.is_some());
            for (t, node, visible) in &texts {
                if visible.get() && node.size().min_element() > 0. {
                    println!("DEBUG79 {:?}", t.0);
                }
            }
            snap(&mut commands, "restarting");
        }
        80 => {
            let unit = chargers
                .iter()
                .find(|c| c.grid_position == Some((4, 9)))
                .unwrap();
            assert!(unit.current_fault.is_none(), "remote reboot failed");
        }
        85 => {
            let unit = chargers
                .iter()
                .find(|c| c.grid_position == Some((4, 9)))
                .unwrap();
            assert!(!unit.is_restarting());
            assert_eq!(unit.current_fault, Some(FaultType::FirmwareFault));
            for (t, node, visible) in &texts {
                if visible.get() && node.size().min_element() > 0. {
                    println!("DEBUG85 {:?}", t.0);
                }
            }
            snap(&mut commands, "restart-failed");
        }
        98 => {
            assert_eq!(tabs.secondary, ui::SecondaryNav::StatsOperations);
            assert_eq!(selected.0, test.faulty);
            snap(&mut commands, "service");
        }
        101 => {
            assert_eq!(jobs.len(), 1);
            assert_eq!(
                requests.active_request_id_for_charger(jobs[0].charger_entity),
                Some(jobs[0].request_id)
            );
        }
        109 | 122 => {
            assert!(mode.drawer && !energy.open && labels.0.is_empty());
            assert_eq!(tabs.secondary, ui::SecondaryNav::StrategyPower);
        }
        111 => {
            assert!(!site.site_upgrades.has_power_management());
            assert_eq!(
                site.bess_state.mode,
                BessMode::TouArbitrage,
                "locked control"
            );
            test.before = game.cash;
        }
        119 => {
            assert!(site.site_upgrades.has_power_management());
            let price = SiteUpgrades::get_cost(UpgradeId::AdvancedPowerManagement);
            assert!((test.before - game.cash - price).abs() < 0.05);
        }
        127 => {
            assert_eq!(site.bess_state.mode, BessMode::TouArbitrage.next());
            assert_eq!(
                site.grid_import.bess_kw, 0.,
                "expected idle battery after changing strategy"
            );
            snap(&mut commands, "strategy");
        }
        134 => {
            assert!(mode.drawer && tabs.secondary == ui::SecondaryNav::StatsOperations);
            assert!(!hud_has_radio());
            let expected = format!(
                "{:.1} dBm",
                site.rf_environment.coverage().weakest.signal_dbm
            );
            assert!(visible_text(&|t| t == "Received signal"));
            assert!(
                visible_text(&|t| t == expected),
                "Operations should show {expected}"
            );
            test.before = game.cash;
            snap(&mut commands, "radio");
        }
        144 => {
            assert_eq!(
                game.cash, test.before,
                "a preview must not purchase the booster"
            );
            let projected = site.rf_environment.preview_booster(test.booster.unwrap());
            let quality = format!("→ {:.1} dB", projected.weakest.sinr_db());
            assert!(visible_text(
                &|t| t.starts_with("Weakest SINR") && t.contains(&quality)
            ));
            snap(&mut commands, "booster-preview");
        }
        146.. if test.shots == 9 => {
            assert!(!energy.open && labels.0.is_empty());
            assert!(game.ledger.is_balanced() && game.ledger.verify_cash(game.cash).is_ok());
            println!(
                "Verified charger focus, navigation, 2D parity, cable purchase/refund, remote actions, dispatch, meter readings, power upgrade, battery controls, billing, station status shortcut, Operations signal and booster forecast."
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
