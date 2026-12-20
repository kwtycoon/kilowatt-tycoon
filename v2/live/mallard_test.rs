//! Film one continuous portrait move with the actual operator, camera,
//! lights and station. A stationary render cannot reveal highlights that
//! flash across the crown when moving from broadside to the front.
use super::*;
use crate::live::operators::Vane;
use bevy::camera::visibility::{VisibilityRange, VisibleEntityRanges};

#[derive(Resource, Default)]
struct Turn {
    ticks: usize,
    elapsed: usize,
    saved: usize,
    target: Handle<Image>,
}

const FRAMES: usize = 390;
const PREROLL: usize = 60;
const STILL: &[(usize, &str)] = &[
    (0, "profile"),
    (64, "cheeks"),
    (132, "front"),
    (198, "bill"),
    (256, "crown"),
    (314, "lapels"),
    (388, "full"),
];

pub(super) fn install(app: &mut App) {
    // A hidden window can return solid black on Metal. Use one physical
    // render target for both stills and the moving portrait.
    let size = UVec2::new(1920, 1080);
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
    app.insert_resource(Turn {
        target,
        ..default()
    })
    .add_systems(
        PostStartup,
        |mut lens: Single<&mut bevy::camera::RenderTarget, With<Orbit>>, tour: Res<Turn>| {
            **lens = tour.target.clone().into();
        },
    )
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .add_systems(OnEnter(AppState::Loading), setup)
    .add_systems(Update, turn.before(photo::toggle))
    .add_systems(Last, capture);
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[allow(clippy::too_many_arguments)]
fn turn(
    mut tour: ResMut<Turn>,
    mut clock: ResMut<GameClock>,
    mut environment: ResMut<EnvironmentState>,
    state: Res<State<AppState>>,
    hosts: Query<(&Host, &Transform)>,
    mut mode: ResMut<ViewMode>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut orbit: Single<&mut Orbit>,
    film: Res<Recording>,
) {
    tour.ticks += 1;
    assert!(
        tour.ticks < 1200,
        "Mallard portrait stalled at {}",
        tour.elapsed
    );
    if *state.get() != AppState::Playing {
        return;
    }
    let Ok((host, root)) = hosts.single() else {
        return;
    };
    assert_eq!(host.kind, CharacterKind::Mallard);
    clock.game_time = 16.35 * 3600.;
    environment.weather.current_weather = WeatherType::Sunny;
    keys.release(KeyCode::KeyO);
    keys.release(KeyCode::F8);
    tour.elapsed += if !film.active() && tour.elapsed >= PREROLL {
        2
    } else {
        1
    };
    match tour.elapsed {
        5 => keys.press(KeyCode::KeyO),
        27 => keys.press(KeyCode::F8),
        40.. => {
            assert!(mode.portrait.is_some());
            mode.focus = None;
            let f = tour.elapsed.saturating_sub(PREROLL) as f32;
            let angle = -1.23 + 2.29 * ease(f / 259. + 0.015) - 1.46 * ease((f - 253.) / 143.);
            let wide = ease((f - 257.) / 131.);
            let detail = (f / 257. * std::f32::consts::PI).sin().max(0.);
            let eye = vec3(0., 1.629 + 0.018 * detail, 0.095 + 0.025 * detail);
            orbit.focus = root.transform_point(eye.lerp(vec3(0., 0.929, 0.), wide));
            orbit.yaw = root.rotation.to_euler(EulerRot::YXZ).0 + angle;
            orbit.pitch = 0.056 + 0.092 * detail + 0.081 * wide
                - 0.168 * ease((f - 128.) / 64.) * (1. - wide);
            orbit.distance = (0.71 - 0.105 * detail).lerp(3.82, wide);
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn capture(
    tour: Res<Turn>,
    mut movie: ResMut<Recording>,
    mut commands: Commands,
    visit: Res<VisitCamera>,
    vane: Query<(&ViewVisibility, &MeshMaterial3d<Vane>)>,
    webs: Query<Entity, (With<VisibilityRange>, With<MeshMaterial3d<Vane>>)>,
    ranges: Res<VisibleEntityRanges>,
    view: Single<Entity, With<Orbit>>,
    lens: Single<(&DepthOfField, &Orbit)>,
    hud: Single<&Camera, With<IsDefaultUiCamera>>,
    mut exit: MessageWriter<AppExit>,
) {
    if tour.elapsed == 4 || tour.elapsed == PREROLL {
        // Use Bevy's per-camera visibility results. A portrait light or
        // shadow frustum can still see a mesh the player cannot.
        assert_eq!(webs.iter().count(), 6, "expected six feather meshes");
        let drawn = webs
            .iter()
            .filter(|&id| ranges.entity_is_in_range_of_view(id, *view))
            .count();
        assert_eq!(
            drawn,
            if tour.elapsed == 4 { 0 } else { 6 },
            "unexpected feather detail at {} m",
            lens.1.distance
        );
    }
    if tour.elapsed < PREROLL {
        return;
    }
    let f = tour.elapsed - PREROLL;
    if f >= FRAMES {
        if tour.saved == STILL.len() && movie.complete() {
            assert!(!movie.active() || movie.frames() == FRAMES);
            println!(
                "Verified Mallard portrait, moving camera, feather distance culling, directional materials, seven stills, bill and full figure."
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    assert!(visit.meeting() && !hud.is_active);
    let frame = movie.frame_entity(&mut commands);
    if let Some((_, label)) = STILL.iter().find(|(n, _)| *n == f) {
        let materials: std::collections::HashSet<_> = vane
            .iter()
            .filter(|(v, _)| v.get())
            .map(|(_, m)| m.0.id())
            .collect();
        assert_eq!(
            materials.len(),
            6,
            "crown or cheeks unavailable at frame {f}"
        );
        assert!((lens.0.focal_distance - lens.1.distance).abs() < 0.012);
        let id =
            frame.unwrap_or_else(|| commands.spawn(Screenshot::image(tour.target.clone())).id());
        commands
            .entity(id)
            .observe(crate::live::verify::save_still(
                "mallard",
                format!("{label}.png"),
            ))
            .observe(
                move |shot: On<ScreenshotCaptured>, mut tour: ResMut<Turn>| {
                    let pixels = shot.image.data.as_deref().expect("portrait readback");
                    let (rgba, remainder) = pixels.as_chunks::<4>();
                    assert!(remainder.is_empty(), "incomplete pixel at {label}");
                    assert!(
                        rgba.iter()
                            .step_by(97)
                            .any(|p| p[1].abs_diff(pixels[1]) > 24),
                        "empty Mallard portrait at {label}"
                    );
                    tour.saved += 1;
                },
            );
    }
}
