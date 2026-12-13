//! Bridge native management views to the original selection, tabs and camera.
//! The core owns charger action eligibility, payment and repair dispatch.
use super::{Orbit, Scene, ViewMode, equipment, inspect};
use bevy::{prelude::*, ui::UiSystems};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger},
    helpers::WorldView,
    resources::{BuildState, BuildTool, MultiSiteManager, SelectedChargerEntity},
    states::{self, AppState, SetupStep},
    systems::GameSystemSet,
    ui,
};

mod views;
pub(super) use views::Bay;
pub(super) use views::{Detail, View};

#[derive(Resource, Default)]
pub(super) struct EnergyView {
    pub open: bool,
}

#[derive(Component)]
pub(super) struct EnergyButton;

#[derive(Component)]
pub(super) struct PowerControls;

pub(super) use kilowatt_tycoon::systems::BlockingModal;

pub(super) fn playable_rect(view: &WorldView, ui_scale: f32) -> Option<Rect> {
    let rect = view.playable_rect()?;
    Some(Rect::from_corners(rect.min / ui_scale, rect.max / ui_scale))
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<EnergyView>()
        .add_systems(
            Update,
            escape
                .in_set(GameSystemSet::Input)
                .before(kilowatt_tycoon::systems::build_keyboard_shortcuts)
                .before(states::toggle_pause)
                .before(ui::close_radial_menu_on_deselect),
        )
        .add_systems(
            Update,
            commands
                .in_set(GameSystemSet::UiUpdate)
                .after(ui::handle_fault_row_clicks)
                .before(ui::update_operations_panel)
                .before(ui::handle_radial_menu_buttons),
        )
        .add_systems(
            PostUpdate,
            reserve_panel
                .after(super::observe::track)
                .before(super::sync_camera)
                // The inspector closes as soon as Garage takes over. Track
                // that deselection now so it can't cancel the camera return
                // on the first frame back at the station.
                .run_if(not(any_match_filter::<(
                    BlockingModal,
                    Without<kilowatt_tycoon::systems::garage::OnSite>,
                )>))
                .before(UiSystems::Prepare),
        );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn escape(
    mut mode: ResMut<ViewMode>,
    mut build: ResMut<BuildState>,
    mut input: ResMut<ButtonInput<KeyCode>>,
    navigation: Res<ui::NavigationState>,
    mut energy: ResMut<EnergyView>,
    mut selected: ResMut<SelectedChargerEntity>,
    scene: Res<Scene>,
    state: Res<State<AppState>>,
    modals: Query<(), BlockingModal>,
    mut details: Query<&mut inspect::Details>,
    mut customizing: ResMut<super::hud::kit::Customizing>,
) {
    if scene.active
        && *state.get() == AppState::Playing
        && input.just_pressed(KeyCode::Escape)
        && modals.is_empty()
    {
        if mode.manage {
            mode.manage = false;
        } else if mode.view_controls {
            mode.view_controls = false;
        } else if mode.locations {
            if mode.confirm_rental.take().is_none() {
                mode.locations = false;
            }
        } else if energy.open {
            energy.open = false;
            selected.0 = None;
        } else if let Some(unit) = selected.0 {
            if !details.single_mut().is_ok_and(|mut page| page.back(unit)) {
                selected.0 = None;
            }
        } else if customizing.0 == Some(build.selected_tool) {
            customizing.0 = None;
        } else if build.selected_tool != BuildTool::Select || build.is_dragging {
            // Shared build input cancels a tool before a later press can
            // close the drawer or pause the shift.
            return;
        } else if mode.follow.enabled {
            mode.follow.enabled = false;
        } else if mode.compact && mode.drawer {
            mode.manage = matches!(
                navigation.primary,
                ui::PrimaryNav::Strategy | ui::PrimaryNav::Stats
            );
            mode.drawer = false;
            super::deck::cancel_tool(&mut build);
        } else if mode.connected {
            mode.local_menu = true;
        } else {
            return;
        }
        input.clear_just_pressed(KeyCode::Escape);
    }
}

fn cycle(list: &[(u32, Entity)], current: Entity, reverse: bool) -> Option<Entity> {
    let i = list.iter().position(|(_, id)| *id == current)?;
    let n = list.len();
    Some(
        list[if reverse {
            (i + n - 1) % n
        } else {
            (i + 1) % n
        }]
        .1,
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn commands(
    mut energy: ResMut<EnergyView>,
    mut mode: ResMut<ViewMode>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut build: ResMut<BuildState>,
    scene: Res<Scene>,
    state: Res<State<AppState>>,
    setup: Option<Res<SetupStep>>,
    tutorial: Res<kilowatt_tycoon::resources::TutorialState>,
    sites: Res<MultiSiteManager>,
    keys: Res<ButtonInput<KeyCode>>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    mut lens: Single<(&mut Orbit, &Camera)>,
    (handling, reels, mut inspections): (
        Res<super::handling::Handling>,
        Res<equipment::lead::Leads>,
        MessageReader<ui::UnitInspected>,
    ),
    pressed: Query<
        (
            &Interaction,
            Option<&inspect::Command>,
            Has<EnergyButton>,
            Option<&super::deck::Action>,
            Option<&super::view_bar::Lens>,
            Option<&super::meters::ChargerBadge>,
        ),
        Changed<Interaction>,
    >,
    modals: Query<(), BlockingModal>,
) {
    if !scene.active
        || *state.get() != AppState::Playing
        || setup.is_some()
        || tutorial.current_step.is_some_and(|s| s.shows_modal())
    {
        energy.open = false;
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    if let Some(id) = selected.0
        && (!chargers.get(id).is_ok_and(|(_, _, b)| b.site_id == site.id)
            || (build.selected_tool != BuildTool::Select && !selected.is_changed()))
    {
        selected.0 = None;
    }
    if !modals.is_empty() {
        return;
    }
    use inspect::Command::*;
    let mut action = if keys.just_pressed(KeyCode::BracketLeft) {
        Some(Previous)
    } else if keys.just_pressed(KeyCode::BracketRight) {
        Some(Next)
    } else if keys.just_pressed(KeyCode::KeyZ) {
        Some(Focus)
    } else if keys.just_pressed(KeyCode::KeyM) && mode.photo.is_none() {
        Some(Meter)
    } else if keys.just_pressed(KeyCode::KeyK) && mode.photo.is_none() {
        Some(Cable)
    } else {
        None
    };
    let mut toggle = keys.just_pressed(KeyCode::KeyP);
    if inspections.read().any(|e| Some(e.0) == selected.0) {
        energy.open = false;
        mode.manage = false;
        mode.drawer = false;
        action = Some(Focus);
    }
    for (press, cmd, button, metric, lens_button, badge) in &pressed {
        if *press != Interaction::Pressed {
            continue;
        }
        if cmd.is_some() {
            action = cmd.copied();
        }
        if let Some(badge) = badge
            && energy.open
            && build.selected_tool == BuildTool::Select
            && chargers
                .get(badge.0)
                .is_ok_and(|(_, _, b)| b.site_id == site.id)
        {
            selected.0 = Some(badge.0);
            action = Some(Focus);
        }
        toggle |= button || metric == Some(&super::deck::Action::Demand);
        if lens_button == Some(&super::view_bar::Lens::Camera) {
            energy.open = false;
        }
    }
    // The live energy map, report and power settings are separate pages.
    // Switching to the map always puts away a pending purchase.
    if toggle && mode.photo.is_none() {
        energy.open = !energy.open;
        if energy.open {
            super::deck::cancel_tool(&mut build);
            mode.manage = false;
            mode.drawer = false;
            mode.locations = false;
            mode.confirm_rental = None;
            mode.view_controls = false;
            selected.0 = None;
            mode.follow.enabled = false;
        }
        return;
    }
    let Some(id) = selected.0 else {
        return;
    };
    energy.open = false;
    if selected.is_changed() && mode.compact {
        // Inspecting a fault replaces the list so the bay has room to focus.
        mode.drawer = false;
        mode.view_controls = false;
    }
    if action == Some(Close) {
        selected.0 = None;
        return;
    }
    if matches!(action, Some(Previous | Next)) {
        let mut list: Vec<_> = chargers
            .iter()
            .filter(|(_, c, owner)| owner.site_id == site.id && c.grid_position.is_some())
            .map(|(id, c, _)| {
                (
                    c.id.strip_prefix("chg_")
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(u32::MAX),
                    id,
                )
            })
            .collect();
        list.sort_unstable();
        selected.0 = cycle(&list, id, action == Some(Previous));
    }
    let live = mode
        .detail
        .is_some_and(|d| d.unit == id && d.view.button() == Cable);
    if (action.is_some() || live)
        && let Some((unit, c, _)) = selected.0.and_then(|id| chargers.get(id).ok())
        && let Some((x, y)) = c.grid_position
    {
        if action.is_some() {
            mode.follow.enabled = false;
        }
        let (orbit, camera) = &mut *lens;
        if let Some(detail) = mode.detail
            && action == Some(detail.view.button())
        {
            **orbit = detail.prior;
            mode.detail = None;
            mode.focus = None;
            return;
        }
        let base = equipment::mounting(&scene, site, (x, y));
        let model = equipment::model_for(c);
        let bay = views::Bay::new(
            unit,
            base,
            model,
            super::inspect::lead(c),
            equipment::lead::Suspension::at(site),
            &handling,
        );
        let mut prior = mode
            .detail
            .map_or_else(|| mode.focus.unwrap_or(**orbit), |d| d.prior);
        prior.fit = orbit.fit;
        // Next and previous stay in the same detail. Entering a new detail
        // never replaces the view that Back must restore.
        let choice = match action {
            Some(Focus | Meter | Cable) => action,
            _ => mode.detail.map(|d| d.view.button()),
        };
        match choice {
            Some(Meter) => {
                **orbit = equipment::meter_view(base, model, -1., 0., orbit.fit);
                mode.focus = Some(equipment::meter_view(base, model, -1., 0.48, orbit.fit));
                mode.detail = Some(Detail {
                    unit,
                    prior,
                    view: View::Meter,
                });
            }
            Some(Cable) => {
                let (shot, view) = bay.cable(unit, &reels, camera, orbit.fit);
                // Never sweep through a vehicle when crossing rows or
                // changing to a new customer on the opposite side.
                if action.is_some() || (shot.yaw - orbit.yaw).cos() < 0. {
                    **orbit = shot;
                }
                mode.focus = Some(shot);
                mode.detail = Some(Detail { unit, prior, view });
            }
            _ => {
                mode.detail = None;
                mode.focus =
                    Some(bay.focus(site.grid.canopy_covering_tile(x, y).is_some(), orbit.fit));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn reserve_panel(
    mut mode: ResMut<ViewMode>,
    mut energy: ResMut<EnergyView>,
    mut orbit: Single<&mut Orbit>,
    scale: Res<UiScale>,
    window: Single<&Window>,
    selected: Res<SelectedChargerEntity>,
    keys: Res<ButtonInput<KeyCode>>,
    sites: Res<MultiSiteManager>,
    scene: Res<Scene>,
    mut notifications: Query<&mut Node, With<ui::ToastContainer>>,
    mut prior_selection: Local<Option<Entity>>,
) {
    if mode.flat || mode.follow.enabled {
        energy.open = false;
    }
    let inset = if mode.flat {
        0.
    } else if energy.open {
        398.
    } else if selected.0.is_some() && !mode.manage && !mode.view_controls {
        inspect::DOCK_WIDTH * inspect::inspection_scale(scale.0) + 32.
    } else {
        0.
    };
    mode.inset = (inset * scale.0 * window.scale_factor()).round() as u32;
    for mut node in &mut notifications {
        let right = px(inset + 20.);
        if node.right != right {
            node.right = right;
        }
    }
    if let Some(Detail { unit, prior, .. }) = mode.detail
        && (selected.0 != Some(unit)
            || mode.flat
            || mode.follow.enabled
            || scene.site != sites.viewed_site_id)
    {
        if !mode.follow.enabled && scene.site == sites.viewed_site_id {
            **orbit = prior;
            mode.focus = None;
        }
        mode.detail = None;
    }
    if scene.site != sites.viewed_site_id {
        mode.before_energy = None;
        mode.focus = None;
    } else if energy.open {
        if mode.before_energy.is_none() {
            mode.before_energy = Some(**orbit);
            mode.reset = true;
        }
    } else if let Some(prior) = mode.before_energy.take()
        && !mode.reset
        && !mode.follow.enabled
        && selected.0.is_none()
    {
        **orbit = prior;
    }
    // Only dismiss a charger move on deselection. Tracking and returning
    // from a customer use the same lens while no charger is selected.
    let dismissed = prior_selection.is_some() && selected.0.is_none();
    *prior_selection = selected.0;
    if (dismissed && !mode.follow.enabled)
        || mode.flat
        || mode.reset
        || keys.just_pressed(KeyCode::Home)
    {
        mode.focus = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_inspection_wraps_and_ignores_stale_selection() {
        let a = Entity::from_raw_u32(5).unwrap();
        let b = Entity::from_raw_u32(7).unwrap();
        let list = [(2, a), (11, b)];
        assert_eq!(cycle(&list, a, true), Some(b));
        assert_eq!(cycle(&list, b, false), Some(a));
        assert_eq!(cycle(&list[..1], a, false), Some(a));
        assert_eq!(cycle(&list, Entity::PLACEHOLDER, false), None);
    }
}
