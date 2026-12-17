//! The selected operator starts at the entrance. Physical arrival at a
//! cabinet hands a single guard or repair assignment to the simulation.
use super::{
    Orbit, Scene, ViewMode,
    lighting::{self, AreaLight},
    management::{self, BlockingModal, EnergyView},
    operators::Models,
    view_bar::Lens,
};
use bevy::{
    camera::visibility::RenderLayers,
    light::NotShadowCaster,
    math::bounding::{Aabb3d, RayCast3d},
    post_process::dof::DepthOfField,
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::{
    helpers::{GamePointer, WorldProjection},
    resources::{
        BuildState, BuildTool, CharacterKind, MultiSiteManager, PlayerProfile,
        SelectedChargerEntity, SiteArchetype, SiteGrid, SiteId, SiteState,
    },
    states::{self, AppState, SetupStep},
    systems::{GameSystemSet, world_input_enabled},
};

mod crew;
#[cfg(not(target_arch = "wasm32"))]
#[path = "host_test.rs"]
mod host_test;
mod locator;
mod motion;
mod orders;
mod sightline;
mod status;
pub(super) mod walk;
pub(super) use orders::{Order, Orders, Patrol, Stride, UnitOrder, call_sign};
pub(super) const WALK_SPEED: f32 = 1.86;
pub(super) const STEP_SPEED: f32 = 1.45;

/// Keep the active holster, the customer's route and the camera on the
/// same side of the cabinet. The operator watches from the other corner.
pub(super) fn guard_post(lead: f32) -> Vec3 {
    vec3(-1.04 * lead, 0., 0.635)
}

#[derive(Component)]
pub(super) struct Host {
    site: SiteId,
    kind: CharacterKind,
}

#[derive(Component)]
struct Guest;

#[derive(Component)]
struct PortraitLight;

#[derive(Component)]
pub(super) struct Visit;

#[derive(Component)]
struct Caption {
    command: Order,
    compact: bool,
    scale: f32,
}

#[derive(Component)]
struct Activity;
#[derive(Component)]
struct HeroButton;

#[derive(Resource, Default)]
pub(super) struct VisitCamera {
    prior: Option<Orbit>,
    toggle: bool,
    tracking: Option<f32>,
    manual: Option<Orbit>,
    view: sightline::View,
}

impl VisitCamera {
    pub(super) fn keep_clear(&self, orbit: &mut Orbit) {
        self.view.lift(orbit);
    }

    pub(super) fn meeting(&self) -> bool {
        self.prior.is_some()
    }
}

pub(super) fn install(app: &mut App) {
    crew::install(app);
    motion::install(app);
    orders::install(app);
    status::install(app);
    locator::install(app);
    app.init_resource::<VisitCamera>()
        .init_resource::<Grounding>()
        .add_systems(
            Update,
            input
                .after(super::photo::toggle)
                .before(GameSystemSet::BuildInput)
                .before(management::escape)
                .before(states::toggle_pause)
                .run_if(in_state(AppState::Playing))
                .run_if(world_input_enabled),
        )
        .add_systems(
            PostUpdate,
            aim.after(super::lens_controls)
                .before(super::observe::track)
                .run_if(not(any_match_filter::<BlockingModal>)),
        )
        .add_systems(
            PostUpdate,
            (place, guests, caption.after(orders::advance), portrait_fill)
                .chain()
                .after(super::sync_camera)
                .before(TransformSystems::Propagate)
                .before(UiSystems::Prepare),
        )
        .add_systems(
            PostUpdate,
            carry_detail
                .after(orders::advance)
                .before(portrait_fill)
                .before(TransformSystems::Propagate),
        )
        .add_systems(PostUpdate, focus_lens.after(lighting::update).after(place));
    #[cfg(not(target_arch = "wasm32"))]
    if std::env::args().any(|s| matches!(s.as_str(), "--verify-host" | "--verify-mallard"))
        && std::env::args().any(|s| s == "--verify-3d")
    {
        host_test::install(app);
    }
}

const PAVEMENT: f32 = 0.13;
/// Metres along the west sidewalk from the cross street centre.
pub(super) const MEETING_POINT: f32 = 11.1;
const HOST_YAW: f32 = -0.81;
const LENS_YAW: f32 = -1.04;
const FOCUS_OFFSET: f32 = 2.21;

#[derive(Resource)]
pub(super) struct Grounding {
    plane: Handle<Mesh>,
    contact: Handle<StandardMaterial>,
    falloff: Handle<StandardMaterial>,
}

impl FromWorld for Grounding {
    fn from_world(world: &mut World) -> Self {
        let image = world
            .resource::<AssetServer>()
            .load("kw://v2/art/contact.png");
        let plane = world
            .resource_mut::<Assets<Mesh>>()
            .add(Plane3d::default().mesh().size(1., 1.));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut shadow = |strength| {
            materials.add(StandardMaterial {
                base_color: Color::srgba(1., 1., 1., strength),
                base_color_texture: Some(image.clone()),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })
        };
        Self {
            plane,
            contact: shadow(0.84),
            falloff: shadow(0.23),
        }
    }
}

impl Grounding {
    pub(super) fn shadows(
        &self,
        p: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
        kind: CharacterKind,
        layers: &RenderLayers,
    ) {
        // Rest-pose sole centers in model XZ. These stay fixed while the
        // chest and arms breathe. Cast a wider, softer penumbra underneath.
        let (feet, width, length) = match kind {
            CharacterKind::Ant => (
                [(-0.198, 0.099, -0.174), (0.198, -0.029, 0.174)],
                0.32,
                0.48,
            ),
            CharacterKind::Mallard => (
                [(-0.1465, 0.1103, -0.192), (0.1487, 0.0178, 0.2269)],
                0.286,
                0.45,
            ),
            CharacterKind::Raccoon => (
                [(-0.1504, 0.1046, -0.118), (0.1476, -0.0035, 0.235)],
                0.285,
                0.46,
            ),
        };
        for (x, z, yaw) in feet {
            for (mat, level, spread) in [(&self.contact, 0.004, 1.), (&self.falloff, 0.002, 1.77)] {
                p.spawn((
                    layers.clone(),
                    Mesh3d(self.plane.clone()),
                    MeshMaterial3d(mat.clone()),
                    NotShadowCaster,
                    Pickable::IGNORE,
                    Transform::from_xyz(x, level, z)
                        .with_scale(vec3(width * spread, 1., length * spread))
                        .with_rotation(Quat::from_rotation_y(yaw)),
                ));
            }
        }
    }

    fn add(
        &self,
        p: &mut bevy::ecs::hierarchy::ChildSpawnerCommands,
        kind: CharacterKind,
        light: f32,
    ) {
        self.shadows(p, kind, &RenderLayers::default());
        // Soft spill from the sign side of the crossing. The existing
        // forecourt controller dims this light with the rest of the street.
        p.spawn((
            AreaLight(light),
            SpotLight {
                intensity: 0.,
                color: Color::srgb_u8(255, 230, 197),
                range: 5.85,
                radius: 0.49,
                inner_angle: 0.31,
                outer_angle: 0.74,
                ..default()
            },
            Transform::from_xyz(-1.68, 3.1, 1.87).looking_at(Vec3::Y * 1.05, Vec3::Y),
        ));
    }
}

// A soft light just off the lens opens up the recessed sockets, leather
// and eyes in a backlit portrait. It exists only during the solo photo.
fn portrait_fill(
    mut commands: Commands,
    mode: Res<ViewMode>,
    eye: Single<(Entity, &Orbit)>,
    mut lights: Query<(Entity, &mut Transform), With<PortraitLight>>,
) {
    if mode.portrait.is_none() {
        for (id, _) in &lights {
            commands.entity(id).despawn();
        }
        return;
    }
    let target = Vec3::NEG_Z * eye.1.distance;
    let offset = vec3(0.68, 0.63, 1.14);
    let pose = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    if let Ok((_, mut position)) = lights.single_mut() {
        position.set_if_neq(pose);
    } else {
        commands.spawn((
            PortraitLight,
            ChildOf(eye.0),
            pose,
            SpotLight {
                intensity: 116_000.,
                color: Color::srgb_u8(255, 243, 228),
                range: 3.55,
                radius: 0.39,
                inner_angle: 0.32,
                outer_angle: 0.87,
                ..default()
            },
        ));
    }
}

// By this point the walker has stepped, but the host's GlobalTransform
// still holds the last rendered root pose. Move the camera and any ongoing
// transition by that same step. This keeps the face centred at 2× and
// preserves the player's own zoom and orbit around the selected detail.
#[allow(clippy::type_complexity)]
fn carry_detail(
    mut mode: ResMut<ViewMode>,
    mut visit: ResMut<VisitCamera>,
    hosts: Query<(&Transform, &GlobalTransform), (With<Host>, Changed<Transform>)>,
    mut camera: Single<(&mut Orbit, &mut Transform), Without<Host>>,
) {
    let detail = mode.portrait.is_some_and(|s| s != Shot::Full);
    let following = visit.meeting()
        && (visit.tracking.is_some() || visit.manual.is_some() && mode.photo.is_none());
    if !detail && (!following || mode.group_photo) {
        return;
    }
    let Ok((pose, previous)) = hosts.single() else {
        return;
    };
    // A wider shot follows the stride but keeps its heading through turns.
    let turn = if detail {
        pose.rotation * previous.rotation().inverse()
    } else {
        Quat::IDENTITY
    };
    let carry = |lens: &mut Orbit| {
        lens.focus = pose.translation + turn * (lens.focus - previous.translation());
        lens.yaw += turn.to_euler(EulerRot::YXZ).0;
    };
    let (lens, eye) = &mut *camera;
    carry(lens);
    // The operator has just advanced this frame. Recheck from their new
    // position before rendering, especially on fast-forward and at low FPS.
    if mode.photo.is_none() && !detail {
        visit.view.moved_to(pose.translation);
        visit.keep_clear(lens);
    }
    **eye = Transform::from_translation(lens.eye()).looking_at(lens.focus, Vec3::Y);
    if let Some(target) = &mut mode.focus {
        carry(target);
    }
}

fn focus_lens(
    visit: Res<VisitCamera>,
    mode: Res<ViewMode>,
    hosts: Query<&Transform, With<Host>>,
    mut camera: Single<(&Transform, &mut DepthOfField), With<Orbit>>,
) {
    if mode.portrait.is_some() {
        // In these views the camera orbits about the actual detail. Keep
        // the fingers and the recessed sockets on the far side readable.
        camera.1.aperture_f_stops = if camera.1.focal_distance < 1.5 {
            if mode.portrait == Some(Shot::Face) {
                13.
            } else {
                8.
            }
        } else {
            3.5
        };
        return;
    }
    if visit.prior.is_some()
        && let Ok(host) = hosts.single()
    {
        let (eye, lens) = &mut *camera;
        let to_face = host.translation + Vec3::Y * 1.43 - eye.translation;
        // The true subject is in front of our in-bounds orbit target.
        // Keep the normal focus if the photographer turns away.
        let depth = eye.forward().dot(to_face);
        if depth > 0.94 * to_face.length() && depth < 12. {
            lens.focal_distance = depth.max(0.5);
        }
    }
}

pub(super) fn entrance(scene: &Scene, site: &SiteState) -> Vec3 {
    if site.archetype == SiteArchetype::Dirtworks {
        // The quarry has a level gravel shoulder. In the preview the
        // operator is on duty beside the third island at shift change.
        if super::dirtworks::preview() {
            return vec3(-11.39, 0., 3.412);
        }
        let gate = SiteGrid::grid_to_world(0, site.grid.entry_pos.1);
        return scene.map(site.world_offset() + gate) + vec3(-3.3, 0., MEETING_POINT - 2.);
    }
    // streets::layout pours level paving 13 cm high down the left side.
    // Stand clear of the EV sign and hydrant. The crossing is two metres
    // north of the entry tile's centre.
    let gate = SiteGrid::grid_to_world(0, site.grid.entry_pos.1);
    scene.map(site.world_offset() + gate) + vec3(-3.3, PAVEMENT, MEETING_POINT - 2.)
}

#[allow(clippy::too_many_arguments)]
fn place(
    mut commands: Commands,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    profile: Res<PlayerProfile>,
    models: Models,
    grounding: Res<Grounding>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    current: Query<(Entity, &Host)>,
) {
    let active = scene.active
        && setup.is_none()
        && matches!(state.get(), AppState::Playing | AppState::Paused);
    let target = sites
        .active_site()
        .zip(profile.character)
        .filter(|(site, _)| active && Some(site.id) == scene.site);
    for (entity, host) in &current {
        if target.is_some_and(|(s, k)| s.id == host.site && k == host.kind) {
            return;
        }
        commands.entity(entity).try_despawn();
    }
    if let Some((site, kind)) = target
        && models.ready(kind)
    {
        commands
            .spawn((
                Host {
                    site: site.id,
                    kind,
                },
                motion::Action::default(),
                Name::new(kind.display_name()),
                Transform::from_translation(entrance(&scene, site))
                    .with_rotation(Quat::from_rotation_y(HOST_YAW)),
                Visibility::Inherited,
            ))
            .with_children(|p| {
                models.pose(p, kind, &RenderLayers::default());
                grounding.add(p, kind, 284_000.);
            });
    }
}

// The other operators only join for the photograph. They are children of
// the active host and never enter the simulation or grant extra perks.
fn guests(
    mut commands: Commands,
    mode: Res<ViewMode>,
    hosts: Query<(Entity, &Host)>,
    guests: Query<Entity, With<Guest>>,
    models: Models,
    grounding: Res<Grounding>,
) {
    if !mode.group_photo || hosts.is_empty() {
        for entity in &guests {
            commands.entity(entity).try_despawn();
        }
        return;
    }
    let Ok((host, selected)) = hosts.single() else {
        return;
    };
    if !guests.is_empty() || !CharacterKind::all().into_iter().all(|k| models.ready(k)) {
        return;
    }
    let friends = CharacterKind::all()
        .into_iter()
        .filter(|&k| k != selected.kind);
    let yaw = LENS_YAW - HOST_YAW;
    commands.entity(host).with_children(|p| {
        for (kind, side) in friends.zip([-1., 1.]) {
            let offset = Quat::from_rotation_y(yaw) * vec3(1.31 * side, 0., -0.08);
            p.spawn((
                Guest,
                Name::new(kind.display_name()),
                Visibility::Inherited,
                Transform::from_translation(offset)
                    .with_rotation(Quat::from_rotation_y(yaw - 0.23 * side)),
            ))
            .with_children(|p| {
                models.pose(p, kind, &RenderLayers::default());
                grounding.add(p, kind, 132_000.);
            });
        }
    });
}

fn portrait(pose: &Transform, fit: f32) -> Orbit {
    // The orbit focus is clamped to the playable grid and the normal lens
    // stops at six metres. Aim through the host to a point inside the lot.
    // This keeps the full figure centered without weakening either limit.
    let yaw = pose.rotation.to_euler(EulerRot::YXZ).0 + LENS_YAW - HOST_YAW;
    let pitch = 0.15_f32;
    let axis = Quat::from_rotation_y(yaw) * vec3(0., pitch.sin(), pitch.cos());
    Orbit {
        focus: pose.translation + Vec3::Y * 0.94 - axis * FOCUS_OFFSET,
        distance: 6.15,
        pitch,
        yaw,
        fit,
    }
}

// Hold a steady heading through corners. Once at a cabinet, show both
// the operator's face and the work area in profile.
fn follow_operator(
    visit: &mut VisitCamera,
    patrol: &Patrol,
    post: Option<Transform>,
    pose: &Transform,
    fit: f32,
) -> Orbit {
    if !patrol.away {
        visit.tracking = None;
        return portrait(pose, fit);
    }
    if let Some(base) = post
        && patrol.destination().is_none()
    {
        visit.tracking = None;
        let local = base.rotation.inverse() * (pose.translation - base.translation);
        if local.xz().length() < 1.95 {
            // The operator stands opposite the active lead. Mirror the
            // composition when the customer changes sides. At the reader
            // move further around to see the hands beside the controls.
            let work = local.x.abs() < 0.64;
            let side = local.x.signum();
            let yaw = base.rotation.to_euler(EulerRot::YXZ).0
                + if work { 1.15 * side } else { -0.16 * side };
            return Orbit {
                focus: pose.translation.lerp(base.translation, 0.34) + Vec3::Y * 0.98,
                distance: if work { 4.3 } else { 4.85 },
                pitch: if work { 0.30 } else { 0.23 },
                yaw,
                fit,
            };
        }
    }
    let facing = pose.rotation.to_euler(EulerRot::YXZ).0;
    let yaw = if let Some(target) = patrol.destination() {
        *visit.tracking.get_or_insert_with(|| {
            let goal = target - pose.translation.xz();
            goal.x.atan2(goal.y) - 1.43
        })
    } else {
        visit.tracking = None;
        facing - 0.40
    };
    Orbit {
        focus: pose.translation + Vec3::Y * 0.97,
        distance: if visit.tracking.is_some() { 4.84 } else { 3.95 },
        pitch: if visit.tracking.is_some() { 0.31 } else { 0.18 },
        yaw,
        fit,
    }
}

pub(super) fn group_portrait(pose: &Transform, fit: f32, aspect: f32) -> Orbit {
    // After a walk the last camera might be looking across the group.
    // Frame from the front of the actual line-up wherever it was called.
    let solo = portrait(pose, fit);
    // Fit 4.6 m across the sidewalk even on a narrower window, using
    // the same 0.63 rad vertical field of view as the station camera.
    let distance = FOCUS_OFFSET + 2.3 / (0.315_f32.tan() * aspect.max(0.25));
    Orbit {
        distance: distance.max(solo.distance),
        ..solo
    }
}

/// Photo mode can orbit the actual subject, including the socket face
/// outside the buildable lot. Ordinary play retains the station limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Shot {
    #[default]
    Full,
    Face,
    Hands,
    Detail,
    Shoes,
}

impl Shot {
    pub fn next(self) -> Self {
        match self {
            Self::Full => Self::Face,
            Self::Face => Self::Hands,
            Self::Hands => Self::Detail,
            Self::Detail => Self::Shoes,
            Self::Shoes => Self::Full,
        }
    }
}

impl Host {
    pub fn compose(&self, pose: &Transform, shot: Shot, fit: f32, aspect: f32) -> Orbit {
        use CharacterKind::*;
        use Shot::*;
        let (aim, yaw, pitch, distance) = match (shot, self.kind) {
            (Full, _) => (
                vec3(0., 0.94, 0.),
                LENS_YAW - HOST_YAW,
                0.15,
                6.15 - FOCUS_OFFSET,
            ),
            (Face, kind) => {
                let y = match kind {
                    Ant => 1.62,
                    Mallard => 1.62,
                    Raccoon => 1.63,
                };
                (vec3(0., y, 0.105), -0.25, 0.10, 0.96)
            }
            (Hands, Ant) => (vec3(0., 0.96, 0.356), 0.19, 0.15, 0.81),
            (Hands, Mallard) => (vec3(-0.303, 1.26, 0.36), -0.56, 0.18, 0.65),
            (Hands, Raccoon) => (vec3(-0.25, 1.19, 0.32), -0.36, 0.13, 0.63),
            (Detail, Ant) => (vec3(0.244, 0.987, 0.415), 1.02, 0.27, 0.435),
            (Detail, Mallard) => (vec3(0.338, 0.73, 0.083), 0.96, 0.29, 0.64),
            (Detail, Raccoon) => (vec3(0.216, 0.93, 0.146), 0.81, 0.23, 0.56),
            (Shoes, _) => (vec3(0., 0.129, 0.079), -0.46, 0.33, 0.84),
        };
        let width = if shot == Full { 0.42 } else { 1.32 };
        Orbit {
            focus: pose.transform_point(aim),
            yaw: pose.rotation.to_euler(EulerRot::YXZ).0 + yaw,
            pitch,
            distance: distance * (width / aspect.max(0.25)).max(1.),
            fit,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn input(
    scene: Res<Scene>,
    mode: Res<ViewMode>,
    mut visit: ResMut<VisitCamera>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    projection: WorldProjection,
    hosts: Query<&Transform, With<Host>>,
    mut patrol: ResMut<Patrol>,
    controls: Query<(Ref<Interaction>, Has<Visit>)>,
    build: Res<BuildState>,
    selected: Res<SelectedChargerEntity>,
    energy: Res<EnergyView>,
) {
    if !scene.active || mode.photo.is_some() || mode.flat {
        return;
    }
    if visit.prior.is_some()
        && !mode.view_controls
        && !mode.manage
        && keys.just_pressed(KeyCode::Escape)
    {
        keys.clear_just_pressed(KeyCode::Escape);
        visit.toggle = true;
        return;
    }
    if mode.follow.enabled
        || mode.locations
        || energy.open
        || selected.0.is_some()
        || build.selected_tool != BuildTool::Select
    {
        return;
    }
    if keys.just_pressed(KeyCode::KeyO)
        || controls
            .iter()
            .any(|(v, action)| action && v.is_changed() && *v == Interaction::Pressed)
    {
        patrol.choosing = false;
        visit.toggle = true;
        return;
    }
    if pointer.just_pressed
        && !mode.view_controls
        && !controls.iter().any(|(i, _)| *i != Interaction::None)
        && let Ok(host) = hosts.single()
        && let Some(ray) = pointer
            .screen_position
            .and_then(|p| projection.active()?.ray(p))
    {
        let body = Aabb3d::new(host.translation + Vec3::Y * 0.91, vec3(0.4, 0.91, 0.4));
        if RayCast3d::from_ray(ray, f32::INFINITY)
            .aabb_intersection_at(&body)
            .is_some()
        {
            *pointer = GamePointer::default();
            visit.toggle = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn aim(
    mut visit: ResMut<VisitCamera>,
    (patrol, hero): (Res<Patrol>, Res<kilowatt_tycoon::resources::HeroAssignment>),
    mut mode: ResMut<ViewMode>,
    mut orbit: Single<&mut Orbit>,
    hosts: Query<(&Host, &Transform)>,
    scene: Res<Scene>,
    sites: Res<MultiSiteManager>,
    state: Res<State<AppState>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time<Real>>,
    controls: Query<(&Interaction, &Lens), Changed<Interaction>>,
    selected: Res<SelectedChargerEntity>,
    build: Res<BuildState>,
    energy: Res<EnergyView>,
    scenery: sightline::Scenery,
) {
    let toggle = std::mem::take(&mut visit.toggle);
    if !toggle && visit.prior.is_none() {
        return;
    }
    let Ok((host, transform)) = hosts.single() else {
        visit.prior = None;
        return;
    };
    if scene.site != sites.viewed_site_id || Some(host.site) != scene.site {
        visit.prior = None;
        return;
    }
    if mode.photo.is_some() {
        if patrol.destination().is_some() && mode.portrait == Some(Shot::Full) {
            mode.focus = Some(follow_operator(
                &mut visit, &patrol, None, transform, orbit.fit,
            ));
        }
        return;
    }
    if mode.flat
        || mode.follow.enabled
        || energy.open
        || selected.0.is_some()
        || *state.get() != AppState::Playing
        || mode.locations
        || build.selected_tool != BuildTool::Select
        || keys.any_just_pressed([KeyCode::KeyF, KeyCode::KeyP])
    {
        if let Some(prior) = visit.prior.take() {
            **orbit = prior;
            if selected.0.is_none() {
                mode.focus = None;
            }
        }
        return;
    }
    if keys.any_just_pressed([KeyCode::KeyV, KeyCode::KeyC])
        || controls.iter().any(|(press, lens)| {
            *press == Interaction::Pressed
                && matches!(lens, Lens::Row | Lens::Neighborhood | Lens::Workshop)
        })
    {
        // Keep the camera target just set by lens_controls.
        visit.prior = None;
        return;
    }
    if mode.reset
        || keys.just_pressed(KeyCode::Home)
        || super::navigation::direction(&keys, true) != Vec2::ZERO
    {
        if visit.prior.take().is_some() {
            mode.focus = None;
        }
        return;
    }
    if toggle {
        mode.view_controls = false;
        visit.tracking = None;
        visit.manual = None;
        visit.view = default();
        if let Some(prior) = visit.prior.take() {
            mode.focus = Some(prior);
            return;
        }
        visit.prior = Some(**orbit);
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let post = visit.view.survey(
        transform.translation,
        &scene,
        site,
        &scenery,
        hero.target().map(|(_, id)| id),
    );
    let mut shot = follow_operator(&mut visit, &patrol, post, transform, orbit.fit);
    let automatic = visit.manual.is_none();
    shot = visit.view.frame(shot, automatic);
    let motion = mode.nav.frame;
    let turn = f32::from(keys.pressed(KeyCode::KeyE)) - f32::from(keys.pressed(KeyCode::KeyQ));
    if motion.adjusting() || turn != 0. || motion.stride.is_some() || patrol.redirect {
        // Pivot around the moving body, even at the entrance, where the
        // portrait's original aim point is behind the operator.
        let manual = visit.manual.get_or_insert_with(|| {
            shot.distance = shot.eye().distance(transform.translation + Vec3::Y * 0.96);
            if motion.stride.is_some() || patrol.redirect {
                shot.pitch = 0.61;
                shot.distance = 7.8;
                shot.yaw = orbit.yaw;
            }
            shot
        });
        manual.yaw += motion.turn.x + turn * time.delta_secs().min(0.1) * 1.65;
        manual.pitch = (manual.pitch + motion.turn.y).clamp(0.09, 1.46);
        manual.distance = (manual.distance * (-motion.magnification()).exp()).clamp(2.25, 32.);
    }
    if let Some(manual) = visit.manual {
        shot = Orbit {
            focus: transform.translation + Vec3::Y * 0.96,
            fit: orbit.fit,
            ..manual
        };
        visit.view.anticipate(&mut shot);
    }
    mode.focus = Some(shot);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn caption(
    mut commands: Commands,
    visit: Res<VisitCamera>,
    mode: Res<ViewMode>,
    hosts: Query<(&Host, &Transform, &motion::Action)>,
    patrol: Res<Patrol>,
    hero: Res<kilowatt_tycoon::resources::HeroAssignment>,
    units: Query<&kilowatt_tycoon::components::Charger>,
    (window, scale): (Single<&Window>, Res<UiScale>),
    modals: Query<(), BlockingModal>,
    server: Res<AssetServer>,
    overlay: Query<(Entity, &Caption)>,
    mut buttons: Query<(&Interaction, &mut BackgroundColor), With<HeroButton>>,
    mut lines: Query<&mut Text, With<Activity>>,
) {
    let showing = visit.meeting()
        && mode.photo.is_none()
        && !mode.view_controls
        && !mode.manage
        && modals.is_empty();
    let Some((host, pose, activity)) = hosts.single().ok().filter(|_| showing) else {
        for (entity, _) in &overlay {
            commands.entity(entity).try_despawn();
        }
        return;
    };
    let compact = window.width() < 1000. || window.height() < 580.;
    let size = if compact { status::size(&scale) } else { 1. };
    let (command, action) = if patrol.destination().is_some() {
        (Order::Stop, "Stop here")
    } else if patrol.away || hero.target().is_some() {
        (Order::Recall, "Recall")
    } else {
        (Order::Move, "Set route")
    };
    let status = patrol
        .message()
        .map(String::from)
        .or_else(|| patrol.journey(pose.translation.xz(), &units))
        .or_else(|| match activity {
            motion::Action::Walk => Some("Walking".into()),
            motion::Action::Run => Some("Running".into()),
            _ => None,
        })
        .or_else(|| patrol.status(&hero))
        .unwrap_or_else(|| "On foot".into());
    let title = format!("{}   ·   {status}", host.kind.call_sign());
    for (entity, old) in &overlay {
        if old.command != command || old.compact != compact || old.scale != size {
            commands.entity(entity).try_despawn();
            continue;
        }
        for mut line in &mut lines {
            line.set_if_neq(Text::new(&title));
        }
        for (press, mut color) in &mut buttons {
            color.set_if_neq(BackgroundColor(if *press == Interaction::None {
                Color::srgb_u8(31, 55, 72)
            } else {
                Color::srgb_u8(48, 82, 101)
            }));
        }
        return;
    }
    let font = server.load("kw://v2/art/Lato-Bold.ttf");
    let text = |s: String, font_size: f32, color| {
        (
            Text::new(s),
            TextFont {
                font: font.clone(),
                font_size: font_size * size,
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    };
    commands
        .spawn((
            Caption {
                command,
                compact,
                scale: size,
            },
            Node {
                position_type: PositionType::Absolute,
                right: px(16),
                max_width: percent(96.),
                flex_wrap: FlexWrap::Wrap,
                row_gap: px(8.),
                bottom: px(84),
                align_items: AlignItems::Center,
                column_gap: px(if compact { 6. * size } else { 12. }),
                padding: UiRect::axes(px(if compact { 8. * size } else { 16. }), px(12)),
                border: UiRect::all(px(1)),
                ..default()
            },
            GlobalZIndex(26),
            FocusPolicy::Block,
            Interaction::None,
            BorderRadius::all(px(12)),
            BorderColor::all(Color::srgb_u8(55, 77, 101)),
            BackgroundColor(Color::srgba(0.035, 0.075, 0.116, 0.965)),
        ))
        .with_children(|p| {
            p.spawn(Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(4),
                ..default()
            })
            .with_children(|labels| {
                labels.spawn((Activity, text(title, 18., Color::srgb_u8(246, 245, 237))));
                let instruction = if compact {
                    "Tap to go   ·   Hold to run   ·   Drag to orbit"
                } else {
                    "WASD to walk   ·   Hold right-click to run   ·   Drag to orbit"
                };
                labels.spawn(text(instruction.into(), 14., Color::srgb_u8(177, 202, 219)));
            });
            for (key, label, name) in [
                (KeyCode::KeyH, action, action),
                (
                    KeyCode::F8,
                    if compact { "Portrait" } else { "Portrait   F8" },
                    "Hero portrait",
                ),
                (
                    KeyCode::KeyG,
                    if compact { "Group" } else { "Group photo   G" },
                    "Group photo",
                ),
                (
                    KeyCode::KeyO,
                    if compact { "Map" } else { "Back to map   Esc" },
                    "Back to map",
                ),
            ] {
                // Hero in the permanent toolbar already opens the map
                // picker. Leave the space by the hero's feet free on mobile.
                if compact && key == KeyCode::KeyH && command == Order::Move {
                    continue;
                }
                let mut button = p.spawn((
                    Button,
                    HeroButton,
                    Name::new(name),
                    Node {
                        border: UiRect::all(px(1)),
                        padding: UiRect::axes(
                            px(if compact { 9. * size } else { 12. }),
                            px(9. * size),
                        ),
                        ..default()
                    },
                    BorderRadius::all(px(8)),
                    BorderColor::all(Color::srgb_u8(61, 95, 116)),
                    BackgroundColor(Color::srgb_u8(31, 55, 72)),
                ));
                if key == KeyCode::KeyH {
                    button.insert(command);
                } else if key == KeyCode::F8 {
                    button.insert(super::photo::PhotoButton);
                } else if key == KeyCode::KeyG {
                    button.insert(super::photo::GroupButton);
                } else {
                    button.insert(Visit);
                }
                button.with_child(text(label.to_owned(), 15., Color::srgb_u8(116, 233, 176)));
            }
        });
}
