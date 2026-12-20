//! Station construction tools.

mod amenities;
mod placement;
use crate::ui::input::{Button, Interaction};
pub use amenities::amenity_benefit;
pub(crate) use amenities::update_amenity_estimate;
pub use placement::PlacementGuide;
pub(crate) use placement::update_placement_guide;

use super::{SecondaryNav as Tab, build_catalog, colors, panel::*};
use crate::resources::{BuildState, BuildTool, GameState, ImageAssets, MultiSiteManager};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

// ============ Panel Markers ============

#[derive(Component)]
pub struct BuildChargersPanel;

#[derive(Component)]
pub struct BuildInfraPanel;

#[derive(Component)]
pub struct BuildAmenitiesPanel;

#[derive(Component)]
pub struct BuildSecurityPanel;

// ============ Build Tool Button ============

#[derive(Component)]
pub struct BuildToolButton {
    pub tool: BuildTool,
}

#[derive(Component)]
pub struct BuildToolButtonText {
    pub tool: BuildTool,
}

/// Clickable info icon on an amenity build button.
#[derive(Component)]
pub struct AmenityInfoButton {
    pub tool: BuildTool,
}

/// Collapsible help text below an amenity build button (hidden by default).
#[derive(Component)]
pub struct AmenityInfoHelpText {
    pub tool: BuildTool,
}

/// Marker for the utility max label in infrastructure panel
#[derive(Component)]
pub struct UtilityMaxLabel;

/// Marker for the "No Transformer" warning in infrastructure panel
#[derive(Component)]
pub struct NoTransformerWarning;

use crate::systems::garage::{Kit, Wiring};

#[derive(Component)]
pub struct SelectWiring;
#[derive(Component)]
pub struct WiringLabel;

// ============ Spawn Functions ============

pub fn spawn_build_panels(
    parent: &mut ChildSpawnerCommands,
    images: &ImageAssets,
    connected: bool,
) {
    for &tab in Tab::tabs_for_primary(super::PrimaryNav::Build) {
        let mut container = match tab {
            Tab::BuildChargers => spawn_panel_container(parent, tab, BuildChargersPanel, false),
            Tab::BuildInfra => spawn_panel_container(parent, tab, BuildInfraPanel, false),
            Tab::BuildAmenities => spawn_panel_container(parent, tab, BuildAmenitiesPanel, false),
            Tab::BuildSecurity => spawn_panel_container(parent, tab, BuildSecurityPanel, false),
            _ => unreachable!("build tabs must have a placement panel"),
        };
        container.with_children(|panel| {
            let icon = match tab {
                Tab::BuildChargers => &images.icon_plug,
                Tab::BuildInfra => &images.icon_power,
                Tab::BuildAmenities => &images.icon_coffee,
                _ => &images.icon_shield_indicator,
            };
            panel
                .spawn((
                    SidebarHeading,
                    Node {
                        column_gap: px(6),
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|header| {
                    header.spawn((
                        ImageNode::new(icon.clone()),
                        Node {
                            width: px(20),
                            height: px(20),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new(tab.display_name().to_uppercase()),
                        TextFont {
                            font_size: FontSize::Px(16.),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });
            if tab == Tab::BuildChargers {
                panel
                    .spawn((
                        Button,
                        SelectWiring,
                        Node {
                            border_radius: BorderRadius::all(px(5)),
                            width: percent(100),
                            height: px(30),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(colors::BUTTON_NORMAL),
                    ))
                    .with_child((
                        WiringLabel,
                        Text::default(),
                        TextFont {
                            font_size: FontSize::Px(13.),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
            }
            if tab == Tab::BuildInfra {
                panel.spawn((
                    UtilityMaxLabel,
                    Text::default(),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(colors::TEXT_PRIMARY),
                ));
                panel.spawn((
                    NoTransformerWarning,
                    Text::new("Add a transformer to run DC chargers."),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(Color::srgb(1., 0.7, 0.3)),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                ));
            }
            if tab == Tab::BuildAmenities {
                amenities::spawn(panel);
            }
            placement::spawn(panel, tab, connected);
            for &tool in tab.tools() {
                if connected && !tool.available_in_connected_play() {
                    continue;
                }
                if tool == BuildTool::Sell {
                    spawn_separator(panel);
                }
                if tool.is_amenity() {
                    spawn_amenity_tool_button(panel, tool, images);
                } else {
                    spawn_build_tool_button(panel, tool);
                }
            }
        });
    }
}

fn spawn_build_tool_button(parent: &mut ChildSpawnerCommands, tool: BuildTool) {
    let cost_text = if tool.cost() > 0 {
        let cost = tool.cost();
        let cost_str = if cost >= 1000 {
            format!("${}k", cost / 1000)
        } else {
            format!("${cost}")
        };
        let name = build_catalog::title(tool);
        match build_catalog::benefit(tool) {
            Some(benefit) => format!("{name} ({cost_str})\n{benefit}"),
            None => format!("{name} ({cost_str})"),
        }
    } else {
        tool.display_name().to_string()
    };

    parent
        .spawn((
            Button,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(32.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(colors::BUTTON_NORMAL),
            BuildToolButton { tool },
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(cost_text),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(colors::TEXT_PRIMARY),
                BuildToolButtonText { tool },
            ));
        });
}

/// Amenity build button with an inline info icon and collapsible help text.
fn spawn_amenity_tool_button(
    parent: &mut ChildSpawnerCommands,
    tool: BuildTool,
    image_assets: &ImageAssets,
) {
    let kind = tool.amenity_type().expect("amenity tool");
    let (w, h) = kind.size().dimensions();
    let cost_text = format!(
        "{} (${}k)\n{}\n{w}×{h} tiles",
        build_catalog::title(tool),
        tool.cost() / 1000,
        amenity_benefit(kind)
    );
    let help_text = tool.description();

    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.,
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|wrapper| {
            wrapper
                .spawn((
                    Button,
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Px(50.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..default()
                    },
                    BackgroundColor(colors::BUTTON_NORMAL),
                    BuildToolButton { tool },
                ))
                .with_children(|btn| {
                    btn.spawn((
                        Text::new(cost_text),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                        BuildToolButtonText { tool },
                    ));
                    if help_text.is_some() {
                        btn.spawn((
                            Button,
                            Node {
                                width: Val::Px(26.0),
                                height: Val::Px(26.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            AmenityInfoButton { tool },
                        ))
                        .with_child((
                            ImageNode::new(image_assets.icon_info.clone()),
                            Node {
                                width: Val::Px(12.0),
                                height: Val::Px(12.0),
                                ..default()
                            },
                        ));
                    }
                });

            if let Some(text) = help_text {
                wrapper.spawn((
                    Text::new(text),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_SECONDARY),
                    Node {
                        display: Display::None,
                        margin: UiRect::horizontal(Val::Px(4.0)),
                        ..default()
                    },
                    AmenityInfoHelpText { tool },
                ));
            }
        });
}

// ============ Update Systems ============

// Keep the base model selectable so a player can turn off a costly kit.
// Placement itself always requires the full installed price. Sell works in debt.
fn selectable(game: &GameState, tool: BuildTool) -> bool {
    tool.cost() == 0 || game.can_afford_build(tool.cost())
}

pub fn handle_build_tool_buttons(
    game_state: Res<GameState>,
    mut build_state: ResMut<BuildState>,
    kit: Option<ResMut<Kit>>,
    cables: Query<&Interaction, (With<SelectWiring>, Changed<Interaction>)>,
    mut interaction_query: Query<(&Interaction, &BuildToolButton), Changed<Interaction>>,
) {
    for (interaction, tool_btn) in &mut interaction_query {
        if *interaction == Interaction::Pressed && selectable(&game_state, tool_btn.tool) {
            build_state.selected_tool = tool_btn.tool;
        }
    }
    if let Some(mut kit) = kit {
        let choices = Wiring::choices(build_state.selected_tool);
        if !choices.contains(&kit.wiring) {
            kit.wiring = Wiring::Original;
        }
        if cables.iter().any(|i| *i == Interaction::Pressed) {
            let current = choices
                .iter()
                .position(|&w| w == kit.wiring)
                .unwrap_or_default();
            kit.wiring = choices[(current + 1) % choices.len()];
        }
    }
}

pub fn update_build_tool_button_colors(
    build_state: Res<BuildState>,
    game_state: Res<GameState>,
    kit: Option<Res<Kit>>,
    mut labels: Query<&mut Text, With<WiringLabel>>,
    mut button_query: Query<(&BuildToolButton, &mut BackgroundColor)>,
    mut text_query: Query<(&BuildToolButtonText, &mut TextColor)>,
) {
    let tool = build_state.selected_tool;
    let kit = kit.as_deref().copied().unwrap_or_default();
    for mut label in &mut labels {
        let title = if !tool.is_charger() {
            "Select charger to choose leads".to_string()
        } else {
            let action = if Wiring::choices(tool).len() > 1 {
                "Switch"
            } else {
                "Fixed"
            };
            format!(
                "{action}  ·  {}  ·  {}",
                kit.wiring.label(tool),
                crate::ui::whole_dollars(kit.price(tool) as f32)
            )
        };
        label.set_if_neq(Text::new(title));
    }
    for (tool_btn, mut bg) in &mut button_query {
        let can_afford = selectable(&game_state, tool_btn.tool);
        let is_selected = build_state.selected_tool == tool_btn.tool;

        if !can_afford {
            *bg = BackgroundColor(colors::BUTTON_DISABLED);
        } else if is_selected {
            *bg = BackgroundColor(colors::BUTTON_SELECTED);
        } else {
            *bg = BackgroundColor(colors::BUTTON_NORMAL);
        }
    }

    for (btn_text, mut text_color) in &mut text_query {
        let can_afford = selectable(&game_state, btn_text.tool);

        if !can_afford {
            *text_color = TextColor(colors::TEXT_DISABLED);
        } else {
            *text_color = TextColor(colors::TEXT_PRIMARY);
        }
    }
}

/// Update the utility max label and transformer warning in the infrastructure panel
pub fn update_utility_max_label(
    multi_site: Res<MultiSiteManager>,
    mut label_query: Query<&mut Text, With<UtilityMaxLabel>>,
    mut warning_query: Query<&mut Node, With<NoTransformerWarning>>,
) {
    let Some(site_state) = multi_site.active_site() else {
        return;
    };

    for mut text in &mut label_query {
        let transformers = site_state.grid.total_transformer_capacity();
        let grid = site_state.grid_capacity_kva;
        let value = format!("Grid limit {grid:.0} kVA    ·    Installed {transformers:.0} kVA");
        if **text != value {
            **text = value;
        }
    }

    // Show warning only when there are DCFC chargers but no transformer
    // L2 chargers use split-phase 240V directly, no transformer needed
    let has_transformer = site_state.grid.has_transformer();
    let has_dcfc = site_state
        .grid
        .get_charger_bays()
        .iter()
        .any(|(_, _, ct)| ct.is_dcfc());
    for mut node in &mut warning_query {
        let visible = if !has_transformer && has_dcfc {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != visible {
            node.display = visible;
        }
    }
}

/// Toggle amenity help text visibility when an info button is clicked.
pub fn handle_amenity_info_clicks(
    info_buttons: Query<(&Interaction, &AmenityInfoButton), Changed<Interaction>>,
    mut help_texts: Query<(&AmenityInfoHelpText, &mut Node)>,
) {
    for (interaction, info_btn) in &info_buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        for (help, mut node) in &mut help_texts {
            node.display = if help.tool == info_btn.tool && node.display == Display::None {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}
