//! A controlled service visit through the running 3D menus. Only this
//! disposable fixture seeds prior cycles. The fit demo cannot add wear.
use super::{PLAN, Run, drive, record::Recording};
use crate::live::workshop::{
    self, Action, Family, View, Workshop,
    studio::{Part, Stage},
};
use crate::live::{deck, workshop::maintenance::InspectLead};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};
use kilowatt_tycoon::{
    components::{Charger, LeadWear},
    resources::{GameClock, GameSpeed, GameState, SelectedChargerEntity},
    states::AppState,
    systems::release_connector,
};
use std::path::PathBuf;

#[derive(Resource, Default)]
struct Visit {
    frame: usize,
    dc: Option<Entity>,
    ac: Option<Entity>,
    leads: [LeadWear; 2],
    time: f32,
    cash: f32,
    shots: usize,
    done: usize,
    faces: usize,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Visit>()
        .add_systems(
            Update,
            input
                .after(drive)
                .before(workshop::control)
                .run_if(in_state(AppState::Playing)),
        )
        .add_systems(Last, (check, check_faces));
}

/// A valid label projection is possible even when the underlying part is
/// missing. Check both mesh hierarchies against the inspection camera.
fn check_faces(
    mut commands: Commands,
    visit: Res<Visit>,
    target: Query<&ImageNode, With<workshop::panel::Viewport>>,
    lens: Query<
        (
            &Camera,
            &GlobalTransform,
            &bevy::camera::visibility::VisibleEntities,
        ),
        With<Part>,
    >,
    groups: Query<(&Part, &GlobalTransform, &InheritedVisibility, &Children)>,
    meshes: Query<(&GlobalTransform, &InheritedVisibility), With<Mesh3d>>,
) {
    if !matches!(
        visit.frame,
        1599 | 1650 | 1755 | 2044 | 2734 | 2824 | 2934 | 2994
    ) {
        return;
    }
    let (camera, eye, visible) = lens.single().unwrap();
    let mut faces = 0;
    for (part, transform, inherited, children) in &groups {
        let name = match part {
            Part::Head => "plug",
            Part::Inlet(family) => {
                let round = matches!(visit.frame, 2734 | 2824);
                let shown = (*family == Family::J1772) == round;
                assert_eq!(inherited.get(), shown, "incorrect inlet at {}", visit.frame);
                if !shown {
                    continue;
                }
                "inlet"
            }
            _ => continue,
        };
        let point = camera
            .world_to_viewport(eye, transform.translation())
            .unwrap();
        let x = if matches!(part, Part::Head) {
            0.25
        } else {
            0.75
        };
        let width = camera.logical_viewport_size().unwrap().x;
        assert!(
            (point.x - width * x).abs() < 1.,
            "{name} misplaced at {point:?}, camera width {width}"
        );
        assert!(inherited.get(), "hidden {name} at {point:?}");
        let rendered = visible.get(std::any::TypeId::of::<Mesh3d>());
        let mut count = 0;
        for child in children {
            let Ok((world, vis)) = meshes.get(*child) else {
                continue;
            };
            if matches!(part, Part::Inlet(_)) {
                assert!(
                    world.translation().distance(transform.translation()) < 0.0001,
                    "vehicle part at {world:?}, expected {transform:?}"
                );
            }
            assert!(
                vis.get() && rendered.contains(child),
                "{name} at {point:?}, child {child:?} missing at {:?}, inherited {vis:?}",
                world.translation()
            );
            count += 1;
        }
        assert!(count >= 3, "{name} missing geometry");
        faces += 1;
    }
    assert_eq!(faces, 2);
    if matches!(visit.frame, 1599 | 2734 | 2934) {
        commands
            .spawn(Screenshot::image(target.single().unwrap().image.clone()))
            .observe(check_silhouettes);
    }
}

/// Read the unlabelled render target. Smooth backdrop gradients have
/// negligible local contrast. The contacts and rims have many edges.
fn check_silhouettes(shot: On<ScreenshotCaptured>, mut visit: ResMut<Visit>) {
    let frame = &shot.image;
    let size = frame.size();
    for (side, name) in [(1, "cable"), (3, "vehicle")] {
        let mut edges = 0;
        let center = size.x * side / 4;
        let half = size.x / 8;
        for y in (size.y / 4..size.y * 3 / 4).step_by(4) {
            let mut last = None::<f32>;
            for x in (center - half..center + half).step_by(4) {
                let value = frame.get_color_at(x, y).unwrap().to_srgba().green;
                if last.is_some_and(|prev| (value - prev).abs() > 0.06) {
                    edges += 1;
                }
                last = Some(value);
            }
        }
        assert!(edges > 80, "missing {name} in pinout, only {edges} edges");
    }
    visit.faces += 1;
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn input(
    run: Res<Run>,
    mut visit: ResMut<Visit>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut clock: ResMut<GameClock>,
    game: Res<GameState>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut timeline: Query<&mut bevy::ui::RelativeCursorPosition, With<workshop::panel::Scrubber>>,
    mut cycles: Query<
        &mut bevy::ui::RelativeCursorPosition,
        (
            With<workshop::panel::Cycles>,
            Without<workshop::panel::Scrubber>,
        ),
    >,
    (active, garage): (Query<&Workshop>, Res<crate::live::garage::Garage>),
    mut surface: Query<
        &mut bevy::ui::RelativeCursorPosition,
        (
            With<workshop::panel::Viewport>,
            Without<workshop::panel::Cycles>,
            Without<workshop::panel::Scrubber>,
        ),
    >,
    mut pointer: ResMut<kilowatt_tycoon::helpers::GamePointer>,
    mut chargers: Query<(Entity, &mut Charger)>,
    mut buttons: Query<(
        &mut Interaction,
        Option<&Action>,
        Has<workshop::Open>,
        Option<&deck::Action>,
        Option<&InspectLead>,
    )>,
) {
    if run.frame < PLAN.len() + 25 {
        return;
    }
    // A confirmed replacement now lands at the installed cabinet. Play
    // the verified path and reopen the bench to examine the new head.
    if visit.frame == 1495 {
        keys.release(KeyCode::Enter);
        if let Some(s) = garage.active.as_ref() {
            if run.elapsed.is_multiple_of(480) {
                eprintln!(
                    "Inspect to Garage at {:.1} seconds, step {}. {:?} {}",
                    s.work().elapsed,
                    s.work().ticket_step,
                    s.primary(),
                    s.work().facts
                );
            }
            if !s.tool_input(&mut keys)
                && !s.travelling()
                && s.work().remaining <= 0.
                && run.elapsed.is_multiple_of(3)
            {
                keys.press(KeyCode::Enter);
            }
            return;
        }
        if active.is_empty() {
            // Handback returns to the lot with no selection. Inspect the
            // same cabinet again after the live service clock stops.
            selected.0 = visit.dc;
            visit.time = clock.game_time;
            keys.press(KeyCode::KeyI);
            return;
        }
        keys.release(KeyCode::KeyI);
    }
    visit.frame += 1;
    let frame = visit.frame;
    if frame == 1 {
        clock.set_speed(GameSpeed::Normal);
        visit.cash = game.cash;
        visit.time = clock.game_time;
        for (id, mut c) in &mut chargers {
            match c.grid_position {
                Some((8, 5)) => {
                    assert_eq!(c.lead_count(), 2);
                    for (head, count) in [(0, 26), (1, 2)] {
                        for _ in 0..count {
                            c.mate_connector(head, 10.);
                            c.apply_contact_load(40., 138.);
                            release_connector(&mut c, 0.);
                        }
                    }
                    assert_eq!(c.current_fault, None);
                    assert!(c.connectors.heads[0].wear() > 0.55);
                    visit.leads = c.connectors.heads;
                    visit.dc = Some(id);
                }
                Some((4, 5)) => visit.ac = Some(id),
                _ => {}
            }
        }
        selected.0 = None;
    }
    let action = match frame {
        3 | 18 => {
            let trigger = if frame == 3 {
                deck::Action::Activity
            } else {
                deck::Action::Close
            };
            let (mut button, ..) = buttons
                .iter_mut()
                .find(|(_, _, _, action, _)| *action == Some(&trigger))
                .unwrap();
            *button = Interaction::Pressed;
            return;
        }
        13 => {
            let (mut button, ..) = buttons
                .iter_mut()
                .find(|(_, _, _, _, target)| {
                    target.is_some_and(|r| Some(r.unit) == visit.dc && r.head == 0)
                })
                .expect("worn lead in Operations");
            *button = Interaction::Pressed;
            return;
        }
        25 => {
            let (mut button, ..) = buttons
                .iter_mut()
                .find(|(_, _, open, ..)| *open)
                .expect("connector action in the dock");
            *button = Interaction::Pressed;
            return;
        }
        // Tap the 3D opening directly, then compare the mated halves.
        100 | 101 => {
            let mut cursor = surface.single_mut().unwrap();
            cursor.cursor_over = true;
            cursor.normalized = Some(workshop::studio::pointer_for(active.single().unwrap(), 6));
            pointer.just_pressed = frame == 100;
            pointer.pressed = frame == 100;
            return;
        }
        190 => Action::View(View::Inlet),
        264 => Action::Reset,
        350 => Action::View(View::Fit),
        // Pause first on earth alone and then with the pilot still open.
        // On withdrawal let the same stages play out at normal speed.
        427 | 455 | 465 | 485 => Action::Playback,
        670 => Action::View(View::Section),
        // Freeze the mated cutaway and switch heads without moving either
        // terminal. The same stroke loads a fresh spring more than a worn one.
        815 => Action::Playback,
        875 => Action::Head(1),
        946 => Action::Head(0),
        961 => Action::Pin(3),
        1010..=1100 => {
            let mut cursor = timeline.single_mut().unwrap();
            cursor.cursor_over = true;
            cursor.normalized = Some(vec2(-0.5 * (frame - 1010) as f32 / 90., 0.));
            pointer.just_pressed = frame == 1010;
            pointer.pressed = frame < 1100;
            return;
        }
        1140 => Action::Pin(2),
        1210 => Action::Pin(6),
        1213 => Action::View(View::Plug),
        1285 => Action::Head(1),
        // After replacement the other head has more wear and opens first.
        1355 | 1497 => Action::Head(0),
        1390 | 1428 | 1495 => Action::Replace,
        1561 => Action::Reset,
        1564 | 2699 => Action::View(View::Pinout),
        // Tap the left DC socket on the cable and the right signal pin
        // on the inlet. These coordinates are in the rendered panel.
        1615 | 1730 | 1780 | 2015 | 2958 => {
            let mut cursor = surface.single_mut().unwrap();
            cursor.cursor_over = true;
            cursor.normalized = Some(match frame {
                1615 => vec2(-0.302, 0.146),
                1730 => vec2(0.293, -0.055),
                1780 | 2015 => vec2(-0.286, -0.120),
                _ => vec2(0.302, 0.146),
            });
            pointer.just_pressed = true;
            pointer.pressed = true;
            return;
        }
        1680 => Action::Pin(3),
        // Cut through the empty L1 well on a DC cable. Later, isolate
        // the completely exposed DC+ pin below a round J1772 handle.
        1838 | 3015 => Action::View(View::Section),
        2010 => Action::View(View::Pinout),
        2024 | 2799 | 2856 => Action::Preview,
        2059 => Action::View(View::Plug),
        2069 => Action::Pin(6),
        // Even a stale button event must not service the sample or the hardware.
        2094 | 2099 => Action::Replace,
        2104..=2224 | 2343..=2423 => {
            let mut cursor = cycles.single_mut().unwrap();
            cursor.cursor_over = true;
            cursor.normalized = Some(vec2(
                if frame < 2244 {
                    (frame - 2104) as f32 / 120. - 0.5
                } else {
                    0.5 - (frame - 2343) as f32 / 80.
                },
                0.,
            ));
            pointer.just_pressed = frame == 2104 || frame == 2343;
            pointer.pressed = frame != 2224 && frame != 2423;
            return;
        }
        2256 => Action::View(View::Section),
        2294 | 2295 => {
            let mut cursor = timeline.single_mut().unwrap();
            cursor.cursor_over = true;
            cursor.normalized = Some(vec2(-0.05, 0.));
            pointer.just_pressed = frame == 2294;
            pointer.pressed = frame == 2294;
            return;
        }
        2464 => Action::View(View::Plug),
        16 | 1410 | 2444 | 2494 | 3334 => {
            keys.press(KeyCode::Escape);
            return;
        }
        17 | 1411 | 2445 | 2495 | 3335 => {
            keys.release(KeyCode::Escape);
            return;
        }
        2506 => {
            clock.pause();
            selected.0 = visit.ac;
            return;
        }
        2514 => {
            keys.press(KeyCode::KeyI);
            return;
        }
        2515 => {
            keys.release(KeyCode::KeyI);
            return;
        }
        2604 => Action::View(View::Inlet),
        // Mate the same round AC nose to a combo inlet, then switch
        // back while paused. Neither DC pin has a mate on this cable.
        2880 => Action::Inlet(Family::Ccs1),
        3100 => Action::View(View::Fit),
        3264 => Action::Playback,
        3284 => Action::Inlet(Family::J1772),
        _ => return,
    };
    let (mut button, ..) = buttons
        .iter_mut()
        .find(|(_, a, ..)| *a == Some(&action))
        .unwrap_or_else(|| panic!("missing button {action:?} at {frame}"));
    *button = Interaction::Pressed;
}

#[allow(clippy::too_many_arguments)]
fn check(
    mut commands: Commands,
    mut visit: ResMut<Visit>,
    mut run: ResMut<Run>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    active: Query<&Workshop>,
    studio: Query<&Stage>,
    mut recording: ResMut<Recording>,
    game: Res<GameState>,
    clock: Res<GameClock>,
    selected: Res<SelectedChargerEntity>,
    chargers: Query<&Charger>,
    mut exit: MessageWriter<AppExit>,
) {
    if run.capture {
        return;
    }
    run.elapsed += 1;
    assert!(
        run.elapsed < 8600,
        "wear inspection stalled at frame {}",
        visit.frame
    );
    if *state.get() == AppState::MainMenu {
        next.set(AppState::Loading);
    }
    let t = visit.frame;
    if t == 0 || (t == 1495 && active.is_empty()) {
        return;
    }
    let dc = chargers.get(visit.dc.unwrap()).unwrap();
    if (13..16).contains(&t) || (25..2494).contains(&t) || (2514..3334).contains(&t) {
        let w = active.single().unwrap();
        assert_eq!(w.unit, selected.0.unwrap());
        assert_eq!(studio.iter().count(), 1);
        assert!(clock.is_paused());
        assert_eq!(clock.game_time, visit.time);
        match t {
            14 => assert_eq!((Some(w.unit), w.head), (visit.dc, 0)),
            30 => assert_eq!((w.view, w.head), (View::Plug, 0)),
            122 => assert_eq!(w.pin, Some(6)),
            218 => assert_eq!((w.view, w.pin), (View::Inlet, Some(6))),
            308 => assert_eq!((w.view, w.pin), (View::Inlet, None)),
            440 | 475 | 548 | 638 | 648 | 664 => {
                assert_eq!(w.view, View::Fit);
                assert_eq!(w.playing, t >= 485);
                let active = workshop::studio::mating(w, w.lead(dc));
                let expected = match t {
                    440 | 648 => [false, false, true, false, false, false, false],
                    475 | 638 => [false, false, true, false, true, true, true],
                    548 => [false, false, true, true, true, true, true],
                    _ => [false; 7],
                };
                assert_eq!(active, expected, "contacts at frame {t}, time {}", w.clock);
            }
            750 => assert_eq!((w.view, w.pin), (View::Section, Some(6))),
            847 | 910 => {
                assert!(!w.playing && w.pin == Some(6));
                assert!((w.clock - 145. / 60.).abs() < 0.01);
                assert_eq!(w.head, usize::from(t == 910));
            }
            983 => assert!(!w.playing && w.pin == Some(3)),
            1120 => assert!(!w.playing && w.clock.abs() < 0.001),
            1320 => assert_eq!(w.head, 1),
            1400 | 1463 => assert!(w.confirming),
            1417 => assert!(!w.confirming),
            1496 => assert_eq!(w.head, 1),
            1555 => assert_eq!((w.head, w.lead(dc)), (0, LeadWear::default())),
            1599 | 2724 => assert_eq!((w.view, w.pin), (View::Pinout, None)),
            1650 => assert_eq!(w.pin, Some(6)),
            1700 => assert_eq!(w.pin, Some(3)),
            1755 => assert_eq!(w.pin, Some(4)),
            1810 => assert_eq!((w.view, w.pin), (View::Pinout, Some(1))),
            1977 => {
                assert_eq!((w.view, w.pin), (View::Section, Some(1)));
                assert!(w.has_motion());
                assert_eq!(
                    workshop::studio::mating(w, w.lead(dc)),
                    [false, false, true, true, true, true, true]
                );
            }
            2044 | 2101 => {
                assert!(w.testing() && !w.confirming);
                assert!(w.lead(dc).wear() >= LeadWear::URGENT);
            }
            2104 | 2423 => assert_eq!(w.lead(dc), LeadWear::default()),
            2164 => assert!((0.35..0.75).contains(&w.lead(dc).wear())),
            2224 | 2324 => assert_eq!(w.lead(dc).wear(), 1.),
            2325..=2422 => assert!(!w.playing && w.pin == Some(6)),
            2449 => assert!(!w.testing() && !w.playing),
            2534 => assert_eq!(w.unit, visit.ac.unwrap()),
            2814 => {
                let ac = chargers.get(visit.ac.unwrap()).unwrap();
                assert!(w.testing() && w.lead(ac).wear() >= LeadWear::URGENT);
                assert_eq!(ac.connectors.heads[0], LeadWear::default());
            }
            2864 => assert!(!w.testing()),
            2934 | 2994 => {
                assert_eq!((w.view, w.inlet), (View::Pinout, Family::Ccs1));
                assert_eq!(w.pin, (t == 2994).then_some(6));
            }
            3066 => {
                assert_eq!((w.view, w.pin), (View::Section, Some(6)));
                assert!(!w.has_motion());
                assert_eq!(w.clock, 0.);
                assert_eq!(workshop::studio::mating(w, LeadWear::default()), [false; 7]);
            }
            3244 | 3274 | 3304 => {
                let ac = chargers.get(visit.ac.unwrap()).unwrap();
                assert_eq!(w.inlet == Family::Ccs1, t < 3284);
                assert_eq!(w.view, View::Fit);
                assert_eq!(w.playing, t < 3264);
                assert_eq!(w.lead(ac), LeadWear::default());
                assert_eq!(
                    workshop::studio::mating(w, w.lead(ac)),
                    [true, true, true, true, true, false, false]
                );
            }
            _ => {}
        }
    } else {
        assert!(
            active.is_empty() && studio.is_empty(),
            "inspection leaked after close at {t}"
        );
    }
    if t < 1495 {
        assert_eq!(dc.connectors.heads, visit.leads);
        assert_eq!(game.cash, visit.cash);
    } else {
        assert_eq!(dc.connectors.heads, [LeadWear::default(), visit.leads[1]]);
        assert_eq!(game.cash, visit.cash - dc.connector_price() as f32);
        assert_eq!(dc.total_repair_opex, dc.connector_price() as f32);
        game.ledger.verify_cash(game.cash).unwrap();
    }
    if t == 2495 {
        assert_eq!(clock.speed, GameSpeed::Normal);
        assert_eq!(selected.0, visit.dc);
    }
    if t >= 3334 {
        assert!(clock.is_paused());
    }
    let shot = match t {
        11 => Some("operations"),
        23 => Some("dock"),
        79 => Some("worn"),
        167 => Some("macro"),
        240 => Some("pin"),
        320 => Some("inlet"),
        379 => Some("fit"),
        440 => Some("earth-first"),
        475 => Some("pilot-open"),
        548 => Some("seated"),
        638 => Some("pilot-first-out"),
        648 => Some("earth-last"),
        689 => Some("section"),
        756 => Some("spring"),
        767 => Some("bevel"),
        840 => Some("engaged"),
        910 => Some("fresh-spring"),
        996 => Some("control"),
        1120 => Some("pilot"),
        1188 => Some("earth"),
        1320 => Some("spare"),
        1463 => Some("confirm"),
        1555 => Some("replaced"),
        1599 => Some("ccs1-pinout"),
        1650 => Some("dc-positive"),
        1700 => Some("cp"),
        1755 => Some("cs"),
        1810 => Some("empty-well"),
        1977 => Some("clearance"),
        2044 => Some("preview"),
        2164 => Some("preview-mid"),
        2243 => Some("preview-end"),
        2324 => Some("preview-flex"),
        2429 => Some("preview-new"),
        2734 => Some("j1772-pinout"),
        2824 => Some("ac-preview"),
        2574 => Some("ac"),
        2654 => Some("ac-inlet"),
        2934 => Some("j1772-on-ccs1"),
        2994 => Some("unused-dc"),
        3066 => Some("dc-pin-only"),
        3244 => Some("j1772-on-ccs1-fit"),
        _ => None,
    };
    let frame = if ((25..2493).contains(&t) || (2515..3334).contains(&t)) && t.is_multiple_of(2) {
        recording.frame_entity(&mut commands)
    } else {
        None
    };
    if let Some(label) = shot {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures/charging");
        std::fs::create_dir_all(&dir).expect("inspection directory");
        let id = frame.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
        commands
            .entity(id)
            .observe(save_to_disk(dir.join(format!("inspect-{label}.png"))))
            .observe(|_: On<ScreenshotCaptured>, mut v: ResMut<Visit>| v.done += 1);
        visit.shots += 1;
    }
    if t > 3342 && visit.shots == visit.done && recording.complete() {
        run.capture = true;
        assert_eq!(visit.shots, 42);
        assert_eq!(visit.faces, 3);
        println!(
            "Verified {n} live inspection views, all three J1772 and CCS1 pairings, both mating faces, projected pin and socket picks, non-billable wear test, fit, scrubbed cutaway, pause and resume, two leads, cancelled and paid replacement, balanced ledger, {f} recorded frames",
            n = visit.done,
            f = recording.frames()
        );
        exit.write(AppExit::Success);
    }
}
