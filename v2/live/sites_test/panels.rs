//! Exercise the physical controls at all six fully built sites. Deliberately
//! use the real pointer projection, the live service clock and the live desk.
use super::*;
use crate::live::{
    garage::{self, ButtonAction, Garage, panel::Movement},
    host,
};
use bevy::camera::visibility::{VisibilitySystems, VisibleEntities};
use kilowatt_tycoon::systems::garage::{Action as Task, Circuit, Location};
use std::collections::VecDeque;

const CAPTURE_WAIT: usize = 12;

#[derive(Clone, Copy, Debug)]
enum Step {
    Capture(&'static str),
    Button(ButtonAction),
    Part(Task),
    Pull(bool),
    Supply(Option<Circuit>),
}

#[derive(Default, Resource)]
struct Inspection {
    script: VecDeque<Step>,
    release: Option<Vec2>,
    drag: Option<(Vec2, Vec2, bool, u8)>,
    started: bool,
    done: bool,
    tested: usize,
    ticks: usize,
    settle: usize,
    frames: usize,
    first: bool,
    walking: bool,
    photo: bool,
    reported: bool,
}

pub(super) fn capture_view() -> (&'static str, Option<Vec2>) {
    match std::env::var("KW_PANEL_TOUCH").as_deref() {
        Ok("landscape") => ("panels-landscape", Some(vec2(844., 390.))),
        Ok(_) => ("panels-touch", Some(vec2(390., 844.))),
        Err(_) => ("panels", None),
    }
}

pub(super) fn install(app: &mut App) {
    if let Some(size) = capture_view().1 {
        app.add_systems(Startup, move |mut window: Single<&mut Window>| {
            window.resolution.set(size.x, size.y);
        });
    }
    app.init_resource::<Inspection>()
        .add_systems(
            PostUpdate,
            check_hardware.after(VisibilitySystems::CheckVisibility),
        )
        .add_systems(
            PostUpdate,
            photograph
                .after(garage::ServiceCamera)
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate),
        )
        .add_systems(
            Update,
            inspect
                .after(drive)
                .before(garage::control)
                .run_if(in_state(AppState::Playing)),
        );
}

/// Hit targets alone can pass while a narrow camera culls the hardware.
/// Inspect this camera's draw list, independent of shadow and UI cameras.
fn check_hardware(
    run: Res<Inspection>,
    garage: Res<Garage>,
    view: Single<&VisibleEntities, With<Orbit>>,
    moving: Query<(Entity, &Movement)>,
) {
    let Some(Step::Capture(name)) = run.script.front().copied() else {
        return;
    };
    if run.settle + 1 != CAPTURE_WAIT {
        return;
    }
    let s = garage.active.as_ref().unwrap();
    let w = s.work();
    let visible = view.get(std::any::TypeId::of::<Mesh3d>());
    let drawn = || {
        moving
            .iter()
            .filter(|(id, _)| visible.contains(id))
            .map(|(_, part)| *part)
    };
    if name.ends_with("-close") {
        // Other rows deliberately leave the close-up. The selected handle,
        // padlock, shackle, card and the right signature must stay in shot.
        let i = w.board.index(w.circuit);
        for part in [Movement::Frame, Movement::Lever(i)] {
            assert!(drawn().any(|p| p == part), "missing {part:?} at {name}");
        }
        for part in [Movement::Padlock, Movement::Shackle, Movement::Card] {
            assert_eq!(drawn().any(|p| p == part), w.tag, "{part:?} at {name}");
        }
        let mut signatures = drawn().filter_map(|p| match p {
            Movement::Signature(owner) => Some(owner.is_none()),
            _ => None,
        });
        assert_eq!(signatures.next(), w.tag.then_some(w.tech));
        assert!(signatures.next().is_none());
        return;
    }
    if !matches!(
        name,
        "directory" | "main" | "main-off" | "row" | "row-off" | "selected" | "tagged"
    ) {
        return;
    }
    assert!(drawn().any(|p| p == Movement::Gauge));
    if s.panel_load().0.round() == 0. {
        // An idle board must show a single zero even when the main is off.
        let segments: Vec<_> = drawn()
            .filter(|p| matches!(p, Movement::Segment(..)))
            .collect();
        assert_eq!(segments.len(), 6);
        for bar in 0..6 {
            assert!(segments.contains(&Movement::Segment(0, bar)));
        }
    }
    let mut handles = vec![false; w.board.switch_count()];
    let mut lamps = vec![false; w.board.switch_count()];
    let mut guides = vec![false; w.board.switch_count()];
    for (id, part) in &moving {
        match *part {
            Movement::Lever(i) => {
                assert!(
                    visible.contains(&id),
                    "culled handle {i} at {:?}",
                    run.script.front()
                );
                handles[i] = true;
            }
            Movement::Trace(i) => {
                let chosen =
                    !w.off && !matches!(run.script.front(), Some(Step::Capture("directory")));
                let lit = chosen
                    && (w.circuit == Circuit::Main
                        || w.board.index(w.circuit) == i
                        || w.board.feeds(w.circuit, i));
                assert_eq!(
                    visible.contains(&id),
                    lit,
                    "selection {i} at {:?}",
                    run.script.front()
                );
                guides[i] = true;
            }
            Movement::Line(i) => {
                let on = !w.off
                    || !(w.circuit == Circuit::Main
                        || w.board.index(w.circuit) == i
                        || w.board.feeds(w.circuit, i));
                assert_eq!(
                    visible.contains(&id),
                    on,
                    "lamp {i} at {:?}",
                    run.script.front()
                );
                lamps[i] = true;
            }
            _ => {}
        }
    }
    assert!(
        handles
            .into_iter()
            .chain(lamps)
            .chain(guides)
            .all(|seen| seen)
    );
}

/// Record the same cabinet with the interface out of the way, keeping the
/// live materials, lighting, clock, and deployed breaker geometry.
fn photograph(
    run: Res<Inspection>,
    garage: Res<Garage>,
    mut camera: Single<(&mut Camera, &mut Transform), With<Orbit>>,
    mut overlay: Query<&mut Visibility, With<kilowatt_tycoon::systems::garage::OnSite>>,
    mut hidden: Local<bool>,
) {
    if run.photo != *hidden {
        for mut v in &mut overlay {
            *v = if run.photo {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
        *hidden = run.photo;
    }
    if run.photo
        && let Some(s) = &garage.active
    {
        let (cam, xf) = &mut *camera;
        let base = s.distribution;
        let b = s.panel_layout();
        let (focus, offset) = if s.breaker_close {
            let switch = b.mount(b.schedule.index(s.work().circuit));
            (
                switch.transform_point(vec3(0., 0., 0.024)),
                vec3(0.105, 0.068, 0.774) * switch.scale.x,
            )
        } else {
            (
                vec3(0., b.center(), 0.13),
                vec3(0.156, 0.145, (b.height() - 0.10) / 0.65),
            )
        };
        let focus = base.transform_point(focus);
        let eye = focus + base.rotation * offset;
        cam.sub_camera_view = None;
        **xf = Transform::from_translation(eye).looking_at(focus, Vec3::Y);
    }
}

fn photo_prefix(test: &Campaign) -> String {
    if test.marina {
        "marina".into()
    } else {
        test.day.to_string()
    }
}

fn itinerary(s: &garage::Session, leave_from_panel: bool) -> VecDeque<Step> {
    use ButtonAction::{Do, Exit, Hero, Pause};
    use Location::{Bay, Panel};
    use Step::*;
    use Task::*;
    let mut steps = VecDeque::from([
        Button(Hero),
        Button(Do(Suspend)),
        Button(Do(Barriers)),
        Capture("location"),
        Button(Do(Go(Panel))),
        Capture("closed"),
        Part(Directory),
        Capture("directory"),
    ]);
    let board = s.work().board;
    let photos = capture_view().1.is_none();
    if photos {
        steps.push_back(Capture("cabinet"));
    }
    steps.extend([
        Part(SelectCircuit(Circuit::Main)),
        Capture("main"),
        Button(ButtonAction::BreakerView),
        Capture("main-close"),
        Button(ButtonAction::BreakerView),
        Part(Switch),
        Supply(Some(Circuit::Main)),
        Capture("main-off"),
    ]);
    if photos && board.count == 36 {
        steps.push_back(Capture("cabinet-main-off"));
    }
    steps.extend([Part(Switch), Supply(None)]);
    for row in 0..board.row_switches() {
        let c = Circuit::Row(row);
        steps.push_back(Part(SelectCircuit(c)));
        if row == 1 {
            steps.push_back(Capture("row"));
            if photos && board.count == 36 {
                steps.push_back(Capture("cabinet-row"));
            }
        }
        steps.extend([Part(Switch), Supply(Some(c))]);
        if row == 1 {
            steps.push_back(Capture("row-off"));
            if photos && board.count == 36 {
                steps.push_back(Capture("cabinet-row-off"));
            }
        }
        steps.extend([Part(Switch), Supply(None)]);
    }
    for &(_, circuit) in &s.breakers {
        if circuit != Circuit::Bay {
            steps.extend([
                Part(SelectCircuit(circuit)),
                Part(Switch),
                Supply(Some(circuit)),
                Part(Switch),
                Supply(None),
            ]);
        }
    }
    steps.extend([
        Part(SelectCircuit(Circuit::Bay)),
        // Tapping the legend twice must keep the choice without throwing it.
        Part(SelectCircuit(Circuit::Bay)),
        Capture("selected"),
        Button(ButtonAction::BreakerView),
        Capture("breaker-close"),
        Pull(false),
        Supply(None),
        Pull(true),
        Supply(Some(Circuit::Bay)),
        Part(Lock),
        Part(Tag),
        Capture("tag-close"),
    ]);
    if photos && board.count == 36 {
        steps.push_back(Capture("cabinet-tag"));
    }
    steps.extend([
        Button(ButtonAction::BreakerView),
        Capture("tagged"),
        Button(Do(Directory)),
        Button(Do(Go(Bay))),
        Capture("test"),
        Part(Check),
        Capture("verified"),
        Button(Do(Go(Panel))),
    ]);
    if leave_from_panel {
        // Breakwater Bay 03. The panel is shut, but isolation and the
        // barriers are still active. No more clicks after confirmation.
        steps.extend([
            Capture("exit-panel"),
            Button(ButtonAction::Leave),
            Capture("exit-prompt"),
            Button(ButtonAction::Resume),
            Button(Pause),
            Button(ButtonAction::PackAndLeave),
        ]);
        return steps;
    }
    steps.extend([
        Button(Do(Directory)),
        Part(Tag),
        Part(Lock),
        Part(Switch),
        Supply(None),
        Button(Do(Directory)),
        Button(Do(Go(Bay))),
        Button(Do(Barriers)),
        Button(Pause),
        Button(Exit),
    ]);
    steps
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn inspect(
    mut run: ResMut<Inspection>,
    mut test: ResMut<Campaign>,
    mut commands: Commands,
    sites: Res<MultiSiteManager>,
    mut clock: ResMut<GameClock>,
    mut garage: ResMut<Garage>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    mut buttons: Query<(
        &ButtonAction,
        &mut Interaction,
        &ComputedNode,
        &InheritedVisibility,
        &UiGlobalTransform,
        Option<&CalculatedClip>,
    )>,
    window: Single<&Window>,
    units: Query<(Entity, &Charger, &BelongsToSite)>,
    operators: Query<&Visibility, With<host::Host>>,
    mechanics: Query<Entity, With<garage::Mechanic>>,
    actors: Res<Actors>,
    mut exit: MessageWriter<AppExit>,
) {
    use Step::*;
    run.frames += 1;
    assert!(
        run.frames < 9600,
        "panel run stalled on site {} at {:?}",
        test.day,
        run.script.front()
    );
    let sites_to_test = if test.marina { 1 } else { ROUTE.len() };
    if test.panels == Some(sites_to_test) {
        if test.shots == test.written && !run.reported {
            run.reported = true;
            // Independently count the physical controls. Dirtworks adds
            // six branch breakers, two row feeds and one main.
            assert_eq!(run.tested, if test.marina { 16 } else { 109 });
            let stations = if test.marina { "station" } else { "stations" };
            println!(
                "Verified {} physical breakers across {sites_to_test} {stations} with the operator, {} screenshots",
                run.tested, test.written
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    if test.day == 0 || test.frame + 2 != test.opening_frame() {
        return;
    }
    let site = sites.active_site().unwrap();
    if !run.started {
        // Exercise an in-water berth, a southern fleet row and a corner
        // scooter pedestal as the actual tickets, all on one company save.
        let pad = if site.archetype == SiteArchetype::Marina {
            test.pads[2]
        } else {
            test.stop().pads[0]
        };
        let (unit, charger, _) = units
            .iter()
            .find(|(_, c, b)| b.site_id == site.id && c.grid_position == Some(pad))
            .unwrap();
        selected.0 = Some(unit);
        keys.press(KeyCode::KeyJ);
        // Exercise the before-opening exit with the marina-only replay.
        clock.game_time = if test.marina {
            0.
        } else {
            [16.15, 10.7, 13.5, 9.3, 16.25, 11.25][test.day - 1] * 3600.
        };
        println!(
            "{}  {} full positions, work order {}",
            site.name,
            test.pads.len(),
            charger.id
        );
        run.started = true;
        run.first = true;
        run.walking = false;
        run.ticks = 0;
        return;
    }
    keys.release(KeyCode::KeyJ);
    let Some(s) = garage.active.as_mut() else {
        assert!(
            run.done,
            "service did not open or exited early at {:?}",
            run.script.front()
        );
        assert!(run.walking);
        assert!(
            units
                .iter()
                .filter(|(_, _, b)| b.site_id == site.id)
                .all(|(_, c, _)| !c.is_disabled && !c.connectors.service)
        );
        run.done = false;
        run.started = false;
        *test.panels.as_mut().unwrap() += 1;
        return;
    };
    if run.first {
        assert_eq!(s.breakers.len(), test.stop().bays);
        assert!(s.breakers.windows(2).all(|w| w[0].0 < w[1].0));
        run.script = itinerary(s, site.archetype == SiteArchetype::Marina);
        run.first = false;
    }
    s.test_roll = Some(0.95);
    let w = s.work();
    if let Some((origin, delta, commit, frame)) = run.drag.take() {
        assert!(
            !w.off && w.powered(),
            "drag changed the live work order before release"
        );
        let release = frame == 2;
        pointer.pressed = !release;
        pointer.just_released = release;
        pointer.screen_position = Some(if commit || frame == 0 {
            origin + delta
        } else {
            origin
        });
        if !release {
            run.drag = Some((origin, delta, commit, frame + 1));
        }
        return;
    }
    if let Some(pos) = run.release.take() {
        pointer.screen_position = Some(pos);
        pointer.just_released = true;
        return;
    }
    if run.done {
        assert!(w.elapsed < 300., "packing did not return to the lot");
        if w.last == Some(Task::Tag) && !w.tag && run.ticks == 2 {
            let prefix = photo_prefix(&test);
            snap(&mut commands, &mut test, &format!("{prefix}-exit-progress"));
        }
        run.ticks += 1;
        if w.remaining <= 0. {
            run.ticks = 0;
        }
        return;
    }
    if s.travelling() || w.remaining > 0. {
        if s.travelling() && run.ticks > 2 {
            assert!(!w.tech);
            assert_eq!(
                operators
                    .iter()
                    .filter(|&&v| v != Visibility::Hidden)
                    .count(),
                1,
                "operator in travel shot"
            );
            assert_eq!(
                mechanics
                    .iter()
                    .filter(|id| actors.exterior.contains_key(id))
                    .count(),
                0,
                "mechanic in travel shot"
            );
            run.walking = true;
        }
        run.ticks += 1;
        return;
    }
    let step = *run.script.front().expect("unexpected end of tour");
    run.photo = matches!(step, Capture(name) if name.starts_with("cabinet"));
    run.settle += 1;
    let wait = match step {
        Capture(_) => CAPTURE_WAIT,
        Button(_) => 4,
        Part(Task::SelectCircuit(_)) => 2,
        Part(_) | Pull(_) => 4,
        Supply(_) => 1,
    };
    if run.settle < wait {
        return;
    }
    run.settle = 0;
    if let Capture(name) = step {
        assert!(!s.travelling());
        if matches!(
            name,
            "directory"
                | "row"
                | "selected"
                | "main"
                | "tagged"
                | "main-off"
                | "row-off"
                | "main-close"
                | "breaker-close"
                | "tag-close"
        ) {
            let screen = Rect::from_corners(Vec2::ZERO, window.physical_size().as_vec2());
            let mut count = 0;
            for (a, _, node, visible, xf, clip) in &buttons {
                if !matches!(a, ButtonAction::Do(_) | ButtonAction::BreakerView)
                    || !visible.get()
                    || node.is_empty()
                {
                    continue;
                }
                let bounds = Rect::from_center_size(xf.translation, node.size());
                let safe = clip
                    .map_or(screen, |c| c.clip.intersect(screen))
                    .inflate(1.);
                assert!(
                    safe.contains(bounds.min) && safe.contains(bounds.max),
                    "{a:?} clipped on {} at {name}, {bounds:?} outside {safe:?}",
                    site.name
                );
                if matches!(a, ButtonAction::Do(Task::SelectCircuit(_))) {
                    count += 1;
                }
            }
            if name == "directory" {
                assert_eq!(count, w.board.switch_count());
            }
        }
        if name.starts_with("exit-") {
            assert_eq!(w.location, Location::Panel);
            assert!(w.verified && w.off && w.barriers && !w.directory);
            let expected = if name == "exit-panel" {
                ButtonAction::Leave
            } else {
                assert_eq!(s.primary(), Some(ButtonAction::PackAndLeave));
                ButtonAction::PackAndLeave
            };
            let screen = Rect::from_corners(Vec2::ZERO, window.physical_size().as_vec2());
            let (_, _, node, _, xf, clip) = buttons
                .iter()
                .find(|(a, _, n, v, ..)| **a == expected && v.get() && !n.is_empty())
                .expect("missing exit control");
            let safe = clip
                .map_or(screen, |c| c.clip.intersect(screen))
                .inflate(1.);
            let rect = Rect::from_center_size(xf.translation, node.size());
            assert!(
                safe.contains(rect.min) && safe.contains(rect.max),
                "clipped {expected:?}"
            );
        }
        if name.ends_with("-close") {
            assert!(s.breaker_close && w.directory);
            if name == "tag-close" {
                assert!(w.tag && w.lock && w.off);
            } else {
                assert!(!w.off);
            }
        }
        if name == "location" {
            assert!(
                s.marker(ButtonAction::Do(Task::Go(Location::Panel)))
                    .is_some(),
                "panel out of view on {}",
                site.name
            );
        } else if name == "selected" {
            assert!(!w.off && w.circuit == Circuit::Bay);
        } else if name == "directory" {
            assert!(w.directory && w.location == Location::Panel);
            assert!(s.marker(ButtonAction::Do(Task::Check)).is_none());
            for i in 0..w.board.switch_count() {
                let branch = w.board.switch(i);
                assert!(
                    s.marker(ButtonAction::Do(Task::SelectCircuit(branch)))
                        .is_some(),
                    "no physical hit target for {branch:?} on {}",
                    site.name
                );
            }
        } else if name == "test" {
            assert!(w.location == Location::Bay && !w.door && !w.verified);
        } else if name == "verified" {
            assert!(w.verified && w.location == Location::Bay && !w.door);
        }
        let name = format!("{}-{name}", photo_prefix(&test));
        snap(&mut commands, &mut test, &name);
    }
    match step {
        Capture(_) => {}
        Button(a) => {
            if a == ButtonAction::PackAndLeave {
                assert_eq!(
                    s.primary(),
                    Some(ButtonAction::Resume),
                    "pausing should default to resuming"
                );
            }
            let found = buttons.iter_mut().find(|(action, _, node, visible, ..)| {
                **action == a && !node.is_empty() && visible.get()
            });
            let Some((_, mut i, ..)) = found else {
                panic!(
                    "missing {a:?} on {}. {} / {:?}",
                    site.name,
                    w.facts,
                    s.primary()
                )
            };
            *i = Interaction::Pressed;
            run.done = matches!(a, ButtonAction::Exit | ButtonAction::PackAndLeave);
        }
        Pull(commit) => {
            let (origin, stroke) = s.switch_stroke().expect("selected lever");
            let delta = stroke.normalize() * stroke.length().max(38.);
            pointer.screen_position = Some(origin);
            pointer.just_pressed = true;
            pointer.pressed = true;
            run.drag = Some((origin, delta, commit, 0));
        }
        Part(a) => {
            let pos = match a {
                Task::SelectCircuit(c) if c == Circuit::Bay || run.tested.is_multiple_of(2) => {
                    s.printed_number(c)
                }
                _ => s.marker(ButtonAction::Do(a)),
            }
            .unwrap_or_else(|| {
                panic!(
                    "no target {a:?} on {}. {} / {:?}",
                    site.name,
                    w.facts,
                    s.primary()
                )
            });
            pointer.screen_position = Some(pos);
            pointer.just_pressed = true;
            pointer.pressed = true;
            run.release = Some(pos);
        }
        Supply(state) => {
            assert_eq!(
                w.off,
                state.is_some(),
                "{} {state:?}: {}",
                site.name,
                w.facts
            );
            let width = s.work().board.columns();
            let cut = |index: usize| match state {
                Some(Circuit::Main) => true,
                Some(Circuit::Row(r)) => index / width == r,
                Some(c) => s.breakers[index].1 == c,
                None => false,
            };
            if let Some(c) = state {
                assert_eq!(w.circuit, c);
                run.tested += 1;
            }
            let ticket = s
                .breakers
                .iter()
                .position(|&(_, c)| c == Circuit::Bay)
                .unwrap();
            assert_eq!(w.powered(), !cut(ticket));
            for (id, unit, b) in &units {
                if b.site_id != site.id {
                    continue;
                }
                let n = unit
                    .id
                    .strip_prefix("chg_")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                let i = s
                    .breakers
                    .iter()
                    .position(|&(number, _)| number == n)
                    .unwrap();
                // The work bay also stays administratively closed to bookings.
                let is_cut = cut(i);
                assert_eq!(
                    unit.is_disabled,
                    id == s.unit() || is_cut,
                    "{} / {} / {state:?}",
                    site.name,
                    unit.id
                );
            }
        }
    }
    run.script.pop_front();
    run.ticks = 0;
}
