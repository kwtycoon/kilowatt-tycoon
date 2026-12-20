//! The 3D client of ChargeOpsPlugin. Both views share the same ECS world.
//! Input and interaction systems submit gameplay decisions. Scene systems
//! project the resulting state into 3D, including the Garage close-ups.
use bevy::{
    asset::io::AssetSourceBuilder,
    camera::{primitives::Frustum, visibility::VisibilitySystems},
    prelude::*,
};
use kilowatt_tycoon::{resources::*, states::AppState, systems::WorldCamera};
mod bay;
mod bends;
mod cart;
#[cfg(not(target_arch = "wasm32"))]
mod catalog;
#[path = "../bevy/charger.rs"]
mod charger;
mod contracts;
mod dashboard;
mod deck;
mod dirtworks;
mod drawer;
mod effects;
mod energy;
mod equipment;
mod frostpeak;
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
mod models;
#[cfg(not(target_arch = "wasm32"))]
mod native_profile;
mod navigation;
pub mod network;
mod observe;
mod operators;
mod people;
mod photo;
mod power_map;
mod preview;
#[cfg(not(target_arch = "wasm32"))]
mod record;
mod records;
mod regulars;
mod response;
mod restart;
#[path = "../bevy/scenery.rs"]
mod scenery;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod schedule_test;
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

#[cfg(target_arch = "wasm32")]
mod web_assets;

pub fn register_assets(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    app.register_asset_source(
        "kw",
        AssetSourceBuilder::platform_default(env!("CARGO_MANIFEST_DIR"), None),
    );
    #[cfg(target_arch = "wasm32")]
    {
        // A 3D game can switch to the overhead view at any time. Keep the
        // same handles for that view without delaying the operator picker.
        let web = |root: String| {
            AssetSourceBuilder::new(move || {
                Box::new(web_assets::WebAssets {
                    http: bevy::asset::io::wasm::HttpWasmAssetReader::new(&root),
                    root: root.clone(),
                })
            })
        };
        app.register_asset_source("kw", web(web_assets::art_root()));
        app.register_asset_source(
            bevy::asset::io::AssetSourceId::Default,
            web("assets".into()),
        );
    }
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

/// Register asset sources before Bevy's AssetPlugin, then install this
/// plugin after ChargeOpsPlugin. Changing view never installs a second world.
pub struct LivePlugin;

impl Plugin for LivePlugin {
    fn build(&self, app: &mut App) {
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::var_os("KW_PROFILE_FRAMES").is_some() {
            app.add_systems(Last, native_profile::frame_times);
        }
        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            OnEnter(AppState::Loading),
            web_assets::defer_sprites.after(kilowatt_tycoon::states::start_asset_loading),
        );
        scene(app);
        let connected = app
            .world()
            .contains_resource::<kilowatt_tycoon::network::Session>();
        if connected {
            network::install(app);
        }
        interface(app);
        field_work(app);
        actors(app);
        menu::install(app);
        welcome::install(app, connected);
        if connected {
            return;
        }
        restart::install(app);
        summary::install(app);
        preview::install(app);
        #[cfg(not(target_arch = "wasm32"))]
        if std::env::args().any(|s| matches!(s.as_str(), "--catalog-assets" | "--catalog-addons")) {
            catalog::install(app);
        } else {
            verify::install(app);
        }
    }
}

fn scene(app: &mut App) {
    models::install(app);
    // WebGL2 uses Bevy's default forward renderer.
    #[cfg(not(target_arch = "wasm32"))]
    app.insert_resource(bevy::pbr::DefaultOpaqueRendererMethod::deferred());
    app.add_systems(Update, mipmaps::surface_maps);
    app.init_resource::<Scene>()
        .init_resource::<ViewMode>()
        .init_resource::<navigation::TouchFocus>()
        .add_systems(
            PreUpdate,
            (
                navigation::touch_focus
                    .after(bevy::input::InputSystems)
                    .before(bevy::ui::UiSystems::Focus),
                navigation::restore_cursor.after(bevy::ui::UiSystems::Focus),
            ),
        )
        .add_systems(
            Update,
            navigation::read
                .run_if(not(resource_exists::<frostpeak::takeoff::Take>))
                .after(photo::toggle)
                .before(kilowatt_tycoon::systems::GameSystemSet::BuildInput)
                .before(kilowatt_tycoon::systems::GameSystemSet::Input),
        )
        .add_systems(Startup, (setup, lot::prepare))
        .add_systems(PostStartup, share_target)
        .add_systems(
            PostUpdate,
            match_sub_view
                .after(VisibilitySystems::UpdateFrusta)
                .before(VisibilitySystems::CheckVisibility),
        )
        .add_systems(
            PostUpdate,
            (
                sync_camera,
                terrain::draw.after(garage::ServiceCamera),
                equipment::sync,
            )
                .chain()
                .before(bevy::camera::CameraUpdateSystems)
                .before(TransformSystems::Propagate),
        );
    app.add_systems(
        PostUpdate,
        lighting::update
            .after(terrain::draw)
            .before(TransformSystems::Propagate),
    );
    lighting::install(app);
    terrain::install(app);
    // Traffic, mooring lines and leads can acquire a visible mesh after
    // transforms propagate. Include them in the very first render extract.
    app.configure_sets(
        PostUpdate,
        VisibilitySystems::CheckVisibility
            .before(bevy::pbr::check_entities_needing_specialization::<StandardMaterial>),
    );
    photo::install(app);
    observe::install(app);
    management::install(app);
    app.add_systems(Startup, toolbar).add_systems(
        PostUpdate,
        lens_controls.before(observe::track).before(sync_camera),
    );
}

fn interface(app: &mut App) {
    input::install(app);
    hud::install(app);
    deck::install(app);
    drawer::install(app);
    upgrades::install(app);
    dashboard::install(app);
    contracts::install(app);
    records::install(app);
    regulars::install(app);
    locations::install(app);
}

fn field_work(app: &mut App) {
    operators::install(app);
    host::install(app);
    cart::install(app);
    inspect::install(app);
    workshop::install(app);
    garage::install(app);
    energy::install(app);
    power_map::install(app);
}

fn actors(app: &mut App) {
    people::install(app);
    traffic::install(app);
    handling::install(app);
    if !app
        .world()
        .contains_resource::<kilowatt_tycoon::network::Session>()
    {
        effects::install(app);
        response::install(app);
    }
    app.init_resource::<equipment::lead::Leads>().add_systems(
        PostUpdate,
        equipment::leads
            .after(people::SkinStage)
            .before(VisibilitySystems::CheckVisibility),
    );
}

/// Bevy's default frustum uses the aspect of the whole window. When the
/// service tray shifts the image, that can cull levers and lamps that are
/// still on screen. Cull the orbit view with the same matrix as the renderer.
fn match_sub_view(
    mut views: Query<(&Camera, &GlobalTransform, &Projection, &mut Frustum), With<Orbit>>,
) {
    for (camera, eye, lens, mut frustum) in &mut views {
        if camera.sub_camera_view.is_some() && camera.logical_viewport_size().is_some() {
            let clip = camera.clip_from_view() * eye.affine().inverse();
            frustum.0 = bevy::shape::ViewFrustum::from_clip_from_world_custom_far(
                &clip,
                &eye.translation(),
                &eye.back(),
                lens.far(),
            );
        }
    }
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
    fn lot_extent(grid: &SiteGrid) -> Vec2 {
        vec2(grid.width as f32, grid.height as f32) * input::SiteProjection::TILE_METERS / 2.
    }

    fn lot_distance(extent: Vec2, aspect: f32) -> f32 {
        ((extent.x + extent.y * 0.23) / aspect).max((extent.y + extent.x * 0.19) * 0.82) * 3.8
    }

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

fn setup(mut commands: Commands, #[cfg(not(target_arch = "wasm32"))] server: Res<AssetServer>) {
    #[cfg(not(target_arch = "wasm32"))]
    use bevy::light::EnvironmentMapLight;
    commands.spawn((
        Camera3d::default(),
        // On Metal, indirect draws intermittently lose a cabinet from
        // the sun pass or a moving lead from the main pass. As in the
        // inspection studio, use direct draws for this view and its shadows.
        #[cfg(target_os = "macos")]
        bevy::render::view::NoIndirectDrawing,
        Camera {
            is_active: false,
            ..default()
        },
        Orbit::default(),
        input::SiteProjection { center: Vec2::ZERO },
        #[cfg(not(target_arch = "wasm32"))]
        EnvironmentMapLight {
            diffuse_map: server.load("kw://v2/art/lighting/street-diffuse.ktx2"),
            specular_map: server.load("kw://v2/art/lighting/street-specular.ktx2"),
            intensity: 2600.,
            ..default()
        },
        lighting::lens(),
        lighting::target(),
        Projection::Perspective(PerspectiveProjection {
            fov: navigation::FOV,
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
    visit: Res<host::VisitCamera>,
    ui_scale: Res<UiScale>,
    time: Res<Time<Real>>,
    window: Single<&Window>,
    mut mode: ResMut<ViewMode>,
    #[cfg(target_arch = "wasm32")] mut leaving_picker: Local<bool>,
) {
    let site = sites.active_site();
    let change = scene.site != sites.viewed_site_id;
    scene.site = sites.viewed_site_id;
    // The browser picker covers the lot. Keep the UI camera and defer the
    // first district, shadows and traffic until the player enters the site.
    scene.active = !mode.flat
        && state.get().is_game_visible()
        && site.is_some()
        && !(cfg!(target_arch = "wasm32") && setup.is_some());
    #[cfg(target_arch = "wasm32")]
    {
        if mode.flat && mode.is_changed() {
            web_assets::enable_classic_art();
        }
        // Present the accepted name or Continue action before WebGL links
        // the first district's shaders. Do not delay later F6 switches.
        if setup.is_some() {
            *leaving_picker = true;
        } else if scene.active && *leaving_picker {
            scene.active = web_assets::station_ready();
            *leaving_picker = !scene.active;
        }
    }
    let warmup = cfg!(target_arch = "wasm32") && !mode.flat && *state.get() == AppState::Loading;
    flat.0.is_active = !scene.active && !warmup;
    let (camera, transform, orbit, projection) = &mut *live;
    camera.is_active = scene.active || warmup;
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
    let extent = Orbit::lot_extent(&site.grid);
    scene.center =
        site.world_offset() + SiteGrid::footprint_center(0, 0, site.grid.width, site.grid.height);
    projection.center = scene.center;
    let aspect = camera
        .sub_camera_view
        .as_ref()
        .map_or(1.6, |v| v.full_size.x as f32 / v.full_size.y.max(1) as f32);
    let fit = Orbit::lot_distance(extent, aspect);
    let controls = !mode.manage
        && *state.get() == AppState::Playing
        && kilowatt_tycoon::systems::world_input_enabled(setup, Some(tutorial), modals);
    if change || mode.reset || (controls && keyboard.just_pressed(KeyCode::Home)) {
        mode.nav = default();
        mode.reset = false;
        mode.focus = None;
        mode.detail = None;
        **orbit = if change && site.archetype == SiteArchetype::Dirtworks && dirtworks::preview() {
            dirtworks::opening(fit)
        } else if change && site.archetype == SiteArchetype::Frostpeak {
            frostpeak::opening(fit)
        } else {
            Orbit {
                distance: fit,
                fit,
                ..default()
            }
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
    let dt = time.delta_secs();
    let on_foot = visit.meeting() && mode.photo.is_none();
    let area = navigation::viewport(&window, camera);
    navigation::drive(&mut mode, orbit, &keyboard, area, dt, on_foot, controls);
    if let Some(target) = mode.focus
        && orbit.approach(target, dt)
    {
        mode.focus = None;
    }
    let sidewalk = if mode.portrait.is_some() || on_foot {
        3.
    } else {
        0.
    };
    // The Canal Street photo orbit can look across the channel. Keep the
    // other sites' pan limits and let the camera settle on its actual target.
    let north = if orbit.focus.z < -extent.y && site.grid.count_content(TileContent::Sidewalk) != 0
    {
        -extent.y - terrain::FAR_QUAY
    } else {
        -extent.y
    };
    orbit.focus = orbit.focus.clamp(
        vec3(-extent.x - sidewalk, 0., north),
        vec3(extent.x, 2., extent.y + sidewalk * 3.5),
    );
    if on_foot {
        visit.keep_clear(orbit);
    }
    **transform = Transform::from_translation(orbit.eye()).looking_at(orbit.focus, Vec3::Y);
}

#[derive(Resource, Default)]
struct ViewMode {
    connected: bool,
    local_menu: bool,
    opening_row: bool,
    flat: bool,
    compact: bool,
    drawer: bool,
    manage: bool,
    view_controls: bool,
    locations: bool,
    confirm_rental: Option<SiteArchetype>,
    photo: Option<Orbit>,
    portrait: Option<host::Shot>,
    inset: u32,
    before_energy: Option<Orbit>,
    // Inspected cabinet and the view to restore after checking its hardware.
    detail: Option<management::Detail>,
    focus: Option<Orbit>,
    follow: observe::Follow,
    reset: bool,
    nav: navigation::Navigation,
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
            3.5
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
fn portrait_service_view_keeps_outer_breakers_in_the_camera_frustum() {
    use bevy::camera::{RenderTargetInfo, SubCameraView, primitives::Sphere};
    let view = SubCameraView {
        size: UVec2::new(390, 844),
        full_size: UVec2::new(390, 318),
        offset: vec2(0., -64.),
    };
    let mut lens = Projection::default();
    lens.update(390., 844.);
    let eye = GlobalTransform::IDENTITY;
    let mut cam = Camera::default();
    cam.computed.target_info = Some(RenderTargetInfo {
        physical_size: view.size,
        ..default()
    });
    cam.computed.clip_from_view = lens.get_clip_from_view_for_sub(&view);
    cam.sub_camera_view = Some(view);
    let visible = |frustum: &Frustum, x| {
        frustum.intersects_sphere(
            &Sphere {
                center: vec3(x, 0., -2.).into(),
                radius: 0.02,
            },
            true,
        )
    };
    let before = lens.compute_frustum(&eye);
    assert!(!visible(&before, 0.75));
    let mut app = App::new();
    app.add_systems(PostUpdate, match_sub_view);
    let id = app
        .world_mut()
        .spawn((Orbit::default(), cam, lens, eye, before))
        .id();
    app.update();
    let after = app.world().get::<Frustum>(id).unwrap();
    for side in [-1., 1.] {
        assert!(visible(after, side * 0.75));
        assert!(!visible(after, side * 1.3));
    }
}

#[cfg(test)]
#[test]
fn modals_freeze_camera_shortcuts_wheel_orbit_and_focus_until_dismissed() {
    use bevy::input::{
        gestures::{PinchGesture, RotationGesture},
        mouse::AccumulatedMouseScroll,
    };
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
        .init_resource::<host::VisitCamera>()
        .init_resource::<host::Patrol>()
        .init_resource::<BuildState>()
        .init_resource::<kilowatt_tycoon::helpers::GamePointer>()
        .init_resource::<Touches>()
        .add_message::<PinchGesture>()
        .add_message::<RotationGesture>()
        .add_systems(Update, navigation::read)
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

    world.resource_mut::<AccumulatedMouseScroll>().delta = Vec2::Y;
    let dialog = world.spawn(ui::LedgerModalUI).id();
    app.update();
    assert_eq!(*app.world().get::<Transform>(camera).unwrap(), initial);
    assert!(app.world().resource::<ViewMode>().focus.is_some());
    app.world_mut().despawn(dialog);
    // The next frame receives a new drag, not the Home edge from the modal.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    app.update();
    let world = app.world_mut();
    world.resource_mut::<ButtonInput<MouseButton>>().clear();
    let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
    window.set_cursor_position(Some(vec2(740., 380.)));
    app.update();
    let view = app.world().get::<Orbit>(camera).unwrap();
    assert!(view.distance < view.fit && view.pitch > Orbit::default().pitch);
    assert_ne!(view.focus, Vec3::ZERO);
    assert!(app.world().resource::<ViewMode>().focus.is_none());
}
