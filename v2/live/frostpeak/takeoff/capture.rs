//! Drive the same stage as interactive rehearsal at an exact film rate.
use super::*;
use crate::live::{record::Recording, verify::save_still};
use bevy::{
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use std::time::Duration;

const WARM: usize = 28;
const HOLD: usize = 5;
const KEYS: &[(f32, &str)] = &[
    (19.21, "flock"),
    (21.821, "friend"),
    (22.62, "wing"),
    (23.38, "look"),
    (24.06, "wave"),
    (24.58, "release"),
    (24.81, "slip"),
    (24.968, "edge"),
    (25.06, "strike"),
    (25.19, "impact"),
    (25.323, "powder"),
    (25.481, "whump"),
    (25.68, "still"),
    (25.98, "buried"),
    (27.73, "warmer"),
    (28.1, "escape"),
    (28.477, "throttle"),
    (28.888, "ride"),
    (29.16, "speed"),
    (29.44, "south"),
    (29.655, "tail"),
    (29.86, "wake"),
    (30., "title"),
    (31.37, "offer"),
    (32.97, "card"),
];
const TOUR: &[(f32, &str)] = &[
    (0.055, "greeting"),
    (0.41, "pitch"),
    (0.873, "ask"),
    (1.359, "explain"),
    (1.781, "rest"),
    (2.3, "cold"),
    (3.649, "gather"),
    (3.968, "announce"),
    (4.177, "open"),
    (4.528, "diversify"),
    (5.54, "crane"),
    (5.71, "pass"),
    (5.93, "pull"),
    (6.92, "wide"),
    (8.21, "reveal"),
    (8.57, "round"),
    (9.22, "leap"),
    (9.64, "fly"),
    (9.95, "race"),
    (10.29, "landing"),
    (10.61, "arrive"),
    (11.45, "pull-in"),
    (12.27, "unload"),
    (12.72, "ski"),
    (13.04, "car-port"),
    (13.37, "car-seat"),
    (13.91, "car-green"),
    (14.09, "rider"),
    (14.81, "sled-port"),
    (15.34, "connect"),
    (15.83, "green"),
    (16.2, "rub"),
    (17.32, "summit"),
    (18.67, "overhead"),
];

// Exercise the actual rehearsal shortcuts and return to the host on
// the ground. Key injection goes through the same PreUpdate as play.
#[derive(Clone, Copy)]
enum Check {
    Capture,
    Pause(f32),
    Step(f32),
    Restart,
    Leave,
    Finished,
}

#[derive(Resource)]
pub(super) struct Capture {
    target: Handle<Image>,
    movie: bool,
    start: f32,
    keys: Vec<(f32, &'static str)>,
    frames: usize,
    samples: usize,
    ticks: usize,
    saved: usize,
    check: Check,
}

impl Capture {
    pub(super) fn driving(&self) -> bool {
        matches!(self.check, Check::Capture)
    }
    pub(super) fn at(&self, n: usize) -> f32 {
        let frame = n.saturating_sub(WARM);
        if self.movie {
            let f = frame.min(self.frames * self.samples - 1);
            let shutter = ((f % self.samples) as f32 + 0.5) / self.samples as f32;
            let t = self.start + (f / self.samples) as f32 / 30.;
            // A short shutter keeps the fast lateral pan legible. Every
            // subframe belongs to exactly one side of each cut.
            let open = if t >= CUT { 0.13 } else { 0.386 };
            t + shutter * open / 30.
        } else {
            self.keys[(frame / HOLD).min(self.keys.len() - 1)].0
        }
    }
}

pub(super) fn install(app: &mut App, start: f32, end: f32) {
    let frames = ((end - start) * 30.) as usize;
    let keys = TOUR
        .iter()
        .chain(KEYS)
        .copied()
        .filter(|(at, _)| *at >= start && *at < end)
        .collect();
    let movie = std::env::var_os("KW_FROSTPEAK_FRAMES").is_some();
    let samples = std::env::var("KW_FILM_SAMPLES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    assert!((1..=8).contains(&samples));
    let size = if std::env::var("KW_FILM_UHD").as_deref() == Ok("1") {
        UVec2::new(3840, 2160)
    } else if movie {
        UVec2::new(1920, 1080)
    } else {
        UVec2::new(1600, 900)
    };
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            size.x,
            size.y,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    Recording::install_at(app, "KW_FROSTPEAK_FRAMES", size, Some(target.clone()));
    app.insert_resource(Capture {
        target,
        movie,
        start,
        frames,
        keys,
        samples,
        ticks: 0,
        saved: 0,
        check: Check::Capture,
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / (30. * samples as f64),
    )))
    .add_systems(Last, connections)
    .add_systems(
        PreUpdate,
        instrument
            .after(bevy::input::InputSystems)
            .before(super::transport),
    )
    .add_systems(
        PostUpdate,
        record
            .after(super::view)
            .after(Performance)
            .before(bevy::camera::CameraUpdateSystems),
    );
}

fn instrument(check: Res<Capture>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    keys.press(match check.check {
        Check::Pause(_) => KeyCode::Space,
        Check::Step(_) => KeyCode::ArrowLeft,
        Check::Restart => KeyCode::KeyR,
        Check::Leave => KeyCode::Escape,
        _ => return,
    });
}

#[allow(clippy::too_many_arguments)]
fn record(
    mut commands: Commands,
    mut lens: Single<&mut bevy::camera::RenderTarget, With<Orbit>>,
    take: Option<Res<Take>>,
    mut capture: ResMut<Capture>,
    mut film: ResMut<Recording>,
    mut exit: MessageWriter<AppExit>,
    game: Res<GameState>,
    build: Res<BuildState>,
    sled: Query<(&Visibility, &Transform), With<Getaway>>,
    hero: Query<&Transform, With<Host>>,
    ui: Single<&Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
    optics: Single<&Projection, With<Orbit>>,
    bills: Query<(&Transform, &ChildOf), With<crate::live::operators::LowerBill>>,
) {
    if capture.ticks == 0 {
        **lens = capture.target.clone().into();
    }
    capture.ticks += 1;
    assert!(
        capture.ticks < capture.frames * capture.samples + 1400,
        "The Off-Season failed to start"
    );
    if matches!(capture.check, Check::Finished) {
        return;
    }
    if matches!(capture.check, Check::Leave) {
        assert!(take.is_none() && sled.is_empty() && ui.is_active);
        assert!(
            matches!(&*optics,Projection::Perspective(p) if (p.fov-crate::live::navigation::FOV).abs()<0.0001)
        );
        if hero.is_empty() {
            return;
        }
        assert!(hero.single().unwrap().translation.distance(MARK) > 4.);
        assert!(!build.is_open && game.sessions_completed == 0);
        game.ledger.verify_cash(game.cash).unwrap();
        println!(
            "Verified Frostpeak takeoff. {} stills, {} frames. Mallard rode out. Pause, step, replay and return to play passed.",
            capture.saved,
            film.frames() / capture.samples
        );
        capture.check = Check::Finished;
        exit.write(AppExit::Success);
        return;
    }
    let take = take.expect("rehearsal ended early");
    if !take.ready() || take.frame <= WARM {
        return;
    }
    match capture.check {
        Check::Pause(t) => {
            assert!(take.frozen && (t - take.time).abs() < 1e-5);
            capture.check = Check::Step(t);
            return;
        }
        Check::Step(t) => {
            assert!(take.frozen && (t - take.time - 1. / 30.).abs() < 1e-5);
            capture.check = Check::Restart;
            return;
        }
        Check::Restart => {
            assert!(!take.frozen && take.time >= capture.start && take.time < capture.start + 0.12);
            capture.check = Check::Leave;
            return;
        }
        _ => {}
    }
    let f = take.frame - WARM - 1;
    if (25.72..28.085).contains(&take.time) && take.bill() > 0.28 {
        assert!(
            bills
                .iter()
                .any(
                    |(at, _)| (at.rotation.angle_between(Quat::IDENTITY) - 0.219 * take.bill())
                        .abs()
                        < 0.001
                ),
            "the active host needs an articulated lower bill"
        );
    }
    let (&show, body) = sled.single().expect("single stunt sled");
    assert_eq!(show != Visibility::Hidden, take.time >= CUT);
    if take.time >= CUT {
        let rider = hero.single().expect("missing rider");
        assert!(rider.translation.distance(body.translation) < 0.001);
        assert!(rider.back().dot(*body.forward()) > 0.999);
    }
    assert!(
        !build.is_open && game.sessions_completed == 0,
        "rehearsal opened the site"
    );
    if capture.movie {
        if f < capture.frames * capture.samples {
            film.frame(&mut commands);
            return;
        }
        if !film.complete() {
            return;
        }
        assert_eq!(film.frames(), capture.frames * capture.samples);
    } else if let Some(&(_, name)) = capture.keys.get(f / HOLD) {
        if f % HOLD == HOLD - 1 {
            commands
                .spawn(Screenshot::image(capture.target.clone()))
                .observe(save_still("frostpeak", format!("{name}.png")))
                .observe(|_: On<ScreenshotCaptured>, mut c: ResMut<Capture>| c.saved += 1);
        }
        return;
    } else if capture.saved != capture.keys.len() {
        return;
    }
    capture.check = Check::Pause(take.time);
}

// The preview lenses are set before propagation. Read the cables only
// once PostUpdate has applied the handling sample for the current key.
fn connections(take: Option<Res<Take>>, handling: Res<crate::live::handling::Handling>) {
    let Some(take) = take else {
        return;
    };
    if !take.ready() || take.frame <= WARM {
        return;
    }
    let stage = take.tour.as_ref().unwrap();
    for (index, (charger, _)) in stage.stops.iter().enumerate() {
        let green = [13.905..14., 15.83..16.][index].clone();
        if green.contains(&take.time) {
            let (_, pose) = handling
                .deployment(*charger)
                .expect("live cable missing on the close-up");
            assert_eq!(pose.indicator(), 2, "latch must confirm before the cut");
        }
    }
    for &(charger, _) in &stage.parked {
        assert!(
            handling
                .deployment(charger)
                .is_some_and(|(_, pose)| pose.indicator() == 2)
        );
    }
}
