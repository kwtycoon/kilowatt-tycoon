//! A second view of ChargeOpsPlugin's ECS world. This plugin never advances
//! the clock, assigns sessions, dispatches energy, or issues transactions.
use bevy::{
    asset::io::AssetSourceBuilder,
    input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
};
use kilowatt_tycoon::{resources::*, states::AppState, systems::WorldCamera};
mod bay;
mod bends;
#[cfg(not(target_arch = "wasm32"))]
mod catalog;
#[path = "../bevy/charger.rs"]
mod charger;
mod contracts;
mod dashboard;
mod deck;
mod drawer;
mod effects;
mod energy;
mod equipment;
mod garage;
mod handling;
mod host;
mod hud;
mod input;
mod inspect;
mod lighting;
mod locations;
#[path = "../bevy/surfaces.rs"]
mod lot;
mod management;
mod menu;
mod meters;
mod mipmaps;
mod observe;
mod operators;
mod people;
mod photo;
mod power_map;
#[cfg(not(target_arch = "wasm32"))]
mod record;
mod records;
mod regulars;
mod response;
mod restart;
#[path = "../bevy/scenery.rs"]
mod scenery;
mod summary;
mod terrain;
mod traffic;
mod upgrades;
#[path = "../bevy/vehicle.rs"]
mod vehicle;
#[cfg(not(target_arch = "wasm32"))]
mod verify;
mod welcome;
mod workshop;

use charger::Status;

/// Model dimensions are authored in millimetres. Scene transforms use metres.
const fn mm(length: u16) -> f32 {
    length as f32 / 1000.
}

pub fn register_assets(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    let root = env!("CARGO_MANIFEST_DIR");
    // Resolve kw://v2/... alongside index.html, including subdirectory deploys.
    #[cfg(target_arch = "wasm32")]
    let root = ".";
    app.register_asset_source("kw", AssetSourceBuilder::platform_default(root, None));
}

#[derive(Resource, Default)]
struct Scene {
    active: bool,
    site: Option<SiteId>,
    center: Vec2,
}
impl Scene {
    fn map(&self, p: Vec2) -> Vec3 {
        input::SiteProjection {
            center: self.center,
        }
        .scene(p, 0.)
    }
}

pub fn install(app: &mut App) {
    // WebGL2 uses Bevy's default forward renderer.
    #[cfg(not(target_arch = "wasm32"))]
    app.insert_resource(bevy::pbr::DefaultOpaqueRendererMethod::deferred());
    app.add_systems(Update, mipmaps::botany);
    app.init_resource::<Scene>()
        .init_resource::<ViewMode>()
        .add_systems(Startup, toolbar)
        .add_systems(
            PostUpdate,
            (
                lens_controls,
                observe::track.run_if(not(any_match_filter::<management::BlockingModal>)),
            )
                .chain()
                .before(sync_camera),
        )
        .add_systems(Startup, (setup, lot::prepare))
        .add_systems(PostStartup, share_target)
        .add_systems(
            PostUpdate,
            (sync_camera, terrain::draw, equipment::sync)
                .chain()
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate),
        );
    app.add_systems(
        PostUpdate,
        lighting::update
            .after(sync_camera)
            .before(TransformSystems::Propagate),
    );
    lighting::install(app);
    terrain::install(app);
    input::install(app);
    hud::install(app);
    deck::install(app);
    drawer::install(app);
    upgrades::install(app);
    dashboard::install(app);
    contracts::install(app);
    welcome::install(app);
    menu::install(app);
    records::install(app);
    restart::install(app);
    regulars::install(app);
    summary::install(app);
    locations::install(app);
    photo::install(app);
    observe::install(app);
    operators::install(app);
    host::install(app);
    management::install(app);
    inspect::install(app);
    workshop::install(app);
    garage::install(app);
    energy::install(app);
    power_map::install(app);
    people::install(app);
    traffic::install(app);
    handling::install(app);
    meters::install(app);
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args().any(|s| matches!(s.as_str(), "--catalog-assets" | "--catalog-addons")) {
        catalog::install(app);
    } else {
        verify::install(app);
    }
    effects::install(app);
    response::install(app);
    app.init_resource::<equipment::lead::Leads>().add_systems(
        PostUpdate,
        equipment::leads
            .after(people::SkinStage)
            .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
}

#[derive(Component, Copy, Clone)]
struct Orbit {
    yaw: f32,
    pitch: f32,
    distance: f32,
    focus: Vec3,
    fit: f32,
}
impl Default for Orbit {
    fn default() -> Self {
        Self {
            yaw: -0.28,
            pitch: 0.82,
            distance: 86.,
            focus: Vec3::ZERO,
            fit: 86.,
        }
    }
}

impl Orbit {
    /// Move along the shortest arc. Return true when the camera has settled.
    fn approach(&mut self, target: Self, dt: f32) -> bool {
        let t = 1. - (-dt * 12.).exp();
        self.focus = self.focus.lerp(target.focus, t);
        let angle = (target.yaw - self.yaw + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.yaw += angle * t;
        self.pitch += (target.pitch - self.pitch) * t;
        self.distance += (target.distance - self.distance) * t;
        self.focus.distance_squared(target.focus) < 0.0001
            && (self.distance - target.distance).abs() < 0.01
            && angle.abs() < 0.001
    }

    fn eye(&self) -> Vec3 {
        self.focus
            + Quat::from_rotation_y(self.yaw)
                * vec3(0., self.pitch.sin(), self.pitch.cos())
                * self.distance
    }
}

fn setup(mut commands: Commands, server: Res<AssetServer>) {
    use bevy::light::EnvironmentMapLight;
    commands.spawn((
        Camera3d::default(),
        Camera {
            is_active: false,
            ..default()
        },
        Orbit::default(),
        input::SiteProjection { center: Vec2::ZERO },
        EnvironmentMapLight {
            diffuse_map: server.load("kw://v2/art/lighting/street-diffuse.ktx2"),
            specular_map: server.load("kw://v2/art/lighting/street-specular.ktx2"),
            intensity: 2600.,
            ..default()
        },
        lighting::lens(),
        lighting::target(),
        Projection::Perspective(PerspectiveProjection {
            fov: 0.63,
            ..default()
        }),
        Transform::from_xyz(0., 60., 60.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_camera(
    mut scene: ResMut<Scene>,
    sites: Res<MultiSiteManager>,
    state: Res<State<AppState>>,
    setup: Option<Res<kilowatt_tycoon::states::SetupStep>>,
    tutorial: Res<TutorialState>,
    modals: Query<(), management::BlockingModal>,
    mut flat: Single<(&mut Camera, &Transform), With<WorldCamera>>,
    mut live: Single<
        (
            &mut Camera,
            &mut Transform,
            &mut Orbit,
            &mut input::SiteProjection,
        ),
        Without<WorldCamera>,
    >,
    keyboard: Res<ButtonInput<KeyCode>>,
    (mouse, motion): (Res<ButtonInput<MouseButton>>, Res<AccumulatedMouseMotion>),
    toolbar: Query<&Interaction, Or<(With<view_bar::Toolbar>, With<view_bar::Lens>)>>,
    wheel: Res<AccumulatedMouseScroll>,
    ui_scale: Res<UiScale>,
    time: Res<Time<Real>>,
    window: Single<&Window>,
    mut mode: ResMut<ViewMode>,
) {
    let site = sites.active_site();
    let change = scene.site != sites.viewed_site_id;
    scene.site = sites.viewed_site_id;
    scene.active = !mode.flat && state.get().is_game_visible() && site.is_some();
    flat.0.is_active = !scene.active;
    let (camera, transform, orbit, projection) = &mut *live;
    camera.is_active = scene.active;
    // A sheet owns the whole viewport, including wheel and held keys. Keep
    // a pending focus move intact so it can resume when the sheet closes.
    if !modals.is_empty() && !change {
        return;
    }
    // Render the entire target for screen-space passes. Shift the optical
    // centre into the original playable rectangle so ray picks, bloom and
    // reprojection all use identical pixel coordinates.
    camera.sub_camera_view = flat
        .0
        .viewport
        .as_ref()
        .map(|v| bevy::camera::SubCameraView {
            full_size: UVec2::new(
                v.physical_size.x.saturating_sub(mode.inset).max(1),
                v.physical_size.y,
            ),
            size: window.physical_size(),
            offset: -v.physical_position.as_vec2(),
        });
    if mode.compact {
        let scale = window.scale_factor() * ui_scale.0;
        let left = if mode.drawer || mode.locations {
            (406. * scale).round() as u32
        } else {
            0
        };
        let edge = (80. * scale).round() as u32;
        let size = window.physical_size();
        camera.sub_camera_view = Some(bevy::camera::SubCameraView {
            full_size: UVec2::new(
                size.x.saturating_sub(left + mode.inset).max(1),
                size.y.saturating_sub(2 * edge).max(1),
            ),
            size,
            offset: -vec2(left as f32, edge as f32),
        });
    }
    if mode.photo.is_some() {
        camera.sub_camera_view = None;
    }
    let Some(site) = site else { return };
    let size = vec2(site.grid.width as f32, site.grid.height as f32);
    scene.center =
        site.world_offset() + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height);
    projection.center = scene.center;
    let extent = size * input::SiteProjection::TILE_METERS / 2.;
    let aspect = camera
        .sub_camera_view
        .as_ref()
        .map_or(1.6, |v| v.full_size.x as f32 / v.full_size.y.max(1) as f32);
    let fit =
        ((extent.x + extent.y * 0.23) / aspect).max((extent.y + extent.x * 0.19) * 0.82) * 3.8;
    let controls = !mode.manage
        && *state.get() == AppState::Playing
        && kilowatt_tycoon::systems::world_input_enabled(setup, Some(tutorial), modals);
    if change || mode.reset || (controls && keyboard.just_pressed(KeyCode::Home)) {
        mode.reset = false;
        mode.focus = None;
        mode.detail = None;
        **orbit = Orbit {
            distance: fit,
            fit,
            ..default()
        };
    } else if (fit - orbit.fit).abs() > 0.05 {
        // Reframe an overview when a dock opens. Keep a close inspection
        // at the same magnification, even as the available width changes.
        if orbit.distance > orbit.fit * 0.55 {
            orbit.distance *= fit / orbit.fit;
        }
        orbit.fit = fit;
    }
    if !scene.active {
        return;
    }
    let axis = |p, n| {
        if controls {
            f32::from(keyboard.pressed(p)) - f32::from(keyboard.pressed(n))
        } else {
            0.
        }
    };
    let dt = time.delta_secs();
    let hovering = controls
        && toolbar.iter().all(|i| *i == Interaction::None)
        && window.cursor_position().is_some_and(|p| {
            camera.sub_camera_view.as_ref().is_none_or(|v| {
                let local = p * window.scale_factor() + v.offset;
                Rect::from_corners(Vec2::ZERO, v.full_size.as_vec2()).contains(local)
            })
        });
    if hovering {
        let scroll = wheel.delta.y
            * if wheel.unit == MouseScrollUnit::Line {
                0.14
            } else {
                0.003
            };
        if scroll != 0. {
            orbit.distance = (orbit.distance * (-scroll).exp()).clamp(mode.closest(), fit * 1.2);
        }
        if mouse.pressed(MouseButton::Middle) {
            orbit.yaw -= motion.delta.x * 0.006;
            orbit.pitch = (orbit.pitch + motion.delta.y * 0.005)
                .clamp(if mode.photo.is_some() { 0.06 } else { 0.18 }, 1.52);
        }
    }
    if (hovering && (wheel.delta.y != 0. || mouse.pressed(MouseButton::Middle)))
        || controls
            && keyboard.any_pressed([
                KeyCode::KeyE,
                KeyCode::KeyQ,
                KeyCode::KeyW,
                KeyCode::KeyA,
                KeyCode::KeyS,
                KeyCode::KeyD,
                KeyCode::ArrowUp,
                KeyCode::ArrowDown,
                KeyCode::ArrowLeft,
                KeyCode::ArrowRight,
            ])
    {
        mode.focus = None;
        mode.detail = None;
        mode.follow.manual = mode.follow.enabled;
    }
    if let Some(target) = mode.focus
        && orbit.approach(target, dt)
    {
        mode.focus = None;
    }
    orbit.yaw += axis(KeyCode::KeyE, KeyCode::KeyQ) * dt;
    let turn = Quat::from_rotation_y(orbit.yaw);
    let delta = turn
        * vec3(
            axis(KeyCode::KeyD, KeyCode::KeyA) + axis(KeyCode::ArrowRight, KeyCode::ArrowLeft),
            0.,
            axis(KeyCode::KeyS, KeyCode::KeyW) + axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
        );
    let sidewalk = if mode.portrait.is_some() { 3. } else { 0. };
    orbit.focus = (orbit.focus + delta * orbit.distance * dt * 0.46).clamp(
        vec3(-extent.x - sidewalk, 0., -extent.y),
        vec3(extent.x, 2., extent.y),
    );
    **transform = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
}

#[derive(Resource, Default)]
struct ViewMode {
    flat: bool,
    compact: bool,
    drawer: bool,
    manage: bool,
    view_controls: bool,
    locations: bool,
    confirm_rental: Option<SiteArchetype>,
    photo: Option<Orbit>,
    group_photo: bool,
    portrait: Option<host::Shot>,
    inset: u32,
    before_energy: Option<Orbit>,
    // Inspected cabinet and the view to restore after checking its hardware.
    detail: Option<management::Detail>,
    focus: Option<Orbit>,
    follow: observe::Follow,
    reset: bool,
    touch: Option<(Vec2, f32)>,
}
impl ViewMode {
    fn closest(&self) -> f32 {
        if self.portrait.is_some() {
            0.38
        } else if self.follow.enabled || self.detail.is_some() {
            0.85
        } else if self.photo.is_some() {
            3.
        } else {
            6.
        }
    }
}

mod neighborhood;
mod view_bar;
use view_bar::{lens_controls, toolbar};

// Bevy keys the shared colour attachment by HDR format and sample count.
// The full-window, non-clearing HUD must read the same target as either world
// camera or it will composite over stale pixels from the previous view.
fn share_target(mut commands: Commands, cameras: Query<Entity, With<Camera2d>>) {
    for camera in &cameras {
        commands.entity(camera).insert(lighting::target());
    }
}

#[cfg(test)]
#[test]
fn modals_freeze_camera_shortcuts_wheel_orbit_and_focus_until_dismissed() {
    use kilowatt_tycoon::ui;
    let mut app = App::new();
    let id = SiteId(1);
    let mut sites = MultiSiteManager::default();
    sites.owned_sites.insert(
        id,
        SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Starter".into(),
            500.,
            50.,
            1,
            (16, 12),
        ),
    );
    sites.viewed_site_id = Some(id);
    app.insert_resource(sites)
        .insert_resource(State::new(AppState::Playing))
        .init_resource::<TutorialState>()
        .init_resource::<Scene>()
        .init_resource::<ViewMode>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>()
        .init_resource::<UiScale>()
        .init_resource::<Time<Real>>()
        .add_systems(PostUpdate, sync_camera);
    let mut window = Window::default();
    window.set_cursor_position(Some(window.size() * 0.5));
    let world = app.world_mut();
    world.spawn(window);
    world.spawn((WorldCamera, Camera::default(), Transform::default()));
    let camera = world
        .spawn((
            Camera::default(),
            Transform::default(),
            Orbit::default(),
            input::SiteProjection { center: Vec2::ZERO },
        ))
        .id();
    app.update();
    let world = app.world_mut();
    let initial = *world.get::<Transform>(camera).unwrap();
    world.resource_mut::<ViewMode>().focus = Some(Orbit {
        distance: 12.,
        ..default()
    });
    world
        .resource_mut::<Time<Real>>()
        .advance_by(std::time::Duration::from_millis(16));
    for key in [KeyCode::Home, KeyCode::KeyW, KeyCode::KeyE] {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
    }
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Middle);
    world.resource_mut::<AccumulatedMouseMotion>().delta = vec2(100., 20.);
    world.resource_mut::<AccumulatedMouseScroll>().delta = Vec2::Y;
    let dialog = world.spawn(ui::LedgerModalUI).id();
    app.update();
    assert_eq!(*app.world().get::<Transform>(camera).unwrap(), initial);
    assert!(app.world().resource::<ViewMode>().focus.is_some());
    app.world_mut().despawn(dialog);
    app.update();
    let view = app.world().get::<Orbit>(camera).unwrap();
    assert!(view.distance < view.fit && view.pitch > Orbit::default().pitch);
    assert_ne!(view.focus, Vec3::ZERO);
    assert!(app.world().resource::<ViewMode>().focus.is_none());
}
