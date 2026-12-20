//! A seekable performance of The Off-Season at the unopened resort.
//! The rehearsal owns the camera and input until the player leaves it.
use super::*;
use crate::live::{
    Scene,
    host::Host,
    response::Dust,
    traffic::{Fork, access::Inlets, quarry::Run, sled},
};
use kilowatt_tycoon::states::AppState;
use std::f32::consts::{FRAC_PI_2, TAU};
mod controls;
mod dialogue;
mod flight;
mod snow;
mod tour;
pub(in crate::live) use tour::{hold_skis, mountain_time, presenter, shoulder, walk};
#[cfg(not(target_arch = "wasm32"))]
mod capture;

pub(in crate::live) const CUT: f32 = 28.1;
const START: f32 = 19.;
const END: f32 = 30.;
pub(in crate::live) const MARK: Vec3 = vec3(18.63, 0., 12.94);
fn full() -> bool {
    option("frostpeak=film") || option("verify-frostpeak-film")
}
pub(in crate::live) fn enabled() -> bool {
    full() || option("frostpeak=takeoff") || option("verify-frostpeak-takeoff")
}

#[derive(Resource, Default)]
pub(in crate::live) struct Take {
    pub time: f32,
    pub(in crate::live) crest: Handle<Image>,
    start: f32,
    end: f32,
    speech: dialogue::PerformanceKeys,
    tour: Option<tour::Tour>,
    stage: Option<Entity>,
    controls: Option<Entity>,
    frozen: bool,
    #[cfg(not(target_arch = "wasm32"))]
    frame: usize,
}
impl Take {
    pub(in crate::live) fn bill(&self) -> f32 {
        self.speech.sample(self.time)
    }

    pub(in crate::live) fn ready(&self) -> bool {
        self.stage.is_some()
    }
}

#[derive(SystemSet, Clone, Debug, Hash, PartialEq, Eq)]
pub(in crate::live) struct Cue;
#[derive(SystemSet, Clone, Debug, Hash, PartialEq, Eq)]
pub(in crate::live) struct Performance;

#[derive(Component)]
struct Bounce;
#[derive(Component)]
struct Getaway;

pub(in crate::live) fn install(app: &mut App) {
    tour::install(app);
    let server = app.world().resource::<AssetServer>();
    let crest = server.load(if option("lang=fr-CA") {
        "kw://v2/art/operators/duck-fr-CA.jpg"
    } else {
        "kw://v2/art/operators/duck-en.jpg"
    });
    let start = if full() { 0. } else { START };
    let end = if option("frostpeak-tag") {
        END + 3.
    } else {
        END
    };
    app.insert_resource(Take {
        time: start,
        crest,
        end,
        start,
        ..default()
    })
    .add_systems(
        PreUpdate,
        transport
            .after(bevy::input::InputSystems)
            .before(kilowatt_tycoon::helpers::pointer::update_pointer_state)
            .before(bevy::ui::UiSystems::Focus)
            .run_if(resource_exists::<Take>),
    )
    .add_systems(
        Update,
        (
            stage,
            timeline.in_set(Cue),
            position,
            drive,
            fill,
            flight::animate,
            snow::fall,
        )
            .chain()
            .run_if(in_state(AppState::Playing))
            .run_if(resource_exists::<Take>),
    )
    .add_systems(
        PostUpdate,
        view.after(crate::live::garage::ServiceCamera)
            .after(crate::live::sync_camera)
            .before(crate::live::terrain::draw)
            .before(bevy::camera::CameraUpdateSystems)
            .before(TransformSystems::Propagate)
            .run_if(resource_exists::<Take>),
    );
    // Terrain needs the rehearsal camera to decide which roofs to hide.
    // Lighting runs after terrain and sets the default focus from the orbit.
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(
        PostUpdate,
        focus
            .after(crate::live::lighting::update)
            .run_if(resource_exists::<Take>),
    );
    #[cfg(not(target_arch = "wasm32"))]
    if option("verify-frostpeak-takeoff") || option("verify-frostpeak-film") {
        capture::install(app, start, end);
    }
}

fn transport(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: controls::Pointer,
    mut commands: Commands,
    mut take: ResMut<Take>,
    hero: Query<Entity, With<Host>>,
    mut ui: Query<&mut Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
    mut optics: Single<(Entity, &mut Projection, &mut Orbit, &mut Camera)>,
) {
    if !take.ready() {
        return;
    }
    let action = pointer.read(&mut commands, &mut take, optics.0, &optics.3);
    if keys.just_pressed(KeyCode::Escape) || action == Some(controls::Action::Play) {
        take.hide_controls(&mut commands);
        if let Some(stage) = take.stage.take() {
            commands.entity(stage).try_despawn();
        }
        // Recreate the standard host without the temporary sleeve and hat.
        for actor in &hero {
            commands.entity(actor).try_despawn();
        }
        if let Ok(mut cam) = ui.single_mut() {
            cam.is_active = true;
        }
        if let Projection::Perspective(ref mut p) = *optics.1 {
            p.fov = crate::live::navigation::FOV;
        }
        *optics.2 = super::opening(optics.2.fit);
        optics.3.viewport = None;
        commands.remove_resource::<Take>();
    }
    if keys.just_pressed(KeyCode::Space) || action == Some(controls::Action::Resume) {
        take.frozen = !take.frozen;
    }
    if keys.just_pressed(KeyCode::KeyR) || action == Some(controls::Action::Replay) {
        take.time = take.start;
        take.frozen = false;
    }
    for (key, step) in [(KeyCode::ArrowLeft, -1.), (KeyCode::ArrowRight, 1.)] {
        if keys.just_pressed(key) {
            take.hide_controls(&mut commands);
            take.frozen = true;
            let jump = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                1.
            } else {
                1. / 30.
            };
            take.time = take.start
                + (take.time - take.start + step * jump).rem_euclid(take.end - take.start);
        }
    }
    if !take.frozen {
        take.hide_controls(&mut commands);
    }
    // Resetting all held keys used to lose Shift between the modifier
    // press and the next frame's arrow key.
    let held = [KeyCode::ShiftLeft, KeyCode::ShiftRight].map(|key| (key, keys.pressed(key)));
    keys.reset_all();
    for (key, down) in held {
        if down {
            keys.press(key);
        }
    }
    keys.clear();
}

#[allow(clippy::too_many_arguments)]
fn stage(
    mut commands: Commands,
    mut take: ResMut<Take>,
    scene: Res<Scene>,
    hero: Query<&Host>,
    parts: Res<Inlets>,
    mut stock: ResMut<sled::Library>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    server: Res<AssetServer>,
    setup: tour::Setup,
) {
    if take.ready() || !scene.active || hero.single().is_err() {
        return;
    }
    let Some(tour) = setup.prepare(&scene) else {
        return;
    };
    take.tour = Some(tour);
    let stage = commands
        .spawn((
            Name::new("The Off-Season"),
            Transform::IDENTITY,
            Visibility::Inherited,
        ))
        .with_children(|root| {
            root.spawn((
                Getaway,
                Dust::default(),
                Transform::IDENTITY,
                Visibility::Hidden,
            ))
            .with_children(|p| stock.spawn(&mut meshes, &parts, p, 0));
            root.spawn((
                Bounce,
                SpotLight {
                    intensity: 210000.,
                    color: Color::srgb_u8(255, 241, 220),
                    range: 3.41,
                    radius: 0.542,
                    inner_angle: 0.31,
                    outer_angle: 0.93,
                    ..default()
                },
                Transform::IDENTITY,
            ));
            if let Some(tour) = &take.tour {
                tour.build(root, &setup, &mut meshes, &mut stock, &parts);
            }
            flight::build(root, &mut meshes, &mut materials);
            snow::build(root, &mut meshes, &mut materials, &server);
        })
        .id();
    take.stage = Some(stage);
}

fn timeline(
    time: Res<Time>,
    mut take: ResMut<Take>,
    #[cfg(not(target_arch = "wasm32"))] capture: Option<Res<capture::Capture>>,
) {
    if !take.ready() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(capture) = capture
        && capture.driving()
    {
        take.time = capture.at(take.frame);
        take.frame += 1;
        return;
    }
    if !take.frozen {
        take.time = take.start
            + (take.time - take.start + time.delta_secs().min(0.12))
                .rem_euclid(take.end - take.start);
    }
}

pub(in crate::live) fn ramp(t: f32, a: f32, z: f32) -> f32 {
    let u = ((t - a) / (z - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Ease the first centimetres, then build to trail speed. Roll, front
// suspension and steering all use this same arc length, even when seeking.
pub(in crate::live) fn distance(t: f32) -> f32 {
    let dt = (t - CUT).max(0.);
    5.19 * dt * dt + 1.58 * dt
}

pub(in crate::live) fn steer(t: f32) -> f32 {
    let d = distance(t);
    0.123 * (-d * 0.34).exp() - 0.044 * (d * 0.38).sin()
}

pub(in crate::live) fn chassis(time: f32) -> (Transform, f32) {
    let d = distance(time);
    let start = ramp(time, CUT, CUT + 0.116);
    let power = start * (1. - ramp(time, CUT + 0.18, CUT + 0.64));
    let height = 0.022 + 0.014 * power + 0.011 * (d * 2.15).sin();
    let pos = vec3(-9.7 + d, height, -22.51 + 0.416 * (d * 0.296).sin());
    let yaw = -FRAC_PI_2 - 0.123 * (d * 0.296).cos();
    let q = Quat::from_euler(
        EulerRot::YXZ,
        yaw,
        0.025 * power + 0.009 * (d * 2.3).sin(),
        -0.051 * (d * 0.32).sin(),
    );
    (Transform::from_translation(pos).with_rotation(q), start)
}

fn fill(take: Res<Take>, mut lights: Query<(&mut Transform, &mut SpotLight), With<Bounce>>) {
    let t = take.time;
    for (mut light, mut lamp) in &mut lights {
        let (mark, offset) = if t < CUT {
            (
                presenter(t).translation + Vec3::Y * 1.6,
                vec3(0.87, 0.558, 1.391),
            )
        } else {
            (
                chassis(t).0.translation + vec3(0.22, 1.671, 0.),
                vec3(1.107, 0.476, 0.776),
            )
        };
        lamp.intensity = if t < CUT { 182000. } else { 97000. };
        *light = Transform::from_translation(mark + offset).looking_at(mark, Vec3::Y);
    }
}

fn position(
    take: Res<Take>,
    mut sleds: Query<(&mut Transform, &mut Visibility, &mut Dust), With<Getaway>>,
) {
    let t = take.time;
    for (mut at, mut vis, mut dust) in &mut sleds {
        dust.clear();
        if t < CUT {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        *at = chassis(t).0;
        dust.powder(t, 53, chassis);
    }
}

#[allow(clippy::type_complexity)]
fn drive(
    take: Res<Take>,
    sled: Query<(), With<Getaway>>,
    mut parts: Query<(&ChildOf, &mut Transform, Option<&Run>), Or<(With<Fork>, With<Run>)>>,
) {
    if take.time < CUT {
        return;
    }
    for (parent, mut frame, belt) in &mut parts {
        if !sled.contains(parent.parent()) {
            continue;
        }
        if let Some(run) = belt {
            *frame = run.roll(-distance(take.time), 0.);
        } else {
            frame.rotation = Quat::from_rotation_y(steer(take.time));
        }
    }
}

fn lens(take: &Take) -> (Vec3, Vec3, f32) {
    let t = take.time;
    if t < START {
        return take.tour.as_ref().unwrap().lens(t);
    }
    if t < 23. {
        return flight::lens(t);
    }
    if t < CUT {
        let close = ramp(t, snow::HIT + 0.257, snow::HIT + 0.791);
        let hit = (t - snow::HIT).max(0.);
        // Short recoil as the powder front hits the tripod. The camera
        // has completely settled by the time Mallard speaks.
        let weight = (-8.7 * hit).exp() * ramp(hit, 0., 0.042) * (1. - close);
        let kick = vec3(
            0.088 * (hit * 52.).sin(),
            -0.163 * (hit * 42.).sin(),
            0.175 * (hit * 19.).sin(),
        ) * weight;
        let eye =
            MARK + vec3(
                0.472 - 0.677 * close,
                1.183 + 0.423 * close,
                5.612 - 3.969 * close,
            ) + kick;
        let aim = MARK + vec3(0., 2.235 - 0.561 * close, 0.12) - kick * 0.47;
        return (eye, aim, 0.883 - 0.423 * close);
    }
    // The optional sung ending looks across the actual moving lift at the
    // clock. The left half of the composition carries the invitation.
    if t >= END {
        let u = ((t - END) / 3.).clamp(0., 1.);
        return (
            vec3(-1.64 + 4.153 * u, 12.16 - 1.148 * u, -12.64 - 2.188 * u),
            vec3(11.507 + 0.832 * u, 11.347, -47.9),
            0.788,
        );
    }
    let pull = ramp(t, CUT + 0.035, CUT + 0.809);
    let stop = ramp(t, 29.10, 29.78);
    // Follow through the acceleration, then let him outrun the camera.
    let base = chassis(t).0.translation;
    let x = base.x.lerp(chassis(29.265).0.translation.x, stop);
    let aim = vec3(x + 0.21 + 0.682 * pull, 1.724 - 0.655 * pull, base.z);
    let eye = vec3(
        x + 1.59 + 0.237 * pull,
        1.583 - 0.638 * pull,
        base.z + 0.934 + 3.6 * pull,
    );
    (eye, aim, 0.398 + 0.231 * pull)
}

// Preserve both ends of the 16:9 action on a narrow window. Beyond
// tablet proportions mat the picture instead of exposing the back of
// the set above and below the actors.
fn compose(size: UVec2, fov: f32) -> (Option<bevy::camera::Viewport>, f32) {
    let w = size.x.max(1);
    let h = size.y.max(1);
    let aspect = w as f32 / h as f32;
    let frame = if aspect < 4. / 3. {
        uvec2(w, (w * 3 / 4).max(1))
    } else if aspect > 2. {
        uvec2(h * 2, h)
    } else {
        uvec2(w, h)
    };
    let viewport = (frame != size && size.min_element() > 0).then(|| bevy::camera::Viewport {
        physical_position: (size - frame) / 2,
        physical_size: frame,
        ..default()
    });
    let scale = (16. / 9.) * frame.y as f32 / frame.x as f32;
    let fov = if scale > 1. {
        2. * ((fov * 0.5).tan() * scale).atan()
    } else {
        fov
    };
    (viewport, fov)
}

fn view(
    take: Res<Take>,
    mut lens_cam: Single<(&mut Transform, &mut Camera, &mut Projection, &mut Orbit)>,
    mut ui: Single<&mut Camera, (With<IsDefaultUiCamera>, Without<Orbit>)>,
) {
    if !take.ready() {
        return;
    }
    ui.is_active = false;
    lens_cam.1.sub_camera_view = None;
    let (eye, aim, fov) = lens(&take);
    let (frame, fov) = lens_cam
        .1
        .physical_target_size()
        .map_or((None, fov), |size| compose(size, fov));
    lens_cam.1.viewport = frame;
    *lens_cam.0 = Transform::from_translation(eye).looking_at(aim, Vec3::Y);
    lens_cam.3.pitch = 0.11;
    lens_cam.3.focus = aim;
    lens_cam.3.distance = eye.distance(aim);
    if let Projection::Perspective(ref mut p) = *lens_cam.2 {
        p.fov = fov;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn focus(
    take: Res<Take>,
    mut focus: Single<&mut bevy::post_process::dof::DepthOfField, With<Orbit>>,
) {
    if take.ready() {
        focus.aperture_f_stops = 5.6;
    }
}

#[test]
fn rehearsal_keeps_the_sled_and_trail_sign_in_frame() {
    let original = 0.629;
    assert_eq!(compose(uvec2(1920, 1080), original).1, original);
    for size in [uvec2(390, 844), uvec2(1440, 900), uvec2(2560, 1080)] {
        let (view, fov) = compose(size, original);
        let area = view.map_or(size, |v| v.physical_size);
        assert!(area.cmple(size).all());
        let width = (fov * 0.5).tan() * area.x as f32 / area.y as f32;
        assert!(width >= (original * 0.5).tan() * 16. / 9. - 0.00001);
    }
}

#[test]
fn leaves_the_plaza_on_the_trail() {
    let mut prev = chassis(CUT).0;
    for frame in 1..=57 {
        let next = chassis(CUT + frame as f32 / 30.).0;
        let forward = *prev.forward();
        let step = next.translation - prev.translation;
        assert!(step.x > 0. && step.length() < 0.8 && step.normalize().dot(forward) > 0.98);
        for x in [-0.61, 0.61] {
            for z in [-1.53, 1.56] {
                assert!((-24.0..-20.).contains(&next.transform_point(vec3(x, 0., z)).z));
            }
        }
        prev = next;
    }
    assert!(prev.translation.x > 10.);
}
