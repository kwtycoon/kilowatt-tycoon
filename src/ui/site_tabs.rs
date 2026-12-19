//! Site switcher tabs - UI for switching between owned sites

use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

use crate::resources::{MultiSiteManager, SiteArchetype, SiteId};

/// The classic strip owns its controls for as long as the same properties
/// are available. Income and selection change without replacing buttons.
#[derive(Component, Default)]
pub struct SiteTabsContainer(Option<Vec<SiteId>>);

/// Only the overhead strip uses these labels. The 3D location sheet
/// shares the input action but supplies its own visuals.
#[derive(Component)]
pub(super) struct TabLabels {
    name: Entity,
    income: Entity,
}

/// Component for individual site tab buttons
#[derive(Component)]
pub struct SiteTab {
    pub site_id: SiteId,
}

/// Component for sell site button
#[derive(Component)]
pub struct SellSiteButton {
    pub site_id: SiteId,
}

/// Spawn the site switcher tabs container
pub fn spawn_site_tabs(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        SiteTabsContainer::default(),
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(52.0),
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(4.0),
            padding: UiRect::all(Val::Px(8.0)),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.3)),
    ));
}

/// Membership changes after a purchase, sale or company switch. Site IDs
/// are unique within a company and establish the order of the tabs.
pub fn update_site_tabs(
    sites: Res<MultiSiteManager>,
    mut commands: Commands,
    mut containers: Query<(Entity, &mut SiteTabsContainer)>,
) {
    for (strip, mut tabs) in &mut containers {
        if tabs.0.as_ref().is_some_and(|ids| {
            ids.len() == sites.owned_sites.len()
                && ids.iter().all(|id| sites.owned_sites.contains_key(id))
        }) {
            continue;
        }
        let mut ids: Vec<_> = sites.owned_sites.keys().copied().collect();
        ids.sort_unstable();
        commands.entity(strip).despawn_related::<Children>();
        if ids.is_empty() {
            commands.spawn((
                ChildOf(strip),
                Text::new("No sites owned. Visit Rent tab to get started."),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.6, 0.6, 0.6)),
            ));
        }
        for &site_id in &ids {
            let button = commands
                .spawn((
                    ChildOf(strip),
                    Button,
                    SiteTab { site_id },
                    Node {
                        border_radius: BorderRadius::all(Val::Px(6.0)),
                        padding: UiRect::all(Val::Px(8.0)),
                        column_gap: Val::Px(6.0),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor::default(),
                ))
                .id();
            let name = commands
                .spawn((
                    ChildOf(button),
                    Text::default(),
                    TextFont {
                        font_size: FontSize::Px(13.0),
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ))
                .id();
            let income = commands
                .spawn((
                    ChildOf(button),
                    Text::default(),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.4, 0.9, 0.4)),
                ))
                .id();
            commands.entity(button).insert(TabLabels { name, income });
        }
        tabs.0 = Some(ids);
    }
}

pub(super) fn refresh_site_tabs(
    sites: Res<MultiSiteManager>,
    game: Res<crate::resources::GameState>,
    build: Res<crate::resources::BuildState>,
    mut tabs: Query<(&SiteTab, &TabLabels, &mut BackgroundColor)>,
    mut labels: Query<(&mut Text, &mut TextColor, &mut Node)>,
) {
    let today = &game.daily_history.current_day;
    let revenue = today.total_revenue();
    for (tab, fields, mut background) in &mut tabs {
        let Some(site) = sites.get_site(tab.site_id) else {
            continue;
        };
        let active = sites.viewed_site_id == Some(tab.site_id);
        let locked = build.is_open && !active;
        background.set_if_neq(BackgroundColor(if active {
            get_archetype_color(site.archetype)
        } else if locked {
            Color::srgba(0.15, 0.15, 0.15, 0.5)
        } else {
            Color::srgb(0.2, 0.2, 0.2)
        }));
        if let Ok((mut name, mut color, _)) = labels.get_mut(fields.name) {
            if **name != site.name {
                name.0.clone_from(&site.name);
            }
            color.set_if_neq(TextColor(if locked {
                Color::srgba(1.0, 1.0, 1.0, 0.35)
            } else {
                Color::WHITE
            }));
        }
        if let Ok((mut text, _, mut node)) = labels.get_mut(fields.income) {
            let show = today.site_id == Some(tab.site_id) && revenue > 0.;
            let display = if show { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
            }
            if show {
                text.set_if_neq(Text::new(format!("+${revenue:.0}")));
            }
        }
    }
}

fn get_archetype_color(archetype: SiteArchetype) -> Color {
    match archetype {
        SiteArchetype::ParkingLot => Color::srgb(0.3, 0.5, 0.7), // Blue
        SiteArchetype::GasStation => Color::srgb(0.8, 0.5, 0.2), // Orange
        SiteArchetype::FleetDepot => Color::srgb(0.4, 0.4, 0.4), // Dark gray (industrial)
        SiteArchetype::Curbside => Color::srgb(0.13, 0.65, 0.53),
        SiteArchetype::Marina => Color::srgb(0.14, 0.58, 0.66),
        SiteArchetype::Frostpeak => Color::srgb(0.23, 0.68, 0.88),
        SiteArchetype::Dirtworks => Color::srgb(0.86, 0.48, 0.12),
        SiteArchetype::ScooterHub => Color::srgb(0.2, 0.7, 0.35), // Green (urban mobility)
    }
}

/// Handle site tab clicks (disabled while the day is running)
pub fn handle_site_tab_clicks(
    #[cfg(feature = "v2")] mut connected: Option<ResMut<crate::network::Session>>,
    build_state: Res<crate::resources::BuildState>,
    interaction_query: Query<(&Interaction, &SiteTab), (Changed<Interaction>, With<Button>)>,
    mut switch_events: MessageWriter<crate::events::SiteSwitchEvent>,
) {
    for (interaction, tab) in &interaction_query {
        if *interaction == Interaction::Pressed {
            #[cfg(feature = "v2")]
            if let Some(session) = connected.as_mut() {
                let _ = session.select(tab.site_id.0);
                continue;
            }
            if build_state.is_open {
                continue;
            }
            info!("Switching to site {:?}", tab.site_id);
            switch_events.write(crate::events::SiteSwitchEvent {
                target_site_id: tab.site_id,
            });
        }
    }
}

/// Handle sell site button clicks
pub fn handle_sell_site_clicks(
    interaction_query: Query<(&Interaction, &SellSiteButton), (Changed<Interaction>, With<Button>)>,
    mut multi_site: ResMut<MultiSiteManager>,
    mut game_state: ResMut<crate::resources::GameState>,
    mut sold_events: MessageWriter<crate::events::SiteSoldEvent>,
    transformers: Query<&crate::components::power::Transformer>,
    units: Query<(
        &crate::components::Charger,
        &crate::components::BelongsToSite,
    )>,
) {
    for (interaction, sell_btn) in &interaction_query {
        if *interaction == Interaction::Pressed {
            if units.iter().any(|(c, owner)| {
                owner.site_id == sell_btn.site_id && (c.isolated || c.connectors.service)
            }) {
                continue;
            }
            info!("Attempting to sell site {:?}", sell_btn.site_id);

            match multi_site.sell_site_with_condition(sell_btn.site_id, |entity| {
                transformers
                    .get(entity)
                    .is_ok_and(|t| t.site_id == sell_btn.site_id && t.destroyed)
            }) {
                Ok(refund_amount) => {
                    info!("Site {:?} sold for ${:.0}", sell_btn.site_id, refund_amount);

                    game_state.refund_site_sale(refund_amount);

                    // Trigger sold event for entity cleanup
                    sold_events.write(crate::events::SiteSoldEvent {
                        site_id: sell_btn.site_id,
                        refund_amount,
                    });
                }
                Err(e) => {
                    warn!("Failed to sell site {:?}: {}", sell_btn.site_id, e);
                }
            }
        }
    }
}
