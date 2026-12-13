//! Run the last visit on a worn assembly through real routing, metering,
//! billing, mechanical release, manual dispatch and the shared repair queue.
use super::{PLAN, PRICE, Run, drive, record::Recording};
use crate::live::workshop::{self, Action, Workshop};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use kilowatt_tycoon::{
    components::{Charger, ConnectorOperation, FaultType, LeadWear, PatienceLevel, VehicleType},
    resources::{
        Account, BuildState, DriverData, DriverSchedule, GameClock, GameSpeed, GameState,
        MultiSiteManager, PricingMode, SelectedChargerEntity, TechnicianState,
    },
    states::AppState,
    systems::{AmbientTrafficTimer, GameSystemSet, release_connector},
    ui::{RadialMenuAction, RadialMenuButton},
};
use std::path::PathBuf;

const KWH: f32 = 40.;
const OPEN: f32 = 8. * 3600.;

#[derive(Default, Resource)]
struct Trial {
    jam: bool,
    pulling: bool,
    attempts: usize,
    unit: Option<Entity>,
    prior_selection: Option<Entity>,
    head: Option<usize>,
    original: [LeadWear; 2],
    paused: usize,
    before: Option<(f32, f32, [LeadWear; 2])>,
    received: bool,
    paid: bool,
    faulted: bool,
    fault_frames: u8,
    dispatches: usize,
    cooldown: usize,
    technician: bool,
    repaired_frames: u8,
    elapsed: usize,
    written: usize,
}

pub(super) fn install(app: &mut App) {
    let jam = std::env::args().any(|s| s == "--verify-jam");
    if jam {
        // The game multiplies the clamped chance by the radio factor.
        // Fix only this trial's environment at unity to force the event.
        app.add_systems(
            Update,
            (|mut sites: ResMut<MultiSiteManager>| {
                if let Some(site) = sites.active_site_mut() {
                    site.rf_environment.jam_multiplier = 1.;
                }
            })
            .after(GameSystemSet::Environment)
            .before(GameSystemSet::ChargingUpdate)
            .run_if(in_state(AppState::Playing)),
        );
    }
    app.insert_resource(Trial { jam, ..default() })
        .add_systems(
            Update,
            actions
                .after(drive)
                .before(workshop::control)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Last, check);
}

fn season(unit: &mut Charger) {
    // Put some service history on both heads in case the driver chooses
    // either side of the dispenser. The last few percent must happen live.
    unit.connector_jam_chance = 0.;
    for side in 0..2 {
        for _ in 0..60 {
            if unit.connectors.heads[side].wear() >= 0.92 {
                break;
            }
            unit.mate_connector(side, 10.);
            unit.apply_contact_load(40., 138.);
            release_connector(unit, 0.);
        }
        unit.mate_connector(side, 10.);
        let remaining = 0.981 - unit.connectors.heads[side].contacts[6];
        unit.apply_contact_load(remaining * 3000., 150.);
        release_connector(unit, 0.);
        assert!((0.98..0.982).contains(&unit.connectors.heads[side].wear()));
    }
}

#[allow(clippy::too_many_arguments)]
fn actions(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    mut selected: ResMut<SelectedChargerEntity>,
    chargers: Query<&Charger>,
    service: Res<TechnicianState>,
    mut sites: ResMut<MultiSiteManager>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mode: ResMut<crate::live::ViewMode>,
    ops: Query<(Entity, &ConnectorOperation)>,
    mut buttons: Query<(&mut Interaction, Option<&Action>, Option<&RadialMenuButton>)>,
) {
    let Some(id) = trial.unit else {
        return;
    };
    if run.capture {
        return;
    }
    let unit = chargers.get(id).unwrap();
    if unit.is_charging && trial.paused < 24 {
        trial.paused += 1;
        match trial.paused {
            1 => {
                selected.0 = trial.prior_selection;
                mode.follow.enabled = true;
                mode.follow.target = Some(ops.iter().find(|(_, op)| op.charger == id).unwrap().0);
                keys.press(KeyCode::KeyI);
            }
            2 => keys.release(KeyCode::KeyI),
            8 | 12 => {
                let (mut button, ..) = buttons
                    .iter_mut()
                    .find(|(_, action, _)| *action == Some(&Action::Replace))
                    .unwrap();
                *button = Interaction::Pressed;
            }
            20 => keys.press(KeyCode::Escape),
            21 => {
                keys.release(KeyCode::Escape);
                assert_eq!(selected.0, trial.prior_selection);
                assert!(mode.follow.enabled);
                assert_eq!(
                    mode.follow.target,
                    ops.iter().find(|(_, op)| op.charger == id).map(|v| v.0)
                );
                if !trial.jam {
                    mode.follow.enabled = false;
                    selected.0 = Some(id);
                }
            }
            _ => {}
        }
    }
    let handling = ops.iter().any(|(_, op)| op.charger == id);
    if trial.jam && trial.faulted && mode.follow.enabled && !handling {
        mode.follow.enabled = false;
        selected.0 = Some(id);
    }
    if trial.fault_frames < 8 || unit.current_fault.is_none() || handling {
        return;
    }
    if trial.cooldown > 0 {
        trial.cooldown -= 1;
        return;
    }
    if service.active_charger().is_some()
        || service.is_charger_queued(id)
        || !service.is_available()
    {
        return;
    }
    if selected.0 != Some(id) {
        selected.0 = Some(id);
        return;
    }
    // The original technician can fail a job. Use the normal dispatch
    // button again once the technician becomes available.
    if let Some((mut button, ..)) = buttons
        .iter_mut()
        .find(|(_, _, b)| b.is_some_and(|r| r.action == RadialMenuAction::Dispatch))
    {
        sites
            .active_site_mut()
            .unwrap()
            .service_strategy
            .maintenance_investment = 30.;
        trial.dispatches += 1;
        trial.cooldown = 45;
        *button = Interaction::Pressed;
    }
}

fn snap(commands: &mut Commands, frame: Option<Entity>, name: &str) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/charging");
    std::fs::create_dir_all(&dir).unwrap();
    let id = frame.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
    commands
        .entity(id)
        .observe(save_to_disk(dir.join(format!("service-{name}.png"))))
        .observe(|_: On<ScreenshotCaptured>, mut t: ResMut<Trial>| t.written += 1);
}

#[allow(clippy::too_many_arguments)]
fn check(
    mut commands: Commands,
    mut run: ResMut<Run>,
    mut t: ResMut<Trial>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut sites: ResMut<MultiSiteManager>,
    mut build: ResMut<BuildState>,
    mut ambient: ResMut<AmbientTrafficTimer>,
    mut clock: ResMut<GameClock>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut game: ResMut<GameState>,
    mut units: Query<(Entity, &mut Charger)>,
    active: Query<&Workshop>,
    (handling, mut recording): (Res<crate::live::handling::Handling>, ResMut<Recording>),
    tech: Res<TechnicianState>,
    mut exit: MessageWriter<AppExit>,
) {
    if run.capture {
        return;
    }
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    t.elapsed += 1;
    assert!(
        t.elapsed < 2900,
        "last session stalled at {}, powered {}, paid {}, faulted {}, dispatches {}, technician {:?}",
        t.elapsed,
        t.received,
        t.paid,
        t.faulted,
        t.dispatches,
        tech.status()
    );
    if *state.get() != AppState::Playing || run.frame < PLAN.len() + 24 {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    if t.unit.is_none() {
        // Following the next customer can leave a different cabinet selected.
        // Exercise that case as well as starting with nothing selected.
        if !t.jam {
            t.prior_selection = Some(
                units
                    .iter()
                    .find(|(_, c)| c.grid_position != Some((8, 5)))
                    .unwrap()
                    .0,
            );
        }
        let (id, mut c) = units
            .iter_mut()
            .find(|(_, c)| c.grid_position == Some((8, 5)))
            .unwrap();
        t.unit = Some(id);
        season(&mut c);
        if t.jam {
            c.connector_jam_chance = 1.;
        }
        t.original = c.connectors.heads;
        game.first_technician_fault_injected = true;
        selected.0 = Some(id);
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = PRICE;
        site.driver_schedule = DriverSchedule {
            drivers: vec![DriverData {
                id: "Last session".into(),
                vehicle: VehicleType::Compact,
                vehicle_name: "Service test".into(),
                arrival_time: OPEN,
                evcc_id: None,
                target_charger: Some(c.id.clone()),
                charge_needed_kwh: KWH,
                patience: PatienceLevel::High,
                notes: String::new(),
            }],
            ..default()
        };
        clock.game_time = OPEN;
        clock.total_game_time = OPEN;
        clock.set_speed(GameSpeed::Normal);
        build.start_day();
        return;
    }
    let id = t.unit.unwrap();
    let (_, c) = units.get(id).unwrap();
    let frame = if t.jam
        && t.paused >= 24
        && t.elapsed.is_multiple_of(2)
        && handling.deployment(id).is_some()
        && t.head.is_some_and(|i| {
            c.connectors.heads[i].delivered_kwh - t.original[i].delivered_kwh >= 12.
        }) {
        recording.frame_entity(&mut commands)
    } else {
        None
    };
    if let Some(i) = c.connectors.engaged {
        t.head = Some(i);
        assert_eq!(c.connectors.heads[i].cycles, t.original[i].cycles + 1);
        // Reaching the wear limit while still connected cannot break
        // payment or create two jobs for the same session.
        if c.connectors.jammed {
            assert!(t.jam && t.received);
            assert_eq!(c.current_fault, Some(FaultType::CableDamage));
            assert!(!c.is_charging && c.current_power_kw == 0.);
            assert_eq!(c.session_count, 0);
            assert_eq!(site.total_revenue, 0.);
            let delta = c.connectors.heads[i].delivered_kwh - t.original[i].delivered_kwh;
            assert!((delta - KWH as f64).abs() < 0.0001);
            let (_, pose) = handling.deployment(id).unwrap();
            let pulling = pose.action.effort > 0.5;
            if pulling && !t.pulling {
                t.attempts += 1;
                if t.attempts == 2 {
                    snap(&mut commands, frame, "jammed");
                }
            }
            t.pulling = pulling;
        } else {
            assert!(c.current_fault.is_none());
        }
        if c.current_power_kw > 0. && !t.received {
            assert!(c.current_power_kw < c.rated_power_kw * 0.78);
            println!(
                "Last visit at {:.1} kW on a {:.1} kW cabinet",
                c.current_power_kw, c.rated_power_kw
            );
            t.received = true;
        }
        if c.session_count > 0 {
            t.paid = true;
            let delta = c.connectors.heads[i].delivered_kwh - t.original[i].delivered_kwh;
            assert!((delta - KWH as f64).abs() < 0.0001);
            assert_eq!(c.connectors.heads[i].wear(), 1.);
            assert!((site.total_revenue - KWH * PRICE).abs() < 0.001);
        }
    }
    if (1..20).contains(&t.paused) {
        let view = active.single().unwrap();
        assert!(!view.confirming);
        assert_eq!(view.unit, id);
        assert_eq!(Some(view.head), t.head);
        assert!(clock.is_paused());
        let sample = (clock.game_time, game.cash, c.connectors.heads);
        assert_eq!(*t.before.get_or_insert(sample), sample);
        if t.paused == 17 && !t.jam {
            snap(&mut commands, frame, "connected");
        }
    }
    if !t.faulted && c.current_fault.is_some() && !c.connectors.jammed {
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        assert!(c.connectors.engaged.is_none() && t.received);
        assert_eq!(t.paid, !t.jam);
        assert_eq!(t.attempts, if t.jam { 3 } else { 0 });
        assert_eq!(c.session_count, u32::from(!t.jam));
        t.faulted = true;
    }
    // The mechanical release runs after the UI update. Let the dock and
    // the light strip catch up to both changes before taking the photograph.
    if t.faulted && c.current_fault.is_some() {
        t.fault_frames = t.fault_frames.saturating_add(1);
        if t.fault_frames == 6 {
            snap(
                &mut commands,
                frame,
                if t.jam { "disconnected" } else { "worn-out" },
            );
        }
    }
    if tech.active_charger() == Some(id) {
        t.technician = true;
    }
    if t.faulted && c.current_fault.is_none() {
        t.repaired_frames = t.repaired_frames.saturating_add(1);
        if t.repaired_frames == 6 {
            snap(
                &mut commands,
                frame,
                if t.jam { "unstuck" } else { "repaired" },
            );
        }
        if t.written < 3 || !recording.complete() {
            return;
        }
        let used = t.head.unwrap();
        assert_eq!(c.connectors.heads[used], LeadWear::default());
        assert_eq!(c.connectors.heads[1 - used], t.original[1 - used]);
        assert!(c.can_accept_driver() && t.technician && t.dispatches > 0);
        assert_eq!(game.sessions_completed, i32::from(!t.jam));
        assert_eq!(game.sessions_failed, i32::from(t.jam));
        assert!(game.ledger.account_balance(Account::RepairParts) > rust_decimal::Decimal::ZERO);
        assert!(game.ledger.is_balanced());
        game.ledger.verify_cash(game.cash).unwrap();
        run.capture = true;
        if t.jam {
            println!(
                "Verified jam at {KWH} kWh, two failed attempts then release, one failed session, no collection, successful service and balanced ledger."
            );
        } else {
            println!(
                "Verified final derated charge, I during Follow, blocked in-use replacement, paid {KWH} kWh, release before cable fault, technician repair, untouched spare lead and balanced ledger."
            );
        }
        exit.write(AppExit::Success);
    }
}
