//! Station upgrades in the 3D game. Comparing a card never emits a purchase.
//! Only the explicit action carries the same UpgradeButton as the 2D sidebar.
use super::{
    ViewMode, deck,
    management::{BlockingModal, EnergyView},
};
use bevy::{prelude::*, ui::UiSystems};
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    resources::*,
    states::AppState,
    systems::GameSystemSet,
    ui::{self, SecondaryNav as Tab},
};

mod catalog;
mod panel;

use catalog::{ALL, Offer, Status};

#[derive(Component)]
pub(super) struct Gallery;

#[derive(Component)]
pub(super) struct Sheet;

#[derive(Component)]
pub(super) struct Listing;

#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    #[default]
    Demand,
    Power,
    Maintenance,
    Security,
}

impl Group {
    const ALL: [Self; 4] = [Self::Demand, Self::Power, Self::Maintenance, Self::Security];

    fn of(id: UpgradeId) -> Self {
        use UpgradeId::*;
        match id {
            DemandBoost | Marketing | DynamicPricing => Self::Demand,
            SmartLoadShedding | AdvancedPowerManagement => Self::Power,
            OemDetect | OemOptimize => Self::Maintenance,
            CyberFirewall | AgenticSoc => Self::Security,
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub(super) enum Control {
    Expand(Group),
    Preview(UpgradeId),
    Back,
    Close,
    Page(Tab),
    Install(UpgradeId),
}

#[derive(Resource, Default)]
struct Selection {
    site: Option<SiteId>,
    group: Option<Group>,
    focus: Option<UpgradeId>,
}

/// Quantized state. Money and the countdown are updated in place so a running
/// station doesn't recreate an entire menu every time a customer pays.
#[derive(PartialEq)]
struct Page {
    connected: bool,
    site: SiteId,
    restriction: Option<&'static str>,
    group: Option<Group>,
    focus: Option<UpgradeId>,
    status: [Status; ALL.len()],
}

impl Page {
    fn offers(&self) -> impl Iterator<Item = (UpgradeId, Status)> {
        ALL.into_iter()
            .zip(self.status)
            .filter(|(id, _)| !self.connected || id.available_in_connected_play())
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Selection>()
        .add_systems(Startup, panel::load)
        .add_systems(
            Update,
            back.in_set(GameSystemSet::Input)
                .before(super::management::escape)
                .run_if(in_state(AppState::Playing))
                .run_if(not(any_match_filter::<BlockingModal>)),
        )
        .add_systems(
            Update,
            choose
                .in_set(GameSystemSet::UiUpdate)
                .after(ui::handle_secondary_tab_clicks)
                .before(ui::update_secondary_tab_row)
                .run_if(in_state(AppState::Playing))
                .run_if(not(any_match_filter::<BlockingModal>)),
        )
        .add_systems(
            PostUpdate,
            (
                menu,
                panel::refresh,
                panel::links,
                panel::add_advice,
                panel::advice_visibility,
                panel::highlight,
            )
                .chain()
                .after(super::sync_camera)
                .after(super::hud::controls)
                .before(UiSystems::Prepare),
        );
}

fn back(
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    mut selection: ResMut<Selection>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
) {
    if showing(&mode, &nav)
        && keys.just_pressed(KeyCode::Escape)
        && selection.focus.take().is_some()
    {
        keys.clear_just_pressed(KeyCode::Escape);
    }
}

fn showing(mode: &ViewMode, nav: &ui::NavigationState) -> bool {
    mode.compact && mode.drawer && nav.secondary == Tab::Upgrades && mode.photo.is_none()
}

#[allow(clippy::too_many_arguments)]
fn choose(
    mut mode: ResMut<ViewMode>,
    mut nav: ResMut<ui::NavigationState>,
    mut focus: ResMut<Selection>,
    mut build: ResMut<BuildState>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut energy: ResMut<EnergyView>,
    sites: Res<MultiSiteManager>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(&Interaction, &Control), Changed<Interaction>>,
    galleries: Query<(), With<Gallery>>,
) {
    if mode.flat && keys.just_pressed(KeyCode::KeyU) {
        build.cancel_placement();
        selected.0 = None;
        nav.set_secondary(Tab::Upgrades);
        return;
    }
    if !mode.compact || mode.flat || mode.photo.is_some() {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let action = buttons
        .iter()
        .find_map(|(state, control)| (*state == Interaction::Pressed).then_some(*control));
    if keys.just_pressed(KeyCode::KeyU) {
        mode.drawer = !showing(&mode, &nav);
        if mode.drawer {
            nav.set_secondary(Tab::Upgrades);
        }
    } else if let Some(action) = action {
        match action {
            Control::Back => focus.focus = None,
            Control::Expand(group) => {
                focus.group = if focus.group == Some(group) {
                    None
                } else {
                    Some(group)
                };
                focus.focus = None;
            }
            Control::Preview(id) => {
                if mode.connected && !id.available_in_connected_play() {
                    return;
                }
                focus.group = Some(Group::of(id));
                nav.set_secondary(Tab::Upgrades);
                mode.drawer = true;
                focus.focus = Some(id);
                focus.site = Some(site.id);
            }
            Control::Page(tab) => {
                nav.set_secondary(tab);
                mode.drawer = true;
                energy.open = false;
            }
            Control::Close => mode.drawer = false,
            Control::Install(_) => {} // The shared purchase handler runs next.
        }
    }
    if showing(&mode, &nav) && (galleries.is_empty() || focus.site != Some(site.id)) {
        // Toolbar, hotkey, locked controls and advice all enter the same gallery.
        if focus.site != Some(site.id) {
            *focus = Selection {
                site: Some(site.id),
                group: Some(Group::Demand),
                ..default()
            };
        }
        deck::cancel_tool(&mut build);
        mode.view_controls = false;
        mode.manage = false;
        mode.locations = false;
        mode.confirm_rental = None;
        mode.follow.enabled = false;
        selected.0 = None;
        energy.open = false;
    }
}

#[allow(clippy::too_many_arguments)]
fn menu(
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    mut commands: Commands,
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    mut selection: ResMut<Selection>,
    art: Res<panel::Art>,
    mut prior: Local<Option<Page>>,
    panels: Query<Entity, With<Gallery>>,
) {
    let site = sites.active_site().filter(|_| showing(&mode, &nav));
    if site.is_none() && prior.is_none() {
        return;
    }
    let next = site.map(|site| {
        let up = &site.site_upgrades;
        if selection.site != Some(site.id) {
            *selection = Selection {
                site: Some(site.id),
                group: Some(Group::Demand),
                ..default()
            };
        }
        Page {
            connected: mode.connected,
            site: site.id,
            restriction: ui::station_restriction(session.as_deref()),
            group: selection.group,
            focus: selection
                .focus
                .filter(|id| !mode.connected || id.available_in_connected_play()),
            status: ALL.map(|id| Status::at(up, id, game.cash)),
        }
    });
    if *prior == next {
        return;
    }
    for root in &panels {
        commands.entity(root).despawn();
    }
    if let (Some(page), Some(site)) = (&next, site) {
        panel::spawn(&mut commands, &art, page, site);
    } else {
        *selection = Selection::default();
    }
    *prior = next;
}
