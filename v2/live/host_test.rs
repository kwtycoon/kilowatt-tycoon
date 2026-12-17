//! Offline camera and entrance regression. Run with --3d --verify-3d --verify-host.
use super::super::{deck::Action, locations::Destination, photo, record::Recording};
use super::*;
use bevy::{
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    time::TimeUpdateStrategy,
};
use kilowatt_tycoon::resources::{
    EnvironmentState, GameClock, SiteArchetype, TutorialState, WeatherType,
};
use std::time::Duration;

#[path = "mallard_test.rs"]
mod mallard;

// Keep the solo and group hours with their entrance so a new stop also
// has a lighting setup. Only the first three stops appear in the reel.
const STOPS: [(SiteArchetype, CharacterKind, [f32; 2]); 6] = [
    (
        SiteArchetype::ParkingLot,
        CharacterKind::Mallard,
        [21., 16.4],
    ),
    (
        SiteArchetype::GasStation,
        CharacterKind::Raccoon,
        [16.1, 18.6],
    ),
    (SiteArchetype::FleetDepot, CharacterKind::Ant, [18.4, 14.8]),
    (
        SiteArchetype::ScooterHub,
        CharacterKind::Mallard,
        [14.5, 21.],
    ),
    (SiteArchetype::Marina, CharacterKind::Raccoon, [9.2, 16.5]),
    (SiteArchetype::Dirtworks, CharacterKind::Ant, [10.2, 17.3]),
];

#[derive(Resource, Default)]
struct Tour {
    site: usize,
    frame: usize,
    ticks: usize,
    before: Option<Orbit>,
    written: usize,
    held: usize,
    detail: usize,
}

const HOST_FRAMES: usize = 84;
const GROUP_FRAMES: usize = 90;
const DETAIL_FRAMES: usize = 28;
const SHOTS: [(Shot, &str); 5] = [
    (Shot::Face, "face"),
    (Shot::Hands, "hands"),
    (Shot::Detail, "detail"),
    (Shot::Shoes, "shoes"),
    (Shot::Full, "full"),
];

pub(super) fn install(app: &mut App) {
    Recording::install(app);
    if std::env::args().any(|s| s == "--verify-mallard") {
        mallard::install(app);
        return;
    }
    let fps = if app.world().resource::<Recording>().active() {
        30.
    } else {
        24.
    };
    app.init_resource::<Tour>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1. / fps,
        )))
        .add_systems(OnEnter(AppState::Loading), setup)
        .add_systems(Update, drive.before(photo::toggle))
        .add_systems(Last, inspect);
}

fn setup(mut profile: ResMut<PlayerProfile>, mut tutorial: ResMut<TutorialState>) {
    tutorial.skip();
    profile.character = Some(STOPS[0].1);
    profile.name = "Avery".into();
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut tour: ResMut<Tour>,
    movie: Res<Recording>,
    mut clock: ResMut<GameClock>,
    mut weather: ResMut<EnvironmentState>,
    state: Res<State<AppState>>,
    hosts: Query<&Transform, With<Host>>,
    mut profile: ResMut<PlayerProfile>,
    mode: Res<ViewMode>,
    projection: WorldProjection,
    mut pointer: ResMut<GamePointer>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    orbit: Single<&Orbit>,
    mut buttons: Query<(
        &mut Interaction,
        &ComputedNode,
        Option<&Action>,
        Option<&Destination>,
        Has<photo::GroupButton>,
        Has<photo::PhotoButton>,
    )>,
) {
    tour.ticks += 1;
    assert!(
        tour.ticks < 2000,
        "host tour stalled at map {} frame {}",
        tour.site,
        tour.frame
    );
    if *state.get() != AppState::Playing || tour.site == STOPS.len() {
        return;
    }
    let (map, kind, [solo, group]) = STOPS[tour.site];
    *pointer = GamePointer::default();
    for key in [
        KeyCode::KeyO,
        KeyCode::KeyG,
        KeyCode::KeyC,
        KeyCode::Escape,
        KeyCode::F8,
        KeyCode::F6,
    ] {
        keys.release(key);
    }
    for (mut press, ..) in &mut buttons {
        press.set_if_neq(Interaction::None);
    }
    // Wait for asynchronous GLB loading before starting the camera move.
    if tour.frame == 21 && hosts.is_empty() {
        return;
    }
    // Hold the normal photo view through the greeting on the three unique
    // hosts. The controls and checks below then continue unchanged.
    let film = movie.active() && tour.site < 3;
    if film && tour.frame == 41 && tour.held < HOST_FRAMES {
        tour.held += 1;
        return;
    }
    if tour.frame == 61 && tour.detail < DETAIL_FRAMES * SHOTS.len() {
        if tour.detail.is_multiple_of(DETAIL_FRAMES) {
            keys.press(KeyCode::KeyC);
        }
        tour.detail += 1;
        return;
    }
    if movie.active()
        && tour.site == 0
        && tour.frame == 68
        && tour.held < HOST_FRAMES + GROUP_FRAMES
    {
        tour.held += 1;
        return;
    }
    tour.frame += 1;
    match tour.frame {
        1 => profile.character = Some(kind),
        5 | 9 | 13 if tour.site > 0 => {
            let mut hits = 0;
            for (mut press, layout, action, station, ..) in &mut buttons {
                let target = if tour.frame == 5 {
                    action == Some(&Action::Sites) && station.is_none()
                } else {
                    station.is_some_and(|s| s.0 == map)
                };
                if target && layout.size().min_element() > 0. {
                    *press = Interaction::Pressed;
                    hits += 1;
                }
            }
            assert_eq!(
                hits, 1,
                "expected one available destination on {map:?} at frame {}",
                tour.frame
            );
        }
        // Keep the real solar rig active for both daylight and night portraits.
        17 | 64 => {
            clock.game_time = if tour.frame == 17 { solo } else { group } * 3600.;
            weather.current_weather = WeatherType::Sunny;
        }
        22 => {
            assert!(!mode.locations);
            tour.before = Some(**orbit);
            if tour.site == 1 {
                let view = projection.active().unwrap();
                let p = view
                    .site
                    .unwrap()
                    .world(hosts.single().unwrap().translation);
                pointer.screen_position = Some(view.screen(p.extend(0.), 1.).unwrap());
                pointer.just_pressed = true;
            } else {
                keys.press(KeyCode::KeyO);
            }
        }
        41 | 42 if film => keys.press(KeyCode::F8),
        53 if tour.site == 2 => {
            let (mut press, ..) = buttons
                .iter_mut()
                .find(|(_, layout, _, _, _, portrait)| {
                    *portrait && layout.size().min_element() > 0.
                })
                .expect("missing Portrait button");
            *press = Interaction::Pressed;
        }
        53 | 63 => keys.press(KeyCode::F8),
        66 if tour.site.is_multiple_of(2) => keys.press(KeyCode::KeyG),
        66 => {
            let (mut press, layout, ..) = buttons
                .iter_mut()
                .find(|(_, _, _, _, group, _)| *group)
                .expect("missing Group photo button");
            assert!(layout.size().min_element() > 0.);
            *press = Interaction::Pressed;
        }
        95 => keys.press(if tour.site.is_multiple_of(2) {
            KeyCode::KeyG
        } else {
            KeyCode::Escape
        }),
        99 => keys.press(if tour.site.is_multiple_of(2) {
            KeyCode::Escape
        } else {
            KeyCode::KeyO
        }),
        127 | 129 if tour.site == 3 => keys.press(KeyCode::F6),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn inspect(
    mut tour: ResMut<Tour>,
    mut movie: ResMut<Recording>,
    mut commands: Commands,
    sites: Res<MultiSiteManager>,
    camera: Res<VisitCamera>,
    orbit: Single<&Orbit>,
    mode: Res<ViewMode>,
    projection: WorldProjection,
    hosts: Query<(Entity, &Host, &Transform)>,
    guests: Query<(Entity, &GlobalTransform), With<Guest>>,
    children: Query<&Children>,
    meshes: Query<&ViewVisibility, (With<Mesh3d>, Without<NotShadowCaster>)>,
    (captions, lights): (Query<(), With<Caption>>, Query<(), With<PortraitLight>>),
    hud: Single<&Camera, With<IsDefaultUiCamera>>,
    lens: Single<&DepthOfField, With<Orbit>>,
    mut exit: MessageWriter<AppExit>,
) {
    if tour.site == STOPS.len() {
        if tour.written == (3 + SHOTS.len()) * STOPS.len() && movie.complete() {
            assert!(
                !movie.active()
                    || movie.frames()
                        == 3 * HOST_FRAMES + GROUP_FRAMES + DETAIL_FRAMES * SHOTS.len()
            );
            println!(
                "Verified all six entrances, three operators, O and pointer focus, solo portraits, 30 detail shots, group photos, Escape, camera return and F6."
            );
            exit.write(AppExit::Success);
        }
        return;
    }
    let (map, kind, _) = STOPS[tour.site];
    match tour.frame {
        41 if tour.held > 0 => {
            assert!(mode.photo.is_some() && !hud.is_active);
            movie.frame(&mut commands);
        }
        61 if tour.detail > 0 => {
            let (shot, label) = SHOTS[(tour.detail - 1) / DETAIL_FRAMES];
            assert_eq!(mode.portrait, Some(shot));
            assert_eq!(lights.iter().count(), 1);
            assert!(mode.photo.is_some() && !mode.group_photo && !hud.is_active);
            let frame = if tour.site < 3 && kind == CharacterKind::Ant {
                movie.frame_entity(&mut commands)
            } else {
                None
            };
            if tour.detail.is_multiple_of(DETAIL_FRAMES) {
                let (_, host, pose) = hosts.single().unwrap();
                let aspect = hud.logical_target_size().map_or(1.6, |s| s.x / s.y.max(1.));
                let expected = host.compose(pose, shot, orbit.fit, aspect);
                assert!(orbit.focus.distance(expected.focus) < 0.009);
                assert!((lens.focal_distance - expected.distance).abs() < 0.012);
                let entity =
                    frame.unwrap_or_else(|| commands.spawn(Screenshot::primary_window()).id());
                commands
                    .entity(entity)
                    .observe(crate::live::verify::save_still(
                        "",
                        format!("host-{label}-{}.png", tour.site + 1),
                    ))
                    .observe(|_: On<ScreenshotCaptured>, mut tour: ResMut<Tour>| tour.written += 1);
            }
        }
        68 if tour.site == 0 && tour.held > HOST_FRAMES => {
            assert!(mode.group_photo && mode.photo.is_some() && !hud.is_active);
            movie.frame(&mut commands);
        }
        50 | 60 | 90 => {
            let photo = tour.frame != 50;
            let group = tour.frame == 90;
            let site = sites.active_site().unwrap();
            let (id, host, transform) = hosts.single().expect("one active operator");
            assert_eq!((site.archetype, host.site, host.kind), (map, site.id, kind));
            assert!(transform.translation.x < -2. * site.grid.width as f32 - 1.);
            assert_eq!(mode.photo.is_some(), photo);
            assert_eq!(mode.group_photo, group);
            assert!((3.75..4.05).contains(&lens.focal_distance));
            assert_eq!(hud.is_active, !photo);
            assert_eq!(captions.iter().count(), usize::from(!photo));
            // Dirtworks has level gravel up to the gate. The other
            // entrances have a 13 cm kerb under the whole group.
            let ground = if map == SiteArchetype::Dirtworks {
                0.
            } else {
                PAVEMENT
            };
            assert_eq!(transform.translation.y, ground);
            assert!(camera.prior.is_some());
            let visible = children
                .iter_descendants(id)
                .filter(|&e| meshes.get(e).is_ok_and(|m| m.get()))
                .count();
            assert!(visible >= 20, "missing host mesh parts on {map:?}");
            let view = projection.active().expect("host camera");
            let rect = view.playable_rect().unwrap();
            assert_eq!(guests.iter().count(), if group { 2 } else { 0 });
            for (guest, pose) in &guests {
                assert!(
                    children
                        .iter_descendants(guest)
                        .filter(|&e| meshes.get(e).is_ok_and(|m| m.get()))
                        .count()
                        >= 20
                );
                let world = view.site.unwrap().world(pose.translation());
                for h in [ground, ground + 1.80] {
                    let at = view.screen(world.extend(0.), h).unwrap();
                    assert!(
                        rect.contains(at) && (at.x - rect.center().x).abs() > rect.width() * 0.2
                    );
                }
            }
            let world = view.site.unwrap().world(transform.translation);
            let at = |height| view.screen(world.extend(0.), height).unwrap();
            let feet = at(ground);
            let head = at(ground + 1.80);
            assert!(rect.contains(feet) && rect.contains(head));
            assert!((feet.y - head.y) > 0.58 * rect.height());
            assert!(at(ground + 0.94).distance(rect.center()) < 0.04 * rect.height());
            let label = if group {
                "group-photo"
            } else if photo {
                "host-photo"
            } else {
                "host"
            };
            commands
                .spawn(Screenshot::primary_window())
                .observe(crate::live::verify::save_still(
                    "",
                    format!("{label}-{}.png", tour.site + 1),
                ))
                .observe(|_: On<ScreenshotCaptured>, mut tour: ResMut<Tour>| tour.written += 1);
            println!(
                "{map:?} {kind:?} visible in {visible} primitives, feet {feet:?} head {head:?}"
            );
        }
        64 | 97 => {
            assert!(mode.photo.is_none() && camera.prior.is_some() && !captions.is_empty());
            assert!(!mode.group_photo && mode.portrait.is_none() && guests.is_empty());
            assert!(lights.is_empty());
        }
        124 => {
            let prior = tour.before.take().unwrap();
            assert!(captions.is_empty() && camera.prior.is_none());
            assert!(orbit.focus.distance(prior.focus) < 0.01);
            assert!((orbit.distance - prior.distance).abs() < 0.01);
            assert!((orbit.pitch - prior.pitch).abs() < 0.001);
            assert!((orbit.yaw - prior.yaw).abs() < 0.001);
        }
        128 if tour.site == 3 => assert!(mode.flat && hosts.is_empty()),
        132 => {
            assert!(!mode.flat && hosts.single().is_ok());
            tour.site += 1;
            tour.frame = 0;
            tour.held = 0;
            tour.detail = 0;
        }
        _ => {}
    }
}
