//! Offline contract acceptance, dispatch and settlement across two full days.
//! Stage the reputation boundary and isolate fleet demand from walk-ins,
//! ambient traffic and random faults. Keep both authored schedules, vehicle
//! requests, normal station clock, cash, pricing and ledger untouched.
use super::super::{
    Scene, ViewMode,
    deck::Action,
    locations::Destination,
    people::Actors,
    summary::{Control, MINT, Page, amount},
    traffic::{Ports, Poses},
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel},
    },
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::{
    components::{
        BelongsToSite, Charger, Driver, DriverState, MovementPhase, VehicleMovement, VehicleType,
    },
    helpers::WorldProjection,
    resources::*,
    states::{AppState, DayEndContinueButton, DayEndScrollBody, day_end::report::DayEndReport},
    systems::AmbientTrafficTimer,
    ui::{self, SecondaryNav as Tab},
};
use rust_decimal::Decimal;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::Duration,
};

pub(super) fn install(app: &mut App) {
    let fast = std::env::var_os("KW_FLEET_FAST").is_some();
    app.insert_resource(Trial {
        speed: if fast {
            GameSpeed::Fast
        } else {
            GameSpeed::Normal
        },
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 18.,
    )))
    .add_systems(PreUpdate, drive.before(InputSystems))
    .add_systems(Last, (observe, review.run_if(in_state(AppState::DayEnd))));
}

struct Plan {
    station: SiteArchetype,
    operator: &'static str,
    vehicle: VehicleType,
    visits: u32,
    tool: BuildTool,
    pads: &'static [(i32, i32)],
    price: f32,
    retainer: f32,
}
const METRO: Plan = Plan {
    station: SiteArchetype::FleetDepot,
    operator: "metro_transit",
    vehicle: VehicleType::Bus,
    visits: 8,
    tool: BuildTool::ChargerDCFC350,
    pads: &[(2, 16), (4, 16), (6, 16), (8, 16)],
    price: 0.25,
    retainer: 8000.,
};
const GRAB: Plan = Plan {
    station: SiteArchetype::ScooterHub,
    operator: "grabfood_saigon",
    vehicle: VehicleType::Scooter,
    visits: 25,
    tool: BuildTool::ChargerL2,
    pads: &[
        (3, 7),
        (5, 7),
        (7, 7),
        (9, 7),
        (11, 7),
        (13, 7),
        (16, 7),
        (18, 7),
        (20, 7),
        (22, 7),
    ],
    price: 0.10,
    retainer: 2000.,
};
const TRANSFORMER: BuildTool = BuildTool::Transformer2500kVA;
const START: usize = 84;

fn route(day: u32) -> &'static Plan {
    if day == 2 { &GRAB } else { &METRO }
}

#[derive(Resource, Default)]
struct Trial {
    speed: GameSpeed,
    ticks: usize,
    day: u32,
    frame: usize,
    close_frame: usize,
    balance: rust_decimal::Decimal,
    pressed: bool,
    pending: usize,
    exiting: bool,
    remaining: usize,
    seen: HashSet<Entity>,
    charging: HashSet<Entity>,
    receipts: HashMap<Entity, Decimal>,
}

impl Trial {
    fn snap(&mut self, commands: &mut Commands, stage: &str) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures");
        std::fs::create_dir_all(&dir).unwrap();
        self.pending += 1;
        let file = format!("fleet-{}-{stage}.png", route(self.day).operator);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(dir.join(file)))
            .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Trial>| test.pending -= 1);
    }
}

#[derive(Debug)]
enum Click {
    Stations,
    Station,
    Accept,
    Build,
    Manage,
    Dashboard,
    Tab(Tab),
    Tool(BuildTool),
    Speed(GameSpeed),
    Start,
    Report(Page),
    Continue,
    Tile(BuildTool, i32, i32),
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut commands: Commands,
    mut test: ResMut<Trial>,
    state: Res<State<AppState>>,
    clock: Res<GameClock>,
    mut sites: ResMut<MultiSiteManager>,
    mut game: ResMut<GameState>,
    fleet: Res<FleetContractManager>,
    offers: Query<&FleetOfferBanner>,
    mut ambient: ResMut<AmbientTrafficTimer>,
    mut chargers: Query<&mut Charger>,
    build: Res<BuildState>,
    projection: WorldProjection,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut mouse: MessageWriter<MouseButtonInput>,
    mut wheel: MessageWriter<MouseWheel>,
    buttons: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&Action>,
            Option<&Destination>,
            Option<&ui::SecondaryTabButton>,
            Option<&ui::BuildToolButton>,
            Option<&FleetOfferAcceptButton>,
            Option<&Control>,
            Has<DayEndContinueButton>,
        ),
        With<Button>,
    >,
) {
    let (window_id, mut window) = window.into_inner();
    let release = std::mem::take(&mut test.pressed);
    if release {
        mouse.write(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Released,
            window: window_id,
        });
    }
    let plan = route(clock.day);
    let request = if *state.get() == AppState::DayEnd {
        test.close_frame += 1;
        match test.close_frame {
            6 => {
                settle(&test, &clock, &sites, &game, &fleet);
                return;
            }
            10 => Click::Report(Page::Finances),
            18 => Click::Report(Page::Operations),
            26 => Click::Report(Page::Fleet),
            // Leave the first day on Fleet to prove the next daily report
            // starts on Overview. Day two has a second contract below the fold.
            34 if clock.day == 1 => Click::Continue,
            34 => {
                let center = window.size() / 2.;
                window
                    .bypass_change_detection()
                    .set_cursor_position(Some(center));
                wheel.write(MouseWheel {
                    unit: MouseScrollUnit::Line,
                    x: 0.,
                    y: -40.,
                    window: window_id,
                });
                return;
            }
            42 => Click::Report(Page::Overview),
            50 => Click::Continue,
            _ => return,
        }
    } else if *state.get() == AppState::Playing {
        if clock.day != test.day {
            if test.day > 0 {
                assert_eq!(clock.day, test.day + 1);
                assert!(
                    test.close_frame >= if test.day == 1 { 34 } else { 50 },
                    "a report tab advanced the day"
                );
                assert!(
                    buttons
                        .iter()
                        .all(|(.., control, next)| control.is_none() && !next),
                    "report controls survived Continue"
                );
            }
            test.day = clock.day;
            test.frame = 0;
            test.close_frame = 0;
            test.balance = game.ledger.cash_balance();
            test.seen.clear();
            test.charging.clear();
            test.receipts.clear();
            assert!(!build.is_open);
            assert_eq!(clock.game_time, 0.);
            assert!(
                fleet
                    .active
                    .iter()
                    .all(|c| c.vehicles_spawned_today == 0 && c.vehicles_charged_today == 0)
            );
            if clock.day == 1 {
                assert_eq!(game.cash, LotTemplate::Large.starting_budget() as f32);
                game.reputation = 79;
                game.first_technician_fault_injected = true;
                ambient.timer.pause();
            }
        }
        test.frame += 1;
        let metro = clock.day == 1;
        match test.frame {
            8 => Click::Stations,
            12 => Click::Station,
            16 if clock.day == 3 => Click::Manage,
            18 if clock.day == 3 => Click::Dashboard,
            _ if clock.day == 3 => return,
            16 => Click::Station,
            21 => {
                assert_eq!(sites.active_site().unwrap().archetype, plan.station);
                if metro {
                    assert!(offers.is_empty(), "fleet offer below required reputation");
                    game.reputation = 80;
                    game.daily_history.current_day.starting_reputation = game.reputation;
                }
                return;
            }
            26 => {
                assert_eq!(offers.single().unwrap().contract_id, plan.operator);
                test.snap(&mut commands, "offer");
                return;
            }
            29 => Click::Accept,
            35 => {
                assert!(offers.is_empty());
                let c = fleet.active.last().expect("accepted contract");
                assert_eq!(c.def.id, plan.operator);
                assert_eq!(c.day_accepted, clock.day);
                assert_eq!(c.def.contracted_price_per_kwh, plan.price);
                assert_eq!(c.def.daily_payment, plan.retainer);
                assert_eq!(fleet.active.len(), clock.day as usize);
                Click::Build
            }
            39 if metro => Click::Tab(Tab::BuildInfra),
            42 if metro => Click::Tool(TRANSFORMER),
            45 if metro => Click::Tile(TRANSFORMER, 4, 6),
            48 if metro => Click::Tab(Tab::BuildChargers),
            51 => Click::Tool(plan.tool),
            frame if (54..74).contains(&frame) && frame % 2 == 0 => {
                let Some(&(x, y)) = plan.pads.get((frame - 54) / 2) else {
                    return;
                };
                Click::Tile(plan.tool, x, y)
            }
            // Continuing to the next day resets the game to 2x.
            78 => Click::Speed(test.speed),
            START => {
                let rent = sites
                    .available_sites_list()
                    .iter()
                    .find(|s| s.archetype == plan.station)
                    .unwrap()
                    .rent_cost;
                let site = sites.active_site_mut().unwrap();
                assert_eq!(site.grid.get_charger_bays().len(), plan.pads.len());
                assert!(site.grid.validate_for_open().can_open);
                let paid = plan.tool.cost() * plan.pads.len() as i32
                    + if metro { TRANSFORMER.cost() } else { 0 };
                super::verify_purchase(test.balance, &game, rent, paid);
                assert!(game.cash > 0.);
                assert_eq!(clock.speed, test.speed);
                assert!(site.driver_schedule.drivers.is_empty());
                site.demand_state.enabled = false;
                for mut charger in &mut chargers {
                    charger.connector_jam_chance = 0.;
                }
                println!(
                    "Day {} opened {} with {} chargers, cash ${:.2}",
                    clock.day,
                    site.name,
                    plan.pads.len(),
                    game.cash
                );
                Click::Start
            }
            _ => return,
        }
    } else {
        return;
    };
    assert!(!release);
    let position = if let Click::Tile(tool, x, y) = request {
        assert_eq!(build.selected_tool, tool);
        let site = sites.active_site().unwrap();
        let view = projection.active().unwrap();
        assert!(view.site.is_some());
        let p = SiteGrid::grid_to_world(x, y) + site.world_offset();
        let screen = view.screen(p.extend(0.), 0.).unwrap();
        assert!(view.world_at(screen).unwrap().distance(p) < 0.1);
        screen
    } else {
        let mut target = None;
        for (node, pos, vis, action, dest, tab, tool, accept, report, next) in &buttons {
            let matches = match request {
                Click::Stations => action == Some(&Action::Sites) && dest.is_none(),
                Click::Station => dest.is_some_and(|s| s.0 == plan.station),
                Click::Accept => accept.is_some_and(|a| a.contract_id == plan.operator),
                Click::Build => action == Some(&Action::Open(Tab::BuildChargers)),
                Click::Manage => action == Some(&Action::Manage),
                Click::Dashboard => action == Some(&Action::Open(Tab::StatsSummary)),
                Click::Tab(t) => tab.is_some_and(|b| b.tab == t),
                Click::Tool(t) => tool.is_some_and(|b| b.tool == t),
                Click::Speed(speed) => action == Some(&Action::Speed(speed)),
                Click::Start => action == Some(&Action::Start),
                Click::Report(page) => matches!(report, Some(Control::Tab(p)) if *p == page),
                Click::Continue => next,
                Click::Tile(..) => unreachable!(),
            };
            if matches && vis.get() && node.size().min_element() > 0. {
                assert!(target.is_none(), "duplicate visible {request:?}");
                target = Some(pos.translation / window.scale_factor());
            }
        }
        target.unwrap_or_else(|| {
            panic!(
                "missing {request:?} on day {} frame {}",
                test.day, test.frame
            )
        })
    };
    assert!(Rect::from_corners(Vec2::ZERO, window.size()).contains(position));
    window
        .bypass_change_detection()
        .set_cursor_position(Some(position));
    mouse.write(MouseButtonInput {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
        window: window_id,
    });
    test.pressed = true;
}

/// Read the actual laid-out page after mouse input and layout. All four
/// pages are mounted together, so searching the whole UI would give false
/// positives even if none of the clicks changed the visible section.
#[allow(clippy::too_many_arguments)]
fn review(
    mut commands: Commands,
    mut test: ResMut<Trial>,
    game: Res<GameState>,
    report: Res<DayEndReport>,
    pages: Query<(Entity, &Page, &Node, &ComputedNode)>,
    buttons: Query<(&Control, &BorderColor)>,
    children: Query<&Children>,
    fields: Query<(&Text, &ComputedNode, &UiGlobalTransform)>,
    body: Query<(&ScrollPosition, &ComputedNode, &UiGlobalTransform), With<DayEndScrollBody>>,
) {
    let (expected, name) = match test.close_frame {
        6 => (Page::Overview, Some("report")),
        14 => (Page::Finances, Some("report-finances")),
        22 => (Page::Operations, Some("report-operations")),
        30 => (Page::Fleet, Some("report-fleet")),
        38 => (Page::Fleet, Some("report-fleet-continued")),
        46 => (Page::Overview, None),
        _ => return,
    };
    let day = test.day;
    assert_eq!(report.day, day);
    assert_eq!(
        game.daily_history.records.len(),
        day as usize,
        "report settled twice"
    );
    let record = game.daily_history.records.last().unwrap();
    assert_eq!(record.day, day);
    let visible = pages
        .iter()
        .filter(|(_, _, n, _)| n.display != Display::None)
        .collect::<Vec<_>>();
    assert_eq!(visible.len(), 1);
    let (root, page, _, layout) = visible[0];
    assert_eq!(*page, expected, "wrong report section on day {day}");
    assert!(layout.size().min_element() > 0.);
    let highlighted = buttons
        .iter()
        .filter_map(|(control, border)| match control {
            Control::Tab(tab) if border.bottom == MINT => Some(*tab),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(highlighted, [expected], "wrong active tab");
    let (scroll, viewport, center) = body.single().expect("one daily report");
    if test.close_frame == 38 {
        assert!(
            scroll.y > 0.,
            "second fleet agreement did not scroll into view"
        );
    } else {
        assert_eq!(scroll.y, 0., "tab switch did not reset scroll");
    }
    let shown = |label: &str| {
        assert!(
            children.iter_descendants(root).any(|entity| {
                fields.get(entity).is_ok_and(|(text, node, pos)| {
                    text.0 == label
                        && node.size().min_element() > 0.
                        && (pos.translation.y - center.translation.y).abs()
                            < viewport.size().y * 0.5
                })
            }),
            "day {day} {expected:?} does not show {label:?}"
        );
    };
    let totals = &record.financials;
    let visits = route(day).visits;
    match expected {
        Page::Overview => {
            shown("Net profit");
            shown(&amount(record.net_profit()));
            shown(&visits.to_string());
        }
        Page::Finances => {
            shown("Income");
            shown(Account::FleetContract.display_label());
            shown(&amount(totals.fleet_contract_revenue));
            shown(&amount(totals.charging_revenue));
        }
        Page::Operations => {
            shown("Energy margin");
            shown(&amount(-totals.energy_cost));
            shown("Sessions completed");
            shown(&visits.to_string());
            shown("All chargers were online at closing. No technician dispatches today.");
        }
        Page::Fleet => {
            let contract = if test.close_frame == 38 {
                report.fleet_contracts.last().unwrap()
            } else {
                report.fleet_contracts.first().unwrap()
            };
            shown(&contract.def.company_name);
            shown(&amount(contract.retainer_earned()));
            shown(&format!(
                "{} / {}",
                contract.vehicles_charged_today, contract.def.vehicles_per_day
            ));
        }
    }
    if let Some(stage) = name {
        test.snap(&mut commands, stage);
    }
}

fn settle(
    test: &Trial,
    clock: &GameClock,
    sites: &MultiSiteManager,
    game: &GameState,
    fleet: &FleetContractManager,
) {
    let plan = route(clock.day);
    let site = sites.active_site().unwrap();
    let c = fleet
        .active
        .iter()
        .find(|c| c.def.id == plan.operator)
        .unwrap();
    let ledger = game.ledger.daily_totals(clock.ledger_date());
    let kwh = site.energy_delivered_kwh_today;
    println!(
        "{} window dispatch {:?}, {} of {} dispatched, {} observed charging, {} paid, {} SLA misses, {} unsettled at close. {:.2} kWh, ${:.2} charging, ${:.2} retainers.",
        plan.operator,
        c.window_spawned,
        c.vehicles_spawned_today,
        c.def.vehicles_per_day,
        test.charging.len(),
        c.vehicles_charged_today,
        c.vehicles_missed_today,
        c.vehicles_spawned_today - c.vehicles_missed_today - c.vehicles_charged_today,
        kwh,
        ledger.charging_revenue,
        ledger.fleet_contract_revenue
    );
    assert_eq!(c.def.vehicles_per_day, plan.visits);
    assert_eq!(c.vehicles_spawned_today, plan.visits, "incomplete dispatch");
    assert_eq!(test.seen.len(), plan.visits as usize);
    assert_eq!(
        c.window_spawned,
        c.def
            .time_windows
            .iter()
            .map(|w| w.vehicle_count)
            .collect::<Vec<_>>(),
        "incomplete fleet window"
    );
    assert_eq!(
        test.charging.len(),
        plan.visits as usize,
        "missing 3D charging sessions"
    );
    assert_eq!(
        c.vehicles_charged_today, plan.visits,
        "unpaid fleet sessions"
    );
    assert_eq!(c.vehicles_missed_today, 0);
    assert_eq!(
        test.remaining, 0,
        "fleet report opened before traffic reached the exit"
    );
    assert_eq!(site.sessions_today as u32, plan.visits);
    assert!(kwh > 0.);
    assert!((site.total_revenue - kwh * plan.price).abs() < 0.01);
    // Rounding belongs to each finished session, including any partial
    // charge at midnight. Audit the actual postings, down to the cent.
    let mut expected: Vec<_> = test.receipts.values().copied().collect();
    let mut posted: Vec<_> = game
        .ledger
        .journal
        .iter()
        .filter(|txn| txn.date == clock.ledger_date())
        .flat_map(|txn| &txn.postings)
        .filter(|p| Account::from_beancount_name(p.account.as_ref()) == Some(Account::Charging))
        .map(|p| -p.amount().unwrap().number)
        .collect();
    expected.sort_unstable();
    posted.sort_unstable();
    assert_eq!(expected.len(), site.sessions_today as usize);
    assert_eq!(expected, posted);
    assert_eq!(ledger.fleet_penalty, c.penalties_today());
    // All owned, active operators earn their retainer even when dispatch
    // only serves the viewed property.
    assert_eq!(
        ledger.fleet_contract_revenue,
        METRO.retainer + if clock.day == 2 { GRAB.retainer } else { 0. }
    );
    assert!(
        fleet
            .active
            .iter()
            .all(|other| other.def.id == plan.operator || other.vehicles_spawned_today == 0)
    );
    assert!(game.ledger.is_balanced());
    game.ledger.verify_cash(game.cash).unwrap();
}

#[allow(clippy::too_many_arguments)]
fn observe(
    mut commands: Commands,
    mut test: ResMut<Trial>,
    state: Res<State<AppState>>,
    mode: Res<ViewMode>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    build: Res<BuildState>,
    fleet: Res<FleetContractManager>,
    (game, clock): (Res<GameState>, Res<GameClock>),
    drivers: Query<(
        Entity,
        &Driver,
        &VehicleMovement,
        &FleetVehicle,
        &BelongsToSite,
    )>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    poses: Res<Poses>,
    ports: Res<Ports>,
    people: Res<Actors>,
    labels: Query<(&Text, &ComputedNode)>,
    mut exit: MessageWriter<AppExit>,
) {
    test.ticks += 1;
    assert!(
        test.ticks < 3400,
        "fleet stalled on day {} frame {}, {:?}",
        test.day,
        test.frame,
        state.get()
    );
    if *state.get() != AppState::Playing || test.frame < 20 || test.close_frame != 0 {
        return;
    }
    let plan = route(test.day);
    let site = sites.active_site().unwrap();
    assert!(mode.compact && scene.active && scene.site == Some(site.id));
    assert_eq!(site.archetype, plan.station);
    if test.day == 3 {
        assert_eq!(sites.owned_sites.len(), 3);
        assert_eq!(fleet.active.len(), 2);
        assert_eq!(site.grid.get_charger_bays().len(), METRO.pads.len());
        assert!(site.grid.has_transformer() && !build.is_open);
        assert!(drivers.is_empty());
        assert_eq!(test.balance, game.ledger.cash_balance());
        if test.frame == 25 {
            assert!(mode.drawer);
            let records = &game.daily_history.records;
            assert_eq!(records.len(), 2);
            let latest = format!("Day 2   {}", amount(records[1].net_profit()));
            for label in ["Daily net profit", "D1", "D2", &latest] {
                assert!(
                    labels
                        .iter()
                        .any(|(text, node)| text.0 == label && node.size().min_element() > 0.),
                    "missing dashboard label {label}"
                );
            }
            test.snap(&mut commands, "history");
        }
        if test.frame >= 27 && test.pending == 0 && !test.exiting {
            test.exiting = true;
            println!(
                "Verified both fleet agreements, on-site dispatch, 3D charging, prices, retainers, daily tabs, scrolling, Continue and two settled days in the depot dashboard."
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    if test.frame <= START {
        return;
    }
    assert!(build.is_open);
    assert_eq!(game.daily_history.current_day.site_id, Some(site.id));
    test.remaining = 0;
    for (id, d, movement, contract, owner) in &drivers {
        if movement.phase != MovementPhase::Exited {
            test.remaining += 1;
        }
        assert_eq!(contract.contract_id, plan.operator);
        assert_eq!(contract.contracted_price_per_kwh, plan.price);
        assert_eq!(owner.site_id, site.id);
        assert_eq!(d.vehicle_type, plan.vehicle);
        if clock.game_time < contract.service_from {
            assert_ne!(d.state, DriverState::Charging, "early session for {}", d.id);
            assert_eq!(d.charge_received_kwh, 0., "early energy for {}", d.id);
        }
        if test.seen.insert(id) {
            println!(
                "{} dispatched {} to {:?} for {:.1} kWh",
                clock.formatted_time(),
                d.id,
                d.assigned_bay,
                d.charge_needed_kwh
            );
        }
        if contract.outcome_recorded
            && d.charge_received_kwh > 0.
            && matches!(d.state, DriverState::Complete | DriverState::Leaving)
        {
            test.receipts.entry(id).or_insert_with(|| {
                Decimal::from_f32_retain(d.charge_received_kwh * plan.price)
                    .unwrap()
                    .round_dp(2)
            });
        }
        if movement.phase == MovementPhase::Parked
            && d.state == DriverState::Charging
            && d.charge_received_kwh > 0.
            && test.charging.insert(id)
        {
            let (c, b) = chargers.get(d.assigned_charger.unwrap()).unwrap();
            assert_eq!(b.site_id, site.id);
            assert!(plan.pads.contains(&c.grid_position.unwrap()));
            assert!(c.current_power_kw > 0. && c.is_charging);
            assert!(ports.0.contains_key(&id) && people.exterior.contains_key(&id));
            let (x, y) = d.assigned_bay.unwrap();
            let center = scene.map(SiteGrid::grid_to_world(x, y) + site.world_offset());
            let (px, py) = c.grid_position.unwrap();
            let pad = scene.map(SiteGrid::grid_to_world(px, py) + site.world_offset());
            super::parking_test::check_stop(id, d, poses.body[&id], center, pad);
            println!(
                "{} charging {} at {:.1} kW",
                clock.formatted_time(),
                d.id,
                c.current_power_kw
            );
            if test.charging.len() == 1 {
                test.snap(&mut commands, "charging");
            }
        }
    }
}
