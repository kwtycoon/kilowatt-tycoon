//! Rent panel UI - Location carousel for renting new sites

use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

use super::panel::spawn_panel_container;
use super::{NavigationState, PrimaryNav, SecondaryNav};
use crate::events::SiteSwitchEvent;
use crate::resources::{GameState, ImageAssets, MultiSiteManager, SiteArchetype, SiteListingInfo};

/// Carousel state for browsing available sites
#[derive(Resource, Debug, Clone, Default)]
pub struct RentCarouselState {
    pub current_index: usize,
}

/// Keep the displayed offer with its panel. A new panel always needs
/// content, even if the player just changed companies on the same page.
#[derive(Component, Default)]
pub struct RentPanel {
    displayed: Option<RentCard>,
}

struct RentCard {
    index: usize,
    count: usize,
    listing: Option<SiteListingInfo>,
    owned: bool,
    shortfall: u32,
}

/// Carousel navigation buttons
#[derive(Component, Debug, Clone, Copy)]
pub enum CarouselButton {
    Previous,
    Next,
}

/// Both views confirm a specific property at the price the player saw.
/// A carousel position alone cannot identify that offer after a refresh.
#[derive(Component)]
pub struct RentSiteButton {
    pub archetype: SiteArchetype,
    pub rent_cost: f32,
}

/// Spawn the rent panel
pub fn spawn_rent_panel(parent: &mut ChildSpawnerCommands) {
    spawn_panel_container(
        parent,
        SecondaryNav::RentLocations,
        RentPanel::default(),
        false, // Not visible by default
    )
    .with_children(|content| {
        // Panel will be populated by update system
        content.spawn((
            Text::new("Loading locations..."),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.7, 0.7, 0.7)),
        ));
    });
}

/// A meter tick can change the company and site manager every frame.
/// Replacing the pressed control before its input is read loses the click.
/// Only rebuild a visible card when the information on it changes.
pub fn update_rent_panel(
    sites: Res<MultiSiteManager>,
    carousel: Res<RentCarouselState>,
    game: Res<GameState>,
    image_assets: Res<ImageAssets>,
    mut panels: Query<(Entity, &Node, &mut RentPanel)>,
    mut commands: Commands,
) {
    for (entity, node, mut panel) in &mut panels {
        if node.display == Display::None {
            continue;
        }
        let listings = sites.available_sites_list();
        let index = carousel.current_index.min(listings.len().saturating_sub(1));
        let listing = listings.get(index);
        let owned = listing.is_some_and(|l| sites.owns_archetype(l.archetype));
        let shortfall = listing
            .filter(|_| !owned)
            .map_or(0, |l| (l.rent_cost - game.cash).max(0.).ceil() as u32);
        if panel.displayed.as_ref().is_some_and(|card| {
            card.index == index
                && card.count == listings.len()
                && card.listing.as_ref() == listing
                && card.owned == owned
                && card.shortfall == shortfall
        }) {
            continue;
        }

        let card = RentCard {
            index,
            count: listings.len(),
            listing: listing.cloned(),
            owned,
            shortfall,
        };
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|parent| {
                render_rent_panel_content(parent, &card, &image_assets);
            });
        panel.displayed = Some(card);
    }
}

fn render_rent_panel_content(
    panel: &mut ChildSpawnerCommands,
    offer: &RentCard,
    image_assets: &ImageAssets,
) {
    // Title
    panel.spawn((
        Text::new("Locations"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgb(0.4, 0.8, 1.0)),
    ));

    panel.spawn((
        Text::new("Choose a location."),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(Color::srgb(0.6, 0.6, 0.6)),
    ));

    let Some(current_site) = &offer.listing else {
        panel.spawn((
            Text::new("No sites available to rent."),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::srgb(0.7, 0.7, 0.7)),
        ));
        return;
    };

    // Carousel navigation
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|nav_row| {
            // Previous button
            let can_go_prev = offer.index > 0;
            nav_row
                .spawn((
                    Button,
                    Node {
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        width: Val::Px(40.0),
                        height: Val::Px(40.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(if can_go_prev {
                        Color::srgb(0.3, 0.4, 0.5)
                    } else {
                        Color::srgb(0.2, 0.2, 0.2)
                    }),
                    CarouselButton::Previous,
                ))
                .with_child((
                    ImageNode::new(image_assets.icon_arrow_left.clone()),
                    Node {
                        width: Val::Px(24.0),
                        height: Val::Px(24.0),
                        ..default()
                    },
                ));

            // Site counter
            nav_row.spawn((
                Text::new(format!("{} / {}", offer.index + 1, offer.count)),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.7, 0.7)),
            ));

            // Next button
            let can_go_next = offer.index < offer.count - 1;
            nav_row
                .spawn((
                    Button,
                    Node {
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        width: Val::Px(40.0),
                        height: Val::Px(40.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(if can_go_next {
                        Color::srgb(0.3, 0.4, 0.5)
                    } else {
                        Color::srgb(0.2, 0.2, 0.2)
                    }),
                    CarouselButton::Next,
                ))
                .with_child((
                    ImageNode::new(image_assets.icon_arrow_right.clone()),
                    Node {
                        width: Val::Px(24.0),
                        height: Val::Px(24.0),
                        ..default()
                    },
                ));
        });

    // Site card
    panel
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(8.0)),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(16.0)),
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(Color::srgba(0.15, 0.17, 0.2, 0.9)),
            BorderColor::all(Color::srgb(0.3, 0.35, 0.4)),
        ))
        .with_children(|card| {
            // Site name
            card.spawn((
                Text::new(&current_site.name),
                TextFont {
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(Color::srgb(0.4, 0.8, 1.0)),
            ));

            // Archetype subtitle
            card.spawn((
                Text::new(current_site.archetype.display_name()),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::srgb(0.6, 0.7, 0.8)),
            ));

            // Description
            card.spawn((
                Text::new(&current_site.description),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.7, 0.7)),
            ));

            // Grid capacity (prominent)
            card.spawn(Node {
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|row| {
                row.spawn((
                    ImageNode::new(image_assets.icon_power.clone()),
                    Node {
                        width: Val::Px(16.0),
                        height: Val::Px(16.0),
                        ..default()
                    },
                ));
                row.spawn((
                    Text::new(format!(
                        "Grid Power: {} kVA",
                        current_site.grid_capacity_kva
                    )),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextColor(if current_site.is_power_constrained() {
                        Color::srgb(1.0, 0.6, 0.2) // Warning orange
                    } else {
                        Color::srgb(0.4, 0.9, 0.4) // Green
                    }),
                ));
            });

            // Power warning if constrained
            if let Some(warning) = current_site.power_warning() {
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|warning_box| {
                    warning_box.spawn((
                        ImageNode::new(image_assets.icon_warning.clone()),
                        Node {
                            width: Val::Px(14.0),
                            height: Val::Px(14.0),
                            ..default()
                        },
                    ));
                    warning_box.spawn((
                        Text::new(warning),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 0.7, 0.3)),
                    ));
                });
            }

            // Climate warning for cold sites
            if let Some(warning) = current_site.archetype.climate_warning() {
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(8.0)),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|warning_box| {
                    warning_box.spawn((
                        ImageNode::new(image_assets.icon_weather_cold.clone()),
                        Node {
                            width: Val::Px(14.0),
                            height: Val::Px(14.0),
                            ..default()
                        },
                    ));
                    warning_box.spawn((
                        Text::new(warning),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.5, 0.8, 1.0)), // Cold blue color
                    ));
                });
            }

            // Stats grid
            card.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            })
            .with_children(|stats| {
                // Popularity bar
                stats
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|pop| {
                        pop.spawn((
                            Text::new("Popularity"),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(Color::srgb(0.6, 0.6, 0.6)),
                        ));

                        // Progress bar
                        pop.spawn((
                            Node {
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                width: Val::Percent(100.0),
                                height: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.2, 0.2, 0.2)),
                        ))
                        .with_child((
                            Node {
                                border_radius: BorderRadius::all(Val::Px(4.0)),
                                width: Val::Percent(current_site.popularity),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgb(0.2, 0.7, 1.0)),
                        ));
                    });
            });

            // Rent button
            let is_owned = offer.owned;
            let can_afford = offer.shortfall == 0;
            let button_enabled = !is_owned && can_afford;

            let mut button = card.spawn((
                Button,
                Node {
                    border_radius: BorderRadius::all(Val::Px(8.0)),
                    width: Val::Percent(100.0),
                    height: Val::Px(48.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    margin: UiRect::top(Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(if button_enabled {
                    Color::srgb(0.2, 0.6, 0.9)
                } else if is_owned {
                    Color::srgb(0.3, 0.3, 0.3)
                } else {
                    Color::srgb(0.5, 0.2, 0.2)
                }),
            ));
            if button_enabled {
                button.insert(RentSiteButton {
                    archetype: current_site.archetype,
                    rent_cost: current_site.rent_cost,
                });
            }
            button.with_child((
                Text::new(if is_owned {
                    "OWNED".to_string()
                } else if !can_afford {
                    format!(
                        "RENT - ${:.0} (Need ${} more)",
                        current_site.rent_cost, offer.shortfall
                    )
                } else {
                    format!("RENT - ${:.0}", current_site.rent_cost)
                }),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

/// System to handle carousel navigation
pub fn handle_carousel_navigation(
    mut carousel: ResMut<RentCarouselState>,
    multi_site: Res<MultiSiteManager>,
    interaction_query: Query<(&Interaction, &CarouselButton), (Changed<Interaction>, With<Button>)>,
) {
    let last = multi_site.available_sites_list().len().saturating_sub(1);
    let current = carousel.current_index.min(last);
    let next = interaction_query.iter().find_map(|(interaction, button)| {
        (*interaction == Interaction::Pressed).then(|| match button {
            CarouselButton::Previous => current.saturating_sub(1),
            CarouselButton::Next => (current + 1).min(last),
        })
    });
    let index = next.unwrap_or(current);
    if index != carousel.current_index {
        carousel.current_index = index;
    }
}

/// System to handle rent button clicks
pub fn handle_rent_button(
    mut multi_site: ResMut<MultiSiteManager>,
    mut game_state: ResMut<GameState>,
    mut nav_state: ResMut<NavigationState>,
    mut switch_events: MessageWriter<SiteSwitchEvent>,
    template_cache: Res<crate::resources::SiteTemplateCache>,
    tiled_assets: Res<bevy::asset::Assets<bevy_ecs_tiled::prelude::TiledMapAsset>>,
    game_data: Res<crate::resources::GameDataAssets>,
    interaction_query: Query<(&Interaction, &RentSiteButton), (Changed<Interaction>, With<Button>)>,
) {
    for (interaction, rent_button) in &interaction_query {
        if *interaction == Interaction::Pressed {
            let Some(listing) = multi_site
                .available_sites_list()
                .iter()
                .find(|l| {
                    l.archetype == rent_button.archetype && l.rent_cost == rent_button.rent_cost
                })
                .cloned()
            else {
                continue;
            };

            // Check if already owned
            if multi_site.owns_archetype(listing.archetype) {
                warn!("Site archetype {:?} already owned", listing.archetype);
                continue;
            }

            // Check if can afford
            if game_state.cash < listing.rent_cost {
                warn!(
                    "Cannot afford site: need ${:.0}, have ${:.0}",
                    listing.rent_cost, game_state.cash
                );
                continue;
            }

            // Rent the site
            match multi_site.rent_site(&listing, &template_cache, &*tiled_assets, &*game_data) {
                Ok(site_id) => {
                    game_state.spend_rent(listing.rent_cost);
                    info!(
                        "Rented site: {} ({:?}) for ${:.0}. New balance: ${:.0}",
                        listing.name, listing.archetype, listing.rent_cost, game_state.cash
                    );
                    info!("Site ID: {:?}", site_id);

                    // Automatically switch to the new site
                    switch_events.write(SiteSwitchEvent {
                        target_site_id: site_id,
                    });

                    // Switch to build panel for the new site
                    nav_state.set_primary(PrimaryNav::Build);
                    return;
                }
                Err(e) => {
                    error!("Failed to rent site: {}", e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
