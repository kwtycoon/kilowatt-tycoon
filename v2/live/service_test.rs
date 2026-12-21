//! Run the last visit on a worn assembly through real routing, metering,
//! billing, mechanical release, manual dispatch and the shared repair queue.
use super::{PLAN, PRICE, Run, drive};
use crate::live::workshop::{self, Action, Workshop};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    text::TextLayoutInfo,
    ui::UiGlobalTransform,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{
        Charger, ConnectorOperation, DriverState, FaultType, LeadWear, PatienceLevel, VehicleType,
    },
    resources::{
        Account, BuildState, DriverData, DriverSchedule, GameClock, GameSpeed, GameState,
        MultiSiteManager, PricingMode, RepairRequestId, RepairRequestRegistry,
        SelectedChargerEntity, TechnicianState,
    },
    states::AppState,
    systems::{
        AmbientTrafficTimer,
        garage::{BayStatus, ServiceCall},
        release_connector,
    },
    ui::{RadialMenuAction, RadialMenuButton},
};

pub(super) fn mixed() -> bool {
    std::env::args().any(|s| s == "--mixed-nacs")
}

const KWH: f32 = 40.;
const OPEN: f32 = 8. * 3600.;

#[derive(Default, Resource)]
struct Trial {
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
    opened_quote: bool,
    approved: Option<ServiceCall>,
    request: Option<RepairRequestId>,
    technician: bool,
    repaired_frames: u8,
    elapsed: usize,
    written: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trial>()
        .add_systems(
            Update,
            actions
                .after(drive)
                .before(workshop::control)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Last, (check, check_connector_labels).chain());
}

// At release the spare still reads "Replace soon · 98%" alongside the
// failed lead. Check the laid-out text, since the button can fit while the
// last glyph of a non-wrapping label overlaps its border.
fn check_connector_labels(
    trial: Res<Trial>,
    buttons: Query<(&Children, &ComputedNode, &UiGlobalTransform), With<workshop::Open>>,
    labels: Query<(&Text, &TextLayoutInfo, &UiGlobalTransform)>,
) {
    if trial.fault_frames != 6 {
        return;
    }
    assert_eq!(buttons.iter().len(), 2);
    for (children, node, transform) in &buttons {
        let (text, layout, position) = children
            .iter()
            .find_map(|child| labels.get(child).ok())
            .expect("connector reading");
        let inside = Rect::from_center_size(transform.translation, node.size()).inflate(-2.);
        let bounds = Rect::from_center_size(position.translation, layout.size);
        assert!(
            !layout.glyphs.is_empty() && super::fully_visible(bounds, inside, None),
            "connector label {:?} at {bounds:?} exceeds {inside:?}",
            text.0
        );
    }
}

pub(super) fn season(unit: &mut Charger, wear: f32) {
    // Put some service history on both heads in case the driver chooses
    // either side of the dispenser. The last few percent must happen live.
    unit.connector_jam_chance = 0.;
    for side in 0..2 {
        for _ in 0..60 {
            if unit.connectors.heads[side].wear() >= wear - 0.06 {
                break;
            }
            unit.mate_connector(side, 10.);
            unit.apply_contact_load(40., 138.);
            release_connector(unit, 0.);
        }
        unit.mate_connector(side, 10.);
        let contact = unit.lead_set().standard(side).power_pair() + 1;
        let remaining = wear - unit.connectors.heads[side].contacts[contact];
        unit.apply_contact_load(remaining * 3000., 150.);
        release_connector(unit, 0.);
        assert!((unit.connectors.heads[side].wear() - wear).abs() < 0.001);
    }
}

#[allow(clippy::too_many_arguments)]
fn actions(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    mut selected: ResMut<SelectedChargerEntity>,
    chargers: Query<&Charger>,
    service: Res<TechnicianState>,
    garage: Res<crate::live::garage::Garage>,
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
    keys.release(KeyCode::KeyT);
    let unit = chargers.get(id).unwrap();
    // The connected lead offers "Open Garage". Check the handoff, then
    // back out of the briefing without clearing the customer or buying a part.
    if trial.paused == 24 {
        let s = garage.active.as_ref().expect("occupied bay briefing");
        assert!(s.briefing && s.unit() == id);
        assert_eq!(Some(s.work().head), trial.head);
        assert!(matches!(
            s.occupancy,
            BayStatus::Occupied(_, DriverState::Charging)
        ));
        assert!(unit.is_charging && unit.connectors.service);
        keys.press(KeyCode::Escape);
        trial.paused += 1;
        return;
    }
    if trial.paused == 25 {
        keys.release(KeyCode::Escape);
        assert!(garage.active.is_none() && !unit.connectors.service);
        assert!(unit.is_charging && unit.connectors.engaged == trial.head);
        assert_eq!(unit.total_repair_opex, 0.);
        assert_eq!(selected.0, Some(id));
        trial.paused += 1;
    }
    if let Some(s) = garage.active.as_ref() {
        assert_eq!(s.unit(), id);
        assert!(trial.opened_quote && s.briefing);
        assert_eq!(s.work().quote.fault, Some(FaultType::CableDamage));
        assert_eq!(Some(s.work().head), trial.head);
        // Enter chooses DIY. Explicitly accept the price once, then let
        // the dispatched worker travel and complete the repair unaided.
        let quote = s.hire_quote().expect("technician quote for failed lead");
        assert!(
            trial.approved.replace(quote).is_none(),
            "quote was not accepted"
        );
        keys.press(KeyCode::KeyT);
        return;
    }
    if unit.is_charging && trial.paused < 24 {
        trial.paused += 1;
        match trial.paused {
            1 => {
                selected.0 = trial.prior_selection;
                mode.follow.enabled = true;
                mode.follow.target = Some(ops.iter().find(|(_, op)| op.charger == id).unwrap().0);
                keys.press(KeyCode::KeyI);
            }
            2 | 23 => keys.release(KeyCode::KeyI),
            at @ (3 | 5 | 7) if mixed() => {
                let wanted = match at {
                    3 => Action::Head(0),
                    5 => Action::Head(1),
                    _ => Action::View(workshop::View::Pinout),
                };
                let (mut button, ..) = buttons
                    .iter_mut()
                    .find(|(_, a, _)| *a == Some(&wanted))
                    .unwrap();
                *button = Interaction::Pressed;
            }
            22 => keys.press(KeyCode::KeyI),
            24 => {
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
                mode.follow.enabled = false;
                selected.0 = Some(id);
            }
            _ => {}
        }
    }
    let handling = ops.iter().any(|(_, op)| op.charger == id);
    if trial.fault_frames < 8 || unit.current_fault.is_none() || handling {
        return;
    }
    if trial.opened_quote {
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
    // Dispatch opens a review. No paid work may start until approval.
    if let Some((mut button, ..)) = buttons
        .iter_mut()
        .find(|(_, _, b)| b.is_some_and(|r| r.action == RadialMenuAction::Dispatch))
    {
        sites
            .active_site_mut()
            .unwrap()
            .service_strategy
            .maintenance_investment = 30.;
        trial.opened_quote = true;
        *button = Interaction::Pressed;
    }
}

fn snap(commands: &mut Commands, frame: Option<Entity>, name: &str) {
    let id = frame.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
    commands
        .entity(id)
        .observe(super::save_still("charging", format!("service-{name}.png")))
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
    (tech, registry): (Res<TechnicianState>, Res<RepairRequestRegistry>),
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
        t.elapsed < 8500,
        "last session stalled at {}, powered {}, paid {}, faulted {}, quote opened {}, technician {:?}",
        t.elapsed,
        t.received,
        t.paid,
        t.faulted,
        t.opened_quote,
        tech.status()
    );
    if *state.get() != AppState::Playing || run.frame < PLAN.len() + 24 {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    if t.unit.is_none() {
        // Following the next customer can leave a different cabinet selected.
        // Exercise that case as well as starting with nothing selected.
        t.prior_selection = Some(
            units
                .iter()
                .find(|(_, c)| c.grid_position != Some((8, 5)))
                .unwrap()
                .0,
        );
        let (id, mut c) = units
            .iter_mut()
            .find(|(_, c)| c.grid_position == Some((8, 5)))
            .unwrap();
        assert_eq!(c.lead_set().mixed(), mixed());
        t.unit = Some(id);
        season(&mut c, 0.981);
        t.original = c.connectors.heads;
        game.first_technician_fault_injected = true;
        selected.0 = Some(id);
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = PRICE;
        site.driver_schedule = DriverSchedule {
            drivers: vec![DriverData {
                max_charge_kw: None,
                arrival_soc: None,
                inlet: mixed().then_some(workshop::Family::Nacs),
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
    let frame = None;
    if let Some(i) = c.connectors.engaged {
        if mixed() {
            assert_eq!(i, 1);
            assert_eq!(site.demand_state.connectors.arrivals, [0, 0, 1, 0]);
            assert_eq!(site.demand_state.connectors.missed, [0; 4]);
        }
        t.head = Some(i);
        assert_eq!(c.connectors.heads[i].cycles, t.original[i].cycles + 1);
        // Reaching the wear limit while still connected cannot break
        // payment or create two jobs for the same session.
        assert!(!c.connectors.jammed && c.current_fault.is_none());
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
        if mixed() && (3..5).contains(&t.paused) {
            assert_eq!((view.head, view.inlet), (0, workshop::Family::Ccs1));
        } else {
            assert_eq!(Some(view.head), t.head);
            if mixed() {
                assert_eq!(view.inlet, workshop::Family::Nacs);
                if t.paused >= 8 {
                    assert_eq!(view.view, workshop::View::Pinout);
                }
            }
        }
        assert!(clock.is_paused());
        let sample = (clock.game_time, game.cash, c.connectors.heads);
        assert_eq!(*t.before.get_or_insert(sample), sample);
        if t.paused == 17 {
            snap(&mut commands, frame, "connected");
        }
    }
    if !t.faulted && c.current_fault.is_some() && !c.connectors.jammed {
        assert_eq!(c.current_fault, Some(FaultType::CableDamage));
        assert!(c.connectors.engaged.is_none() && t.received);
        assert!(t.paid);
        assert_eq!(c.session_count, 1);
        t.faulted = true;
    }
    // The mechanical release runs after the UI update. Let the dock and
    // the light strip catch up to both changes before taking the photograph.
    if t.faulted && c.current_fault.is_some() {
        t.fault_frames = t.fault_frames.saturating_add(1);
        if t.fault_frames == 6 {
            snap(&mut commands, frame, "worn-out");
        }
    }
    assert!(tech.manual.is_none(), "unexpected hands-on technician");
    if let Some(request) = c.connectors.callout {
        assert_eq!(*t.request.get_or_insert(request), request);
        let booked = registry.get(request).unwrap();
        assert_eq!(booked.charger_entity, id);
        assert_eq!(
            booked.service,
            Some(t.approved.expect("paid work before approval"))
        );
        assert_eq!(game.daily_history.current_day.dispatches, 1);
    }
    if let Some(target) = tech.active_charger() {
        assert_eq!(target, id);
        assert_eq!(tech.active_request_id(), Some(t.request.unwrap()));
        t.technician = true;
    }
    if t.faulted && c.current_fault.is_none() {
        t.repaired_frames = t.repaired_frames.saturating_add(1);
        if t.repaired_frames == 6 {
            snap(&mut commands, frame, "repaired");
        }
        if t.written < 3 {
            return;
        }
        let used = t.head.unwrap();
        assert_eq!(c.connectors.heads[used], LeadWear::default());
        assert_eq!(c.connectors.heads[1 - used], t.original[1 - used]);
        assert!(c.can_accept_driver() && t.technician && c.connectors.callout.is_none());
        let receipt = registry.get(t.request.unwrap()).unwrap();
        assert_eq!(
            receipt.service.unwrap().paid,
            Some(t.approved.unwrap().total())
        );
        assert_eq!(c.total_repair_opex, t.approved.unwrap().total());
        assert_eq!(game.daily_history.current_day.dispatches, 1);
        assert_eq!(game.sessions_completed, 1);
        assert_eq!(game.sessions_failed, 0);
        assert!(game.ledger.account_balance(Account::RepairParts) > rust_decimal::Decimal::ZERO);
        assert!(game.ledger.is_balanced());
        game.ledger.verify_cash(game.cash).unwrap();
        run.capture = true;
        println!(
            "Verified final derated charge, I during Follow, cancelled Garage visit while connected, paid {KWH} kWh, release before cable fault, technician repair, untouched spare lead and balanced ledger."
        );
        exit.write(AppExit::Success);
    }
}
