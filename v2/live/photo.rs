//! Full-window camera for watching the running simulation. A click exits
//! without activating a control or placing anything underneath it.
use super::{
    Orbit, Scene, ViewMode,
    host::{Host, Shot},
    management::EnergyView,
};
use bevy::prelude::*;
use kilowatt_tycoon::{
    helpers::GamePointer,
    resources::{BuildState, BuildTool, MultiSiteManager, SelectedChargerEntity, SiteGrid},
    states::{self, AppState, SetupStep},
    systems::{BlockingModal, GameSystemSet, world_input_enabled},
};

#[derive(Component)]
pub(super) struct PhotoButton;

#[derive(Component)]
pub(super) struct GroupButton;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        toggle
            .before(GameSystemSet::BuildInput)
            .before(GameSystemSet::Input)
            .before(states::toggle_pause),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn toggle(
    mut mode: ResMut<ViewMode>,
    mut hud: Single<&mut Camera, With<IsDefaultUiCamera>>,
    mut orbit: Single<&mut Orbit>,
    (scene, sites): (Res<Scene>, Res<MultiSiteManager>),
    (visit, hosts): (Res<super::host::VisitCamera>, Query<(&Host, &Transform)>),
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    modals: Query<(), BlockingModal>,
    tutorial: Res<kilowatt_tycoon::resources::TutorialState>,
    build: Res<BuildState>,
    selected: Res<SelectedChargerEntity>,
    energy: Res<EnergyView>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut pointer: ResMut<GamePointer>,
    mut actions: Query<(&mut Interaction, Has<PhotoButton>, Has<GroupButton>)>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let allowed = scene.active
        && *state.get() == AppState::Playing
        && world_input_enabled(setup, Some(tutorial), modals)
        && scene.site == sites.viewed_site_id;
    let aspect = hud.logical_target_size().map_or(1.6, |s| s.x / s.y.max(1.));
    if let Some(prior) = mode.photo {
        let exit = !allowed
            || keys.any_just_pressed([KeyCode::F8, KeyCode::Escape, KeyCode::F6, KeyCode::KeyP])
            || (mode.group_photo && keys.just_pressed(KeyCode::KeyG))
            || pointer.just_pressed
            || mouse.just_pressed(MouseButton::Right);
        for (mut action, ..) in &mut actions {
            action.set_if_neq(Interaction::None);
        }
        *pointer = GamePointer::default();
        mouse.clear_just_pressed(MouseButton::Right);
        if exit {
            keys.clear_just_pressed(KeyCode::Escape);
            hud.is_active = true;
            mode.photo = None;
            mode.group_photo = false;
            mode.portrait = None;
            if !mode.follow.enabled {
                mode.focus = None;
                **orbit = prior;
            }
        } else if keys.just_pressed(KeyCode::KeyC)
            && let Some(shot) = mode.portrait
            && let Ok((host, transform)) = hosts.single()
        {
            mode.portrait = Some(shot.next());
            mode.focus = Some(host.compose(transform, shot.next(), orbit.fit, aspect));
        } else if keys.just_pressed(KeyCode::KeyC)
            && !mode.follow.enabled
            && !visit.meeting()
            && selected.0.is_none()
            && let Some(site) = sites.active_site()
        {
            mode.focus = Some(super::neighborhood::visit(
                site.archetype,
                mode.focus.as_ref().unwrap_or(&orbit),
                keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
            ));
        }
        return;
    }
    if !allowed || energy.open || build.selected_tool != BuildTool::Select {
        return;
    }
    let clicked = actions
        .iter()
        .any(|(a, photo, _)| photo && *a == Interaction::Pressed);
    let group = visit.meeting()
        && (keys.just_pressed(KeyCode::KeyG)
            || actions
                .iter()
                .any(|(a, _, group)| group && *a == Interaction::Pressed));
    if !group && !clicked && !keys.just_pressed(KeyCode::F8) {
        return;
    }
    mode.view_controls = false;
    hud.is_active = false;
    let prior = mode.focus.unwrap_or(**orbit);
    mode.photo = Some(prior);
    mode.group_photo = group;
    if visit.meeting() {
        if let Ok((host, transform)) = hosts.single() {
            if group {
                mode.focus = Some(super::host::group_portrait(transform, orbit.fit, aspect));
            } else {
                mode.portrait = Some(Shot::Full);
                mode.focus = Some(host.compose(transform, Shot::Full, orbit.fit, aspect));
            }
        }
        return;
    }
    // A focused inspection or tracking shot is already composed. For the
    // overview, lower the eye to the customer side of the nearest row.
    if !mode.follow.enabled
        && selected.0.is_none()
        && mode.focus.is_none()
        && orbit.distance > 0.58 * orbit.fit
        && orbit.focus.length_squared() < 0.01
        && let Some(site) = sites.active_site()
    {
        let mut bays = site
            .grid
            .get_charger_bays()
            .into_iter()
            .map(|(x, y, _)| scene.map(site.world_offset() + SiteGrid::grid_to_world(x, y)));
        if let Some(first) = bays.next() {
            let (lo, hi) = bays.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
            orbit.focus =
                lo.lerp(hi, 0.5) + vec3(-(hi.x - lo.x) * 0.16, 1.44, (hi.z - lo.z) * 0.235);
            orbit.distance = ((hi.x - lo.x) * 0.52 + (hi.z - lo.z) * 0.39 + 4.1).clamp(14., 36.);
            orbit.pitch = 0.332;
            orbit.yaw = -0.399;
        }
    }
}
