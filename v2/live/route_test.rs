//! cargo v2 --verify-3d --verify-traffic
//! Exercise the scheduled driver path at First Street, from entry to exit.
//! The fixture supplies demand only. ChargeOps creates the drivers, selects
//! their bays, moves them, charges them and removes them at the exit.
use super::super::{
    Orbit, Scene, ViewMode,
    handling::{Handling, VisitStep},
    traffic::{Ports, Poses},
    vehicle::Library,
};
use super::{PLAN, PRICE, Run, record::Recording};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use bevy_northstar::prelude::AgentPos;
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{
        Charger, Driver, DriverState, MovementPhase, PatienceLevel, VehicleMovement, VehicleType,
    },
    resources::{
        BuildState, DriverData, DriverSchedule, GameClock, GameSpeed, GameState, MultiSiteManager,
        PricingMode, SelectedChargerEntity, SiteGrid, TILE_SIZE,
    },
    states::AppState,
    systems::ambient_traffic::AmbientTrafficTimer,
};
use std::time::Duration;

const CUSTOMERS: [&str; 2] = ["Route-01", "Route-02"];
const START: f32 = 11. * 3600.;
const REQUEST: f32 = 35.;

#[derive(Default, Debug)]
struct Visit {
    entity: Option<Entity>,
    last: Vec2,
    tiles: Vec<(i32, i32)>,
    inbound: f32,
    charging: bool,
    outbound: f32,
    exited: bool,
}

#[derive(Resource, Default)]
struct Test {
    visits: [Visit; 2],
    taken: [bool; 3],
    written: usize,
    started: bool,
    actions: Vec<VisitStep>,
    held: usize,
    requested: usize,
    saved: usize,
}

pub(super) fn install(app: &mut App) {
    Recording::install_from(app, "KW_ROUTE_FRAMES");
    if std::env::args().any(|arg| arg == "--photo-visit") {
        // Use the same Photo control a player can click while following a
        // customer. It hides the HUD without detaching the tracking camera.
        use crate::live::photo;
        app.add_systems(
            Update,
            (|test: Res<Test>,
              mode: Res<ViewMode>,
              mut action: Single<&mut Interaction, With<photo::PhotoButton>>| {
                if test.started && mode.follow.enabled && mode.photo.is_none() {
                    **action = Interaction::Pressed;
                }
            })
            .after(super::drive)
            .before(photo::toggle),
        );
    }
    app.init_resource::<Test>().add_systems(Last, verify);
}

fn capture(commands: &mut Commands, label: &str) {
    commands
        .spawn(Screenshot::primary_window())
        .observe(super::save_still("", format!("route-{label}.png")))
        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Test>| test.written += 1);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn verify(
    mut commands: Commands,
    mut run: ResMut<Run>,
    (mut test, mut recording): (ResMut<Test>, ResMut<Recording>),
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    vehicles: Res<Library>,
    assets: Res<AssetServer>,
    mut exit: MessageWriter<AppExit>,
    mut step: ResMut<TimeUpdateStrategy>,
    mut orbit: Single<&mut Orbit>,
    scene: Res<Scene>,
    (ports, poses, mut mode, work): (Res<Ports>, Res<Poses>, ResMut<ViewMode>, Res<Handling>),
    mut sites: ResMut<MultiSiteManager>,
    (mut clock, mut build, mut selected, mut ambient, game): (
        ResMut<GameClock>,
        ResMut<BuildState>,
        ResMut<SelectedChargerEntity>,
        ResMut<AmbientTrafficTimer>,
        Res<GameState>,
    ),
    drivers: Query<(
        Entity,
        &Driver,
        &VehicleMovement,
        &GlobalTransform,
        &AgentPos,
    )>,
    mut chargers: Query<&mut Charger>,
) {
    if run.capture {
        return;
    }
    run.elapsed += 1;
    assert!(
        run.elapsed < 3000 && run.frame < 1900,
        "traffic playtest stalled at frame {}: {:?}",
        run.frame,
        test.visits
    );
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    if *state.get() != AppState::Playing || run.frame < PLAN.len() + 24 || !vehicles.ready(&assets)
    {
        return;
    }
    let site = sites.active_site_mut().expect("rented First Street");
    if !test.started {
        assert_eq!(chargers.iter().count(), 8);
        test.started = true;
        selected.0 = None;
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = PRICE;
        // Compare the same reverse turn on successive photo captures.
        // The ordinary traffic test still exercises free charger ranking.
        let shot = std::env::args().any(|s| s == "--photo-visit");
        site.driver_schedule = DriverSchedule {
            drivers: CUSTOMERS
                .into_iter()
                .enumerate()
                .map(|(i, id)| DriverData {
                    max_charge_kw: None,
                    arrival_soc: None,
                    inlet: None,
                    id: id.to_string(),
                    evcc_id: Some(format!("AB00000000{i:02}")),
                    vehicle: if i == 0 {
                        VehicleType::Compact
                    } else {
                        VehicleType::Sedan
                    },
                    vehicle_name: "Route test".into(),
                    arrival_time: START + i as f32 * 920.,
                    target_charger: shot.then(|| {
                        let pad = [(10, 5), (6, 9)][i];
                        chargers
                            .iter()
                            .find(|c| c.grid_position == Some(pad))
                            .expect("photo route cabinet")
                            .id
                            .clone()
                    }),
                    patience: PatienceLevel::High,
                    charge_needed_kwh: REQUEST,
                    notes: String::new(),
                })
                .collect(),
            ..default()
        };
        for mut charger in &mut chargers {
            charger.connector_jam_chance = 0.;
        }
        *step = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1. / 30.));
        clock.game_time = START;
        clock.total_game_time = START;
        clock.set_speed(GameSpeed::Normal);
        orbit.focus = scene.map(SiteGrid::grid_to_world(3, 10) + site.world_offset());
        orbit.distance = 26.;
        orbit.pitch = 0.56;
        orbit.yaw = -0.48;
        mode.follow.enabled = true;
        build.start_day();
        return;
    }

    assert!(!clock.day_ending && scene.active);
    let world = |tile: (i32, i32)| SiteGrid::grid_to_world(tile.0, tile.1) + site.world_offset();
    // Do not request two readbacks from the same render target in one
    // frame. Movie mode collects every frame instead of the three stills.
    if test.visits[0].entity.is_some() && mode.follow.target == test.visits[0].entity {
        recording.frame(&mut commands);
    }
    let mut visible = [false; 2];
    for (entity, d, m, g, agent) in &drivers {
        let Some(i) = CUSTOMERS.iter().position(|id| *id == d.id) else {
            continue;
        };
        visible[i] = true;
        let p = g.translation().truncate();
        let visit = &mut test.visits[i];
        if visit.entity.is_none() {
            assert!(
                p.distance(world(site.grid.entry_pos)) < TILE_SIZE,
                "spawn at entry"
            );
            visit.entity = Some(entity);
            visit.last = p;
        }
        assert_eq!(visit.entity, Some(entity));
        let tile = (agent.0.x as i32, agent.0.y as i32);
        if visit.tiles.last() != Some(&tile) {
            visit.tiles.push(tile);
        }
        let distance = p.distance(visit.last);
        assert!(distance < TILE_SIZE, "vehicle teleported {distance} pixels");
        visit.last = p;
        match m.phase {
            MovementPhase::Arriving => visit.inbound += distance,
            MovementPhase::Parked
                if d.state == DriverState::Charging && d.charge_received_kwh > 0. =>
            {
                assert!(visit.inbound > TILE_SIZE * 3.);
                assert!(p.distance(world(d.assigned_bay.unwrap())) < 1.);
                let charger = chargers
                    .get(d.assigned_charger.unwrap())
                    .expect("assigned charger");
                assert!(charger.is_charging && charger.current_power_kw > 0.);
                assert!(ports.0.contains_key(&entity));
                if !visit.charging {
                    let (x, y) = d.assigned_bay.expect("assigned bay");
                    let pad = site
                        .grid
                        .get_tile(x, y)
                        .unwrap()
                        .linked_charger_pad
                        .unwrap();
                    assert_eq!(charger.grid_position, Some(pad));
                    let pose = poses.body[&entity];
                    let center = scene.map(world((x, y)));
                    let axis = (center - scene.map(world(pad))).normalize();
                    super::parking_test::check_stop(entity, d, pose, center, scene.map(world(pad)));
                    assert!(
                        pose.forward().dot(axis).abs() > 0.99,
                        "park within the stripes: {pose:?}"
                    );
                    println!(
                        "{} bay=({x},{y}) pad={pad:?} parked yaw={:.1}° inbound={:?}",
                        d.id,
                        g.rotation().to_euler(EulerRot::ZYX).0.to_degrees(),
                        visit.tiles
                    );
                    visit.tiles.clear();
                    visit.tiles.push((x, y));
                }
                visit.charging = true;
            }
            MovementPhase::DepartingHappy | MovementPhase::Exited => {
                assert!(visit.charging && d.charge_received_kwh >= REQUEST);
                visit.outbound += distance;
            }
            MovementPhase::DepartingAngry => panic!("{} left unserved", d.id),
            _ => {}
        }
        if let Some(frame) = work.get(entity) {
            assert_eq!(m.phase, MovementPhase::Parked, "moved with driver outside");
            if d.state == DriverState::Charging {
                assert!(frame.stationed() && frame.lid == 1.);
                let normal = frame.plug.rotation * Vec3::Z;
                assert!(
                    ports.0[&entity].distance(frame.plug.translation + normal * 0.019) < 0.0001
                );
            }
        }
        if i == 0 {
            let snapshots = [
                visit.inbound >= TILE_SIZE * 4.,
                visit.charging && d.charge_received_kwh > REQUEST * 0.35,
                visit.outbound >= TILE_SIZE * 3.,
            ];
            if snapshots[0] && !snapshots[2] {
                assert_eq!(
                    mode.follow.target,
                    Some(entity),
                    "follow the first customer"
                );
            }
            let mut captured = false;
            for (j, label) in ["arrival", "charging", "departure"].into_iter().enumerate() {
                if snapshots[j] && !test.taken[j] {
                    assert!(ports.0.contains_key(&entity));
                    if !recording.active() {
                        capture(&mut commands, label);
                        captured = true;
                    } else {
                        test.written += 1;
                    }
                    test.taken[j] = true;
                }
            }
            if let Some(frame) = work.get(entity) {
                if test.actions.last().copied() != Some(frame.step) {
                    println!(
                        "Frame {} {:?} at {:?} cable {:?}",
                        run.frame, frame.step, frame.root.translation, frame.plug.translation
                    );
                    test.actions.push(frame.step);
                    test.held = 0;
                }
                test.held += 1;
                use VisitStep::*;
                let shoot = match frame.step {
                    Exit | Board => matches!(test.held, 16 | 29 | 43 | 56),
                    Approach | BackToDoor => matches!(test.held, 16 | 45),
                    OpenCover | CloseCover => matches!(test.held, 12 | 20 | 28 | 36),
                    Carry | ReturnLead => matches!(test.held, 12 | 31 | 54 | 82 | 110),
                    StepAway | Retrieve => matches!(test.held, 4 | 21 | 42),
                    Waiting => test.held == 3,
                    _ => matches!(test.held, 2 | 8 | 14),
                };
                if shoot && !captured && !recording.active() {
                    let name =
                        format!("compact-{:?}-{:02}.png", frame.step, test.held).to_lowercase();
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(super::save_still("charging", name))
                        .observe(|_: On<ScreenshotCaptured>, mut test: ResMut<Test>| {
                            test.saved += 1
                        });
                    test.requested += 1;
                }
            }
        }
    }
    if let [Some(a), Some(b)] = test
        .visits
        .each_ref()
        .map(|v| v.entity.and_then(|id| poses.body.get(&id)))
        && test.visits.iter().all(|v| v.outbound > 0.)
    {
        let spacing = a.translation.distance(b.translation);
        assert!(spacing >= 4., "departing cars overlapped at {spacing} m");
    }
    for ((visit, seen), id) in test.visits.iter_mut().zip(visible).zip(CUSTOMERS) {
        if !seen
            && !visit.exited
            && let Some(entity) = visit.entity
        {
            assert!(visit.outbound > TILE_SIZE * 3.);
            assert!(
                visit.last.distance(world(site.grid.exit_pos)) < TILE_SIZE,
                "despawn before exit"
            );
            assert!(
                !ports.0.contains_key(&entity),
                "3D vehicle leaked after departure"
            );
            println!("{id} outbound={:?}", visit.tiles);
            visit.exited = true;
        }
    }
    if test.visits.iter().all(|v| v.exited)
        && test.written == 3
        && test.saved == test.requested
        && recording.complete()
    {
        use VisitStep::*;
        assert_eq!(
            test.actions,
            [
                Exit, Approach, Lift, Carry, OpenCover, Insert, Check, StepAway, Waiting, Retrieve,
                Extract, CloseCover, ReturnLead, Dock, BackToDoor, Board
            ]
        );
        assert!(!mode.follow.enabled && mode.follow.target.is_none());
        assert!(!recording.active() || recording.frames() > 30);
        assert_eq!(site.driver_schedule.next_driver_index, 2);
        assert_eq!(site.sessions_today, 2);
        assert_eq!(game.sessions_completed, 2);
        let (energy, fees) = super::charging_postings(&game);
        assert_eq!(energy.len(), 2);
        assert_eq!(fees.len(), 2);
        let expected = PRICE * site.energy_delivered_kwh_today + super::idle_revenue(&game);
        assert!((site.total_revenue - expected).abs() < 0.01);
        assert_eq!(site.energy_delivered_kwh_today, REQUEST * 2.);
        assert!(game.ledger.is_balanced());
        assert!(game.ledger.verify_cash(game.cash).is_ok());
        run.capture = true;
        println!(
            "Verified two routes, {:.2} kWh, ${:.2} revenue and vehicle cleanup",
            site.energy_delivered_kwh_today, site.total_revenue
        );
        exit.write(AppExit::Success);
    }
}
