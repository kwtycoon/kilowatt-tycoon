//! Generic panel helpers and shared UI components

use super::{SecondaryNav, colors};
use crate::resources::ImageAssets;
use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

// ============ Panel Content Marker ============

/// Marker component that identifies which panel this content belongs to.
/// Used for generic visibility toggling.
#[derive(Component)]
pub struct PanelContent(pub SecondaryNav);

/// The docked view already identifies the page in its fixed header.
#[derive(Component)]
pub struct SidebarHeading;

// ============ Spawn Helpers ============

/// Spawn a panel container with the given marker and content
pub fn spawn_panel_container<'a, M: Component>(
    parent: &'a mut ChildSpawnerCommands,
    panel: SecondaryNav,
    marker: M,
    default_visible: bool,
) -> bevy::ecs::system::EntityCommands<'a> {
    parent.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(10.0),
            width: Val::Percent(100.0),
            display: if default_visible {
                Display::Flex
            } else {
                Display::None
            },
            ..default()
        },
        PanelContent(panel),
        marker,
    ))
}

/// Spawn a labeled row with a value (e.g., "Cash: $1,000,000")
pub fn spawn_labeled_row<M: Component>(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    initial_value: &str,
    label_marker: M,
) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(colors::TEXT_SECONDARY),
            ));
            row.spawn((
                Name::new(format!("Reading/{label}")),
                Text::new(initial_value),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(colors::TYCOON_GREEN),
                label_marker,
            ));
        });
}

pub use crate::resources::StrategyControl;

/// Marker for minus buttons
#[derive(Component)]
pub struct MinusButton;

/// Marker for plus buttons
#[derive(Component)]
pub struct PlusButton;

/// Marker for slider fill bars - stores which control it represents
#[derive(Component, Clone, Copy)]
pub struct SliderFill(pub StrategyControl);

pub(super) const RAIL_INSET: f32 = 9.;

#[derive(Component)]
pub(super) struct SliderThumb(pub StrategyControl);

#[derive(Component)]
pub struct SliderValue(pub StrategyControl);

#[derive(Component)]
pub struct SliderHandle(pub StrategyControl);

/// Marker for the outermost column node wrapping an entire slider control.
/// Toggling `Display` on this hides/shows the whole slider (label, value, buttons, bar).
#[derive(Component, Clone, Copy)]
pub struct SliderContainer(pub StrategyControl);

/// Marker for the info icon button that toggles help text.
#[derive(Component, Clone, Copy)]
pub struct InfoButton(pub StrategyControl);

/// Marker for the collapsible help text below a slider control.
#[derive(Component, Clone, Copy)]
pub struct InfoHelpText(pub StrategyControl);

// Rasterizing the sign at the current font size keeps its stroke visible
// on phones. A scaled image can lose the entire stroke between samples.
fn adjustment_button(
    row: &mut ChildSpawnerCommands,
    control: StrategyControl,
    marker: impl Component,
    action: &str,
    sign: &'static str,
) {
    row.spawn((
        Button,
        Node {
            width: px(34.),
            flex_shrink: 0.,
            border_radius: BorderRadius::all(px(6)),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(colors::BUTTON_NORMAL),
        control,
        marker,
        Name::new(format!("{action} {control:?}")),
    ))
    .with_child((
        Text::new(sign),
        TextFont {
            font_size: FontSize::Px(19.),
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Spawn a slider control with +/- buttons and a visual bar.
///
/// If `help_text` is `Some`, an info icon is added to the label row and a
/// hidden help text block is spawned below the slider (toggled via
/// `handle_info_button_clicks`).
pub fn spawn_slider_control(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    initial_value: &str,
    control: StrategyControl,
    image_assets: &ImageAssets,
    help_text: Option<&str>,
) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                width: Val::Percent(100.0),
                ..default()
            },
            SliderContainer(control),
        ))
        .with_children(|container| {
            // Label row with value (and optional info icon)
            container
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|row| {
                    // Left group: label + optional info icon
                    row.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        ..default()
                    })
                    .with_children(|left| {
                        left.spawn((
                            Text::new(label),
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(colors::TEXT_SECONDARY),
                        ));
                        if help_text.is_some() {
                            left.spawn((
                                Button,
                                Node {
                                    width: Val::Px(14.0),
                                    height: Val::Px(14.0),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::NONE),
                                InfoButton(control),
                                Name::new(format!("Explain {control:?}")),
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
                    row.spawn((
                        Name::new(format!("Reading/Strategy/{control:?}")),
                        Text::new(initial_value),
                        TextFont {
                            font_size: FontSize::Px(if control == StrategyControl::EnergyPrice {
                                21.
                            } else {
                                15.
                            }),
                            ..default()
                        },
                        TextColor(colors::TYCOON_GREEN),
                        SliderValue(control),
                    ));
                });

            // Button row: [-] [bar] [+]
            container
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(4.0),
                    width: Val::Percent(100.0),
                    height: Val::Px(32.0),
                    ..default()
                })
                .with_children(|row| {
                    adjustment_button(row, control, MinusButton, "Decrease", "−");

                    // The full height is interactive, including the space above the rail.
                    row.spawn((
                        Button,
                        Name::new(format!("Slide {control:?}")),
                        SliderHandle(control),
                        Node {
                            flex_grow: 1.,
                            height: percent(100),
                            padding: UiRect::horizontal(px(RAIL_INSET)),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_children(|area| {
                        area.spawn((
                            Node {
                                width: percent(100),
                                height: px(7),
                                border_radius: BorderRadius::MAX,
                                ..default()
                            },
                            Pickable::IGNORE,
                            BackgroundColor(colors::SLIDER_TRACK),
                        ))
                        .with_children(|rail| {
                            rail.spawn((
                                Node {
                                    height: percent(100),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                Pickable::IGNORE,
                                BackgroundColor(colors::SLIDER_FILL),
                                SliderFill(control),
                            ))
                            .with_child((
                                Node {
                                    position_type: PositionType::Absolute,
                                    right: px(-8),
                                    top: px(-4.5),
                                    width: px(16),
                                    height: px(16),
                                    border_radius: BorderRadius::MAX,
                                    border: UiRect::all(px(3)),
                                    ..default()
                                },
                                Pickable::IGNORE,
                                BackgroundColor(Color::srgb(1., 0.96, 0.84)),
                                BorderColor::all(colors::SLIDER_FILL),
                                SliderThumb(control),
                            ));
                        });
                    });

                    adjustment_button(row, control, PlusButton, "Increase", "+");
                });

            // Collapsible help text (hidden by default)
            if let Some(text) = help_text {
                container.spawn((
                    Text::new(text),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_SECONDARY),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    InfoHelpText(control),
                    Name::new(format!("Reading/Help/{control:?}")),
                ));
            }
        });
}

/// Spawn a separator line
pub fn spawn_separator(parent: &mut ChildSpawnerCommands) {
    parent.spawn((
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(1.0),
            margin: UiRect::vertical(Val::Px(4.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.2)),
    ));
}

/// Toggle help text visibility when an info button is clicked.
pub fn handle_info_button_clicks(
    info_buttons: Query<(&Interaction, &InfoButton), Changed<Interaction>>,
    mut help_texts: Query<(&InfoHelpText, &mut Node)>,
) {
    for (interaction, info_btn) in &info_buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        for (help, mut node) in &mut help_texts {
            node.display = if help.0 == info_btn.0 && node.display == Display::None {
                Display::Flex
            } else {
                Display::None
            };
        }
    }
}
