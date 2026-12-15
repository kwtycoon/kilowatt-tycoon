//! Two-process, offline acceptance run for v2/tools/verify-live.sh return.
//! Use real buttons, disk checkpoints, metered visits and the main renderer.
//! No fixture injects a company, a booking, cash or a successful charge.
use super::super::deck::Action;
use bevy::{
    input::{ButtonState, InputSystems, mouse::MouseButtonInput},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    time::TimeUpdateStrategy,
    ui::UiGlobalTransform,
    window::PrimaryWindow,
};
use kilowatt_tycoon::{
    components::{Charger, Driver, DriverState},
    helpers::WorldProjection,
    resources::*,
    returns::{BookedVehicle, Customer, ReturnVisits},
    save::{CompanySaves, SaveStatus},
    states::{self, AppState},
    ui::{self, SecondaryNav as Tab},
    weekly::{Challenge as WeekEvent, Weekly, WeeklyChoice, WeeklyRecords, WeeklyScore},
};
use std::{env, fs, path::PathBuf, time::Duration};

#[derive(Debug, Clone, Copy)]
enum Step {
    Next,
    Submit,
    SkipGuide,
    Build,
    Infrastructure,
    Tool(BuildTool),
    Pad(i32, i32),
    Start,
    Press(&'static str),
    Report(u32),
    WeekReport(u32),
    Home(u32),
    Morning(u32),
    Charging,
    Challenge,
    Shot(&'static str),
    Done,
}

use Step::{
    Build, Challenge, Charging, Done, Home, Infrastructure, Morning, Next, Pad, Press, Report,
    Shot, SkipGuide, Start, Submit, Tool, WeekReport,
};

// Stagger the pads across both sides of the drive aisle. Using opposite
// bays on the same approach blocks walk-ins behind a reversing cab.
const BAYS: usize = 3;
const FIRST: &[Step] = &[
    Next,
    Submit,
    SkipGuide,
    Build,
    Tool(BuildTool::ChargerDCFC150),
    Pad(4, 5),
    Pad(8, 9),
    Pad(10, 5),
    Infrastructure,
    Tool(BuildTool::Transformer500kVA),
    Pad(13, 1),
    Start,
    Report(1),
    Shot("report"),
    Press("Company menu"),
    Home(2),
    Shot("home"),
    Done,
];

const SECOND: &[Step] = &[
    Home(2),
    Press("New game"),
    Shot("confirm"),
    Press("Keep company"),
    Press("Continue company"),
    Morning(2),
    Shot("offer"),
    Press("Accept job"),
    Press("Menu"),
    Press("Save now"),
    Shot("saved"),
    Press("Resume"),
    // Interrupt an actual charge. Reopening must roll back to the accepted
    // booking before midnight, without paying or granting credit twice.
    Start,
    Charging,
    Press("Menu"),
    Press("Company menu"),
    Shot("leave"),
    Press("Leave shift"),
    Home(2),
    Press("Continue company"),
    Morning(2),
    Start,
    Charging,
    Report(2),
    Shot("earned"),
    Press("Company menu"),
    Home(3),
    Press("Weekly challenge"),
    Press("Previous week"),
    Shot("practice"),
    Press("Next week"),
    Shot("weekly"),
    Press("Start challenge"),
    Challenge,
    Shot("challenge"),
    Press("Menu"),
    Press("Leave challenge"),
    Press("End attempt"),
    Home(3),
    // Finish a fresh event on its starting hardware. This intentionally
    // exercises real missed deadlines as well as paid on-time departures.
    Press("Weekly challenge"),
    Press("Start challenge"),
    Challenge,
    Start,
    WeekReport(1),
    Press("Continue"),
    Start,
    WeekReport(2),
    Press("Continue"),
    Start,
    WeekReport(3),
    Shot("score"),
    Press("Return to menu"),
    Home(3),
    Press("Weekly challenge"),
    Shot("best"),
    Press("Back"),
    Press("Continue company"),
    Morning(3),
    Shot("regular"),
    Done,
];

#[derive(Resource)]
struct Probe {
    dir: PathBuf,
    steps: &'static [Step],
    ticks: usize,
    delay: usize,
    pressed: bool,
    pending: usize,
    interrupted: bool,
    checkpoint: Option<[Vec<u8>; 2]>,
    record: Option<(WeekEvent, WeeklyScore)>,
}

impl Probe {
    fn generations(&self) -> [Vec<u8>; 2] {
        ["a", "b"].map(|key| fs::read(self.dir.join(format!("kwtycoon.company.{key}"))).unwrap())
    }

    fn capture(&mut self, commands: &mut Commands, label: &str) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("v2/captures");
        fs::create_dir_all(&path).unwrap();
        self.pending += 1;
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path.join(format!("return-{label}.png"))))
            .observe(|_: On<ScreenshotCaptured>, mut probe: ResMut<Probe>| probe.pending -= 1);
    }
}

pub(super) fn install(app: &mut App) {
    let dir = PathBuf::from(env::var_os("KW_SAVE_DIR").expect("use verify-live.sh return"))
        .canonicalize()
        .expect("test directory");
    let first = env::args().any(|arg| arg == "--open-company");
    let second = env::args().any(|arg| arg == "--reopen-company");
    assert!(
        first != second
            && dir.parent() == Some(env::temp_dir().canonicalize().unwrap().as_path())
            && dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("kw-return.")
            && dir.join(".kw-return-probe").is_file()
            && env::var_os("KW_NO_SAVE").is_none(),
        "Refusing non-isolated save check. Use v2/tools/verify-live.sh return."
    );
    assert_eq!(
        dir.join(".expected").is_file(),
        second,
        "wrong launch order"
    );
    app.insert_resource(Probe {
        dir,
        steps: if first { FIRST } else { SECOND },
        ticks: 0,
        delay: 18,
        pressed: false,
        pending: 0,
        interrupted: false,
        checkpoint: None,
        record: None,
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 12.,
    )))
    .add_systems(PreUpdate, drive.before(InputSystems));
}

// Compare the business as seen on the report to what was actually restored,
// including the individual leads, even when ECS handles have all changed.
fn expected(profile: &PlayerProfile, game: &GameState, chargers: &Query<&mut Charger>) -> String {
    let mut equipment: Vec<_> = chargers
        .iter()
        .map(|c| {
            (
                c.grid_position,
                c.session_count,
                c.total_energy_delivered_kwh,
                c.connectors.heads.map(|h| (h.cycles, h.wear())),
            )
        })
        .collect();
    equipment.sort_by_key(|c| c.0);
    assert_eq!(equipment.len(), BAYS);
    assert!(
        equipment
            .iter()
            .any(|c| c.2 > 0. && c.3.iter().any(|h| h.0 > 0))
    );
    format!(
        "{profile:?} {:?} {} {} {equipment:?}",
        game.ledger.cash_balance(),
        game.sessions_completed,
        game.daily_history.records.len()
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut commands: Commands,
    mut probe: ResMut<Probe>,
    window: Single<(Entity, &mut Window), With<PrimaryWindow>>,
    mut mouse: MessageWriter<MouseButtonInput>,
    buttons: Query<
        (
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            Option<&Name>,
            Option<&Action>,
            Option<&ui::BuildToolButton>,
            Option<&ui::SecondaryTabButton>,
            Has<states::NextButton>,
            Has<states::StartButton>,
            Has<ui::TutorialSkipButton>,
        ),
        With<Button>,
    >,
    projection: WorldProjection,
    state: Res<State<AppState>>,
    (saves, weekly, visits): (Res<CompanySaves>, Res<Weekly>, Res<ReturnVisits>),
    records: Res<WeeklyRecords>,
    (clock, build, sites, profile): (
        Res<GameClock>,
        Res<BuildState>,
        Res<MultiSiteManager>,
        Res<PlayerProfile>,
    ),
    mut game: ResMut<GameState>,
    mut chargers: Query<&mut Charger>,
    booked: Query<(&BookedVehicle, &Driver)>,
    mut exit: MessageWriter<AppExit>,
) {
    let (id, mut window) = window.into_inner();
    if std::mem::take(&mut probe.pressed) {
        mouse.write(MouseButtonInput {
            window: id,
            button: MouseButton::Left,
            state: ButtonState::Released,
        });
    }
    let Some(&step) = probe.steps.first() else {
        return;
    };
    probe.ticks += 1;
    assert!(
        probe.ticks < 5400,
        "return stalled at {step:?}, {:?}, day {} @ {}, {saves:?}",
        state.get(),
        clock.day,
        clock.game_time
    );
    if *state.get() == AppState::Loading || probe.pending > 0 {
        return;
    }
    assert_ne!(*state.get(), AppState::GameOver, "run ended at {step:?}");
    if probe.delay > 0 {
        probe.delay -= 1;
        return;
    }
    let saved = || {
        assert_eq!(saves.status, SaveStatus::Saved, "checkpoint missing");
        saves.summary.as_ref().expect("company summary")
    };
    let mut click = None;
    match step {
        Report(day) => {
            if *state.get() != AppState::DayEnd {
                return;
            }
            let site = sites.active_site().unwrap();
            assert_eq!(clock.day, day);
            assert_eq!(game.daily_history.records.len(), day as usize);
            assert!(site.sessions_today > 0 && site.energy_delivered_kwh_today > 0.);
            assert_eq!(saved().day, day + 1);
            assert_eq!(saved().cash, game.cash);
            assert_eq!(
                visits.regular(site.id),
                (day == 2).then_some(Customer::Cabs)
            );
            assert_eq!(visits.card(site.id).unwrap().pending, day == 1);
            fs::write(
                probe.dir.join(".expected"),
                expected(&profile, &game, &chargers),
            )
            .unwrap();
            println!(
                "Day {day} settled {} sessions, {:.2} kWh, {}",
                site.sessions_today,
                site.energy_delivered_kwh_today,
                visits.report().unwrap()
            );
        }
        Home(day) => {
            assert!(saves.show_continue && !weekly.active());
            if let Some((event, score)) = &probe.record {
                assert_eq!(records.best(event), Some(*score), "missing persisted score");
            }
            assert_eq!(saved().day, day);
            assert!(
                saved()
                    .offer
                    .as_ref()
                    .unwrap()
                    .contains(Customer::Cabs.name())
            );
            if day == 3 {
                let bytes = probe.generations();
                if let Some(original) = &probe.checkpoint {
                    assert!(
                        *original == bytes,
                        "challenge changed the company checkpoint"
                    );
                } else {
                    probe.checkpoint = Some(bytes);
                }
            }
        }
        Morning(day) => {
            let site = sites.active_site().unwrap();
            assert!(!build.is_open && !weekly.active() && !saves.show_continue);
            assert_eq!((clock.day, clock.game_time), (day, 0.));
            assert_eq!(site.sessions_today, 0);
            assert_eq!(site.name, saved().site);
            assert_eq!(game.cash, saved().cash);
            assert_eq!(
                expected(&profile, &game, &chargers),
                fs::read_to_string(probe.dir.join(".expected")).unwrap()
            );
            let card = visits.card(site.id).expect("reservation restored");
            assert_eq!(card.title, Customer::Cabs.name());
            assert_eq!(card.pending, day == 2 && !probe.interrupted);
            assert_eq!(
                visits.regular(site.id),
                (day == 3).then_some(Customer::Cabs)
            );
        }
        Charging => {
            assert!(build.is_open && *state.get() == AppState::Playing);
            assert_eq!(saved().day, 2);
            if !booked.iter().any(|(b, d)| {
                b.customer == Customer::Cabs
                    && d.state == DriverState::Charging
                    && d.charge_received_kwh > 0.
            }) {
                return;
            }
            if !probe.interrupted {
                probe.interrupted = true;
                probe.capture(&mut commands, "charging");
            }
        }
        Challenge => {
            let event = weekly.challenge().expect("challenge active");
            assert_eq!(event.choice, WeeklyChoice::Current);
            assert_eq!(sites.active_site().unwrap().archetype, event.archetype);
            assert!(game.daily_history.records.is_empty());
            assert_eq!(clock.day, 1);
        }
        WeekReport(day) => {
            if *state.get() != AppState::DayEnd {
                return;
            }
            let event = weekly.challenge().expect("weekly report");
            assert_eq!(clock.day, day);
            assert_eq!(game.daily_history.records.len(), day as usize);
            assert_eq!(weekly.finished(), day == 3);
            assert_eq!(weekly.result_error(), None);
            assert!(weekly.score().served > 0 && weekly.score().served <= event.target);
            assert!(weekly.score().served <= game.sessions_completed as u32);
            assert_eq!(&probe.generations(), probe.checkpoint.as_ref().unwrap());
            println!("Day {day} weekly   {}", weekly.outcome());
            if day == 3 {
                assert!(weekly.new_best());
                assert_eq!(records.best(event), Some(weekly.score()));
                assert!(probe.dir.join("kwtycoon.weekly.a").is_file());
                probe.record = Some((event.clone(), weekly.score()));
            } else {
                assert_eq!(records.best(event), None);
                assert!(!probe.dir.join("kwtycoon.weekly.a").exists());
            }
        }
        Shot(label) => probe.capture(&mut commands, label),
        Done => {
            println!(
                "Verified {}",
                if probe.interrupted {
                    "cold company resume, new-game cancel, interrupted booking rollback, metered cab charges, earned regulars, weekly exit and three-day personal best"
                } else {
                    "first shift to day-two checkpoint and company menu"
                }
            );
            exit.write(AppExit::Success);
        }
        Pad(x, y) => {
            let site = sites.active_site().unwrap();
            let pos = site.world_offset() + SiteGrid::grid_to_world(x, y);
            click = Some(
                projection
                    .active()
                    .unwrap()
                    .screen(pos.extend(0.), 0.)
                    .unwrap(),
            );
        }
        _ => {
            if matches!(step, Start) && !weekly.active() {
                // The first-day lesson and jam rolls are outside the shared
                // RandomIncidents set. Keep this retention check deterministic.
                game.first_technician_fault_injected = true;
                assert_eq!(chargers.iter().count(), BAYS);
                for mut unit in &mut chargers {
                    unit.connector_jam_chance = 0.;
                }
                assert!(
                    sites
                        .active_site()
                        .unwrap()
                        .grid
                        .validate_for_open()
                        .can_open
                );
            }
            for (node, pose, visible, label, action, tool, tab, next, name, skip) in &buttons {
                let wanted = match step {
                    Next => next,
                    Submit => name,
                    SkipGuide => skip,
                    Build => action == Some(&Action::Open(Tab::BuildChargers)),
                    Infrastructure => tab.is_some_and(|t| t.tab == Tab::BuildInfra),
                    Tool(kind) => tool.is_some_and(|t| t.tool == kind),
                    Start => action == Some(&Action::Start),
                    Press(text) => label.is_some_and(|n| n.as_str() == text),
                    _ => unreachable!(),
                };
                if wanted && visible.get() && node.size().min_element() > 0. {
                    assert!(click.is_none(), "duplicate button {step:?}");
                    click = Some(pose.translation / window.scale_factor());
                }
            }
            assert!(
                click.is_some(),
                "no visible {step:?} in {:?}, {saves:?}",
                state.get()
            );
        }
    }
    if let Some(point) = click {
        assert!(Rect::from_corners(Vec2::ZERO, window.size()).contains(point));
        window
            .bypass_change_detection()
            .set_cursor_position(Some(point));
        mouse.write(MouseButtonInput {
            window: id,
            button: MouseButton::Left,
            state: ButtonState::Pressed,
        });
        probe.pressed = true;
    }
    probe.steps = &probe.steps[1..];
    // A short DC top-up at 2x speed is only a few frames on the meter.
    probe.delay = if matches!(step, Start) { 1 } else { 6 };
}
