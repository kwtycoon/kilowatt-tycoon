//! Exercise the physical controls at all seven fully built sites. Deliberately
//! use the real pointer projection, the live service clock and the live desk.
use super::*;
use crate::live::{
    garage::{
        self, ButtonAction, Garage,
        panel::{MeterPiece, Movement},
    },
    host,
};
use bevy::camera::visibility::{VisibilitySystems, VisibleEntities};
use kilowatt_tycoon::systems::garage::{Action as Task, Circuit, Location};
use std::collections::VecDeque;

const CAPTURE_WAIT: usize = 12;

/// Seven full properties exercise every cabinet frame, both single-phase
/// supplies and the dedicated shore / pier protection in the same company.
pub(super) fn fixture(
    site: SiteArchetype,
    grid: &SiteGrid,
    (x, y): (i32, i32),
    i: usize,
) -> BuildTool {
    use BuildTool::*;
    use SiteArchetype::*;
    match site {
        ParkingLot if i < 4 => ChargerDCFC50,
        ParkingLot | ScooterHub => ChargerL2,
        GasStation if i == 0 => ChargerDCFC350,
        GasStation => ChargerDCFC50,
        Frostpeak if grid.get_content(x + 1, y) == TileContent::SledBay => ChargerDCFC50,
        Frostpeak => ChargerDCFC150,
        Marina if grid.get_content(x, y + 1) == TileContent::BoatSlip => ChargerDCFC100,
        Marina | FleetDepot => ChargerDCFC150,
        Dirtworks => ChargerMCS1000,
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Capture(&'static str),
    Button(ButtonAction),
    Part(Task),
    Pull(bool),
    Supply(Option<Circuit>),
    Fitted(Circuit),
}

#[derive(Default, Resource)]
struct Inspection {
    script: VecDeque<Step>,
    release: Option<Vec2>,
    drag: Option<(Vec2, Vec2, bool, u8)>,
    started: bool,
    exit_frame: Option<usize>,
    tested: usize,
    fitted: usize,
    rejected: usize,
    ticks: usize,
    settle: usize,
    frames: usize,
    first: bool,
    walking: bool,
    photo: bool,
    hatch_photo: bool,
    readings: Vec<kilowatt_tycoon::systems::garage::voltage::Stage>,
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
        .add_systems(PostUpdate, meter_photos.after(garage::ServiceCamera))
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
    instruments: Query<(&MeterPiece, &Children)>,
    cabinets: Query<&crate::live::charger::garage::Pose>,
) {
    if let Some(s) = garage.active.as_ref()
        && let Some(test) = s.work().measuring()
    {
        let visible = view.get(std::any::TypeId::of::<Mesh3d>());
        let device = s.electrical.breaker(s.work().board, Circuit::Bay);
        let reading = test.reading(device);
        let cabinet = cabinets.single().expect("one active service bay");
        assert_eq!(cabinet.door, 0., "front latch must stay shut while testing");
        if test.kit_out() {
            assert_eq!(cabinet.rear, 1., "probes inside a closed hatch");
        }
        let drawn = |piece| {
            instruments
                .iter()
                .any(|(p, children)| *p == piece && children.iter().any(|c| visible.contains(&c)))
        };
        if !test.kit_out() {
            assert!(!drawn(MeterPiece::Case));
            assert!(!drawn(MeterPiece::Lead(true)) && !drawn(MeterPiece::Lead(false)));
            assert!(reading.is_none());
            return;
        }
        assert_eq!(test.hatch(), 1.);
        assert!(drawn(MeterPiece::Case));
        assert!(drawn(MeterPiece::Value(reading.map(|r| r.0))));
        if let Some((_, mode)) = reading {
            assert!(drawn(MeterPiece::Units(mode)));
            assert!(drawn(MeterPiece::Lead(true)) && drawn(MeterPiece::Lead(false)));
        }
        return;
    }
    let name = match run.script.front().copied() {
        Some(Step::Capture(name)) if run.settle + 1 == CAPTURE_WAIT => name,
        Some(Step::Fitted(_)) if run.settle + 1 == 4 => "fitted",
        _ => return,
    };
    let s = garage.active.as_ref().unwrap();
    let w = s.work();
    let visible = view.get(std::any::TypeId::of::<Mesh3d>());
    let drawn = || {
        moving
            .iter()
            .filter(|(id, _)| visible.contains(id))
            .map(|(_, part)| *part)
    };
    if name == "fitted" || name.ends_with("-close") {
        // Other rows deliberately leave the close-up. The selected handle,
        // padlock, shackle, card and the right signature must stay in shot.
        let i = w.board.index(w.circuit);
        if name == "fitted" {
            assert!(w.lock && w.tag && w.off);
        }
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

// Record the frame of actual contact after advancing the work clock.
// A slow desktop render must never turn a moving lead into a 0 V result.
fn meter_photos(
    mut commands: Commands,
    mut test: ResMut<Campaign>,
    mut run: ResMut<Inspection>,
    garage: Res<Garage>,
) {
    use kilowatt_tycoon::systems::garage::voltage::{Mode::*, Stage::*, Terminal::*};
    let Some(s) = garage.active.as_ref() else {
        return;
    };
    let w = s.work();
    let Some(meter) = w.measuring() else { return };
    assert!(w.lock && w.tag && !w.verified && !w.door);
    assert_eq!(meter.live, !w.feeds_ticket());
    if !meter.live && !run.hatch_photo && meter.stage() == OpenHatch && meter.fraction() >= 0.84 {
        run.hatch_photo = true;
        let name = format!("{}-rear-access", photo_prefix(&test));
        snap(&mut commands, &mut test, &name);
    }
    let device = s.electrical.breaker(w.board, Circuit::Bay);
    let Some((volts, mode)) = meter.reading(device) else {
        return;
    };
    let stage = meter.stage();
    if run.readings.last() == Some(&stage) {
        return;
    }
    run.readings.push(stage);
    let shot = match stage {
        Prove(m) | Reprove(m) => {
            assert_eq!((volts, mode), (240, m));
            match stage {
                Prove(Ac) if !meter.live => "prove",
                Reprove(Dc) | Reprove(Ac) if w.power.spec.count == 0 || m == Dc => "reprove",
                _ => return,
            }
        }
        Measure(m, a, b) => {
            assert_eq!(
                (volts, mode),
                (if meter.live { device.volts } else { 0 }, m)
            );
            match (a, b) {
                (A, B) if meter.live => "live-reading",
                (A, B) => "ac-reading",
                (B, Earth) => "earth-reading",
                (Negative, Positive) => "dc-reading",
                _ => return,
            }
        }
        _ => panic!("reading without leads"),
    };
    let name = format!("{}-{shot}", photo_prefix(&test));
    snap(&mut commands, &mut test, &name);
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
    let mut steps = VecDeque::from([Button(Hero)]);
    if !s.docked() {
        steps.push_back(Button(ButtonAction::BringCart));
    }
    steps.extend([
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
    let exercise = |c| {
        [
            Part(Lock),
            Part(Tag),
            Fitted(c),
            Part(Tag),
            Part(Lock),
            Part(Switch),
            Supply(None),
        ]
    };
    steps.extend(exercise(Circuit::Main));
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
        steps.extend(exercise(c));
    }
    let mut wrong = true;
    for &(_, circuit) in &s.breakers {
        if circuit == Circuit::Bay {
            continue;
        }
        steps.extend([
            Part(SelectCircuit(circuit)),
            Part(Switch),
            Supply(Some(circuit)),
        ]);
        if wrong {
            // A real, signed lock on an adjacent feed must fail at the bay.
            steps.extend([
                Part(Lock),
                Part(Tag),
                Fitted(circuit),
                Button(Do(Directory)),
                Button(Do(Go(Bay))),
                Part(Check),
                Capture("wrong-feed"),
                Button(Do(Go(Panel))),
                Button(Do(Directory)),
                Part(Tag),
                Part(Lock),
                Part(Switch),
                Supply(None),
            ]);
            wrong = false;
        } else {
            steps.extend(exercise(circuit));
        }
    }
    steps.extend([
        Part(SelectCircuit(Circuit::Bay)),
        // Tapping the legend twice must keep the choice without throwing it.
        Part(SelectCircuit(Circuit::Bay)),
        Capture("selected"),
        Button(ButtonAction::BreakerView),
        Capture("breaker-close"),
    ]);
    if photos {
        steps.push_back(Capture("cabinet-breaker"));
    }
    steps.extend([
        Pull(false),
        Supply(None),
        Pull(true),
        Supply(Some(Circuit::Bay)),
        Part(Lock),
        Part(Tag),
        Fitted(Circuit::Bay),
        Capture("tag-close"),
    ]);
    if photos {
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
        run.frames < 18000,
        "panel run stalled on site {} at {:?}",
        test.day,
        run.script.front()
    );
    let sites_to_test = if test.marina { 1 } else { ROUTE.len() };
    if test.panels == Some(sites_to_test) {
        if test.shots == test.written && !run.reported {
            run.reported = true;
            // Independently count the physical controls. Dirtworks adds
            // six branches, two rows and one main. Frostpeak has
            // ten branches, three rows and a main.
            assert_eq!(run.tested, if test.marina { 16 } else { 123 });
            assert_eq!(run.fitted, run.tested);
            assert_eq!(run.rejected, sites_to_test);
            println!(
                "Fitted and released {} personal locks and tags, rejected {} wrong feeds",
                run.fitted, run.rejected
            );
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
        } else if site.archetype == SiteArchetype::ParkingLot
            && capture_view().1.is_some_and(|size| size.x < size.y)
        {
            // Test the 240 V pedestal against a locked 480 V feed. The
            // desktop ticket uses the other half of this mixed lineup.
            test.pads[4]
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
            test.stop().panel_hour * 3600.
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
            run.exit_frame.is_some(),
            "service did not open or exited early at {:?}",
            run.script.front()
        );
        assert!(run.walking);
        assert!(
            units
                .iter()
                .filter(|(_, _, b)| b.site_id == site.id)
                .all(|(_, c, _)| !c.is_disabled && !c.isolated && !c.connectors.service)
        );
        run.exit_frame = None;
        run.started = false;
        *test.panels.as_mut().unwrap() += 1;
        return;
    };
    if run.first {
        assert_eq!(s.breakers.len(), test.stop().bays);
        assert!(s.breakers.windows(2).all(|w| w[0].0 < w[1].0));
        if test.mixed_panels() {
            use kilowatt_tycoon::systems::garage::electrical::{Poles, Zone};
            let gear = &s.electrical;
            assert_eq!(gear.main.breaker.amps, test.stop().main_amps);
            assert_eq!(gear.branches.len(), s.breakers.len());
            let mut piers = 0;
            for (_, unit, owner) in &units {
                if owner.site_id != site.id {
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
                let branch = gear.branches[i].breaker;
                let expected = match unit.rated_power_kw.round() as u16 {
                    11 | 12 if site.archetype == SiteArchetype::ScooterHub => {
                        (63, 220, Poles::PhaseNeutral)
                    }
                    11 | 12 => (60, 240, Poles::Two),
                    50 => (90, 480, Poles::Three),
                    100 => (175, 480, Poles::Three),
                    150 => (300, 480, Poles::Three),
                    350 => (600, 480, Poles::Three),
                    1000 => (2000, 480, Poles::Three),
                    other => panic!("unknown cabinet {other}"),
                };
                assert_eq!((branch.amps, branch.volts, branch.poles), expected);
                if site.archetype == SiteArchetype::Marina {
                    let pier = branch.zone == Zone::Pier;
                    piers += usize::from(pier);
                    assert_eq!(pier, expected.0 == 175);
                    if !pier {
                        assert_eq!(branch.zone, Zone::Shore);
                    }
                }
            }
            assert_eq!(
                piers,
                if site.archetype == SiteArchetype::Marina {
                    6
                } else {
                    0
                }
            );
            println!(
                "{} main {}, work bay {}, rows {:?}",
                site.name,
                gear.main.breaker.label(),
                gear.breaker(s.work().board, Circuit::Bay).label(),
                gear.rows.iter().map(|r| r.breaker.amps).collect::<Vec<_>>()
            );
        }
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
    if let Some(start) = run.exit_frame {
        // The long walkthrough itself can take ten simulated minutes.
        // Only count the actual time spent packing and leaving.
        assert!(
            run.frames - start < 360,
            "packing did not return to the lot"
        );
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
        Fitted(_) => 4,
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
            assert!(s.marker(ButtonAction::Do(Task::Check)).is_some());
            assert!(s.marker(ButtonAction::Do(Task::Door)).is_none());
            run.hatch_photo = false;
        } else if name == "wrong-feed" {
            assert!(
                w.powered()
                    && !w.verified
                    && w.tag
                    && w.lock
                    && w.location == Location::Bay
                    && !w.door
            );
            assert_eq!(w.last, Some(Task::Check));
            assert_eq!(run.readings.len(), 2, "live feed must stop at first pair");
            run.readings.clear();
            run.rejected += 1;
        } else if name == "verified" {
            assert!(w.verified && w.location == Location::Bay && !w.door);
            assert!(!w.power.rear_open);
            assert!(s.marker(ButtonAction::Do(Task::Check)).is_none());
            let dc = w.power.spec.count > 0;
            assert_eq!(
                run.readings.len(),
                if dc { 13 } else { 5 },
                "missing observations at {}",
                site.name
            );
            println!(
                "{} confirmed {} meter readings and a separate live-feed rejection",
                site.name,
                run.readings.len()
            );
            run.readings.clear();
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
            if matches!(a, ButtonAction::Exit | ButtonAction::PackAndLeave) {
                run.exit_frame = Some(run.frames);
            }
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
        Fitted(c) => {
            assert!(w.off && w.lock && w.tag && !w.verified);
            assert_eq!(w.circuit, c);
            assert!(s.marker(ButtonAction::Do(Task::Switch)).is_none());
            run.fitted += 1;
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
                    unit.isolated, is_cut,
                    "isolation on {} / {state:?}",
                    unit.id
                );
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
