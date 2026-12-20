//! Offline native acceptance test. Use --3d --verify-3d on the main binary.
//! Inputs go through the same camera, placement, selection, dispatch and
//! revenue systems as a normal game. Network score submission is disabled.
use super::{record, traffic, vehicle};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, MovementPhase, VehicleMovement, VehicleType},
    helpers::{GamePointer, WorldProjection},
    resources::*,
    states::AppState,
    systems::GameSystemSet,
};
use std::{path::PathBuf, time::Duration};

#[path = "dirtworks/test.rs"]
mod dirtworks;

#[path = "frostpeak/test.rs"]
mod frostpeak;

#[path = "cart_test.rs"]
mod cart_test;

#[path = "cast_test.rs"]
mod cast_test;

#[path = "moods_test.rs"]
mod moods_test;

#[path = "fleet_test.rs"]
mod fleet_test;

#[path = "incidents_test.rs"]
mod incidents_test;

#[path = "hero_test.rs"]
mod hero_test;

#[path = "navigation_test.rs"]
mod navigation_test;

#[path = "management_test.rs"]
mod management_test;

#[path = "upgrades_test.rs"]
mod upgrades_test;

#[path = "notice_test.rs"]
mod notice_test;

#[path = "menu_test.rs"]
mod menu_test;

#[path = "return_test.rs"]
mod return_test;

#[path = "onboarding_test.rs"]
mod onboarding_test;

#[path = "operator_test.rs"]
mod operator_test;

#[path = "open_days.rs"]
mod open_days;

#[path = "sites_test.rs"]
mod sites_test;

#[path = "route_test.rs"]
mod route_test;

#[path = "parking_test.rs"]
mod parking_test;

#[path = "wear_test.rs"]
mod wear_test;

#[path = "garage_test.rs"]
mod garage_test;
#[path = "rescue_test.rs"]
mod rescue_test;
#[path = "service_test.rs"]
mod service_test;

/// Keep verification screenshots separate from reference art and other
/// runs when a directory is supplied. Direct launches retain the usual paths.
fn capture_dir(group: &str) -> PathBuf {
    let root = std::env::var_os("KW_VERIFY_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures"));
    let dir = root.join(group);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| {
        panic!(
            "Could not create the verification directory {} ({e})",
            dir.display()
        )
    });
    dir
}

/// Keep the same GPU readback and completion observers in both modes.
/// Logs-only checks skip the image encoder and leave reference stills alone.
pub(super) fn save_still(
    group: &'static str,
    name: impl AsRef<std::path::Path>,
) -> impl FnMut(On<ScreenshotCaptured>) {
    let logs_only = std::env::args_os().any(|arg| arg == "--verify-logs-only");
    let mut write = (!logs_only).then(|| save_to_disk(capture_dir(group).join(name)));
    move |frame| {
        if let Some(write) = &mut write {
            write(frame);
        }
    }
}

// At the large budget used by the full-lot test, two adjacent display
// balances can be a quarter dollar apart. Check every cent in the same
// decimal journal that actually paid for the property and equipment.
fn verify_purchase(opening: rust_decimal::Decimal, game: &GameState, rent: f32, spent: i32) {
    use rust_decimal::Decimal;
    let expected = Decimal::from_f32_retain(rent).unwrap().round_dp(2) + Decimal::from(spent);
    assert_eq!(
        opening - game.ledger.cash_balance(),
        expected,
        "construction and rental debits"
    );
    game.ledger.verify_cash(game.cash).unwrap();
}

pub(super) fn install(app: &mut App) {
    let routes = std::env::args().any(|s| s == "--verify-traffic");
    if !routes && !std::env::args().any(|s| s == "--verify-3d") {
        return;
    }
    assert!(
        !app.is_plugin_added::<bevy::audio::AudioPlugin>(),
        "automated play must never open a speaker device"
    );
    parking_test::trace_if_requested(app);
    app.world_mut()
        .remove_resource::<kilowatt_tycoon::api::LeaderboardService>();
    // Supply incidents explicitly. A random cable theft during a route
    // changes the assigned bay and cannot be used to test its clearance.
    app.configure_sets(
        Update,
        kilowatt_tycoon::systems::RandomIncidents.run_if(|| false),
    );
    if moods_test::install_fleet(app) {
        return;
    }
    if super::preview::option("verify-frostpeak") {
        frostpeak::install(app);
        return;
    }
    if super::preview::option("verify-frostpeak-takeoff")
        || super::preview::option("verify-frostpeak-film")
        || super::dirtworks::option("verify-dirtworks-film")
    {
        return;
    }
    if std::env::args().any(|s| s == "--verify-dirtworks") {
        dirtworks::install(app);
        return;
    }
    if std::env::args().any(|s| s == "--verify-garage-practice") {
        return;
    }
    if std::env::args().any(|s| s == "--verify-return") {
        return_test::install(app);
        return;
    }
    if std::env::args().any(|s| matches!(s.as_str(), "--verify-host" | "--verify-mallard")) {
        return;
    }
    if std::env::args().any(|s| s == "--verify-operators") {
        operator_test::install(app);
        return;
    }
    if std::env::args().any(|s| {
        matches!(
            s.as_str(),
            "--verify-onboarding"
                | "--verify-shift"
                | "--verify-maintenance"
                | "--verify-booked"
                | "--verify-garage-tech"
        )
    }) {
        onboarding_test::install(app);
        return;
    }
    if std::env::args().any(|s| s == "--verify-menus") {
        menu_test::install(app);
        return;
    }
    app.add_systems(OnEnter(AppState::Loading), profile);
    if std::env::args().any(|s| s == "--verify-open-days") {
        open_days::install(app);
        return;
    }
    if std::env::args().any(|s| s == "--verify-fleet") {
        fleet_test::install(app);
        return;
    }
    if !routes && !std::env::args().any(|s| s == "--verify-moods") {
        record::Recording::install(app);
    }
    let every_bay =
        std::env::args().any(|s| matches!(s.as_str(), "--verify-bays" | "--verify-panels"));
    if every_bay
        || std::env::args().any(|s| {
            matches!(
                s.as_str(),
                "--verify-sites"
                    | "--verify-marina"
                    | "--verify-marina-rescue"
                    | "--verify-connectors"
            )
        })
    {
        sites_test::install(app, every_bay);
        return;
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )))
    .init_resource::<Run>()
    .add_systems(
        Update,
        drive
            .before(GameSystemSet::BuildInput)
            .before(GameSystemSet::Input)
            .run_if(in_state(AppState::Playing)),
    );
    if std::env::args().any(|s| s.starts_with("--verify-garage")) {
        garage_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-wear") {
        wear_test::install(app);
    } else if std::env::args().any(|s| s.starts_with("--verify-jam")) {
        rescue_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-service") {
        service_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-incidents") {
        incidents_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-parts-cart") {
        cart_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-navigation") {
        navigation_test::install(app);
    } else if std::env::args().any(|s| s == "--verify-hero") {
        hero_test::install(app);
    } else if routes {
        route_test::install(app);
    } else {
        if std::env::args().any(|s| s == "--verify-people") {
            app.world_mut().resource_mut::<Run>().cast = true;
            super::people::portraits::install(app);
        } else if std::env::args().any(|s| s == "--verify-moods") {
            app.world_mut().resource_mut::<Run>().cast = true;
            moods_test::install(app);
        } else if std::env::args().any(|s| s == "--verify-cast") {
            app.world_mut().resource_mut::<Run>().cast = true;
            cast_test::install(app);
        }
        if std::env::args().any(|s| s == "--verify-management") {
            app.world_mut().resource_mut::<Run>().management = true;
            management_test::install(app);
        }
        if std::env::args().any(|s| s == "--verify-upgrades") {
            app.world_mut().resource_mut::<Run>().upgrades = true;
            upgrades_test::install(app);
        }
        if std::env::args().any(|s| s == "--verify-notices") {
            app.world_mut().resource_mut::<Run>().notices = true;
            notice_test::install(app);
        }
        if std::env::args().any(|s| s == "--verify-parking") {
            parking_test::install(app);
        } else if std::env::args().any(|s| s == "--verify-lighting") {
            app.world_mut().resource_mut::<Run>().lighting = true;
            app.add_systems(
                Update,
                light_study.after(drive).before(super::photo::toggle),
            );
        }
        app.add_systems(Last, check);
    }
}

fn profile(mut profile: ResMut<PlayerProfile>, mut tutorial: ResMut<TutorialState>) {
    tutorial.skip();
    profile.character = Some(if std::env::args().any(|arg| arg == "--hero=ant") {
        CharacterKind::Ant
    } else if std::env::args().any(|arg| arg == "--hero=mallard") {
        CharacterKind::Mallard
    } else {
        CharacterKind::Raccoon
    });
    profile.name = "Local playtest".into();
}

pub(super) fn capturing(run: Res<Run>) -> bool {
    run.capture
}

#[derive(Resource, Default)]
pub(super) struct Run {
    frame: usize,
    elapsed: usize,
    initial_cash: f32,
    cabinet: Option<BuildTool>,
    visible_frames: usize,
    powered: bool,
    capture: bool,
    management: bool,
    upgrades: bool,
    notices: bool,
    lighting: bool,
    canopy: Option<(i32, i32)>,
    cast: bool,
}

const PLAN: &[(BuildTool, i32, i32)] = &[
    (BuildTool::Transformer1000kVA, 1, 6),
    (BuildTool::SolarCanopy, 13, 7),
    (BuildTool::BatteryStorage, 13, 4),
    (BuildTool::AmenityWifiRestrooms, 1, 0),
    (BuildTool::ChargerDCFC150, 4, 9),
    (BuildTool::ChargerDCFC350, 6, 9),
    (BuildTool::ChargerDCFC150, 8, 9),
    (BuildTool::ChargerDCFC50, 10, 9),
    (BuildTool::ChargerL2, 4, 5),
    (BuildTool::ChargerDCFC50, 6, 5),
    (BuildTool::ChargerDCFC150, 8, 5),
    (BuildTool::ChargerDCFC350, 10, 5),
];

#[allow(clippy::too_many_arguments)]
fn drive(
    mut kit: ResMut<kilowatt_tycoon::systems::garage::Kit>,
    mut run: ResMut<Run>,
    mut build: ResMut<BuildState>,
    mut pointer: ResMut<GamePointer>,
    projection: WorldProjection,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut ui: Query<&mut Interaction>,
    selected: Res<SelectedChargerEntity>,
    chargers: Query<&Charger>,
) {
    let site = sites.active_site().expect("rented site");
    if (run.upgrades || run.notices) && run.capture {
        return; // Use actual window events for these UI playtests.
    }
    if site.root_entity.is_none() {
        return;
    }
    let frame = run.frame;
    run.frame += 1;
    *pointer = GamePointer::default();
    for mut interaction in &mut ui {
        interaction.set_if_neq(Interaction::None);
    }
    if frame < 8 {
        return;
    }
    let view = projection.active().expect("active site camera");
    match frame {
        8 | 11 => keys.press(KeyCode::F6),
        9 | 12 => keys.release(KeyCode::F6),
        10 => assert!(view.site.is_none(), "F6 should return to 2D"),
        13 => {
            assert!(view.site.is_some(), "F6 should restore 3D");
            run.initial_cash = game.cash;
        }
        _ => {}
    }
    let Some(i) = frame.checked_sub(16) else {
        return;
    };
    if let Some(target) = run.canopy
        && (PLAN.len() + 9..=PLAN.len() + 12).contains(&i)
    {
        // Exercise real roof picks on both sides of the lot. The two DC
        // modules share one roof and have separate service tickets.
        let pads = [
            (8, 9),
            if target == (4, 5) { (10, 9) } else { (4, 5) },
            target,
        ];
        let k = i - PLAN.len() - 9;
        if k > 0 {
            let id = selected
                .0
                .expect("PV panel should select the covered charger");
            assert_eq!(chargers.get(id).unwrap().grid_position, Some(pads[k - 1]));
        }
        if let Some(&(x, y)) = pads.get(k) {
            let (u, v) = site
                .grid
                .get_tile(x, y)
                .unwrap()
                .linked_parking_bay
                .unwrap();
            let pad = SiteGrid::grid_to_world(x, y);
            let at = pad.lerp(SiteGrid::grid_to_world(u, v), 0.66) + site.world_offset();
            pointer.screen_position = Some(view.screen(at.extend(0.), 4.90).unwrap());
            pointer.just_pressed = true;
        }
        return;
    }
    let planned = |&(tool, x, y): &(BuildTool, i32, i32)| {
        // Keep the fixture budget unchanged for the large fleet cabinet.
        match (run.cabinet, x, y) {
            (Some(unit), 10, 9) => unit,
            (Some(BuildTool::ChargerDCFC350), 10, 5) => BuildTool::ChargerDCFC50,
            _ => tool,
        }
    };
    use kilowatt_tycoon::systems::garage::{Kit, Wiring};
    let kit_for = |x, y| {
        if (x, y) == (8, 5) && service_test::mixed() {
            Kit {
                wiring: Wiring::Mixed,
                ..default()
            }
        } else {
            Kit::default()
        }
    };
    let (tool, x, y, height) = if let Some(pad @ &(_, x, y)) = PLAN.get(i) {
        kit.set_if_neq(kit_for(x, y));
        (planned(pad), x, y, 0.)
    } else if i == PLAN.len() + 3 {
        let spent = PLAN
            .iter()
            .map(|pad| kit_for(pad.1, pad.2).price(planned(pad)))
            .sum::<i32>();
        assert_eq!(
            game.cash,
            run.initial_cash - spent as f32,
            "construction debits"
        );
        assert_eq!(site.grid.get_charger_bays().len(), 8);
        assert_eq!(site.grid.total_transformer_capacity(), 1000.);
        assert_eq!(site.grid.total_solar_kw, 25.);
        assert_eq!(site.grid.total_battery_kwh, 200.);
        assert!(site.grid.validate_for_open().can_open);
        (BuildTool::Select, 6, 9, 1.25)
    } else if run.canopy.is_some() && (PLAN.len() + 5..=PLAN.len() + 7).contains(&i) {
        // A joined DC row and one AC bay in the second row.
        let (x, y) = [(10, 9), (8, 9), (4, 5)][i - PLAN.len() - 5];
        (BuildTool::PhotovoltaicCanopy, x, y, 0.)
    } else if run.lighting && (PLAN.len() + 5..=PLAN.len() + 7).contains(&i) {
        (
            BuildTool::PhotovoltaicCanopy,
            4 + 2 * (i - PLAN.len() - 5) as i32,
            9,
            0.,
        )
    } else {
        if i == PLAN.len() + 4 {
            let target = selected.0.expect("camera picked charger");
            assert_eq!(chargers.get(target).unwrap().grid_position, Some((6, 9)));
        }
        // After setup the management check selects tools through the HUD.
        // Preserve its selection while it moves the pointer over the lot.
        if !(run.management && run.capture) {
            build.selected_tool = BuildTool::Select;
        }
        return;
    };
    build.selected_tool = tool;
    let world = SiteGrid::grid_to_world(x, y) + site.world_offset();
    let screen = view
        .screen(world.extend(0.), height)
        .expect("project tile to screen");
    if height == 0. {
        assert!(
            view.world_at(screen)
                .expect("construction ray")
                .distance(world)
                < 0.1
        );
    }
    pointer.screen_position = Some(screen);
    pointer.just_pressed = true;
}

const PRICE: f32 = 0.48;

/// Energy and post-charge occupation both post to Income:Charging.
/// Keep the individual receipts available for count and rounding checks.
fn charging_postings(game: &GameState) -> (Vec<rust_decimal::Decimal>, Vec<rust_decimal::Decimal>) {
    let mut energy = Vec::new();
    let mut idle = Vec::new();
    for tx in &game.ledger.journal {
        if tx.date != game.ledger.current_date {
            continue;
        }
        for p in &tx.postings {
            if Account::from_beancount_name(p.account.as_ref()) == Some(Account::Charging) {
                let amount = -p.amount().unwrap().number;
                if tx.narration.as_ref() == "Post-charge idle fee" {
                    idle.push(amount);
                } else {
                    energy.push(amount);
                }
            }
        }
    }
    (energy, idle)
}

fn idle_revenue(game: &GameState) -> f32 {
    use rust_decimal::prelude::ToPrimitive;
    charging_postings(game)
        .1
        .iter()
        .sum::<rust_decimal::Decimal>()
        .to_f32()
        .unwrap()
}

#[allow(clippy::too_many_arguments)]
fn check(
    mut commands: Commands,
    mut run: ResMut<Run>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut sites: ResMut<MultiSiteManager>,
    mut game: ResMut<GameState>,
    mut clock: ResMut<GameClock>,
    mut build: ResMut<BuildState>,
    mut chargers: Query<(Entity, &mut Charger)>,
    mut selected: ResMut<SelectedChargerEntity>,
    ports: Res<traffic::Ports>,
    vehicles: Res<vehicle::Library>,
    assets: Res<AssetServer>,
    mut orbit: Single<&mut super::Orbit>,
    mut time_strategy: ResMut<TimeUpdateStrategy>,
) {
    run.elapsed += 1;
    assert!(
        run.elapsed < 1800,
        "playtest stalled in {:?} at frame {}",
        state.get(),
        run.frame
    );
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    if *state.get() != AppState::Playing || run.capture {
        return;
    }
    let start = PLAN.len() + 24;
    if run.frame < start {
        return;
    }
    let site = sites.active_site_mut().expect("active First Street");
    if run.frame == start {
        if run.lighting {
            assert_eq!(site.grid.photovoltaic_canopies.len(), 3);
            assert_eq!(
                site.grid.total_solar_kw,
                25. + BuildTool::canopy_capacity_for_span(3)
            );
        }
        assert_eq!(chargers.iter().count(), 8);
        selected.0 = None;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = PRICE;
        site.demand_state.enabled = false;
        site.bess_state.soc_kwh = 100.;
        site.bess_state.mode = BessMode::TouArbitrage;
        game.first_technician_fault_injected = true;
        clock.game_time = 15. * 3600.;
        clock.total_game_time = clock.game_time;
        clock.set_speed(GameSpeed::Normal);
        // Place deterministic customers at the arrival boundary. The real
        // driver_arrival_system must adopt them and request power.
        for (entity, mut charger) in &mut chargers {
            let (x, y) = charger.grid_position.unwrap();
            let bay = site
                .grid
                .get_tile(x, y)
                .unwrap()
                .linked_parking_bay
                .unwrap();
            let p = SiteGrid::grid_to_world(bay.0, bay.1);
            charger.connector_jam_chance = 0.;
            commands.spawn((
                Driver {
                    id: format!("local-{x}-{y}"),
                    vehicle_type: match x {
                        4 => VehicleType::Compact,
                        6 => VehicleType::Sedan,
                        8 => VehicleType::Suv,
                        _ => VehicleType::Crossover,
                    },
                    assigned_charger: Some(entity),
                    assigned_bay: Some(bay),
                    charge_needed_kwh: if (x, y) == (4, 9) { 1.5 } else { 130. },
                    ..default()
                },
                VehicleMovement {
                    phase: MovementPhase::Parked,
                    ..default()
                },
                BelongsToSite::new(site.id),
                ChildOf(site.root_entity.unwrap()),
                Transform::from_translation(p.extend(2.5))
                    .with_rotation(Quat::from_rotation_z(std::f32::consts::PI)),
                Visibility::Inherited,
            ));
        }
        build.start_day();
        return;
    }
    assert!(!clock.day_ending);
    // The first customers reach their plugs at different times. Assert
    // actual delivery and a full set of physical cycles before freezing
    // the lot for UI and camera checks. A fixed twenty frames used to
    // assume that merely parking could start a charge.
    if !run.powered {
        let active = chargers
            .iter()
            .filter(|(_, c)| c.current_power_kw > 0.)
            .count();
        let connected = chargers
            .iter()
            .filter(|(_, c)| c.connectors.heads.iter().map(|h| h.cycles).sum::<u32>() == 1)
            .count();
        assert!(
            run.frame < start + 230,
            "charge did not settle with {active} powered, {connected} mated, {} paid",
            game.sessions_completed
        );
        if game.sessions_completed == 0 || active != 7 || connected != 8 {
            return;
        }
        assert_eq!(game.sessions_completed, 1, "expected one paid charge");
        assert!(site.energy_delivered_kwh_today >= 1.5);
        assert!(
            (site.total_revenue - site.energy_delivered_kwh_today * PRICE).abs() < 0.01,
            "tariff settlement"
        );
        assert!(
            chargers.iter().any(|(_, c)| c.current_power_kw > 0.),
            "power dispatch"
        );
        let meter = &site.utility_meter;
        assert!(meter.total_imported_kwh() > 0.);
        assert!(meter.total_energy_cost > 0. && meter.closing_demand_charge() > 0.);
        assert!(meter.closing_demand_kw() > 0.);
        assert!(meter.energy.residual_kwh().abs() < 0.001);
        assert!((meter.energy.settled - f64::from(site.energy_delivered_kwh_today)).abs() < 0.001);
        assert!(meter.energy.unsettled_kwh() > 0.);
        let tariff = site.site_energy_config.current_rate(clock.game_time);
        assert!((meter.total_energy_cost - meter.total_imported_kwh() * tariff).abs() < 0.05);
        assert!(site.bess_state.total_discharged_kwh > 0.);
        assert!(game.ledger.is_balanced());
        assert!(game.ledger.verify_cash(game.cash).is_ok());
        run.powered = true;
        clock.pause();
        *time_strategy = TimeUpdateStrategy::ManualDuration(Duration::from_millis(220));
    }
    if !vehicles.ready(&assets) || ports.0.len() < 7 {
        return;
    }
    // A GLB can become available after the first simulation frames. Leave
    // time for the new hierarchy, pipelines and temporal AA to settle.
    run.visible_frames += 1;
    if (run.management || run.lighting || run.cast || run.upgrades || run.notices)
        && run.visible_frames == 18
    {
        run.capture = true;
        return;
    }
    if run.visible_frames == 18 {
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_still("", "live.png"));
    }
    if run.visible_frames == 23 {
        orbit.focus = vec3(-3., 0.95, 5.8);
        orbit.yaw = -0.62;
        orbit.pitch = 0.34;
        orbit.distance = 18.6;
    }
    if run.visible_frames < 50 {
        return;
    }
    // Post the real meter to the journal exactly once, without triggering
    // the day-end flow or submitting a score from the test profile.
    let bill = site.utility_meter.net_bill()
        + site.pending_maintenance
        + site.pending_amenity
        + site.pending_warranty;
    let before = game.cash;
    game.flush_site_costs(&mut sites.owned_sites);
    assert!(
        (before - game.cash - bill).abs() < 0.05,
        "utility settlement"
    );
    assert!(game.ledger.account_balance(Account::Energy) > rust_decimal::Decimal::ZERO);
    assert!(game.ledger.account_balance(Account::DemandCharge) > rust_decimal::Decimal::ZERO);
    assert!(game.ledger.is_balanced());
    assert!(game.ledger.verify_cash(game.cash).is_ok());
    run.capture = true;
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_still("", "live-close.png"))
        .observe(
            |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                println!("Verified 3D construction, picking, F6, storage, utility billing, paid sessions and journal settlement");
                exit.write(AppExit::Success);
            },
        );
}

// Exercise the same full-window view players can open from the toolbar.
// Sample multiple light conditions without advancing billing or demand.
#[derive(Default)]
struct Study {
    frame: usize,
    home: Option<super::Orbit>,
}

#[allow(clippy::too_many_arguments)]
fn light_study(
    run: Res<Run>,
    mut study: Local<Study>,
    mut clock: ResMut<GameClock>,
    mut environment: ResMut<EnvironmentState>,
    mut actions: Single<&mut Interaction, With<super::photo::PhotoButton>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mode: Res<super::ViewMode>,
    mut orbit: Single<&mut super::Orbit>,
    hud: Single<&Camera, With<IsDefaultUiCamera>>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    if !run.capture {
        return;
    }
    study.frame += 1;
    let mut capture = |name: &str| {
        assert!(mode.photo.is_some() && !hud.is_active);
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_still("", format!("{name}.png")));
    };
    match study.frame {
        1 => {
            study.home = Some(**orbit);
            **actions = Interaction::Pressed;
            environment.weather.current_weather = WeatherType::Sunny;
        }
        17 => capture("forecourt"),
        18 => clock.game_time = 17.9 * 3600.,
        34 => capture("sunset"),
        35 => {
            orbit.focus = vec3(-5.5, 1.42, 5.85);
            orbit.distance = 15.8;
            orbit.pitch = 0.315;
            orbit.yaw = -0.36;
        }
        52 => capture("golden-hour"),
        53 => clock.game_time = 21. * 3600.,
        70 => capture("after-dark"),
        71 => {
            clock.game_time = 15.45 * 3600.;
            environment.weather.current_weather = WeatherType::Rainy;
            environment.weather.temperature_f = 60.;
        }
        92 => capture("rain"),
        93 => {
            environment.weather.current_weather = WeatherType::Cold;
            environment.weather.temperature_f = 20.;
        }
        114 => capture("flurries"),
        115 => keys.press(KeyCode::Escape),
        116 => keys.release(KeyCode::Escape),
        125 => {
            let home = study.home.unwrap();
            assert!(hud.is_active && mode.photo.is_none());
            assert!(
                orbit.focus.distance(home.focus) < 0.01
                    && (orbit.distance - home.distance).abs() < 0.01
            );
            println!(
                "Verified Photo view, day, sunset, night, rain, cold weather and restored HUD and camera."
            );
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}

// Bevy stores each ancestor clip in its own local space. Check all four
// corners so a transformed clip cannot hide one side of a control.
fn fully_visible(bounds: Rect, screen: Rect, clip: Option<&bevy::ui::CalculatedClip>) -> bool {
    [
        bounds.min,
        bounds.max,
        vec2(bounds.min.x, bounds.max.y),
        vec2(bounds.max.x, bounds.min.y),
    ]
    .into_iter()
    .all(|point| screen.contains(point) && clip.is_none_or(|clip| clip.contains_point(point)))
}
