//! Full-window camera for watching the running simulation. A click exits
//! without activating a control or placing anything underneath it.
use super::{
    Orbit, Scene, ViewMode,
    host::{Host, Shot},
    management::EnergyView,
};
use bevy::prelude::*;
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    helpers::GamePointer,
    resources::{BuildState, BuildTool, MultiSiteManager, SelectedChargerEntity, SiteGrid},
    states::{self, AppState, SetupStep},
    systems::{BlockingModal, GameSystemSet, world_input_enabled},
};

#[derive(Component)]
pub(super) struct PhotoButton;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        toggle
            .before(GameSystemSet::BuildInput)
            .before(GameSystemSet::Input)
            .before(states::toggle_pause),
    );
}

// Wait for a single finger to lift so a pinch never closes the photo.
// A quick tap can start and end between two WebGL frames. Consume both
// edges before navigation can interpret the same tap as a hero order.
pub(super) fn exit_tap(touches: &mut Touches, pending: &mut Option<u64>) -> bool {
    let contacts = {
        let mut fingers = touches.iter().chain(touches.iter_just_released());
        (fingers.next(), fingers.next())
    };
    let (Some(finger), None) = contacts else {
        *pending = None;
        return false;
    };
    let id = finger.id();
    if touches.any_just_canceled()
        || finger.distance().length_squared() >= super::navigation::TOUCH_SLOP.powi(2)
    {
        *pending = None;
    } else if touches.just_pressed(id) {
        *pending = Some(id);
    }
    if touches.just_released(id) && pending.take() == Some(id) {
        touches.clear_just_pressed(id);
        touches.clear_just_released(id);
        return true;
    }
    false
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
    (mut pointer, mut touches, mut pending): (
        ResMut<GamePointer>,
        ResMut<Touches>,
        Local<Option<u64>>,
    ),
    mut actions: Query<(&mut Interaction, Has<PhotoButton>)>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let allowed = scene.active
        && *state.get() == AppState::Playing
        && world_input_enabled(setup, Some(tutorial), modals)
        && scene.site == sites.viewed_site_id;
    let aspect = hud.logical_target_size().map_or(1.6, |s| s.x / s.y.max(1.));
    if let Some(prior) = mode.photo {
        let tap = exit_tap(&mut touches, &mut pending);
        let exit = !allowed
            || keys.any_just_pressed([KeyCode::F8, KeyCode::Escape, KeyCode::F6, KeyCode::KeyP])
            || tap
            || (pointer.just_pressed && !pointer.is_touch && !touches.any_just_pressed())
            || mouse.just_pressed(MouseButton::Right);
        // A click to exit must not press an invisible button beneath the photo.
        for (mut action, _) in &mut actions {
            action.set_if_neq(Interaction::None);
        }
        *pointer = GamePointer::default();
        mouse.clear_just_pressed(MouseButton::Right);
        if exit {
            keys.clear_just_pressed(KeyCode::Escape);
            hud.is_active = true;
            mode.photo = None;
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
                site,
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
        .any(|(a, photo)| photo && *a == Interaction::Pressed);
    if !clicked && !keys.just_pressed(KeyCode::F8) {
        return;
    }
    // The finger opening the portrait must lift before another tap can exit.
    *pending = None;
    mode.view_controls = false;
    hud.is_active = false;
    let prior = mode.focus.unwrap_or(**orbit);
    mode.photo = Some(prior);
    if visit.meeting() {
        if let Ok((host, transform)) = hosts.single() {
            mode.portrait = Some(Shot::Full);
            mode.focus = Some(host.compose(transform, Shot::Full, orbit.fit, aspect));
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
