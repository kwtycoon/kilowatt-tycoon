//! Station selection and rental review. The original SiteTab and RentSiteButton
//! handlers own switching, construction state, cash and ledger transactions.
use super::{
    ViewMode,
    deck::{Bays, money},
};
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use bevy_ecs_tiled::prelude::TiledMapAsset;
use kilowatt_tycoon::ui::input::Interaction;
use kilowatt_tycoon::{
    components::{BelongsToSite, Charger, ConnectorOperation},
    data::tiled_loader::{build_site_grid_from_map, extract_template_from_map},
    resources::{BuildState, GameDataAssets, GameState, MultiSiteManager, SiteArchetype, SiteId},
    systems::GameSystemSet,
    ui,
};
use std::collections::HashMap;

mod panel;

/// Two saved stations may have been built from the same starter template.
/// Distinguish them without renaming either property or changing its identity.
pub(super) fn station_label(
    sites: &MultiSiteManager,
    site: &kilowatt_tycoon::resources::SiteState,
) -> String {
    if sites
        .owned_sites
        .values()
        .any(|other| other.id != site.id && other.name == site.name)
    {
        format!("{} · #{}", site.name, site.id.0)
    } else {
        site.name.clone()
    }
}

#[derive(Component)]
struct Picker;

/// There is exactly one destination control for a given action. Only the
/// separate confirmation button ever carries the engine's RentSiteButton.
#[derive(Component)]
#[cfg_attr(
    target_arch = "wasm32",
    allow(
        dead_code,
        reason = "Native playtests use the destination to drive the picker."
    )
)]
pub(super) struct Destination(pub SiteArchetype);

#[derive(Component, Clone, Copy)]
enum Control {
    Close,
    Back,
    Review(SiteArchetype),
    Visit,
    Confirm,
}

#[derive(Component)]
enum Reading {
    Station(SiteId),
    Cash,
    Rent(f32),
    Equipment { cost: f32, rent: f32 },
    Remaining(f32),
    Shortfall(f32),
}

#[derive(PartialEq)]
struct Listing {
    kind: SiteArchetype,
    name: String,
    site: Option<SiteId>,
    capacity: f32,
    bays: Option<usize>,
    rent: f32,
    affordable: bool,
}

#[derive(PartialEq)]
struct Choices {
    entries: Vec<Listing>,
    current: Option<SiteId>,
    running: bool,
    confirm: Option<SiteArchetype>,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, panel::load)
        .add_systems(
            Update,
            choose
                .in_set(GameSystemSet::UiUpdate)
                .before(ui::handle_rent_button),
        )
        .add_systems(
            PostUpdate,
            (menu, refresh, panel::highlight)
                .chain()
                .after(super::sync_camera)
                .before(UiSystems::Prepare),
        );
}

fn choose(
    mut mode: ResMut<ViewMode>,
    buttons: Query<(&Interaction, &Control), Changed<Interaction>>,
) {
    if !mode.compact || !mode.locations || mode.photo.is_some() {
        return;
    }
    for (press, control) in &buttons {
        if *press != Interaction::Pressed {
            continue;
        }
        match *control {
            Control::Review(kind) => mode.confirm_rental = Some(kind),
            Control::Back => mode.confirm_rental = None,
            Control::Visit | Control::Confirm | Control::Close => {
                mode.locations = false;
                mode.confirm_rental = None;
            }
        }
        break;
    }
}

// Unrented properties have no SiteState. Count their authored bays from
// the same loaded TMX used by rent_site, once per map.
fn map_bays(map: &TiledMapAsset) -> Option<usize> {
    let layout = extract_template_from_map(&map.map)?.initial_layout?;
    let grid = build_site_grid_from_map(&map.map, layout.entry_pos?, layout.exit_pos?);
    Some(grid.get_parking_bays().len())
}

#[allow(clippy::too_many_arguments)]
fn menu(
    mut commands: Commands,
    mode: Res<ViewMode>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    build: Res<BuildState>,
    data: Option<Res<GameDataAssets>>,
    maps: Res<Assets<TiledMapAsset>>,
    art: Res<panel::Art>,
    mut previous: Local<Option<Choices>>,
    mut counts: Local<HashMap<SiteArchetype, usize>>,
    panels: Query<Entity, With<Picker>>,
) {
    let showing = mode.compact && mode.locations && mode.photo.is_none();
    if !showing && previous.is_none() {
        return;
    }
    let next = showing.then(|| {
        if mode.connected {
            // Different properties can share the same template. The saved
            // lot and its id identify the network station in this picker.
            let mut entries = sites
                .owned_sites
                .values()
                .map(|s| Listing {
                    kind: s.archetype,
                    name: station_label(&sites, s),
                    site: Some(s.id),
                    capacity: s.grid_capacity_kva,
                    bays: Some(s.grid.get_parking_bays().len()),
                    rent: 0.,
                    affordable: true,
                })
                .collect::<Vec<_>>();
            entries.sort_by_key(|s| s.site.map(|id| id.0));
            return Choices {
                entries,
                current: sites.viewed_site_id,
                running: false,
                confirm: None,
            };
        }
        let entries = sites
            .available_sites_list()
            .iter()
            .map(|source| {
                let kind = source.archetype;
                let owned = sites.owned_sites.values().find(|s| s.archetype == kind);
                if let std::collections::hash_map::Entry::Vacant(slot) = counts.entry(kind) {
                    let count = owned
                        .map(|s| s.grid.get_parking_bays().len())
                        .or_else(|| map_bays(maps.get(data.as_ref()?.tiled_maps.get(&kind)?)?));
                    if let Some(n) = count {
                        slot.insert(n);
                    }
                }
                Listing {
                    kind,
                    name: source.name.clone(),
                    site: owned.map(|s| s.id),
                    capacity: owned.map_or(source.grid_capacity_kva, |s| s.grid_capacity_kva),
                    bays: counts.get(&kind).copied(),
                    rent: source.rent_cost,
                    affordable: game.cash >= source.rent_cost,
                }
            })
            .collect();
        Choices {
            entries,
            current: sites.viewed_site_id,
            running: build.is_open,
            confirm: mode.confirm_rental,
        }
    });
    if *previous == next {
        return;
    }
    for e in &panels {
        commands.entity(e).despawn();
    }
    *previous = next;
    if let Some(choices) = previous.as_ref() {
        panel::spawn(&mut commands, &art, choices);
    }
}

/// Update labels in place so a new charge or payment never replaces the
/// button under a player's cursor.
fn refresh(
    game: Res<GameState>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    leads: Query<&ConnectorOperation>,
    mut readings: Query<(&Reading, &mut Text, &mut TextColor)>,
) {
    use panel::{GOLD, MINT, PAPER, SUB};
    for (reading, mut text, mut color) in &mut readings {
        let (value, tint) = match *reading {
            Reading::Station(id) if build.is_open && sites.viewed_site_id == Some(id) => {
                Bays::at(id, &chargers, &leads).status()
            }
            Reading::Station(id) => {
                let Some(site) = sites.get_site(id) else {
                    continue;
                };
                match site.grid.get_charger_bays().len() {
                    0 => ("No chargers installed".into(), GOLD),
                    1 => ("1 charger installed".into(), SUB),
                    n => (format!("{n} chargers installed"), SUB),
                }
            }
            Reading::Cash => (money(game.cash), PAPER),
            Reading::Rent(rent) if game.cash < rent => (
                format!(
                    "{}  ·  {} short",
                    money(rent),
                    money((rent - game.cash).ceil())
                ),
                GOLD,
            ),
            Reading::Rent(rent) => (format!("{}  one-time rent", money(rent)), PAPER),
            Reading::Equipment { cost, rent } => {
                let short = (cost + rent - game.cash).ceil();
                if short > 0. && game.cash >= rent {
                    (format!("{}  ·  {} short", money(cost), money(short)), GOLD)
                } else {
                    (money(cost), PAPER)
                }
            }
            Reading::Remaining(cost) => (
                money(game.cash - cost),
                if game.cash >= cost { MINT } else { GOLD },
            ),
            Reading::Shortfall(cost) => {
                (format!("{} short", money((cost - game.cash).ceil())), GOLD)
            }
        };
        if text.0 != value {
            text.0 = value;
        }
        color.set_if_neq(TextColor(tint));
    }
}
