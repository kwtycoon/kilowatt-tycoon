//! A real metered visit. Only the service history and release probability
//! are seeded. Orders, walking, help, stowing and departure run in the game.
use super::{PLAN, PRICE, Run, drive, hero_test, record::Recording, service_test};
use crate::live::{
    ViewMode, charger,
    equipment::lead::Leads,
    handling::{Handling, VisitStep},
    host::{Host, Order, Patrol},
    people::{Actors, PALETTE_SIZE, WornBy},
    photo,
    welcome::assistance::{self, LotPin, Response},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::*,
    events::{ChargingCompleteEvent, DriverLeftEvent, RepairCompleteEvent},
    resources::*,
    states::AppState,
    systems::{AmbientTrafficTimer, GameSystemSet},
};
use std::time::Duration;

const KWH: f32 = 40.;
const OPEN: f32 = 8. * 3600.;

#[derive(Resource, Default)]
struct Trial {
    route: String,
    frames: usize,
    recorded: usize,
    unit: Option<Entity>,
    driver: Option<Entity>,
    before: [LeadWear; 2],
    head: Option<usize>,
    pressed: bool,
    projection: usize,
    retries: usize,
    checks: usize,
    tugs: usize,
    pulling: bool,
    stuck: usize,
    walking: bool,
    working: bool,
    reaching: bool,
    pressing: bool,
    freed: bool,
    handed_back: bool,
    progress: f32,
    halfway: bool,
    raised: bool,
    returned: bool,
    answered: bool,
    greeted: bool,
    thanked: bool,
    paused: Option<(Transform, Transform, f32)>,
    receipts: usize,
    exits: usize,
    finishes: usize,
    shots: usize,
    written: usize,
    verified: bool,
}

impl Trial {
    fn tech(&self) -> bool {
        matches!(self.route.as_str(), "jam-tech" | "jam-close")
    }
    fn ready(&self) -> bool {
        self.route == "jam-guard"
    }
    fn photo(&mut self, commands: &mut Commands, frame: Option<Entity>, stage: &str) {
        let shot = frame.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
        commands
            .entity(shot)
            .observe(super::save_still(
                "charging",
                format!("{}-{stage}.png", self.route),
            ))
            .observe(|_: On<ScreenshotCaptured>, mut t: ResMut<Trial>| t.written += 1);
        self.shots += 1;
        if frame.is_some() {
            println!(
                "{}  {stage} at movie frame {}",
                self.route,
                self.recorded - 1
            );
        } else {
            println!("{}  {stage} at tick {}", self.route, self.frames);
        }
    }
}

pub(super) fn install(app: &mut App) {
    let route = std::env::args()
        .find_map(|a| {
            a.strip_prefix("--verify-jam")
                .map(|rest| format!("jam{rest}"))
        })
        .unwrap();
    app.insert_resource(Trial { route, ..default() })
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / 30.,
        )))
        .add_systems(
            OnEnter(AppState::Loading),
            hero_test::choose.after(super::profile),
        )
        .add_systems(
            Update,
            (|mut sites: ResMut<MultiSiteManager>| {
                if let Some(site) = sites.active_site_mut() {
                    site.rf_environment.jam_multiplier = 1.;
                }
            })
            .after(GameSystemSet::GridSync)
            .before(GameSystemSet::ChargingUpdate)
            .run_if(in_state(AppState::Playing)),
        )
        .add_systems(
            Update,
            play.after(drive)
                .before(photo::toggle)
                .before(assistance::respond)
                .before(GameSystemSet::TimeUpdate)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Last, check);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn play(
    run: Res<Run>,
    mut trial: ResMut<Trial>,
    (mut clock, mut build, mut ambient, mut game): (
        ResMut<GameClock>,
        ResMut<BuildState>,
        ResMut<AmbientTrafficTimer>,
        ResMut<GameState>,
    ),
    mut sites: ResMut<MultiSiteManager>,
    mut units: Query<(Entity, &mut Charger)>,
    drivers: Query<(Entity, &ConnectorOperation)>,
    (hero, hosts): (Res<HeroAssignment>, Query<&Host>),
    mut selected: ResMut<SelectedChargerEntity>,
    mut mode: ResMut<ViewMode>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut controls: Query<(
        &mut Interaction,
        Option<&Order>,
        Option<&Response>,
        Has<LotPin>,
    )>,
    recording: Res<Recording>,
) {
    if run.frame < PLAN.len() + 48 || (trial.unit.is_none() && hosts.is_empty()) {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    keys.release(KeyCode::KeyH);
    if trial.unit.is_none() {
        let (id, mut c) = units
            .iter_mut()
            .find(|(_, c)| c.grid_position == Some((8, 5)))
            .unwrap();
        trial.unit = Some(id);
        service_test::season(&mut c, 0.845);
        trial.before = c.connectors.heads;
        c.connector_jam_chance = 1.;
        game.first_technician_fault_injected = true;
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = PRICE;
        site.driver_schedule = DriverSchedule {
            drivers: vec![DriverData {
                max_charge_kw: None,
                inlet: None,
                id: "Cable assistance".into(),
                vehicle: VehicleType::Compact,
                vehicle_name: "Customer".into(),
                arrival_time: OPEN,
                evcc_id: None,
                target_charger: Some(c.id.clone()),
                charge_needed_kwh: KWH,
                patience: PatienceLevel::High,
                notes: String::new(),
            }],
            ..default()
        };
        selected.0 = None;
        if trial.ready() {
            selected.0 = Some(id);
            keys.press(KeyCode::KeyH);
        }
        return;
    }
    let unit = trial.unit.unwrap();
    if !build.is_open {
        if trial.ready() && !hero.guards(site.id, unit) {
            return;
        }
        selected.0 = None;
        clock.game_time = OPEN;
        clock.total_game_time = OPEN;
        clock.set_speed(GameSpeed::Normal);
        build.start_day();
    }
    if trial.driver.is_none()
        && let Some((id, _)) = drivers.iter().find(|(_, op)| op.charger == unit)
    {
        trial.driver = Some(id);
        mode.follow.enabled = true;
        mode.follow.target = Some(id);
        return;
    }
    let Some(driver) = trial.driver else {
        return;
    };
    // A projection switch destroys the rendered scene. The paid visit,
    // physical lock and dispatched worker must survive it together.
    if trial.route == "jam-tech" && !recording.active() && trial.pressed && trial.projection < 20 {
        trial.projection += 1;
        assert_eq!(drivers.get(driver).unwrap().1.phase, PlugPhase::Stuck);
        let c = units.get(unit).unwrap().1;
        assert!(c.connectors.jammed && c.connectors.engaged == trial.head);
        match trial.projection {
            2 | 12 => keys.press(KeyCode::F6),
            3 | 13 => keys.release(KeyCode::F6),
            7 => assert!(mode.flat && !mode.follow.enabled),
            17 => {
                assert!(!mode.flat);
                let (mut i, ..) = controls
                    .iter_mut()
                    .find(|(_, _, b, pin)| {
                        !pin && matches!(b,Some(Response::Watch(d,c)) if *d==driver && *c==unit)
                    })
                    .expect("cannot return to a live service call");
                *i = Interaction::Pressed;
            }
            20 => assert!(mode.follow.enabled && mode.follow.target == Some(driver)),
            _ => {}
        }
        return;
    }
    if trial.route == "jam-overview" && trial.handed_back && !mode.follow.enabled {
        mode.follow.enabled = true;
        mode.follow.target = Some(driver);
    }
    if trial.stuck == 0 || trial.ready() || trial.pressed {
        return;
    }
    match trial.stuck {
        30 => clock.pause(),
        38 => clock.resume(),
        41 if (trial.tech() && !recording.active()) || trial.route == "jam-overview" => {
            mode.follow.enabled = false
        }
        48 if trial.route == "jam-tech" && !recording.active() => {
            let (mut i, ..) = controls
                .iter_mut()
                .find(|(_, _, b, pin)| {
                    *pin && matches!(b,Some(Response::Watch(d,c)) if *d==driver && *c==unit)
                })
                .expect("no Watch action at the vehicle inlet");
            *i = Interaction::Pressed;
        }
        72 => {
            if trial.route == "jam-close" {
                clock.game_time = 86400.;
            } else if trial.tech() {
                assert!(mode.follow.enabled && mode.follow.target == Some(driver));
                let (mut i, ..) = controls.iter_mut().find(|(_,_,b,_)|
                    matches!(b,Some(Response::Dispatch(d,c,None)) if *d==driver && *c==unit)).expect("no tech button");
                *i = Interaction::Pressed;
            } else {
                assert!(
                    controls
                        .iter()
                        .any(|(_, b, ..)| b == Some(&Order::Help(driver, unit)))
                );
                keys.press(KeyCode::KeyH);
            }
            trial.pressed = true;
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn check(
    mut commands: Commands,
    mut t: ResMut<Trial>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    (work, actors, leads, mut film): (Res<Handling>, Res<Actors>, Res<Leads>, ResMut<Recording>),
    drivers: Query<(&Driver, &VehicleMovement, Option<&ConnectorOperation>)>,
    chargers: Query<&Charger>,
    skins: Query<(&bevy::mesh::skinning::SkinnedMesh, &WornBy)>,
    (hero, tech, patrol, requests): (
        Res<HeroAssignment>,
        Res<TechnicianState>,
        Res<Patrol>,
        Res<RepairRequestRegistry>,
    ),
    (clock, game, sites): (Res<GameClock>, Res<GameState>, Res<MultiSiteManager>),
    mut receipts: MessageReader<ChargingCompleteEvent>,
    mut exits: MessageReader<DriverLeftEvent>,
    mut finished: MessageReader<RepairCompleteEvent>,
    mut quit: MessageWriter<AppExit>,
) {
    if t.verified {
        if t.route != "jam-close" || *state.get() == AppState::DayEnd {
            if t.route == "jam-close" {
                assert!(
                    drivers.is_empty()
                        || drivers
                            .iter()
                            .all(|(_, m, op)| op.is_none() && m.phase == MovementPhase::Exited)
                );
                println!("Closing crew cleared the bay and the day settled normally.");
            }
            quit.write(AppExit::Success);
        } else {
            t.frames += 1;
            assert!(t.frames < 2300, "a released car blocked settlement");
        }
        return;
    }
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    t.frames += 1;
    assert!(
        t.frames < 2300,
        "{} stalled at tick {}, driver {:?}, held {}, hero {:?}, tech {:?}, exits {}",
        t.route,
        t.frames,
        t.driver,
        t.stuck,
        hero.activity,
        tech.status(),
        t.exits
    );
    let (Some(id), Some(driver)) = (t.unit, t.driver) else {
        return;
    };
    let c = chargers.get(id).unwrap();
    for r in receipts.read() {
        assert_eq!((r.driver_entity, r.charger_entity), (driver, id));
        assert!((r.revenue - KWH * PRICE).abs() < 0.001);
        t.receipts += 1;
    }
    for e in exits.read() {
        assert_eq!(e.driver_entity, driver);
        assert!(!e.angry && t.returned && (e.revenue - KWH * PRICE).abs() < 0.001);
        t.exits += 1;
    }
    for e in finished.read() {
        assert_eq!(e.charger_entity, id);
        assert_eq!(e.repair_cost > 0., t.tech());
        assert!(t.working);
        t.finishes += 1;
    }
    if let Ok((d, movement, Some(op))) = drivers.get(driver) {
        assert_eq!(movement.phase, MovementPhase::Parked);
        let Some(frame) = work.get(driver) else {
            return;
        };
        let capture = if t.ready()
            || !matches!(
                frame.step,
                VisitStep::Exit | VisitStep::Approach | VisitStep::Lift | VisitStep::Carry
            ) {
            film.frame_entity(&mut commands)
        } else {
            None
        };
        t.recorded += usize::from(capture.is_some());
        if work.greeting(driver)
            && !t.greeted
            && frame
                .action
                .signal
                .is_some_and(|a| a.amount * a.wave > 0.95 && a.beat >= 0.61)
            && work.acknowledgement().is_some_and(|a| a.amount > 0.9)
        {
            t.greeted = true;
            t.photo(&mut commands, capture, "hello");
        }
        if work.thanking(driver)
            && !t.thanked
            && frame
                .action
                .signal
                .is_some_and(|s| s.amount > 0.95 && s.beat >= 0.6)
            && work.acknowledgement().is_some_and(|s| s.amount > 0.9)
        {
            assert!(t.returned && frame.action.grip.is_none());
            assert_eq!(frame.step, VisitStep::BackToDoor);
            t.thanked = true;
            t.photo(&mut commands, capture, "thanks");
        }
        if matches!(frame.step, VisitStep::Reseat | VisitStep::Check) {
            assert_eq!(op.phase, PlugPhase::Fitting);
            assert_eq!(frame.indicator(), 1);
            assert_eq!(c.connectors.engaged, None);
            assert_eq!(d.charge_received_kwh, 0.);
            assert_eq!(c.current_power_kw, 0.);
            if frame.step == VisitStep::Reseat {
                t.retries += 1;
                if t.retries == 16 {
                    t.photo(&mut commands, capture, "reseat");
                }
            } else {
                t.checks += 1;
                if t.checks == 7 {
                    let (skin, _) = skins
                        .iter()
                        .find(|(_, owner)| owner.0 == driver)
                        .expect("missing driver's skinned mesh at the active inlet");
                    assert_eq!(skin.joints.len(), PALETTE_SIZE);
                    assert_eq!(
                        skin.joints
                            .iter()
                            .collect::<std::collections::HashSet<_>>()
                            .len(),
                        PALETTE_SIZE,
                        "the customer needs independent finger and thumb joints"
                    );
                    t.photo(&mut commands, capture, "check");
                }
            }
        }
        if let Some(head) = c.connectors.engaged {
            t.head = Some(head);
            assert_eq!(c.connectors.heads[head].cycles, t.before[head].cycles + 1);
            assert_eq!(c.connectors.heads[1 - head], t.before[1 - head]);
        }
        if let Some(r) = frame.rescue {
            if let Some(progress) = work.release_progress(driver, &hero, &tech) {
                assert!(r.engaged() && progress >= t.progress);
                t.progress = progress;
                if !t.halfway && progress >= 0.55 {
                    t.halfway = true;
                    if t.route == "jam-overview" || t.route == "jam-close" {
                        t.photo(&mut commands, capture, "progress");
                    }
                }
            }
            let here = r.stance.translation;
            assert!(
                here.xz().distance(frame.plug.translation.xz()) < 1.25,
                "working away from the plug"
            );
            if !t.reaching && r.elapsed > 0.55 {
                t.reaching = true;
                t.photo(&mut commands, capture, "reach");
            }
            if !t.pressing && r.engaged() {
                assert_eq!(frame.latch, 1.);
                assert!(frame.action.grip.is_none());
                assert!(c.connectors.jammed);
                t.pressing = true;
                t.photo(&mut commands, capture, "press");
            }
            if !t.freed && r.released.is_some_and(|t| t > 0.19) {
                assert!(!c.connectors.jammed && t.pressing);
                assert_eq!(frame.indicator(), 2);
                t.freed = true;
                t.photo(&mut commands, capture, "released");
            }
            if !t.handed_back && frame.action.reach > 0.70 {
                assert!(t.freed && r.withdrawing() && r.reach() == 0.);
                t.handed_back = true;
                t.photo(&mut commands, capture, "handoff");
            }
        }
        if c.connectors.jammed {
            assert_eq!(c.current_fault, Some(FaultType::StuckConnector));
            assert!(c.fault_discovered && c.fault_is_detected && !c.is_charging);
            assert_eq!(
                (
                    c.current_power_kw,
                    c.requested_power_kw,
                    c.allocated_power_kw
                ),
                (0., 0., 0.)
            );
            assert_eq!(d.state, DriverState::Complete);
            assert_eq!((t.receipts, t.exits), (1, 0));
            let pulling = frame.action.effort > 0.5;
            if pulling && !t.pulling {
                t.tugs += 1;
                if t.tugs == 2 {
                    t.photo(&mut commands, capture, "tug");
                }
            }
            t.pulling = pulling;
            if op.phase == PlugPhase::Stuck {
                t.stuck += 1;
                assert!(d.reserves_bay(true));
                assert_eq!(frame.step, VisitStep::Stuck);
                assert_eq!(frame.indicator(), 3);
                assert!(actors.exterior.contains_key(&driver));
                let end = frame
                    .plug
                    .transform_point(charger::tail(frame.action.model));
                let wire = leads.endpoint(id, frame.side).unwrap();
                assert!(wire.distance(end) < 0.0001);
                if clock.is_paused() {
                    let value = (frame.plug, frame.root, clock.total_real_time);
                    assert_eq!(*t.paused.get_or_insert(value), value);
                }
                t.raised |= frame
                    .action
                    .signal
                    .is_some_and(|a| a.wave * a.amount > 0.65);
                t.answered |= work
                    .acknowledgement()
                    .is_some_and(|a| a.urgent && a.amount > 0.8);
                t.walking |= if t.tech() {
                    tech.status() == TechStatus::WalkingOnSite
                } else {
                    patrol.walking_to(id)
                };
                let working = if t.tech() {
                    tech.status() == TechStatus::Repairing
                        && tech.repair_remaining().is_some_and(|r| r < 300.)
                } else {
                    hero.releasing_connector() && hero.progress() > 0.46
                };
                if working && !t.working {
                    t.working = true;
                    t.photo(&mut commands, capture, "help");
                }
                if t.stuck == 25 && !working {
                    t.photo(&mut commands, capture, "call");
                }
                if t.stuck == 46 && ((t.tech() && !film.active()) || t.route == "jam-overview") {
                    t.photo(&mut commands, capture, "overview");
                }
            }
        }
        if !c.connectors.jammed && frame.step == VisitStep::Stuck {
            assert_eq!(frame.indicator(), 2);
        }
        if frame.step == VisitStep::Dock && !t.returned {
            t.returned = true;
            assert_eq!(c.connectors.engaged, None);
            t.photo(&mut commands, capture, "return");
        }
    }
    if t.exits == 0 || t.shots != t.written || !film.complete() {
        return;
    }
    let site = sites.active_site().unwrap();
    let i = t.head.unwrap();
    assert_eq!((t.receipts, t.finishes, t.exits), (1, 1, 1));
    assert!(t.retries > 10 && t.checks > 6 && t.raised && t.returned);
    assert_eq!(t.tugs, 2);
    assert!(t.reaching && t.pressing && t.halfway && t.freed && t.handed_back);
    assert!(t.working && (t.ready() || (t.walking && t.pressed && t.paused.is_some())));
    assert!(t.tech() || (t.answered && t.thanked));
    if t.ready() {
        assert!(t.greeted);
    }
    assert!(!c.connectors.jammed && c.current_fault.is_none() && c.can_accept_driver());
    assert_eq!(c.session_count, 1);
    assert!(
        (c.connectors.heads[i].delivered_kwh - t.before[i].delivered_kwh - KWH as f64).abs()
            < 0.0001
    );
    assert!(requests.active_for_charger(id).is_none());
    assert_eq!((game.sessions_completed, game.sessions_failed), (1, 0));
    // The receipt closes before service. A jam keeps the lead seated,
    // so one distinct idle fee is due when the driver actually unplugs.
    let idle = c.idle.expect("missing idle interval after a paid visit");
    let end = idle
        .end
        .expect("the driver left with an open idle interval");
    assert_eq!(idle.receipt, c.receipt.as_ref().unwrap().serial);
    assert_eq!(idle.per_minute, site.service_strategy.idle_fee_min);
    let rate_cents = (f64::from(idle.per_minute) * 100.).round();
    let fee_cents = ((end - idle.start) * rate_cents / 60.).round() as i64;
    assert!(fee_cents > 0);
    let energy_cents = (KWH * PRICE * 100.).round() as i64;
    let total = (energy_cents + fee_cents) as f32 / 100.;
    for actual in [
        c.total_revenue,
        site.total_revenue,
        game.daily_history.current_day.charging_revenue,
    ] {
        assert!(
            (actual - total).abs() < 0.001,
            "expected {energy_cents} cents energy and {fee_cents} cents idle, got {actual}"
        );
    }
    let (energy, fees) = super::charging_postings(&game);
    assert_eq!(energy, [rust_decimal::Decimal::new(energy_cents, 2)]);
    assert_eq!(fees, [rust_decimal::Decimal::new(fee_cents, 2)]);
    assert_eq!(
        game.ledger.account_balance(Account::RepairParts),
        rust_decimal::Decimal::ZERO
    );
    assert!(game.ledger.is_balanced());
    game.ledger.verify_cash(game.cash).unwrap();
    println!(
        "Verified {}. A worn lead re-seated before power, two pulls, held car and attached cable, on-site help, one energy receipt ({energy_cents} cents), one idle fee ({fee_cents} cents) and no parts charge. {} frames.",
        t.route, t.frames
    );
    t.verified = true;
}
