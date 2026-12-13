//! Fixed-step native readback. Without a pipe, capture the edit points
//! and contact frames for quick iteration on the staging.
use super::*;
use crate::live::{record::Recording, verify::save_still};
use bevy::{
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use std::time::Duration;

const WARM: usize = 24;
const FRAMES: usize = 900;
const HOLD: usize = 5;
const KEYS: &[(f32, &str)] = &[
    (0.0, "quarry"),
    (0.25, "intro"),
    (0.55, "haul-road"),
    (0.842, "fly"),
    (1.103, "approach-wide"),
    (1.314, "yard"),
    (1.52, "islands"),
    (1.713, "gantry"),
    (1.888, "plaza"),
    (2.07, "hover"),
    (2.28, "glide"),
    (2.474, "reframe"),
    (2.63, "face"),
    (2.81, "arc"),
    (3.068, "settle"),
    (3.36, "quiet"),
    (4.21, "brake"),
    (5.1, "electric"),
    (5.768, "start-pan"),
    (6.143, "hey"),
    (6.50, "reverse"),
    (6.975, "pat"),
    (7.35, "minute"),
    (7.72, "wide"),
    (7.75, "reverse-wide"),
    (7.89, "tyre"),
    (8.181, "before-hit"),
    (8.42, "approach"),
    (8.624, "break"),
    (8.978, "crunch"),
    (9.02, "crease"),
    (9.20, "passing"),
    (9.36, "roll"),
    (9.55, "reply"),
    (9.82, "now"),
    (10.13, "reaction"),
    (10.32, "end-reply"),
    (10.352, "operator"),
    (10.671, "nod"),
    (10.958, "return"),
    (11.08, "cut"),
    (12.61, "walk"),
    (14.08, "hook"),
    (15.216, "slide"),
    (15.577, "type"),
    (16.22, "monitor"),
    (16.71, "stairs"),
    (18.01, "maintenance"),
    (19.24, "pass"),
    (19.762, "grow"),
    (19.984, "reach"),
    (20.231, "grasp"),
    (20.455, "stand"),
    (20.741, "upright"),
    (20.879, "pivot"),
    (20.97, "aisle"),
    (21.105, "cross"),
    (21.238, "doorway"),
    (21.487, "left"),
    (21.891, "reveal"),
    (22.052, "push"),
    (22.248, "swing"),
    (22.372, "open"),
    (22.504, "drop"),
    (22.672, "heel"),
    (22.748, "bank"),
    (22.833, "land"),
    (22.976, "stone"),
    (23.104, "gap"),
    (23.141, "impact"),
    (23.228, "desk"),
    (23.319, "metal"),
    (23.375, "post"),
    (23.523, "roof"),
    (23.731, "frame"),
    (23.919, "out"),
    (24.061, "papers"),
    (24.12, "headset"),
    (24.45, "coffee"),
    (24.874, "wheels"),
    (25.11, "shoulder"),
    (25.335, "lift"),
    (25.57, "touch"),
    (25.82, "brush"),
    (26.12, "lower"),
    (26.72, "punchline"),
    (26.97, "hand"),
    (27.51, "socket"),
    (27.846, "seat"),
    (28.071, "click"),
    (28.37, "latch"),
    (28.58, "chair"),
    (28.81, "swivel"),
    (29.132, "turn"),
    (29.372, "fall"),
    (29.542, "clap"),
    (29.85, "end"),
];

#[derive(Resource, Default)]
pub(super) struct Capture {
    target: Handle<Image>,
    film: bool,
    stills: usize,
    ticks: usize,
    samples: usize,
    animated: bool,
    answered: bool,
    complete: bool,
}

impl Capture {
    pub(super) fn seconds(&self, n: usize) -> f32 {
        let f = n.saturating_sub(WARM);
        if self.film {
            // Scene time within a 180 degree shutter. Integrating a set
            // of real subframes lets wheels, cables and dust blur naturally.
            let i = f.min(FRAMES * self.samples - 1);
            let fraction = ((i % self.samples) as f32 + 0.5) / self.samples as f32;
            ((i / self.samples) as f32 + 0.5 * fraction) / 30.
        } else {
            KEYS[(f / HOLD).min(KEYS.len() - 1)].0
        }
    }
}

pub(super) fn install(app: &mut App) {
    let uhd = std::env::var("KW_FILM_UHD").is_ok_and(|v| v == "1");
    let size = if uhd {
        UVec2::new(3840, 2160)
    } else {
        UVec2::new(1920, 1080)
    };
    let samples = std::env::var("KW_FILM_SAMPLES")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(1);
    assert!((1..=8).contains(&samples));
    // The device scale of the desktop may change after Winit creates
    // a hidden window. Render all takes directly into a physical image.
    let film = std::env::var_os("KW_TOUR_FRAMES").is_some();
    let size = if uhd || film {
        size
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
    Recording::install_at(app, "KW_TOUR_FRAMES", size, Some(target.clone()));
    app.insert_resource(Capture {
        target,
        film,
        samples,
        ..default()
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / (30. * samples as f64),
    )))
    .add_systems(
        PostUpdate,
        record
            .after(super::view)
            .before(bevy::camera::CameraUpdateSystems),
    );
}

#[allow(clippy::too_many_arguments)]
fn record(
    mut lens: Single<&mut bevy::camera::RenderTarget, With<Orbit>>,
    mut commands: Commands,
    take: Res<Take>,
    mut capture: ResMut<Capture>,
    jaws: Query<&bevy::mesh::morph::MeshMorphWeights, With<crate::live::operators::AntMouth>>,
    replies: Query<&bevy::mesh::morph::MeshMorphWeights, With<set::pat::Jaw>>,
    mut movie: ResMut<Recording>,
    mut exit: MessageWriter<AppExit>,
    game: Res<GameState>,
    build: Res<BuildState>,
    chargers: Query<&Charger>,
) {
    if capture.complete {
        return;
    }
    if !capture.animated
        && jaws
            .iter()
            .any(|v| crate::live::models::weights(v).iter().sum::<f32>() > 0.18)
    {
        capture.animated = true;
    }
    if replies
        .iter()
        .any(|v| crate::live::models::weights(v).iter().sum::<f32>() > 0.1)
    {
        capture.answered = true;
        assert!(
            jaws.iter()
                .all(|v| crate::live::models::weights(v) == [0., 0.]),
            "Ant is mouthing Pat's reply"
        );
    }
    if capture.ticks == 0 {
        **lens = capture.target.clone().into();
    }
    capture.ticks += 1;
    assert!(
        capture.ticks < 1000 + FRAMES * capture.samples,
        "Could not capture Dirtworks"
    );
    if !take.running() || take.frame <= WARM {
        return;
    }
    let f = take.frame - WARM - 1;
    if f == 0 {
        // The closing badge describes the actual unit behind Ant. Verify
        // the purchase before spending a full take on the wrong machine.
        let (entity, _) = take.outlet.as_ref().expect("missing closing bay");
        let unit = chargers
            .get(*entity)
            .expect("closing dispenser was removed");
        assert_eq!(
            unit.lead_set().a,
            kilowatt_tycoon::components::ConnectorStandard::Mcs
        );
        assert_eq!(
            unit.rated_power_kw, 1000.,
            "MCS badge must match the nameplate"
        );
    }
    assert!(
        !build.is_open && game.sessions_completed == 0,
        "the rehearsal opened the site"
    );
    if capture.film {
        if f < FRAMES * capture.samples {
            movie.frame(&mut commands);
            if f.is_multiple_of(30 * capture.samples) {
                println!("Dirtworks take {}/{FRAMES}", f / capture.samples);
            }
            return;
        }
        if !movie.complete() {
            return;
        }
        assert_eq!(movie.frames(), FRAMES * capture.samples);
    } else if let Some(&(_, name)) = KEYS.get(f / HOLD) {
        if f % HOLD == HOLD - 1 {
            commands
                .spawn(Screenshot::image(capture.target.clone()))
                .observe(save_still("incident", format!("{name}.png")))
                .observe(|_: On<ScreenshotCaptured>, mut c: ResMut<Capture>| c.stills += 1);
        }
        return;
    } else if capture.stills < KEYS.len() {
        return;
    }
    capture.complete = true;
    assert!(capture.animated, "Ant's voice did not animate the jaw");
    assert!(capture.answered, "Pat did not answer");
    let contact = take.handoff().expect("ending has a handoff");
    assert!(contact.stationed(), "Ant did not finish the connection");
    game.ledger.verify_cash(game.cash).unwrap();
    println!(
        "Verified Dirtworks rehearsal, {} story frames, {} movie frames. Charging plug seated, company unchanged.",
        capture.stills,
        movie.frames() / capture.samples
    );
    exit.write(AppExit::Success);
}
