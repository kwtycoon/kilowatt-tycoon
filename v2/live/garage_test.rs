//! A real First Street job, via the public service UI. No tutorial, sound,
//! network, or company save. The deterministic incident choice is native only.
use super::{PLAN, Run, drive};
use crate::live::{
    garage::{self, ButtonAction, Garage},
    record::Recording,
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::{
    components::{Charger, FaultType, LeadWear, PatienceLevel, SeveredCable, VehicleType},
    helpers::GamePointer,
    resources::*,
    states::AppState,
    systems::{
        AmbientTrafficTimer,
        garage::{Action, BayStatus, Incident, Location, Status, Test},
    },
};
use std::{path::PathBuf, time::Duration};

#[derive(Copy, Clone)]
struct Stroke {
    point: Vec2,
    offset: Vec2,
    at: u32,
    frames: u32,
    reverse: bool,
    step: u32,
}

#[derive(Resource, Default)]
struct Trial {
    unit: Option<Entity>,
    ticks: usize,
    wait: usize,
    last: u32,
    spare: LeadWear,
    stage: u8,
    live: bool,
    fatal: bool,
    tech: bool,
    ac: bool,
    touch: bool,
    rework: bool,
    failed: bool,
    paused: Option<(u32, f32)>,
    pause_done: bool,
    pressed: Option<Stroke>,
    fit: bool,
    clear: bool,
    rack: bool,
    initial_rep: i32,
    initial_failed: i32,
    reversed: bool,
    twin_step: u8,
    hand_frame: u32,
    first_power: usize,
    picked: u32,
    snaps: usize,
    files: usize,
    captured: Vec<String>,
    elapsed: f32,
    ledger: usize,
}

pub(super) fn install(app: &mut App) {
    let args: Vec<_> = std::env::args().collect();
    let flag = |v: &str| args.iter().any(|a| a == v);
    // Size the portrait surface before the first frame. Resizing a live
    // surface in Update leaves one frame with mismatched depth textures.
    if !flag("--verify-garage-touch") && std::env::var_os("KW_TOUR_FRAMES").is_none() {
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set_physical_resolution(2240, 1260);
        });
    }
    if flag("--verify-garage-touch") {
        app.add_systems(Startup, |mut window: Single<&mut Window>| {
            window.resolution.set(390., 844.);
        });
    }
    app.insert_resource(Trial {
        live: flag("--verify-garage-live") || flag("--verify-garage-fatal"),
        fatal: flag("--verify-garage-fatal"),
        tech: flag("--verify-garage-tech"),
        ac: flag("--verify-garage-ac"),
        touch: flag("--verify-garage-touch"),
        rework: flag("--verify-garage-rework"),
        fit: flag("--verify-garage-fit"),
        clear: flag("--verify-garage-clear"),
        rack: flag("--verify-garage-rack"),
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        if std::env::var_os("KW_TOUR_FRAMES").is_some() {
            1. / 30.
        } else {
            1. / 12.
        },
    )))
    .add_systems(
        Update,
        press
            .after(drive)
            .before(garage::control)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(Last, observe);
}

#[allow(clippy::too_many_arguments)]
fn press(
    mut t: ResMut<Trial>,
    mut garage: ResMut<Garage>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    mut ui: Query<(&ButtonAction, &mut Interaction)>,
    tags: Query<(&ButtonAction, &InheritedVisibility, &ComputedNode), With<garage::Callout>>,
    window: Single<&Window>,
    clock: Res<GameClock>,
) {
    if t.unit.is_none() {
        return;
    }
    if t.stage == 1 {
        if t.touch {
            assert!(window.width() < window.height());
        }
        keys.press(if t.live { KeyCode::KeyH } else { KeyCode::KeyJ });
        t.stage = 2;
        return;
    }
    for k in [
        KeyCode::KeyJ,
        KeyCode::KeyH,
        KeyCode::KeyC,
        KeyCode::KeyU,
        KeyCode::Enter,
        KeyCode::KeyP,
    ] {
        keys.release(k);
    }
    let Some(s) = garage.active.as_mut() else {
        return;
    };
    s.test_roll = Some(if t.fatal { 0.0 } else { 0.8 });
    let w = s.work();
    if t.clear {
        t.wait += 1;
        match s.occupancy {
            BayStatus::Occupied(visitor, _) => {
                assert!(s.primary().is_none() && s.briefing);
                // Enter must never dismiss a paying customer.
                if t.wait == 3 {
                    keys.press(KeyCode::Enter);
                } else if t.wait == 24 {
                    let (_, mut button) = ui
                        .iter_mut()
                        .find(|(b, _)| **b == ButtonAction::SendAway(visitor))
                        .unwrap();
                    *button = Interaction::Pressed;
                }
            }
            BayStatus::Clearing => assert!(s.primary().is_none() && s.briefing),
            BayStatus::Free => {
                assert_eq!(w.interrupted, 1);
                if s.briefing || s.primary() == Some(ButtonAction::Do(Action::Suspend)) {
                    keys.press(KeyCode::Enter);
                }
            }
        }
        return;
    }
    let movie = std::env::var_os("KW_TOUR_FRAMES").is_some();
    if t.ticks.is_multiple_of(480) {
        eprintln!(
            "At {:.1} seconds · {:?} · {:?} · {}",
            w.elapsed,
            s.primary(),
            s.working_part(),
            w.facts
        );
    }
    if let Some(mut pull) = t.pressed.take() {
        assert_eq!(w.ticket_step, pull.step, "a drag committed before release");
        pull.at += 1;
        let end = pull.at >= pull.frames;
        let mut u = pull.at as f32 / pull.frames as f32;
        if pull.reverse {
            if pull.at == pull.frames / 2 + 1 {
                assert!(s.scrubbing() && w.parts == 0.);
            }
            u = 1. - (2. * u - 1.).abs();
        }
        let pos = pull.point + pull.offset * u;
        *pointer = GamePointer {
            screen_position: Some(pos),
            pressed: !end,
            just_released: end,
            is_touch: t.touch,
            ..default()
        };
        t.pressed = (!end).then_some(pull);
        return;
    }
    if let Some((a, value, ready)) = s.working_part() {
        if t.ac {
            s.tool_input(&mut keys);
            return;
        }
        *pointer = GamePointer {
            is_touch: t.touch,
            ..default()
        };
        if !ready {
            return;
        }
        t.hand_frame += 1;
        let frame = t.hand_frame;
        let point = window.size()
            * vec2(
                if t.touch { 0.5 } else { 0.39 },
                if t.touch { 0.25 } else { 0.5 },
            );
        if a == Action::Retainer {
            let slip = t.fit && w.adjustments == 1;
            let turning = slip || value < 0.68;
            *pointer = GamePointer {
                screen_position: Some(point),
                just_pressed: frame == 1,
                pressed: turning,
                just_released: !turning,
                is_touch: t.touch,
            };
        } else {
            let target = if t.fit && a == Action::Fit && w.adjustments == 0 {
                0.35
            } else {
                0.
            };
            let n = if movie { 26 } else { 10 };
            let start = if value > 0. { 0.65 } else { -0.65 };
            let u = (frame - 1) as f32 / n as f32;
            let p = point
                + Vec2::X
                    * ((target - start)
                        * (window.width() * 0.29).clamp(88., 208.)
                        * u.clamp(0., 1.));
            if frame <= n + 2 {
                *pointer = GamePointer {
                    screen_position: Some(p),
                    just_pressed: frame == 1,
                    pressed: frame <= n + 1,
                    just_released: frame == n + 2,
                    is_touch: t.touch,
                };
            }
            if frame == n * 2 {
                assert!(
                    (value - target).abs() < 0.09,
                    "alignment {value}, expected {target}"
                );
                let (_, mut i) = ui
                    .iter_mut()
                    .find(|(a, _)| **a == ButtonAction::Apply)
                    .unwrap();
                *i = Interaction::Pressed;
            }
        }
        return;
    }
    t.hand_frame = 0;
    if t.rework && !t.pause_done && w.door && w.shield_out && w.remaining <= 0. {
        if let Some((steps, at)) = t.paused {
            assert!(clock.is_paused());
            assert_eq!(w.elapsed, at);
            t.paused = Some((steps + 1, at));
            if steps >= 8 {
                keys.press(KeyCode::KeyP);
                t.pause_done = true;
            }
        } else {
            keys.press(KeyCode::KeyP);
            t.paused = Some((0, w.elapsed));
        }
        return;
    }
    if matches!(w.test, Test::Failed(_)) {
        t.failed = true;
    }
    if t.last != w.ticket_step || w.remaining > 0. || s.travelling() {
        t.last = w.ticket_step;
        t.wait = 0;
        return;
    }
    t.wait += 1;
    let step = if std::env::var_os("KW_TOUR_FRAMES").is_some() {
        30
    } else {
        10
    };
    let dwell = if s.briefing || w.complete() || w.status == Status::Warning {
        2 * step
    } else if w.door || w.directory {
        step
    } else {
        step / 2
    };
    if t.wait < dwell {
        return;
    }
    let mut action = s.primary().unwrap();
    if s.briefing {
        if w.finish == 0 {
            action = ButtonAction::Do(Action::Finish(1));
        } else if !w.stock[0] {
            action = ButtonAction::Do(Action::Upgrade);
        } else {
            action = ButtonAction::Dispatch(t.tech);
        }
    } else if t.rack
        && w.power.drawer == Some(1)
        && w.power.rack.modules[1].online()
        && !w.power.purchased[1]
    {
        assert!(w.power.rack.modules[1].worn());
        action = ButtonAction::Do(Action::ReplaceModule(1));
    } else if t.live && w.status == Status::Warning {
        action = ButtonAction::Do(Action::ContinueLive);
    } else if t.live && action == ButtonAction::Do(Action::Go(Location::Panel)) {
        action = ButtonAction::Do(Action::Door);
    } else if t.fit && !t.failed && w.slots[0].proud {
        let slot = w.slots[0];
        // Ignore the visible amber witness and commission the bad fit.
        action = ButtonAction::Do(if w.location == Location::Panel {
            if !w.directory {
                Action::Directory
            } else if w.tag {
                Action::Tag
            } else if w.lock {
                Action::Lock
            } else if w.off {
                Action::Switch
            } else {
                Action::Go(Location::Bay)
            }
        } else if !w.door {
            if w.off {
                Action::Go(Location::Panel)
            } else {
                Action::Startup
            }
        } else if !w.shield_out {
            Action::Door
        } else if slot.free {
            Action::Guide
        } else if slot.loose {
            Action::Retainer
        } else {
            Action::Shield
        });
    } else if t.rework && !t.failed && w.slots[0].purchased && w.door && w.slots[0].free {
        action = ButtonAction::Do(if !w.shield_out {
            Action::Door
        } else if w.slots[0].loose {
            Action::Retainer
        } else {
            Action::Shield
        });
    } else if t.fit
        && t.failed
        && w.shield_out
        && !w.slots[0].proud
        && t.twin_step < 4
        && (t.twin_step > 0 || action == ButtonAction::Do(Action::Shield))
    {
        // Loosen the spare, then switch back to the repaired head. The
        // player should see B marked on the cabinet before refitting the cover.
        action = ButtonAction::Do(match t.twin_step {
            0 => Action::Select(1),
            1 => Action::Retainer,
            2 => Action::Select(0),
            _ => {
                assert_eq!(s.primary(), Some(ButtonAction::Do(Action::Select(1))));
                assert!(w.slots[1].loose && !w.slots[0].loose);
                Action::Select(1)
            }
        });
        t.twin_step += 1;
    } else if w.complete() {
        if t.fatal {
            return;
        }
        if t.rework {
            assert!(t.failed && t.pause_done && w.parts == 435.);
        }
        if t.fit {
            assert!(t.failed && t.reversed && w.adjustments == 2 && w.parts == 435.);
            assert_eq!(t.twin_step, 4);
        }
        if !t.ac {
            assert!(t.picked >= 4, "expected taps on physical parts");
        }
        assert_eq!(w.status, Status::HandedBack);
        assert_eq!(w.test, Test::Loaded);
        assert_eq!(w.exposures > 0, t.live);
        assert_eq!(w.tech, t.tech);
        assert!(w.parts >= 85.);
        if t.rack {
            assert_eq!(w.parts, 435. + w.power.spec.module_price());
            let load = w.pulse.expect("service on an open site uses dispatch");
            assert!(load.input_kwh > load.delivered_kwh && load.delivered_kwh > 0.);
            assert!(load.peak_kw > 0.99 * load.target_kw);
            assert!(load.slot_kw[1] > 0.);
        }
        assert!(!w.barriers && !w.off && !w.door && !w.shield_out);
        t.elapsed = w.elapsed;
        t.stage = 3;
    }
    eprintln!("Garage {:6.2}s  {:?}  {}", w.elapsed, action, w.facts);
    if action == ButtonAction::Do(Action::Seat)
        || (t.twin_step == 4 && action == ButtonAction::Do(Action::Select(1)))
    {
        assert!(
            tags.iter()
                .any(|(a, visible, node)| *a == action && visible.get() && !node.is_empty()),
            "missing part label for {action:?}"
        );
    }
    t.wait = 0;
    if t.ac {
        keys.press(match action {
            ButtonAction::Do(Action::Finish(_)) => KeyCode::KeyC,
            ButtonAction::Do(Action::Upgrade) => KeyCode::KeyU,
            _ => {
                assert_eq!(Some(action), s.primary());
                KeyCode::Enter
            }
        });
        return;
    }
    if let Some(pos) = s.marker(action) {
        let offset = match action {
            ButtonAction::Do(Action::Remove) if w.verified => {
                vec2(0., if t.touch { 44. } else { 100. })
            }
            ButtonAction::Do(Action::Shield | Action::Door | Action::Directory) if !t.live => {
                vec2(0., -45.)
            }
            ButtonAction::Do(Action::Fit) => vec2(-65., 0.),
            _ => Vec2::ZERO,
        };
        t.picked += 1;
        *pointer = GamePointer {
            screen_position: Some(pos),
            just_pressed: true,
            pressed: true,
            is_touch: t.touch,
            ..default()
        };
        let reverse = t.fit && action == ButtonAction::Do(Action::Remove) && !t.reversed;
        t.reversed |= reverse;
        let frames = if offset == Vec2::ZERO {
            1
        } else if reverse {
            14
        } else if movie {
            12
        } else {
            5
        };
        t.pressed = Some(Stroke {
            point: pos,
            offset,
            at: 0,
            frames,
            reverse,
            step: w.ticket_step,
        });
    } else {
        let Some((_, mut i)) = ui.iter_mut().find(|(b, _)| **b == action) else {
            panic!("missing button {action:?}");
        };
        *i = Interaction::Pressed;
    }
}

fn snap(t: &mut Trial, commands: &mut Commands, video: Option<Entity>, name: &str) {
    if t.captured.iter().any(|v| v == name) {
        return;
    }
    t.captured.push(name.to_string());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/garage");
    std::fs::create_dir_all(&dir).unwrap();
    let id = video.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
    let prefix = if t.rack {
        "rack-"
    } else if t.clear {
        "clear-"
    } else if t.fit {
        "fit-"
    } else if t.ac {
        "ac-"
    } else if t.tech {
        "tech-"
    } else if t.touch {
        "touch-"
    } else if t.rework {
        "rework-"
    } else if t.fatal {
        "fatal-"
    } else if t.live {
        "live-"
    } else {
        ""
    };
    commands
        .entity(id)
        .observe(save_to_disk(dir.join(format!("{prefix}{name}.png"))))
        .observe(|_: On<ScreenshotCaptured>, mut t: ResMut<Trial>| t.files += 1);
    t.snaps += 1;
}

#[allow(clippy::too_many_arguments)]
fn observe(
    mut commands: Commands,
    run: Res<Run>,
    mut t: ResMut<Trial>,
    garage: Res<Garage>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut sites: ResMut<MultiSiteManager>,
    mut build: ResMut<BuildState>,
    mut clock: ResMut<GameClock>,
    mut game: ResMut<GameState>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut units: Query<(Entity, &mut Charger)>,
    mut ambient: ResMut<AmbientTrafficTimer>,
    mut exit: MessageWriter<AppExit>,
    (mut record, mut strategy): (ResMut<Recording>, ResMut<TimeUpdateStrategy>),
    (drivers, mut mode): (
        Query<(Entity, &kilowatt_tycoon::components::Driver)>,
        ResMut<crate::live::ViewMode>,
    ),
) {
    t.ticks += 1;
    assert!(t.ticks < 5600, "garage stalled at stage {}", t.stage);
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    if *state.get() != AppState::Playing || run.frame < PLAN.len() + 24 {
        return;
    }
    let site = sites.active_site_mut().unwrap();
    if t.stage == 0 {
        let grid = if t.ac { (4, 5) } else { (10, 9) };
        let (id, mut c) = units
            .iter_mut()
            .find(|(_, c)| c.grid_position == Some(grid))
            .unwrap();
        if !t.ac && !t.clear {
            c.mate_connector(1, 10.);
            c.connectors.heads[1].latch = 0.43;
            kilowatt_tycoon::systems::release_connector(&mut c, 0.);
            t.spare = c.connectors.heads[1];
        }
        if !t.clear {
            c.current_fault = Some(FaultType::CableDamage);
            c.fault_occurred_at = Some(8. * 3600.);
            c.connectors.damaged_head = Some(0);
            c.fault_is_detected = true;
            c.fault_discovered = true;
            commands.entity(id).insert(SeveredCable);
        }
        if t.rack {
            c.rack.modules[1].tripped = true;
            c.rack.modules[1].wear = 0.83;
        }
        c.connector_jam_chance = 0.;
        let target = c.id.clone();
        t.unit = Some(id);
        t.stage = if t.clear { 5 } else { 1 };
        t.ledger = game.sessions_completed as usize;
        selected.0 = Some(id);
        ambient.timer.pause();
        site.demand_state.enabled = false;
        site.service_strategy.pricing.mode = PricingMode::Flat;
        site.service_strategy.pricing.flat.price_kwh = 0.48;
        site.driver_schedule = DriverSchedule {
            drivers: vec![DriverData {
                id: "First customer".into(),
                vehicle: VehicleType::Compact,
                vehicle_name: "Repaired lead".into(),
                arrival_time: 8. * 3600.
                    + if t.clear {
                        1.
                    } else if t.rework || t.fit {
                        280.
                    } else {
                        180.
                    },
                evcc_id: None,
                target_charger: Some(target),
                charge_needed_kwh: if t.clear { 30. } else { 3. },
                patience: PatienceLevel::High,
                notes: String::new(),
            }],
            ..default()
        };
        game.first_technician_fault_injected = true;
        clock.game_time = 8. * 3600.;
        clock.total_game_time = clock.game_time;
        clock.set_speed(GameSpeed::Normal);
        build.start_day();
        return;
    }
    if t.stage == 5 {
        if drivers
            .iter()
            .any(|(_, d)| d.assigned_charger == t.unit && d.charge_received_kwh > 0.25)
        {
            t.initial_rep = game.reputation;
            t.initial_failed = game.sessions_failed;
            selected.0 = t.unit;
            t.stage = 1;
        }
        return;
    }
    if let Some(s) = garage.active.as_ref() {
        assert_eq!(s.unit(), t.unit.unwrap());
        if t.clear {
            let (_, c) = units.get(s.unit()).unwrap();
            assert!(c.connectors.service);
            if t.wait == 17 {
                assert!(c.is_charging);
                assert_eq!(game.reputation, t.initial_rep);
                snap(&mut t, &mut commands, None, "occupied");
            }
            if s.occupancy == BayStatus::Clearing {
                assert!(!c.is_charging);
                snap(&mut t, &mut commands, None, "departure");
            }
            if s.work().suspended && drivers.is_empty() && t.snaps == t.files {
                assert_eq!(t.files, 2);
                assert_eq!(s.work().interrupted, 1);
                assert_eq!(game.reputation, t.initial_rep + BayStatus::REPUTATION);
                assert_eq!(game.sessions_failed, t.initial_failed + 1);
                assert_eq!(game.sessions_completed as usize, t.ledger);
                assert!(!c.is_charging && c.connectors.engaged.is_none());
                assert!(c.total_revenue > 0.);
                assert!((c.total_revenue - 0.48 * c.total_energy_delivered_kwh).abs() < 0.0001);
                game.ledger.verify_cash(game.cash).unwrap();
                println!(
                    "Verified occupied Garage, one metered dismissal, unplug, drive out and unobstructed repair."
                );
                exit.write(AppExit::Success);
            }
            return;
        }
        assert!(clock.in_service());
        let w = s.work();
        let frame = record.frame_entity(&mut commands);
        let still = if w.status == Status::Incident(Incident::Fatal) {
            if t.wait > 15 { Some("incident") } else { None }
        } else if w.status == Status::Warning {
            Some("warning")
        } else if let Some((a, value, ready)) = s.working_part() {
            match a {
                _ if !ready => None,
                Action::Retainer if value > 0.58 => Some("tension"),
                Action::Retainer => None,
                Action::Seat => Some("reseat"),
                _ if value.abs() < 0.12 => Some("aligned"),
                _ => Some("align"),
            }
        } else if s.scrubbing() {
            Some("pull")
        } else if w.last == Some(Action::Slip) && w.remaining <= 0. {
            Some("slip")
        } else if w.last == Some(Action::FitProud) && w.remaining <= 0. {
            Some("proud")
        } else if clock.is_paused() && !w.complete() {
            Some("paused")
        } else if matches!(w.test, Test::Failed(_)) && w.remaining <= 0. {
            Some("failed")
        } else if s.briefing && t.wait >= 7 {
            Some(if w.stock[0] { "kit" } else { "brief" })
        } else if s.travelling() && w.elapsed > 2. {
            Some("route")
        } else if w.remaining > 0.
            && matches!(w.last, Some(Action::ReplaceModule(_)))
            && (0.265..=0.32).contains(&w.progress())
        {
            Some("lift")
        } else if w.remaining > 0. && (0.35..=0.62).contains(&w.progress()) {
            match w.last {
                Some(Action::Fit) => Some("install"),
                Some(Action::Door) if w.door => Some("latch"),
                Some(Action::Tag) => Some("tag"),
                Some(Action::Remove) => Some("transfer"),
                Some(Action::LoadTest) => Some("test"),
                Some(Action::ReplaceModule(_)) => Some("swap"),
                Some(Action::Guide) => Some("guide"),
                Some(Action::Shield) => Some("cover"),
                _ => None,
            }
        } else if t.wait >= 4 && w.remaining == 0. && !s.travelling() && !s.briefing {
            if let Some(i) = w.power.drawer {
                Some(if w.power.purchased[i] {
                    "replaced"
                } else if w.power.rack.modules[i].tripped {
                    "tripped"
                } else {
                    "reset"
                })
            } else if w.complete() {
                Some("receipt")
            } else if w.test == Test::Loaded {
                Some("passed")
            } else if w.location == Location::Panel && w.verified {
                Some("lockout")
            } else if w.location == Location::Panel && w.directory {
                Some("directory")
            } else if w.door && w.shield_out {
                if w.slots[0].assembly == kilowatt_tycoon::systems::garage::Assembly::Empty {
                    Some("empty")
                } else {
                    Some("cassette")
                }
            } else if w.door {
                Some("interior")
            } else if w.barriers && !w.off {
                Some("barricades")
            } else {
                None
            }
        } else {
            None
        };
        if let Some(name) = still {
            snap(&mut t, &mut commands, frame, name);
        }
        if w.status == Status::Incident(Incident::Fatal)
            && t.wait > 28
            && t.snaps == t.files
            && record.complete()
        {
            assert!(t.fatal && w.exposures == 1 && !w.tested());
            println!("Verified fatal exposure, frozen shift and incident report.");
            exit.write(AppExit::Success);
        }
        return;
    }
    if t.stage == 3 {
        let (_, c) = units.get(t.unit.unwrap()).unwrap();
        assert_eq!(clock.speed, GameSpeed::Normal);
        assert_eq!(c.current_fault, None);
        assert_eq!(c.connectors.revision, [1, 0]);
        assert_eq!(c.connectors.heads[1], t.spare);
        assert!(c.connectors.reinforced_guide[0] && !c.is_disabled && !c.connectors.service);
        assert_eq!(c.connectors.finish, 1);
        if t.rack {
            assert_eq!(c.rack.modules[1].revision, 1);
            assert!(!c.rack.degraded(c.rack_spec().count));
        }
        game.ledger.verify_cash(game.cash).unwrap();
        *strategy = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1. / 30.));
        t.stage = 4;
    } else if t.stage == 4 {
        let (_, c) = units.get(t.unit.unwrap()).unwrap();
        if let Some((id, _)) = drivers.iter().find(|(_, d)| d.assigned_charger == t.unit) {
            mode.follow.target = Some(id);
            mode.follow.enabled = true;
            selected.0 = None;
        }
        let frame = if c.session_count == 0 {
            record.frame_entity(&mut commands)
        } else {
            None
        };
        if c.current_power_kw > 0. {
            t.first_power += 1;
            if t.first_power >= 24 {
                snap(&mut t, &mut commands, frame, "customer");
            }
        }
        if c.session_count > 0
            && game.sessions_completed as usize > t.ledger
            && t.snaps == t.files
            && record.complete()
        {
            assert!(c.total_revenue > 0.);
            println!(
                "Verified {:.1} s garage repair, actual metered customer on the same charger, {} captures, {} frames.",
                t.elapsed,
                t.files,
                record.frames()
            );
            exit.write(AppExit::Success);
        }
    }
}
