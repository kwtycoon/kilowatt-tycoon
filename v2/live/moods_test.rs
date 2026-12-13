//! Compare driver reactions and equipment alerts in one reproducible live lot.
use super::{Run, drive, record::Recording};
use crate::live::{
    Orbit, Scene, effects::MarkerAreas, input::SiteProjection, photo, preview, sync_camera,
};
use bevy::{prelude::*, render::view::screenshot::Screenshot, time::TimeUpdateStrategy};
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, Driver, DriverMood, DriverState, FaultType, VehicleType},
    resources::{GameClock, MultiSiteManager, SiteArchetype, SiteGrid},
    states::AppState,
};
use std::{f32::consts::FRAC_PI_2, time::Duration};

#[derive(Resource)]
struct Capture(Handle<Image>);

fn target(app: &mut App) {
    // Hidden Metal windows can return solid black. Render directly to
    // the same image for both stills and the moving camera.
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
    app.insert_resource(Capture(target));
}

pub(super) fn install(app: &mut App) {
    target(app);
    app.add_systems(Update, stage.after(drive).before(photo::toggle));
}

#[allow(clippy::too_many_arguments)]
fn stage(
    run: Res<Run>,
    capture: Res<Capture>,
    mut commands: Commands,
    mut frame: Local<usize>,
    mut clock: ResMut<GameClock>,
    mut timing: ResMut<TimeUpdateStrategy>,
    sites: Res<MultiSiteManager>,
    mut camera: Single<(&mut Orbit, &SiteProjection, &mut bevy::camera::RenderTarget)>,
    mut drivers: Query<(&mut Driver, &mut Transform)>,
    mut chargers: Query<&mut Charger>,
    mut recording: ResMut<Recording>,
    mut exit: MessageWriter<AppExit>,
) {
    if !run.capture {
        return;
    }
    *frame += 1;
    let f = *frame;
    let site = sites.active_site().unwrap();
    let (orbit, projection, target) = &mut *camera;
    let world = |x, y| SiteGrid::grid_to_world(x, y) + site.world_offset();
    let point = |x, y| projection.scene(world(x, y), 0.);
    let lane = |x| SiteGrid::grid_to_world(x, 7).lerp(SiteGrid::grid_to_world(x, 6), 0.52);
    let aim = |orbit: &mut Orbit, focus, distance, yaw, pitch| {
        orbit.focus = focus;
        orbit.distance = distance;
        orbit.yaw = yaw;
        orbit.pitch = pitch;
    };
    if f == 1 {
        **target = capture.0.clone().into();
        *timing = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1. / 30.));
        clock.game_time = 16.3 * 3600.;
        for (mut d, _) in &mut drivers {
            d.mood = match d.id.as_str() {
                "local-6-9" => DriverMood::Happy,
                "local-8-9" => DriverMood::Impatient,
                "local-10-9" => DriverMood::Angry,
                _ => DriverMood::Neutral,
            };
        }
        for mut c in &mut chargers {
            if c.grid_position == Some((4, 9)) {
                c.current_fault = Some(FaultType::GroundFault);
                c.fault_discovered = true;
            }
        }
    }
    let row = (point(6, 9) + point(8, 8)) * 0.5;
    match f {
        1 => aim(orbit, row + vec3(0., 1., 0.), 47., -0.21, 0.67),
        25 => aim(orbit, row + vec3(0., 1., 0.), 30., -0.21, 0.50),
        47 => {
            aim(orbit, row + vec3(0., 0.85, 3.), 30., -0.13, 0.59);
            commands.spawn((
                Driver {
                    id: "lane".into(),
                    vehicle_type: VehicleType::Sedan,
                    state: DriverState::Leaving,
                    mood: DriverMood::Happy,
                    ..default()
                },
                BelongsToSite::new(site.id),
                ChildOf(site.root_entity.unwrap()),
                Transform::from_translation(lane(3).extend(2.5))
                    .with_rotation(Quat::from_rotation_z(-FRAC_PI_2)),
                Visibility::Inherited,
            ));
        }
        _ => {}
    }
    if f > 47 {
        let t = ((f - 47) as f32 / 155.).min(1.);
        // One continuous sunset, including the instant the trails die out.
        let dusk = ((f as f32 - 112.) / 110.).clamp(0., 1.);
        clock.game_time = (16.3 + 3.95 * dusk * dusk * (3. - 2. * dusk)) * 3600.;
        for (mut d, mut tr) in &mut drivers {
            if d.id == "lane" {
                tr.translation = lane(3).lerp(lane(11), t).extend(2.5);
                if f == 118 {
                    d.mood = DriverMood::Impatient;
                } else if f == 151 {
                    d.mood = DriverMood::Angry;
                }
            }
        }
    }
    let still = match f {
        21 => Some("overview"),
        43 => Some("faces"),
        89 => Some("arrival"),
        139 => Some("waiting"),
        180 => Some("departure"),
        240 => Some("night"),
        _ => None,
    };
    let video = recording.active() && (55..=246).contains(&f);
    if let Some(still) = still {
        let target = if video {
            recording.frame_entity(&mut commands).unwrap()
        } else {
            commands.spawn(Screenshot::image(capture.0.clone())).id()
        };
        save(&mut commands, target, still, "");
    } else if video {
        recording.frame(&mut commands);
    }
    if f >= 258 && recording.complete() {
        println!("Verified driver and charger markers");
        exit.write(AppExit::Success);
    }
}

fn save(commands: &mut Commands, target: Entity, still: &'static str, suffix: &str) {
    commands
        .entity(target)
        .observe(
            move |s: On<bevy::render::view::screenshot::ScreenshotCaptured>| {
                let pixels = s.image.data.as_deref().expect("frame pixels");
                assert!(
                    pixels.as_chunks::<4>().0.iter().any(|p| p[1] > 48),
                    "blank {still} frame"
                );
            },
        )
        .observe(super::save_still("moods", format!("{still}{suffix}.png")));
}

#[derive(Resource)]
struct Fleet {
    frame: usize,
    drivers: Vec<(Entity, Vec2)>,
    expected: SiteArchetype,
    saved: usize,
}

pub(super) fn install_fleet(app: &mut App) -> bool {
    use SiteArchetype::*;
    let Some((_, site)) = [
        ("verify-moods-snow", Frostpeak),
        ("verify-moods-quarry", Dirtworks),
        ("verify-moods-water", Marina),
        ("verify-moods-road", FleetDepot),
    ]
    .into_iter()
    .find(|(key, _)| preview::option(key)) else {
        return false;
    };
    preview::inspection_lot(app, site);
    target(app);
    app.add_systems(Update, |mut frames: Local<u32>| {
        *frames += 1;
        assert!(*frames < 900, "fleet views did not settle");
    });
    app.insert_resource(Fleet {
        expected: site,
        drivers: Vec::new(),
        frame: 0,
        saved: 0,
    })
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )))
    .add_systems(
        PostUpdate,
        fleet
            .run_if(in_state(AppState::Playing))
            .after(sync_camera)
            .before(TransformSystems::Propagate)
            .before(bevy::camera::CameraUpdateSystems),
    );
    true
}

#[allow(clippy::too_many_arguments)]
fn fleet(
    mut commands: Commands,
    mut test: ResMut<Fleet>,
    mut clock: ResMut<GameClock>,
    sites: Res<MultiSiteManager>,
    capture: Res<Capture>,
    scene: Res<Scene>,
    markers: Res<MarkerAreas>,
    mut drivers: Query<&mut Transform, (With<Driver>, Without<Orbit>)>,
    mut recording: ResMut<Recording>,
    mut camera: Single<
        (
            &mut Camera,
            &mut Transform,
            &mut bevy::camera::RenderTarget,
            &SiteProjection,
        ),
        With<Orbit>,
    >,
    mut exit: MessageWriter<AppExit>,
) {
    use VehicleType::*;
    if !scene.active {
        return;
    }
    let site = sites.active_site().unwrap();
    assert_eq!(test.expected, site.archetype);
    let (name, rows, z, spacing, range): (&str, &[&[VehicleType]], f32, f32, f32) =
        match site.archetype {
            SiteArchetype::Dirtworks => (
                "quarry",
                &[&[HaulTruck, Excavator], &[WheelLoader, Bulldozer]],
                16.,
                10.8,
                26.,
            ),
            SiteArchetype::Frostpeak => (
                "snow",
                &[&[Snowmobile, Snowmobile, Snowmobile]],
                -1.4,
                3.7,
                14.,
            ),
            SiteArchetype::Marina => ("water", &[&[Speedboat, Speedboat]], -34., 7., 22.),
            _ => (
                "road",
                &[
                    &[Compact, Sedan, Suv, Crossover],
                    &[Scooter, Motorcycle, Tractor, Pickup],
                    &[CamperVan, Bus, Semi, Firetruck],
                ],
                -6.,
                5.8,
                28.,
            ),
        };
    // Approach for two seconds, then hold for the entire fade.
    const FRAMES: usize = 104;
    let index = test.frame / FRAMES;
    let frame = test.frame % FRAMES;
    let Some(kinds) = rows.get(index) else {
        if test.saved == 2 * rows.len() && recording.complete() {
            println!("Verified {name} fleet marker coverage");
            exit.write(AppExit::Success);
        }
        return;
    };
    test.frame += 1;
    let (cam, transform, target, projection) = &mut *camera;
    cam.sub_camera_view = None;
    let center = vec3(0., if name == "quarry" { 1.7 } else { 0.8 }, z);
    let direction = vec3(-0.28, 0.62, if name == "water" { -1. } else { 1. }).normalize();
    **transform =
        Transform::from_translation(center + direction * range).looking_at(center, Vec3::Y);
    let angle = match site.archetype {
        SiteArchetype::Marina => 0.15,
        SiteArchetype::Frostpeak => std::f32::consts::PI + 0.58,
        SiteArchetype::Dirtworks => std::f32::consts::PI + 0.46,
        _ => std::f32::consts::PI + 0.16,
    };
    let back = Quat::from_rotation_y(angle) * Vec3::Z;
    let distance = (60. - frame as f32).max(0.);
    let remaining = if distance < 12. {
        distance * distance / 24.
    } else {
        distance - 6.
    };
    let offset = projection.world(back * (remaining * 0.148)) - projection.world(Vec3::ZERO);
    if frame == 0 {
        clock.pause();
        clock.game_time = 16.1 * 3600.;
        **target = capture.0.clone().into();
        for (e, _) in test.drivers.drain(..) {
            commands.entity(e).try_despawn();
        }
        for (i, &kind) in kinds.iter().enumerate() {
            let x = (i as f32 - (kinds.len() - 1) as f32 / 2.) * spacing;
            let (front, rear, _) = crate::live::traffic::bounds(kind);
            let pos = vec3(x, 0., z) - back * ((rear + front) / 2.);
            let world = projection.world(pos) - site.world_offset();
            let id = commands
                .spawn((
                    Driver {
                        id: format!("staged-{kind:?}-{i}"),
                        vehicle_type: kind,
                        state: DriverState::Leaving,
                        mood: [DriverMood::Happy, DriverMood::Angry, DriverMood::Impatient][i % 3],
                        ..default()
                    },
                    BelongsToSite::new(site.id),
                    ChildOf(site.root_entity.unwrap()),
                    Transform::from_translation((world + offset).extend(2.))
                        .with_rotation(Quat::from_rotation_z(angle)),
                    Visibility::Inherited,
                ))
                .id();
            test.drivers.push((id, world));
        }
    } else if frame <= 60 {
        for &(id, world) in &test.drivers {
            drivers.get_mut(id).unwrap().translation = (world + offset).extend(2.);
        }
    }
    let video = recording.active() && (10..100).contains(&frame);
    if matches!(frame, 46 | 96) {
        for (&(id, _), kind) in test.drivers.iter().zip(*kinds) {
            assert!(markers.0.contains_key(&id), "missing marker on {kind:?}");
        }
        let still = if video {
            recording.frame_entity(&mut commands).unwrap()
        } else {
            commands.spawn(Screenshot::image(capture.0.clone())).id()
        };
        commands.entity(still).observe(
            |_: On<bevy::render::view::screenshot::ScreenshotCaptured>, mut test: ResMut<Fleet>| {
                test.saved += 1
            },
        );
        save(
            &mut commands,
            still,
            match name {
                "road" => ["cars", "bikes", "heavy"][index],
                "quarry" if index == 1 => "dozer",
                _ => name,
            },
            if frame == 46 { "-moving" } else { "" },
        );
    } else if video {
        recording.frame(&mut commands);
    }
}
