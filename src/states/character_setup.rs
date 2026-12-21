//! Character selection and name input state systems and UI

use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use rand::Rng;

use super::CharacterSetupUI;
use crate::helpers::ui_builders::colors;
use crate::resources::{CharacterKind, ImageAssets, PlayerProfile, TutorialState};

/// The current setup overlay during play. Removed once the player submits a name.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetupStep {
    #[default]
    CharacterSelection,
    NameInput,
}

pub(super) fn install_controls(app: &mut App) {
    // The shared condition is evaluated once for the whole set. Only
    // submit after every system that reads the selection or needs SetupStep.
    app.add_systems(
        Update,
        (
            handle_character_card_hover,
            handle_character_selection,
            handle_next_button,
            handle_name_input,
            cycle_placeholder_names,
            animate_cursor,
            handle_start_button,
        )
            .chain()
            .run_if(super::is_playing.and_then(resource_exists::<SetupStep>)),
    );
}

/// Setup overlays live in Playing. Their keys belong to the overlay, as do
/// Space and Enter while a tutorial dialog is awaiting confirmation.
pub(crate) fn gameplay_shortcuts_enabled(
    setup: Option<Res<SetupStep>>,
    tutorial: Option<Res<TutorialState>>,
) -> bool {
    setup.is_none()
        && tutorial
            .and_then(|state| state.current_step)
            .is_none_or(|step| !step.shows_modal())
}

/// Marker component for character selection cards
#[derive(Component, Debug, Clone, Copy)]
pub struct CharacterCard {
    pub kind: CharacterKind,
}

/// Only the classic picker reorders cards around its selected operator.
#[derive(Component)]
pub struct CardsContainer;

/// Marker component for the "Next" button in character selection
#[derive(Component)]
pub struct NextButton;

/// Marker component for the "Start" button in name input
#[derive(Component)]
pub struct StartButton;

/// Marker component for the text input field
#[derive(Component)]
pub struct NameInputText;

/// Marker component for the blinking cursor
#[derive(Component)]
pub struct BlinkingCursor {
    pub timer: Timer,
}

impl Default for BlinkingCursor {
    fn default() -> Self {
        Self {
            timer: Timer::from_seconds(0.5, TimerMode::Repeating),
        }
    }
}

/// Marker for the character preview in step 2
#[derive(Component)]
pub struct CharacterPreview;

/// Funny placeholder tycoon names that cycle in the name input field
const PLACEHOLDER_NAMES: &[&str] = &[
    "Wattson Prime",
    "Sir Charges-a-Lot",
    "Grid McConnected",
    "Volt Vibes",
    "Amped & Ready",
    "Pluggy Smalls",
    "Current Affairs",
    "Ohm Sweet Ohm",
    "Relay On",
    "Chargezilla",
    "Static Spark",
    "Kilowatt Cowboy",
    "Power Ranger-ish",
    "Zap Stack",
    "Load Balancer",
    "Peak Shaver",
    "Electron Whisperer",
    "Phase Changer",
    "The Gridfather",
    "Fast & the Curious",
    "OCPP-timus Prime",
    "The OCPP-erator",
    "Cap'n OCPP",
    "Agent OCPP",
    "OCPP-rah Winfrey",
    "OCPP & Loaded",
    "OpenADR-enaline",
    "ADR-ian Volt",
    "OpenADR-ift",
    "OCPI Wan Kenobi",
    "MC OCPI",
    "OCPI-derman",
    "Professor OCPI",
    "Surge Protector",
    "Flux Capacitor",
    "AC/DC Slater",
    "Amp-ire State",
    "Joule Thief",
    "Watt's Up Doc",
    "Megawatt Mind",
    "Circuit Breaker",
    "The Transformer",
    "Demand Charger",
];

/// Cycles through placeholder names in the name input field until the player types
#[derive(Component)]
pub struct PlaceholderCycler {
    pub timer: Timer,
    pub index: usize,
    pub active: bool,
}

/// Setup the character selection screen (runs as overlay during Playing state)
pub fn setup_character_selection(
    mut commands: Commands,
    image_assets: Res<ImageAssets>,
    mut profile: ResMut<PlayerProfile>,
    existing_step: Option<Res<SetupStep>>,
    saves: Option<Res<crate::save::CompanySaves>>,
) {
    // Only show on first play; skip if setup already done or in progress
    if existing_step.is_some() || profile.character.is_some() {
        return;
    }

    // Initialize the setup step resource
    commands.insert_resource(SetupStep::CharacterSelection);

    let selected = saves
        .as_deref()
        .filter(|s| s.show_continue)
        .and_then(|s| s.summary.as_ref())
        .map_or(CharacterKind::Raccoon, |s| s.operator);
    profile.character = Some(selected);

    if saves.as_deref().is_some_and(|s| s.show_continue) {
        commands.spawn((CharacterSetupUI, Node::default()));
        return;
    }

    spawn_character_selection_ui(&mut commands, &image_assets, selected);
}

fn spawn_character_selection_ui(
    commands: &mut Commands,
    image_assets: &ImageAssets,
    selected: CharacterKind,
) {
    // Create the root UI container (semi-transparent so the game world is visible behind)
    commands
        .spawn((
            CharacterSetupUI,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(colors::OVERLAY_BG),
            GlobalZIndex(1000),
        ))
        .with_children(|parent| {
            // Modal panel container
            parent
                .spawn((
                    Node {
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(20.0)),
                        row_gap: Val::Px(20.0),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(colors::PANEL_BG),
                    BorderColor::all(Color::srgba(0.0, 0.7, 0.5, 0.6)),
                ))
                .with_children(|modal| {
                    // Character cards container
                    modal
                        .spawn((
                            Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(30.0),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            CardsContainer,
                        ))
                        .with_children(|cards| classic_cards(cards, image_assets, selected));
                });
        });
}

fn classic_cards(parent: &mut ChildSpawnerCommands, images: &ImageAssets, selected: CharacterKind) {
    let mut others = CharacterKind::all()
        .into_iter()
        .filter(|&kind| kind != selected);
    let left = others.next().expect("first alternative");
    let right = others.next().expect("second alternative");
    for kind in [left, selected, right] {
        spawn_character_card(parent, images, kind, kind == selected);
    }
}

/// Spawn a character card (selected or unselected style)
fn spawn_character_card(
    parent: &mut ChildSpawnerCommands,
    image_assets: &ImageAssets,
    character: CharacterKind,
    is_selected: bool,
) {
    let image_handle = match character {
        CharacterKind::Ant => image_assets.character_main_ant.clone(),
        CharacterKind::Mallard => image_assets.character_main_mallard.clone(),
        CharacterKind::Raccoon => image_assets.character_main_raccoon.clone(),
    };

    let perk = character.perk();

    if is_selected {
        // Selected card: Large with full details
        parent
            .spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(12.0)),
                    width: Val::Px(320.0),
                    height: Val::Px(620.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(0.0)),
                    ..default()
                },
                BackgroundColor(colors::PANEL_BG),
                Outline {
                    width: Val::Px(4.0),
                    offset: Val::Px(0.0),
                    color: Color::srgb(0.2, 0.7, 0.2), // TYCOON_GREEN
                },
            ))
            .with_children(|card| {
                // Title at top
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|title_section| {
                    title_section.spawn((
                        Text::new("SELECT YOUR OPERATOR"),
                        TextFont {
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

                // Character portrait - clickable area
                card.spawn((
                    Button,
                    Node {
                        width: Val::Px(320.0),
                        height: Val::Px(240.0),
                        ..default()
                    },
                    CharacterCard { kind: character },
                ))
                .with_children(|img_btn| {
                    img_btn.spawn((
                        ImageNode::new(image_handle),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                    ));
                });

                // Content section
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(16.0)),
                    row_gap: Val::Px(8.0),
                    flex_grow: 1.0,
                    ..default()
                })
                .with_children(|content| {
                    // Character name
                    content.spawn((
                        Text::new(character.display_name()),
                        TextFont {
                            font_size: FontSize::Px(26.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));

                    // Role
                    content.spawn((
                        Text::new(character.role()),
                        TextFont {
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.2, 0.7, 0.2)), // Green accent
                    ));

                    // Bio
                    content.spawn((
                        Text::new(character.bio()),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_SECONDARY),
                        TextLayout::default().with_linebreak(bevy::text::LineBreak::WordBoundary),
                    ));
                });

                // Perk section (darker background strip)
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::all(Val::Px(16.0)),
                    row_gap: Val::Px(4.0),
                    ..default()
                })
                .with_children(|perk_section| {
                    // Perk name only (no description — consistent across characters)
                    perk_section.spawn((
                        Text::new(format!("PERK: {}", perk.name().to_uppercase())),
                        TextFont {
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(colors::MODAL_BORDER_GLOW), // Bright neon green so perk stands out
                    ));
                });

                // Next button at bottom
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|btn_section| {
                    btn_section
                        .spawn((
                            Button,
                            Node {
                                border_radius: BorderRadius::all(Val::Px(6.0)),
                                width: Val::Percent(100.0),
                                height: Val::Px(50.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(colors::BUTTON_GOLD),
                            NextButton,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("Next"),
                                TextFont {
                                    font_size: FontSize::Px(20.0),
                                    ..default()
                                },
                                TextColor(colors::TEXT_PRIMARY),
                            ));
                        });
                });
            });
    } else {
        // Unselected card: Smaller with portrait and name only
        parent
            .spawn((
                Button,
                Node {
                    border_radius: BorderRadius::all(Val::Px(12.0)),
                    width: Val::Px(200.0),
                    height: Val::Px(280.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::Center,
                    padding: UiRect::all(Val::Px(0.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.1, 0.13, 0.8)), // Dimmed
                Outline {
                    width: Val::Px(0.0),
                    offset: Val::Px(0.0),
                    color: Color::srgb(0.2, 0.7, 0.2),
                },
                CharacterCard { kind: character },
            ))
            .with_children(|card| {
                // Character portrait
                card.spawn((
                    ImageNode::new(image_handle),
                    Node {
                        width: Val::Px(200.0),
                        height: Val::Px(200.0),
                        ..default()
                    },
                ));

                // Name section
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    padding: UiRect::all(Val::Px(12.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                })
                .with_children(|name_section| {
                    name_section.spawn((
                        Text::new(character.display_name()),
                        TextFont {
                            font_size: FontSize::Px(18.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_SECONDARY),
                    ));
                });
            });
    }
}

/// The 3D picker highlights its fixed cards in place. Replacing the whole
/// overlay here would also tear down its portrait targets during a click.
pub fn handle_character_selection(
    cards: Query<(&Interaction, &CharacterCard), (Changed<Interaction>, With<Button>)>,
    mut profile: ResMut<PlayerProfile>,
    mut commands: Commands,
    classic: Query<Entity, With<CardsContainer>>,
    image_assets: Res<ImageAssets>,
) {
    let Some(kind) = cards
        .iter()
        .find_map(|(press, card)| (*press == Interaction::Pressed).then_some(card.kind))
    else {
        return;
    };
    if profile.character == Some(kind) {
        return;
    }
    profile.character = Some(kind);
    for entity in &classic {
        commands
            .entity(entity)
            .despawn_children()
            .with_children(|cards| classic_cards(cards, &image_assets, kind));
    }
}

/// Handle hover effects on character cards
pub fn handle_character_card_hover(
    mut interaction_query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<CharacterCard>),
    >,
) {
    for (interaction, mut bg_color) in &mut interaction_query {
        match *interaction {
            Interaction::Hovered => {
                *bg_color = BackgroundColor(Color::srgb(0.12, 0.14, 0.17));
            }
            Interaction::None => {
                *bg_color = BackgroundColor(colors::PANEL_BG);
            }
            _ => {}
        }
    }
}

/// Handle Next button click to move to name input step
pub fn handle_next_button(
    mut interaction_query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<NextButton>),
    >,
    mut step: ResMut<SetupStep>,
    mut commands: Commands,
    setup_ui: Query<Entity, With<CharacterSetupUI>>,
    image_assets: Res<ImageAssets>,
    profile: Res<PlayerProfile>,
) {
    for (interaction, mut bg_color) in &mut interaction_query {
        match *interaction {
            Interaction::Pressed => {
                // Transition to name input step
                *step = SetupStep::NameInput;

                // Despawn current UI
                for entity in &setup_ui {
                    commands.entity(entity).try_despawn();
                }

                // Spawn name input UI
                spawn_name_input_ui(&mut commands, &image_assets, &profile);
            }
            Interaction::Hovered => {
                *bg_color = BackgroundColor(colors::BUTTON_GOLD_HOVER);
            }
            Interaction::None => {
                *bg_color = BackgroundColor(colors::BUTTON_GOLD);
            }
        }
    }
}

/// Spawn the name input UI
fn spawn_name_input_ui(
    commands: &mut Commands,
    image_assets: &ImageAssets,
    profile: &PlayerProfile,
) {
    commands
        .spawn((
            CharacterSetupUI,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(colors::OVERLAY_BG),
            GlobalZIndex(1000),
        ))
        .with_children(|parent| {
            // Modal panel container with neon green border glow
            parent
                .spawn((
                    Node {
                        border_radius: BorderRadius::all(Val::Px(12.0)),
                        width: Val::Px(540.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(30.0)),
                        row_gap: Val::Px(20.0),
                        align_items: AlignItems::Center,
                        border: UiRect::all(Val::Px(3.0)),
                        ..default()
                    },
                    BackgroundColor(colors::PANEL_BG),
                    BorderColor::all(colors::MODAL_BORDER_GLOW),
                    Outline {
                        width: Val::Px(4.0),
                        offset: Val::Px(2.0),
                        color: Color::srgba(0.0, 0.9, 0.7, 0.3),
                    },
                ))
                .with_children(|modal| {
                    // Title
                    modal.spawn((
                        Text::new("NAME YOUR OPERATOR"),
                        TextFont {
                            font_size: FontSize::Px(48.0),
                            ..default()
                        },
                        TextColor(colors::TITLE_GOLD),
                    ));

                    // Subtitle
                    modal.spawn((
                        Text::new(
                            "Your goal is to build and operate a profitable EV charging network.",
                        ),
                        TextFont {
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                        TextLayout::default().with_linebreak(bevy::text::LineBreak::WordBoundary),
                    ));

                    // Avatar + Input row (side by side)
                    modal
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(20.0),
                            ..default()
                        })
                        .with_children(|row| {
                            // Character avatar (circular with purple ring)
                            if let Some(character) = profile.character {
                                let image_handle = match character {
                                    CharacterKind::Ant => image_assets.character_main_ant.clone(),
                                    CharacterKind::Mallard => {
                                        image_assets.character_main_mallard.clone()
                                    }
                                    CharacterKind::Raccoon => {
                                        image_assets.character_main_raccoon.clone()
                                    }
                                };

                                row.spawn((
                                    ImageNode::new(image_handle),
                                    Node {
                                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                                        width: Val::Px(100.0),
                                        height: Val::Px(100.0),
                                        border: UiRect::all(Val::Px(3.0)),
                                        ..default()
                                    },
                                    BorderColor::all(Color::srgb(0.5, 0.2, 0.7)),
                                    CharacterPreview,
                                ));
                            }

                            // Text input field (white background, dark text)
                            row.spawn((
                                Node {
                                    border_radius: BorderRadius::all(Val::Px(6.0)),
                                    flex_grow: 1.0,
                                    height: Val::Px(55.0),
                                    justify_content: JustifyContent::FlexStart,
                                    align_items: AlignItems::Center,
                                    padding: UiRect::axes(Val::Px(15.0), Val::Px(10.0)),
                                    flex_direction: FlexDirection::Row,
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(0.92, 0.92, 0.92)),
                            ))
                            .with_children(|field| {
                                let is_default_name = profile.name == "Player";
                                let start_index = if is_default_name {
                                    rand::rng().random_range(0..PLACEHOLDER_NAMES.len())
                                } else {
                                    0
                                };
                                let display_text = if is_default_name {
                                    PLACEHOLDER_NAMES[start_index].to_string()
                                } else {
                                    profile.name.clone()
                                };
                                let text_color = if is_default_name {
                                    colors::TEXT_MUTED
                                } else {
                                    Color::srgb(0.1, 0.4, 0.1)
                                };

                                field.spawn((
                                    Text::new(display_text),
                                    TextFont {
                                        font_size: FontSize::Px(24.0),
                                        ..default()
                                    },
                                    TextColor(text_color),
                                    NameInputText,
                                    PlaceholderCycler {
                                        timer: Timer::from_seconds(2.0, TimerMode::Repeating),
                                        index: start_index,
                                        active: is_default_name,
                                    },
                                ));

                                // Blinking cursor
                                field.spawn((
                                    Text::new("|"),
                                    TextFont {
                                        font_size: FontSize::Px(24.0),
                                        ..default()
                                    },
                                    TextColor(text_color),
                                    BlinkingCursor::default(),
                                ));
                            });
                        });

                    // Start Mission button
                    modal
                        .spawn((
                            Button,
                            Node {
                                border_radius: BorderRadius::all(Val::Px(6.0)),
                                width: Val::Px(200.0),
                                height: Val::Px(50.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(if profile.name.is_empty() {
                                colors::BUTTON_DISABLED
                            } else {
                                colors::BUTTON_GOLD
                            }),
                            StartButton,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("START MISSION"),
                                TextFont {
                                    font_size: FontSize::Px(18.0),
                                    ..default()
                                },
                                TextColor(if profile.name.is_empty() {
                                    colors::TEXT_MUTED
                                } else {
                                    colors::TEXT_PRIMARY
                                }),
                            ));
                        });
                });
        });
}

/// Read text in the order it was typed, using the user's keyboard layout.
pub fn handle_name_input(
    mut keyboard: MessageReader<KeyboardInput>,
    mut profile: ResMut<PlayerProfile>,
    mut text_query: Query<(&mut Text, &mut TextColor, &mut PlaceholderCycler), With<NameInputText>>,
    mut start_button_query: Query<&mut BackgroundColor, With<StartButton>>,
    mut cursor_color_query: Query<&mut TextColor, (With<BlinkingCursor>, Without<NameInputText>)>,
) {
    let Ok((mut text, mut text_color, mut cycler)) = text_query.single_mut() else {
        // Don't carry keys from the character cards into the name field.
        keyboard.clear();
        return;
    };
    let mut changed = false;
    for key in keyboard.read().filter(|event| event.state.is_pressed()) {
        let backspace = key.key_code == KeyCode::Backspace;
        let typed = key.text.as_deref().unwrap_or_default();
        if !backspace && !typed.chars().any(|ch| !ch.is_control()) {
            continue;
        }
        if cycler.active {
            cycler.active = false;
            profile.name.clear();
        }
        if backspace {
            profile.name.pop();
        } else {
            let remaining = 20usize.saturating_sub(profile.name.chars().count());
            profile
                .name
                .extend(typed.chars().filter(|ch| !ch.is_control()).take(remaining));
        }
        changed = true;
    }
    if !changed {
        return;
    }

    let green = Color::srgb(0.1, 0.4, 0.1);
    *text_color = TextColor(green);
    if let Ok(mut cursor_color) = cursor_color_query.single_mut() {
        *cursor_color = TextColor(green);
    }
    **text = profile.name.clone();
    if let Ok(mut bg_color) = start_button_query.single_mut() {
        *bg_color = BackgroundColor(if profile.name.trim().is_empty() {
            colors::BUTTON_DISABLED
        } else {
            colors::BUTTON_GOLD
        });
    }
}

/// Animate the blinking cursor
pub fn animate_cursor(
    time: Res<Time>,
    mut cursor_query: Query<(&mut BlinkingCursor, &mut Visibility)>,
) {
    for (mut cursor, mut visibility) in &mut cursor_query {
        cursor.timer.tick(time.delta());
        if cursor.timer.just_finished() {
            *visibility = match *visibility {
                Visibility::Visible => Visibility::Hidden,
                _ => Visibility::Visible,
            };
        }
    }
}

/// Cycle through funny placeholder names in the name input field (random order)
pub fn cycle_placeholder_names(
    time: Res<Time>,
    mut query: Query<(&mut PlaceholderCycler, &mut Text), With<NameInputText>>,
) {
    for (mut cycler, mut text) in &mut query {
        if !cycler.active {
            continue;
        }

        cycler.timer.tick(time.delta());
        if cycler.timer.just_finished() {
            let mut rng = rand::rng();
            let mut next = rng.random_range(0..PLACEHOLDER_NAMES.len());
            if PLACEHOLDER_NAMES.len() > 1 {
                while next == cycler.index {
                    next = rng.random_range(0..PLACEHOLDER_NAMES.len());
                }
            }
            cycler.index = next;
            **text = PLACEHOLDER_NAMES[cycler.index].to_string();
        }
    }
}

/// Handle "START MISSION" button click -- dismiss overlay and start tutorial
pub fn handle_start_button(
    mut interaction_query: Query<
        (&Interaction, &mut BackgroundColor),
        (Changed<Interaction>, With<StartButton>),
    >,
    mut profile: ResMut<PlayerProfile>,
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
    mut commands: Commands,
    setup_ui: Query<Entity, With<CharacterSetupUI>>,
    mut tutorial_state: ResMut<TutorialState>,
    cycler_query: Query<&PlaceholderCycler, With<NameInputText>>,
) {
    let Ok(cycler) = cycler_query.single() else {
        return;
    };
    let valid = !profile.name.trim().is_empty();
    let mut submit = keyboard.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]);
    for (interaction, mut bg) in &mut interaction_query {
        submit |= *interaction == Interaction::Pressed;
        bg.0 = if !valid {
            colors::BUTTON_DISABLED
        } else if *interaction == Interaction::Hovered {
            colors::BUTTON_GOLD_HOVER
        } else {
            colors::BUTTON_GOLD
        };
    }
    if !valid || !submit {
        return;
    }
    // Don't use the same Enter press to skip the welcome dialog.
    keyboard.clear_just_pressed(KeyCode::Enter);
    keyboard.clear_just_pressed(KeyCode::NumpadEnter);
    profile.name = if cycler.active {
        PLACEHOLDER_NAMES[cycler.index].to_string()
    } else {
        profile.name.trim().to_string()
    };
    finish_character_setup(&mut commands, &setup_ui, &mut tutorial_state);
}

/// Both the in-game name screen and the browser launcher enter the same
/// tutorial and dismiss the same setup overlay after a valid submission.
pub fn finish_character_setup(
    commands: &mut Commands,
    setup_ui: &Query<Entity, With<CharacterSetupUI>>,
    tutorial_state: &mut TutorialState,
) {
    for entity in setup_ui {
        commands.entity(entity).try_despawn();
    }
    commands.remove_resource::<SetupStep>();
    if !tutorial_state.completed && !tutorial_state.skipped {
        tutorial_state.start();
    }
    // Both launch paths can finish while the app is already Playing.
    // Notify the page only on a successful new setup, never on Continue.
    #[cfg(target_arch = "wasm32")]
    if let (Some(window), Ok(event)) =
        (web_sys::window(), web_sys::Event::new("kw-company-started"))
    {
        let _ = window.dispatch_event(&event);
    }
}

/// Cleanup character setup UI when exiting the state
pub fn cleanup_character_setup(
    mut commands: Commands,
    setup_ui: Query<Entity, With<CharacterSetupUI>>,
) {
    for entity in &setup_ui {
        commands.entity(entity).try_despawn();
    }
    commands.remove_resource::<SetupStep>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{BuildState, BuildTool, GameClock};
    use crate::ui::LedgerModalState;
    use bevy::input::{ButtonState, InputPlugin, keyboard::Key};

    fn type_key(app: &mut App, key_code: KeyCode, text: Option<&str>) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Character(text.unwrap_or_default().into()),
            state: ButtonState::Pressed,
            text: text.map(Into::into),
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    #[test]
    fn a_selection_keeps_the_picker_and_its_fixed_cards_alive() {
        let mut app = App::new();
        app.init_resource::<ImageAssets>()
            .insert_resource(PlayerProfile::new())
            .add_systems(Update, handle_character_selection);
        let root = app.world_mut().spawn(CharacterSetupUI).id();
        let cards = CharacterKind::all().map(|kind| {
            app.world_mut()
                .spawn((
                    ChildOf(root),
                    Button,
                    CharacterCard { kind },
                    Interaction::None,
                ))
                .id()
        });
        for i in [1, 0, 2, 1, 1] {
            *app.world_mut().get_mut::<Interaction>(cards[i]).unwrap() = Interaction::Pressed;
            app.update();
            assert_eq!(
                app.world().resource::<PlayerProfile>().character,
                Some(CharacterKind::all()[i])
            );
            assert_eq!(app.world().get::<Children>(root).unwrap().as_ref(), &cards);
            *app.world_mut().get_mut::<Interaction>(cards[i]).unwrap() = Interaction::None;
            app.update();
        }
    }

    #[test]
    fn setup_isolates_name_typing_from_gameplay_shortcuts() {
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .insert_resource(State::new(crate::states::AppState::Playing))
            .init_resource::<ImageAssets>()
            .init_resource::<Time>()
            .insert_resource(PlayerProfile::new())
            .init_resource::<SetupStep>()
            .init_resource::<GameClock>()
            .init_resource::<BuildState>()
            .init_resource::<LedgerModalState>()
            .init_resource::<TutorialState>()
            .add_systems(
                Update,
                (
                    crate::systems::build_keyboard_shortcuts,
                    crate::systems::keyboard_shortcuts,
                    crate::ui::handle_ledger_keyboard,
                )
                    .run_if(gameplay_shortcuts_enabled),
            );
        install_controls(&mut app);
        // A key on the character cards must not submit the default name.
        type_key(&mut app, KeyCode::Enter, Some("\r"));
        type_key(&mut app, KeyCode::KeyL, Some("l"));
        app.update();
        assert_eq!(app.world().resource::<PlayerProfile>().name, "Player");
        assert!(!app.world().resource::<TutorialState>().is_active());

        app.world_mut()
            .spawn((NextButton, Interaction::Pressed, BackgroundColor::default()));
        app.update();
        assert_eq!(*app.world().resource::<SetupStep>(), SetupStep::NameInput);
        type_key(&mut app, KeyCode::Backspace, None);
        app.update();
        assert!(app.world().resource::<PlayerProfile>().name.is_empty());
        for (key, text) in [
            (KeyCode::KeyL, "L"),
            (KeyCode::KeyE, "é"),
            (KeyCode::KeyA, "a"),
            (KeyCode::Space, " "),
            (KeyCode::KeyX, "X"),
            (KeyCode::Digit1, "1"),
        ] {
            type_key(&mut app, key, Some(text));
        }
        app.update();
        assert_eq!(app.world().resource::<PlayerProfile>().name, "Léa X1");
        assert!(!app.world().resource::<LedgerModalState>().is_open);
        assert!(!app.world().resource::<GameClock>().is_paused());
        assert_eq!(
            app.world().resource::<BuildState>().selected_tool,
            BuildTool::ChargerL2
        );
        type_key(&mut app, KeyCode::NumpadEnter, Some("\r"));
        app.update();
        assert!(!app.world().contains_resource::<SetupStep>());
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::NumpadEnter)
        );
        app.update();
        assert_eq!(
            app.world().resource::<TutorialState>().current_step,
            Some(crate::resources::TutorialStep::Welcome)
        );
    }
}
