//! Radial action menu for chargers (tower defense style)
//!
//! Layout:
//! - Center: Charger icon with ID label and selection ring
//! - Top: Status + Health bar card
//! - Bottom: Power bar card
//! - Left: Circular Reboot button with icon
//! - Right: Circular Dispatch button with icon

use crate::components::{FaultType, SeveredCable};
use crate::ui::connector_status::Condition;
use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

use crate::components::charger::{Charger, ChargerEconomy, ChargerState};
use crate::events::{RemoteActionRequestEvent, TechnicianDispatchEvent};
use crate::helpers::WorldProjection;
use crate::resources::{
    BuildState, BuildTool, GameState, HeroAssignment, ImageAssets, PlayerProfile,
    RepairRequestRegistry, RepairRequestSource, SelectedChargerEntity, TechnicianState,
};
use crate::systems::build_input::PlacementCursor;
use crate::ui::fault_text;
use kwt_engine::rf::LinkState;

// ============ Constants ============

const MENU_RADIUS: f32 = 100.0;
const BUTTON_SIZE: f32 = 60.0;
const CARD_WIDTH: f32 = 160.0;
const CARD_HEIGHT: f32 = 50.0;
const CENTER_RING_SIZE: f32 = 80.0;
const ICON_SIZE: f32 = 32.0;

// Colors
const CARD_BG: Color = Color::srgba(0.1, 0.12, 0.15, 0.95);
const BUTTON_BG: Color = Color::srgba(0.2, 0.22, 0.25, 0.95);
const BUTTON_BG_HOVER: Color = Color::srgba(0.3, 0.32, 0.35, 0.95);
const BUTTON_BG_PRESSED: Color = Color::srgba(0.15, 0.5, 0.8, 0.95);
const BUTTON_BG_DISABLED: Color = Color::srgba(0.15, 0.15, 0.15, 0.8);
const BUTTON_BORDER: Color = Color::srgba(0.4, 0.42, 0.45, 0.9);
const BUTTON_BG_NEEDS_REBOOT: Color = Color::srgba(0.7, 0.55, 0.1, 0.95);
const BUTTON_BORDER_NEEDS_REBOOT: Color = Color::srgba(1.0, 0.8, 0.2, 1.0);
const BUTTON_BG_NEEDS_DISPATCH: Color = Color::srgba(0.6, 0.15, 0.15, 0.95);
const BUTTON_BORDER_NEEDS_DISPATCH: Color = Color::srgba(1.0, 0.3, 0.3, 1.0);
const CENTER_RING_BORDER: Color = Color::srgb(0.2, 0.6, 0.9);
const HEALTH_BAR_GREEN: Color = Color::srgb(0.2, 0.8, 0.3);
const POWER_BAR_ORANGE: Color = Color::srgb(0.9, 0.6, 0.2);
const BAR_TRACK: Color = Color::srgba(0.2, 0.2, 0.2, 0.8);
const BACKDROP_DIAMETER: f32 = 300.0;
const BACKDROP_BG: Color = Color::srgba(0.08, 0.08, 0.12, 0.7);
const LABEL_BG: Color = Color::srgba(0.1, 0.1, 0.12, 0.85);

// ============ Components ============

#[derive(Component)]
pub struct RadialMenu {
    pub charger_entity: Entity,
}

/// The perspective renderer supplies the contents of this persistent menu.
/// Its buttons use the same RadialMenuAction handlers as the overhead menu.
#[derive(Component)]
pub struct DockedInspector;

#[derive(Component)]
pub struct RadialMenuButton {
    pub action: RadialMenuAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadialMenuAction {
    Reboot,
    /// The hero restarts the cabinet on site. Offered when the network is
    /// down, because a remote reboot cannot arrive.
    HeroRestart,
    Dispatch,
    #[cfg(feature = "v2")]
    Rack(crate::network::RackOffer),
    UpgradeAntiTheft,
}

// Marker components for live updates
#[derive(Component)]
pub struct RadialStatusText;

#[derive(Component)]
pub struct RadialHealthBar;

#[derive(Component)]
pub struct RadialHealthText;

#[derive(Component)]
pub struct RadialPowerBar;

#[derive(Component)]
pub struct RadialPowerText;

#[derive(Component)]
pub struct RadialChargerId;

#[derive(Component)]
pub struct RadialKwhTodayText;

#[derive(Component)]
pub struct RadialKwhLifetimeText;

#[derive(Component)]
pub struct RadialCenterIcon;

#[derive(Component)]
pub struct RadialButtonIcon;

/// Full-screen invisible layer that dismisses the radial menu when clicked
#[derive(Component)]
pub struct RadialMenuDismissLayer;

/// Component for animating GIF frames (used for UI-based GIF playback)
#[derive(Component)]
pub struct GifAnimator {
    pub frames: Vec<Handle<Image>>,
    pub current_frame: usize,
    pub timer: Timer,
}

/// Resource holding pre-loaded GIF animation frames
#[derive(Resource, Default)]
pub struct GifAnimationFrames {
    pub dancing_banana: Vec<Handle<Image>>,
    pub dancing_banana_loaded: bool,
}

/// Tracks button press flash effect with a timer
#[derive(Component)]
pub struct ButtonPressFlash {
    pub timer: Timer,
    pub success: bool, // true = action executed, false = disabled/unavailable
}

impl ButtonPressFlash {
    pub fn new(success: bool) -> Self {
        Self {
            timer: Timer::from_seconds(0.3, TimerMode::Once),
            success,
        }
    }
}

/// Tracks action-needed pulse animation for buttons that should draw attention
#[derive(Component)]
pub struct ActionNeededPulse {
    pub timer: Timer,
    pub base_color: Color,
    pub highlight_color: Color,
}

impl ActionNeededPulse {
    pub fn new(base_color: Color, highlight_color: Color) -> Self {
        Self {
            timer: Timer::from_seconds(1.5, TimerMode::Repeating),
            base_color,
            highlight_color,
        }
    }
}

// ============ Menu Spawning ============

/// Spawn radial menu when charger is selected
pub fn spawn_radial_menu(
    #[cfg(feature = "v2")] session: Option<Res<crate::network::Session>>,
    mut commands: Commands,
    selected: Res<SelectedChargerEntity>,
    chargers: Query<(&Charger, &GlobalTransform, Has<SeveredCable>)>,
    existing_menus: Query<(Entity, &RadialMenu, Has<DockedInspector>)>,
    existing_dismiss_layers: Query<Entity, With<RadialMenuDismissLayer>>,
    cameras: WorldProjection,
    windows: Query<&Window>,
    images: Res<ImageAssets>,
    mut build_state: ResMut<BuildState>,
    placement_cursors: Query<Entity, With<PlacementCursor>>,
    tech_state: Res<TechnicianState>,
    game_state: Res<GameState>,
    profile: Option<Res<PlayerProfile>>,
    requests: Option<Res<RepairRequestRegistry>>,
) {
    // Only proceed if a charger is selected
    let Some(charger_entity) = selected.0 else {
        return;
    };

    let Some(camera) = cameras.active() else {
        return;
    };
    let docked = camera.site.is_some();
    if docked
        && existing_menus
            .iter()
            .any(|(_, menu, dock)| dock && menu.charger_entity == charger_entity)
    {
        // Keep UI focus, scroll position and button interactions across frames.
        return;
    }

    // Despawn existing menus and dismiss layers before spawning new one
    // (close_radial_menu_on_deselect handles the deselection case)
    for (menu, _, _) in &existing_menus {
        commands.entity(menu).try_despawn();
    }
    for layer in &existing_dismiss_layers {
        commands.entity(layer).try_despawn();
    }

    // Cancel any active build placement when showing radial menu
    for cursor_entity in &placement_cursors {
        commands.entity(cursor_entity).try_despawn();
    }
    build_state.selected_tool = BuildTool::Select;

    let Ok((charger, global_transform, cut)) = chargers.get(charger_entity) else {
        return;
    };

    if docked {
        commands.spawn((
            RadialMenu { charger_entity },
            DockedInspector,
            Node::default(),
        ));
        return;
    }

    // Convert world position to screen position
    let Ok(_window) = windows.single() else {
        return;
    };

    // Use GlobalTransform for correct world position (chargers are children of site root)
    let world_pos = global_transform.translation().truncate();

    let Some(screen_pos) = camera.charger_menu(world_pos, BACKDROP_DIAMETER / 2. + 20.) else {
        return;
    };

    // Spawn full-screen dismiss layer (click anywhere outside menu to dismiss)
    commands.spawn((
        Button,
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            ..default()
        },
        BackgroundColor(Color::NONE),
        RadialMenuDismissLayer,
        ZIndex(999), // Below radial menu (1000) but above other UI
    ));

    // Spawn menu container (using screen coordinates)
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(0.0),
                height: Val::Px(0.0),
                left: Val::Px(screen_pos.x),
                top: Val::Px(screen_pos.y),
                ..default()
            },
            RadialMenu { charger_entity },
            ZIndex(1000),
        ))
        .with_children(|parent| {
            // === Backdrop Circle ===
            // Use PickingBehavior::IGNORE so clicks pass through to the buttons
            parent.spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(BACKDROP_DIAMETER / 2.0)),
                    width: Val::Px(BACKDROP_DIAMETER),
                    height: Val::Px(BACKDROP_DIAMETER),
                    position_type: PositionType::Absolute,
                    left: Val::Px(-BACKDROP_DIAMETER / 2.0),
                    top: Val::Px(-BACKDROP_DIAMETER / 2.0),
                    ..default()
                },
                BackgroundColor(BACKDROP_BG),
                Pickable::IGNORE,
            ));

            // === Center Ring with Charger Icon ===
            spawn_center_ring(parent, charger, &images);

            // === Top Card: Status + Health ===
            spawn_status_card(parent, charger, cut);

            // === Bottom Card: Power ===
            spawn_power_card(parent, charger);

            let enabled = |action| {
                is_action_enabled(
                    action,
                    charger,
                    charger_entity,
                    &tech_state,
                    Some(&game_state),
                )
            };
            let hero = profile
                .as_deref()
                .map_or("your hero", fault_text::hero_name);
            let (left, label) = restart_button(charger, hero);
            spawn_action_button(
                parent,
                left,
                -MENU_RADIUS,
                0.0,
                enabled(left),
                is_action_recommended(left, charger),
                images.icon_action_soft_reboot.clone(),
                &label,
            );

            // === Right Button: Dispatch ===
            let right = RadialMenuAction::Dispatch;
            #[cfg(feature = "v2")]
            let right = session
                .as_deref()
                .and_then(|s| s.rack_offer(charger.grid_position))
                .map_or(right, RadialMenuAction::Rack);
            let dispatch_recommended = is_action_recommended(right, charger);
            let retry = requests.as_deref().is_some_and(|r| {
                r.awaiting_approval()
                    .any(|r| r.charger_entity == charger_entity)
            });
            #[cfg(feature = "v2")]
            let retry = session
                .as_deref()
                .map_or(retry, |s| s.awaiting_repair_approval(charger.grid_position));
            let label: String = match right {
                #[cfg(feature = "v2")]
                RadialMenuAction::Rack(offer) => fault_text::rack_label(offer),
                _ if retry => "Send again".into(),
                _ => "Dispatch".into(),
            };
            spawn_action_button(
                parent,
                right,
                MENU_RADIUS,
                0.0,
                enabled(right),
                dispatch_recommended,
                images.icon_action_dispatch.clone(),
                &label,
            );

            #[cfg(feature = "v2")]
            if session.is_some() {
                return;
            }
            // === Bottom Button: Upgrade anti-theft cable or Sell ===
            let upgrade_label = anti_theft_button_label(charger);
            let upgrade_icon = if charger.anti_theft_cable {
                images.icon_action_refund.clone()
            } else {
                images.icon_action_anti_theft.clone()
            };
            spawn_action_button(
                parent,
                RadialMenuAction::UpgradeAntiTheft,
                0.0,
                MENU_RADIUS,
                enabled(RadialMenuAction::UpgradeAntiTheft),
                false,
                upgrade_icon,
                &upgrade_label,
            );
        });
}

/// The left button restarts the charger: remotely while it is connected,
/// or by sending the hero to the cabinet when a software fault is stranded
/// without a network.
fn restart_button(charger: &Charger, hero: &str) -> (RadialMenuAction, String) {
    if let Some(r) = &charger.restart {
        (RadialMenuAction::Reboot, fault_text::restart_progress(r))
    } else if charger.link == LinkState::Offline && HeroAssignment::can_restart(charger) {
        (RadialMenuAction::HeroRestart, format!("Send {hero}"))
    } else if charger.link == LinkState::Offline {
        (RadialMenuAction::Reboot, fault_text::NO_CONNECTION.into())
    } else {
        (RadialMenuAction::Reboot, "Reboot".into())
    }
}

fn anti_theft_button_label(charger: &Charger) -> String {
    let (action, amount) = if charger.anti_theft_cable {
        ("Sell Protection", charger.anti_theft_cable_refund())
    } else {
        ("Anti-theft", charger.anti_theft_cable_price())
    };
    format!("{action} ({})", super::whole_dollars(amount as f32))
}

fn spawn_center_ring(parent: &mut ChildSpawnerCommands, charger: &Charger, images: &ImageAssets) {
    // Outer ring with border
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(CENTER_RING_SIZE / 2.0)),
                width: Val::Px(CENTER_RING_SIZE),
                height: Val::Px(CENTER_RING_SIZE),
                position_type: PositionType::Absolute,
                left: Val::Px(-CENTER_RING_SIZE / 2.0),
                top: Val::Px(-CENTER_RING_SIZE / 2.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                border: UiRect::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(CARD_BG),
            BorderColor::all(CENTER_RING_BORDER),
        ))
        .with_children(|ring| {
            // Charger icon - preserve aspect ratio (288x560 original, ~1:2 ratio)
            let icon_handle = get_charger_icon(charger, images);
            ring.spawn((
                ImageNode::new(icon_handle),
                Node {
                    width: Val::Px(35.0),
                    height: Val::Px(68.0), // Preserve ~1:2 aspect ratio
                    ..default()
                },
                RadialCenterIcon,
            ));

            // Charger ID text
            ring.spawn((
                Text::new(charger.id.to_uppercase()),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.85, 1.0)),
                RadialChargerId,
            ));
        });
}

fn status(charger: &Charger, cut: bool) -> (String, Color) {
    // A restart or a lost link is not a fault and gets its own words.
    if let Some(condition) = fault_text::condition(charger) {
        let fault = charger.current_fault.filter(|_| charger.fault_discovered);
        return match fault {
            Some(f) if charger.restart.is_none() => (
                format!("{} · {condition}", f.display_name()),
                get_status_color(charger.state()),
            ),
            _ => (condition, Color::srgb(0.7, 0.85, 1.0)),
        };
    }
    if let Some(fault) = charger.current_fault.filter(|_| charger.fault_discovered)
        && !matches!(fault, FaultType::CableDamage | FaultType::CableTheft)
    {
        return (
            fault.display_name().to_string(),
            get_status_color(charger.state()),
        );
    }
    if charger.rack_degraded() {
        return (
            fault_text::reduced_power(charger),
            Color::srgb(1., 0.75, 0.25),
        );
    }
    if !matches!(
        charger.state(),
        ChargerState::Charging | ChargerState::Disabled
    ) && let Some(alert) = Condition::alert(charger, cut)
    {
        return alert;
    }
    (
        format!("Status: {}", charger.state().display_name()),
        get_status_color(charger.state()),
    )
}

fn spawn_status_card(parent: &mut ChildSpawnerCommands, charger: &Charger, cut: bool) {
    let card_y = -MENU_RADIUS - 10.0;
    let card_height = CARD_HEIGHT + 24.0;

    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(8.0)),
                width: Val::Px(CARD_WIDTH),
                height: Val::Px(card_height),
                position_type: PositionType::Absolute,
                left: Val::Px(-CARD_WIDTH / 2.0),
                top: Val::Px(card_y - card_height / 2.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(CARD_BG),
        ))
        .with_children(|card| {
            // Status text
            let (message, status_color) = status(charger, cut);
            card.spawn((
                Text::new(message),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(status_color),
                RadialStatusText,
            ));

            // Health bar container
            card.spawn((Node {
                width: Val::Percent(100.0),
                height: Val::Px(8.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                ..default()
            },))
                .with_children(|row| {
                    row.spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            width: Val::Percent(70.0),
                            height: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(BAR_TRACK),
                    ))
                    .with_children(|track| {
                        track.spawn((
                            Node {
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                width: Val::Percent(charger.health * 100.0),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(HEALTH_BAR_GREEN),
                            RadialHealthBar,
                        ));
                    });

                    row.spawn((
                        Text::new(format!("{:.0}%", charger.health * 100.0)),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.7, 0.7, 0.7)),
                        RadialHealthText,
                    ));
                });

            card.spawn((
                Text::new(format!(
                    "Today: {:.1} kWh",
                    charger.energy_delivered_kwh_today
                )),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.85, 1.0)),
                RadialKwhTodayText,
            ));

            card.spawn((
                Text::new(format!(
                    "Lifetime: {:.1} kWh",
                    charger.total_energy_delivered_kwh
                )),
                TextFont {
                    font_size: FontSize::Px(10.0),
                    ..default()
                },
                TextColor(Color::srgb(0.7, 0.85, 1.0)),
                RadialKwhLifetimeText,
            ));
        });
}

fn spawn_power_card(parent: &mut ChildSpawnerCommands, charger: &Charger) {
    let card_y = MENU_RADIUS + 10.0;

    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(8.0)),
                width: Val::Px(CARD_WIDTH),
                height: Val::Px(CARD_HEIGHT),
                position_type: PositionType::Absolute,
                left: Val::Px(-CARD_WIDTH / 2.0),
                top: Val::Px(card_y - CARD_HEIGHT / 2.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(CARD_BG),
        ))
        .with_children(|card| {
            // Power label
            card.spawn((
                Text::new("Power"),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::srgb(0.6, 0.6, 0.6)),
            ));

            // Power bar container
            card.spawn((Node {
                width: Val::Percent(100.0),
                height: Val::Px(8.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                ..default()
            },))
                .with_children(|row| {
                    // Power bar track
                    let power_pct = if charger.rated_power_kw > 0.0 {
                        (charger.current_power_kw / charger.rated_power_kw * 100.0)
                            .clamp(0.0, 100.0)
                    } else {
                        0.0
                    };

                    row.spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(3.0)),
                            width: Val::Percent(50.0),
                            height: Val::Px(6.0),
                            ..default()
                        },
                        BackgroundColor(BAR_TRACK),
                    ))
                    .with_children(|track| {
                        // Power bar fill
                        track.spawn((
                            Node {
                                border_radius: BorderRadius::all(Val::Px(3.0)),
                                width: Val::Percent(power_pct),
                                height: Val::Percent(100.0),
                                ..default()
                            },
                            BackgroundColor(POWER_BAR_ORANGE),
                            RadialPowerBar,
                        ));
                    });

                    // Power text
                    row.spawn((
                        Text::new(format!(
                            "{:.0} / {:.0} kW",
                            charger.current_power_kw, charger.rated_power_kw
                        )),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.7, 0.7, 0.7)),
                        RadialPowerText,
                    ));
                });
        });
}

fn spawn_action_button(
    parent: &mut ChildSpawnerCommands,
    action: RadialMenuAction,
    x: f32,
    y: f32,
    enabled: bool,
    recommended: bool,
    icon: Handle<Image>,
    label: &str,
) {
    let (bg_color, border_color) = if recommended {
        // Use attention-grabbing colors when action is recommended
        match action {
            RadialMenuAction::Reboot | RadialMenuAction::HeroRestart => {
                (BUTTON_BG_NEEDS_REBOOT, BUTTON_BORDER_NEEDS_REBOOT)
            }
            #[cfg(feature = "v2")]
            RadialMenuAction::Rack(_) => (BUTTON_BG_NEEDS_DISPATCH, BUTTON_BORDER_NEEDS_DISPATCH),
            RadialMenuAction::Dispatch => (BUTTON_BG_NEEDS_DISPATCH, BUTTON_BORDER_NEEDS_DISPATCH),
            RadialMenuAction::UpgradeAntiTheft => (BUTTON_BG, BUTTON_BORDER),
        }
    } else if enabled {
        (BUTTON_BG, BUTTON_BORDER)
    } else {
        (BUTTON_BG_DISABLED, Color::srgba(0.25, 0.25, 0.25, 0.6))
    };
    let text_alpha = if enabled { 1.0 } else { 0.5 };

    // Button container (includes label below). Fixed width so wide labels don't shift center.
    parent
        .spawn((Node {
            position_type: PositionType::Absolute,
            left: Val::Px(x - BUTTON_SIZE / 2.0),
            top: Val::Px(y - BUTTON_SIZE / 2.0),
            width: Val::Px(BUTTON_SIZE),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(4.0),
            ..default()
        },))
        .with_children(|container| {
            // Circular button
            let mut button = container.spawn((
                Button,
                Node {
                    border_radius: BorderRadius::all(Val::Px(BUTTON_SIZE / 2.0)),
                    width: Val::Px(BUTTON_SIZE),
                    height: Val::Px(BUTTON_SIZE),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(bg_color),
                BorderColor::all(border_color),
                RadialMenuButton { action },
            ));

            // Add pulse animation if action is recommended
            if recommended {
                let highlight_color = match action {
                    RadialMenuAction::Reboot | RadialMenuAction::HeroRestart => {
                        BUTTON_BORDER_NEEDS_REBOOT
                    }
                    #[cfg(feature = "v2")]
                    RadialMenuAction::Rack(_) => BUTTON_BORDER_NEEDS_DISPATCH,
                    RadialMenuAction::Dispatch => BUTTON_BORDER_NEEDS_DISPATCH,
                    RadialMenuAction::UpgradeAntiTheft => BUTTON_BORDER,
                };
                button.insert(ActionNeededPulse::new(bg_color, highlight_color));
            }

            button.with_children(|btn| {
                // Icon - dim when disabled for clearer visual feedback
                let icon_alpha = if enabled { 1.0 } else { 0.4 };
                btn.spawn((
                    ImageNode::new(icon).with_color(Color::srgba(1.0, 1.0, 1.0, icon_alpha)),
                    Node {
                        width: Val::Px(ICON_SIZE),
                        height: Val::Px(ICON_SIZE),
                        ..default()
                    },
                    RadialButtonIcon,
                ));
            });

            // Label below button (with pill background)
            container
                .spawn((
                    Node {
                        border_radius: BorderRadius::all(Val::Px(8.0)),
                        padding: UiRect::new(
                            Val::Px(8.0),
                            Val::Px(8.0),
                            Val::Px(3.0),
                            Val::Px(3.0),
                        ),
                        ..default()
                    },
                    BackgroundColor(LABEL_BG),
                ))
                .with_child((
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::srgba(0.8, 0.8, 0.8, text_alpha)),
                ));
        });
}

fn get_charger_icon(charger: &Charger, images: &ImageAssets) -> Handle<Image> {
    crate::systems::get_charger_image(images, charger)
}

fn get_status_color(state: ChargerState) -> Color {
    match state {
        ChargerState::Available => Color::srgb(0.2, 0.8, 0.2),
        ChargerState::Charging => Color::srgb(0.2, 0.6, 1.0),
        ChargerState::Warning => Color::srgb(1.0, 0.8, 0.2),
        ChargerState::Offline => Color::srgb(1.0, 0.3, 0.3),
        ChargerState::Disabled => Color::srgb(0.5, 0.5, 0.5),
    }
}

pub fn is_action_enabled(
    action: RadialMenuAction,
    charger: &Charger,
    charger_entity: Entity,
    tech_state: &TechnicianState,
    game_state: Option<&GameState>,
) -> bool {
    match action {
        RadialMenuAction::Reboot => {
            matches!(
                charger.state(),
                ChargerState::Warning | ChargerState::Offline
            ) && charger
                .current_fault
                .is_some_and(|f| !f.requires_technician())
                && charger.link != LinkState::Offline
                && !charger.is_restarting()
                && !charger.is_on_cooldown(charger.reboot_action())
        }
        RadialMenuAction::HeroRestart => {
            HeroAssignment::can_restart(charger) && !charger.is_restarting()
        }
        #[cfg(feature = "v2")]
        RadialMenuAction::Rack(offer) => {
            charger.rack.revision == offer.revision
                && charger.rack_work() == Some(offer.work)
                && (offer.max_cents == 0
                    || game_state.is_some_and(|s| s.cash * 100. >= offer.max_cents as f32))
        }
        RadialMenuAction::Dispatch => {
            // Button is enabled if charger needs a technician AND not already queued/being serviced
            charger
                .current_fault
                .map(|f| f.requires_technician())
                .unwrap_or(false)
                && !tech_state.is_charger_queued(charger_entity)
        }
        RadialMenuAction::UpgradeAntiTheft => {
            charger.anti_theft_cable
                || game_state
                    .is_some_and(|game| game.can_afford_build(charger.anti_theft_cable_price()))
        }
    }
}

pub fn is_action_recommended(action: RadialMenuAction, charger: &Charger) -> bool {
    match action {
        RadialMenuAction::Reboot => {
            charger.state() == ChargerState::Warning
                && charger.link != LinkState::Offline
                && !charger.is_restarting()
                && charger
                    .current_fault
                    .map(|f| !f.requires_technician())
                    .unwrap_or(false)
        }
        RadialMenuAction::HeroRestart => HeroAssignment::can_restart(charger),
        #[cfg(feature = "v2")]
        RadialMenuAction::Rack(_) => true,
        RadialMenuAction::Dispatch => charger
            .current_fault
            .map(|f| f.requires_technician())
            .unwrap_or(false),
        RadialMenuAction::UpgradeAntiTheft => false,
    }
}

// ============ Menu Interactions ============

pub fn handle_radial_menu_buttons(
    #[cfg(feature = "v2")] mut station_input: crate::ui::StationInput,
    #[cfg(feature = "v2")] connected: Option<Res<crate::network::Displayed>>,
    mut commands: Commands,
    mut interaction_query: Query<
        (
            Entity,
            &Interaction,
            &RadialMenuButton,
            &mut BackgroundColor,
            Option<&ActionNeededPulse>,
        ),
        Changed<Interaction>,
    >,
    menu_query: Query<&RadialMenu>,
    mut chargers: Query<&mut Charger>,
    charger_sites: Query<&crate::components::BelongsToSite>,
    tech_state: Res<TechnicianState>,
    mut repair_requests: ResMut<RepairRequestRegistry>,
    mut game_state: ResMut<GameState>,
    mut action_events: MessageWriter<RemoteActionRequestEvent>,
    mut dispatch_events: MessageWriter<TechnicianDispatchEvent>,
    mut selected: ResMut<SelectedChargerEntity>,
    mut tips_state: ResMut<crate::systems::gameplay_tips::GameplayTipsState>,
    mut hero: Option<ResMut<HeroAssignment>>,
) {
    for (button_entity, interaction, button, mut bg_color, pulse_opt) in &mut interaction_query {
        // Get the charger entity from the menu
        let Ok(menu) = menu_query.single() else {
            continue;
        };

        // Selection can change before the previous menu is despawned.
        // A successful press also consumes this selection for the frame.
        if selected.0 != Some(menu.charger_entity) {
            continue;
        }

        let Ok(mut charger) = chargers.get_mut(menu.charger_entity) else {
            continue;
        };

        let enabled = is_action_enabled(
            button.action,
            &charger,
            menu.charger_entity,
            &tech_state,
            Some(&game_state),
        );

        // Handle interaction feedback and actions
        match *interaction {
            Interaction::Hovered if enabled => {
                *bg_color = BackgroundColor(BUTTON_BG_HOVER);
            }
            Interaction::None if enabled => {
                // If button has pulse animation, don't set static color - let pulse handle it
                if pulse_opt.is_none() {
                    *bg_color = BackgroundColor(BUTTON_BG);
                }
            }
            Interaction::None if !enabled => {
                // Disabled buttons never have pulse animation
                *bg_color = BackgroundColor(BUTTON_BG_DISABLED);
            }
            Interaction::Pressed => {
                #[cfg(feature = "v2")]
                if station_input.shared() {
                    use crate::network::Action;
                    if !enabled {
                        continue;
                    }
                    let Some(display) = connected.as_ref() else {
                        continue;
                    };
                    let s = &display.0;
                    let Some(outlet) = s
                        .outlets
                        .iter()
                        .position(|o| Some(o.pad) == charger.grid_position)
                    else {
                        continue;
                    };
                    let incident = s.incidents[outlet];
                    let action = match button.action {
                        RadialMenuAction::Reboot => Action::Reboot {
                            outlet,
                            fault_revision: s.outlets[outlet].fault_revision,
                        },
                        RadialMenuAction::HeroRestart => Action::Hero {
                            order: crate::network::Order::Restart { outlet },
                        },
                        RadialMenuAction::Dispatch => {
                            let Some(incident) = incident else { continue };
                            if s.property.hero.covering_jam(&s.outlets[outlet], incident) {
                                continue;
                            }
                            match s
                                .property
                                .return_visits
                                .iter()
                                .find(|v| v.incident == incident)
                            {
                                Some(&visit) => Action::Retry { outlet, visit },
                                None => Action::Dispatch { outlet, incident },
                            }
                        }
                        RadialMenuAction::Rack(offer) => {
                            if s.property.rack_offers.get(outlet) != Some(&Some(offer)) {
                                continue;
                            }
                            Action::ServiceRack { outlet, offer }
                        }
                        RadialMenuAction::UpgradeAntiTheft => continue,
                    };
                    if station_input
                        .act(crate::resources::SiteId(s.id), action)
                        .is_ok()
                    {
                        *bg_color = BackgroundColor(BUTTON_BG_PRESSED);
                    }
                    continue;
                }
                // Track that the player attempted a radial menu action (for tip gating)
                if enabled {
                    match button.action {
                        RadialMenuAction::Reboot | RadialMenuAction::HeroRestart => {
                            tips_state.manual_reboots += 1
                        }
                        #[cfg(feature = "v2")]
                        RadialMenuAction::Rack(_) => continue,
                        RadialMenuAction::Dispatch => tips_state.manual_dispatches += 1,
                        RadialMenuAction::UpgradeAntiTheft => {}
                    }
                }

                // Start visual flash effect - insert flash component for timed animation
                let action_success = if enabled {
                    match button.action {
                        RadialMenuAction::Reboot => {
                            let action = charger.reboot_action();

                            info!(
                                "Radial menu: Sending {:?} action to charger {}",
                                action, charger.id
                            );
                            action_events.write(RemoteActionRequestEvent {
                                charger_entity: menu.charger_entity,
                                action,
                            });
                            true
                        }
                        RadialMenuAction::HeroRestart => {
                            // Free and offline too. It does not bring the network back.
                            match (charger_sites.get(menu.charger_entity), hero.as_mut()) {
                                (Ok(belongs), Some(hero)) => {
                                    hero.assign_repair(belongs.site_id, menu.charger_entity);
                                    true
                                }
                                _ => false,
                            }
                        }
                        RadialMenuAction::Dispatch => {
                            if let Ok(belongs) = charger_sites.get(menu.charger_entity)
                                && let Some(request_id) = repair_requests.observe_fault(
                                    menu.charger_entity,
                                    belongs.site_id,
                                    &charger,
                                    charger.fault_detected_at.unwrap_or_default(),
                                    RepairRequestSource::ManualDispatch,
                                )
                            {
                                dispatch_events.write(TechnicianDispatchEvent {
                                    request_id,
                                    charger_entity: menu.charger_entity,
                                    charger_id: charger.id.clone(),
                                });
                                true
                            } else {
                                false
                            }
                        }
                        #[cfg(feature = "v2")]
                        RadialMenuAction::Rack(_) => continue,
                        RadialMenuAction::UpgradeAntiTheft => {
                            crate::systems::charger::toggle_cable_protection(
                                &mut charger,
                                &mut game_state,
                            )
                        }
                    }
                } else {
                    info!(
                        "Radial menu: {:?} action not available for charger {} (state: {:?}, fault: {:?})",
                        button.action,
                        charger.id,
                        charger.state(),
                        charger.current_fault
                    );
                    false
                };

                // Set initial flash color and handle dismissal
                if action_success {
                    *bg_color = BackgroundColor(BUTTON_BG_PRESSED);
                    // Dismiss menu after successful action by deselecting charger.
                    // Note: We don't insert ButtonPressFlash here since the menu
                    // is being closed immediately and the button will be despawned.
                    selected.0 = None;
                } else {
                    // Only insert flash component for failed actions where the menu stays open
                    commands
                        .entity(button_entity)
                        .insert(ButtonPressFlash::new(action_success));
                    *bg_color = BackgroundColor(Color::srgba(0.5, 0.2, 0.2, 0.95));
                }
            }
            _ => {}
        }
    }
}

/// Animate button press flash effect over time
pub fn update_button_flash(
    mut commands: Commands,
    mut query: Query<(
        Entity,
        &mut ButtonPressFlash,
        &mut BackgroundColor,
        &RadialMenuButton,
        Option<&ActionNeededPulse>,
    )>,
    menu_query: Query<&RadialMenu>,
    chargers: Query<&Charger>,
    time: Res<Time>,
    tech_state: Res<TechnicianState>,
    game_state: Res<GameState>,
) {
    for (entity, mut flash, mut bg_color, button, pulse_opt) in &mut query {
        flash.timer.tick(time.delta());

        // Get current enabled state for proper reset color
        let enabled = menu_query
            .single()
            .ok()
            .and_then(|menu| {
                chargers
                    .get(menu.charger_entity)
                    .ok()
                    .map(|charger| (charger, menu.charger_entity))
            })
            .map(|(charger, charger_entity)| {
                is_action_enabled(
                    button.action,
                    charger,
                    charger_entity,
                    &tech_state,
                    Some(&game_state),
                )
            })
            .unwrap_or(false);

        let progress = flash.timer.fraction();

        if flash.timer.is_finished() {
            // Remove flash component and reset to normal color
            commands.entity(entity).try_remove::<ButtonPressFlash>();
            // If button has pulse animation, don't set static color - let pulse handle it
            if pulse_opt.is_none() {
                *bg_color = BackgroundColor(if enabled {
                    BUTTON_BG
                } else {
                    BUTTON_BG_DISABLED
                });
            }
        } else {
            // Interpolate from flash color back to normal
            let target_color = if enabled {
                BUTTON_BG
            } else {
                BUTTON_BG_DISABLED
            };
            let flash_color = if flash.success {
                BUTTON_BG_PRESSED
            } else {
                Color::srgba(0.5, 0.2, 0.2, 0.95)
            };

            // Ease out - flash is brightest at start, fades to normal
            let t = progress * progress; // Quadratic ease out
            let r = lerp_color_channel(flash_color.to_srgba().red, target_color.to_srgba().red, t);
            let g = lerp_color_channel(
                flash_color.to_srgba().green,
                target_color.to_srgba().green,
                t,
            );
            let b =
                lerp_color_channel(flash_color.to_srgba().blue, target_color.to_srgba().blue, t);
            let a = lerp_color_channel(
                flash_color.to_srgba().alpha,
                target_color.to_srgba().alpha,
                t,
            );

            *bg_color = BackgroundColor(Color::srgba(r, g, b, a));
        }
    }
}

fn lerp_color_channel(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Animate action-needed pulse effect for buttons requiring player attention
pub fn update_action_pulse(
    mut query: Query<(&mut ActionNeededPulse, &mut BackgroundColor)>,
    time: Res<Time>,
) {
    for (mut pulse, mut bg_color) in &mut query {
        pulse.timer.tick(time.delta());

        // Use sine wave for smooth pulsing: 0 -> 1 -> 0
        let progress = pulse.timer.fraction();
        let sine_wave = (progress * std::f32::consts::PI * 2.0).sin();
        // Map sine from [-1, 1] to [0, 1]
        let t = (sine_wave + 1.0) / 2.0;

        // Interpolate between base and highlight colors
        let base_srgba = pulse.base_color.to_srgba();
        let highlight_srgba = pulse.highlight_color.to_srgba();

        let r = lerp_color_channel(base_srgba.red, highlight_srgba.red, t);
        let g = lerp_color_channel(base_srgba.green, highlight_srgba.green, t);
        let b = lerp_color_channel(base_srgba.blue, highlight_srgba.blue, t);
        let a = lerp_color_channel(base_srgba.alpha, highlight_srgba.alpha, t);

        *bg_color = BackgroundColor(Color::srgba(r, g, b, a));
    }
}

// ============ Real-time Updates ============

pub fn update_radial_menu_data(
    menu_query: Query<&RadialMenu>,
    chargers: Query<(&Charger, Has<SeveredCable>)>,
    mut status_text: Query<(&mut Text, &mut TextColor), With<RadialStatusText>>,
    mut health_bar: Query<&mut Node, (With<RadialHealthBar>, Without<RadialPowerBar>)>,
    mut health_text: Query<
        &mut Text,
        (
            With<RadialHealthText>,
            Without<RadialStatusText>,
            Without<RadialPowerText>,
            Without<RadialKwhTodayText>,
            Without<RadialKwhLifetimeText>,
        ),
    >,
    mut power_bar: Query<&mut Node, (With<RadialPowerBar>, Without<RadialHealthBar>)>,
    mut power_text: Query<
        &mut Text,
        (
            With<RadialPowerText>,
            Without<RadialStatusText>,
            Without<RadialHealthText>,
            Without<RadialKwhTodayText>,
            Without<RadialKwhLifetimeText>,
        ),
    >,
    mut kwh_today_text: Query<
        &mut Text,
        (
            With<RadialKwhTodayText>,
            Without<RadialStatusText>,
            Without<RadialHealthText>,
            Without<RadialPowerText>,
            Without<RadialKwhLifetimeText>,
        ),
    >,
    mut kwh_lifetime_text: Query<
        &mut Text,
        (
            With<RadialKwhLifetimeText>,
            Without<RadialStatusText>,
            Without<RadialHealthText>,
            Without<RadialPowerText>,
            Without<RadialKwhTodayText>,
        ),
    >,
    mut center_icon: Query<&mut ImageNode, With<RadialCenterIcon>>,
    images: Res<ImageAssets>,
) {
    let Ok(menu) = menu_query.single() else {
        return;
    };

    let Ok((charger, cut)) = chargers.get(menu.charger_entity) else {
        return;
    };

    for (mut text, mut color) in &mut status_text {
        let (message, ink) = status(charger, cut);
        text.set_if_neq(Text::new(message));
        color.set_if_neq(TextColor(ink));
    }

    for mut icon in &mut center_icon {
        icon.image = get_charger_icon(charger, &images);
    }

    for mut node in &mut health_bar {
        node.width = Val::Percent(charger.health * 100.0);
    }

    for mut text in &mut health_text {
        **text = format!("{:.0}%", charger.health * 100.0);
    }

    let power_pct = if charger.rated_power_kw > 0.0 {
        (charger.current_power_kw / charger.rated_power_kw * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    for mut node in &mut power_bar {
        node.width = Val::Percent(power_pct);
    }

    for mut text in &mut power_text {
        **text = format!(
            "{:.0} / {:.0} kW",
            charger.current_power_kw, charger.rated_power_kw
        );
    }

    for mut text in &mut kwh_today_text {
        **text = format!("Today: {:.1} kWh", charger.energy_delivered_kwh_today);
    }

    for mut text in &mut kwh_lifetime_text {
        **text = format!("Lifetime: {:.1} kWh", charger.total_energy_delivered_kwh);
    }
}

/// Handle clicks on the dismiss layer to close the radial menu
pub fn handle_dismiss_layer_click(
    mut selected: ResMut<SelectedChargerEntity>,
    query: Query<&Interaction, (Changed<Interaction>, With<RadialMenuDismissLayer>)>,
) {
    for interaction in &query {
        if *interaction == Interaction::Pressed {
            selected.0 = None;
        }
    }
}

/// Close menu when clicking outside or pressing Escape
pub fn close_radial_menu_on_deselect(
    mut commands: Commands,
    mut selected: ResMut<SelectedChargerEntity>,
    menu_query: Query<Entity, With<RadialMenu>>,
    dismiss_layer_query: Query<Entity, With<RadialMenuDismissLayer>>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    // Close on Escape key when menu is open
    if keyboard.just_pressed(KeyCode::Escape) && selected.0.is_some() {
        selected.0 = None;
    }

    // Despawn menu and dismiss layer when selection cleared
    if selected.is_changed() && selected.0.is_none() {
        for entity in &menu_query {
            commands.entity(entity).try_despawn();
        }
        for entity in &dismiss_layer_query {
            commands.entity(entity).try_despawn();
        }
    }
}

// ============ Ad Viewer Modal ============

/// Embedded GIF data (works on both native and WASM)
const DANCING_BANANA_GIF: &[u8] = include_bytes!("../../assets/ads/dancing-banana.gif");

/// Load GIF frames from embedded data and store in resource
pub fn load_gif_frames(
    mut gif_frames: ResMut<GifAnimationFrames>,
    mut images: ResMut<Assets<Image>>,
) {
    if gif_frames.dancing_banana_loaded {
        return;
    }

    // Decode GIF frames using the image crate from embedded bytes
    let Ok(decoder) = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(DANCING_BANANA_GIF))
    else {
        warn!("Failed to decode embedded GIF");
        gif_frames.dancing_banana_loaded = true;
        return;
    };

    use image::AnimationDecoder;
    let frames_iter = decoder.into_frames();

    for frame_result in frames_iter {
        let Ok(frame) = frame_result else {
            continue;
        };

        let rgba_image = frame.into_buffer();
        let (width, height) = rgba_image.dimensions();

        // Create a Bevy Image from the frame
        let bevy_image = Image::new(
            bevy::render::render_resource::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            rgba_image.into_raw(),
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::RENDER_WORLD,
        );

        let handle = images.add(bevy_image);
        gif_frames.dancing_banana.push(handle);
    }

    info!(
        "Loaded {} frames from dancing banana GIF",
        gif_frames.dancing_banana.len()
    );
    gif_frames.dancing_banana_loaded = true;
}

/// Update GIF animations by cycling through frames
pub fn update_gif_animations(
    mut query: Query<(&mut ImageNode, &mut GifAnimator)>,
    time: Res<Time>,
) {
    for (mut image_node, mut animator) in &mut query {
        if animator.frames.is_empty() {
            continue;
        }

        animator.timer.tick(time.delta());

        if animator.timer.just_finished() {
            animator.current_frame = (animator.current_frame + 1) % animator.frames.len();
            image_node.image = animator.frames[animator.current_frame].clone();
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[test]
fn map_status_preserves_live_charging_and_calls_out_urgent_idle_wear() {
    use crate::components::{ConnectorStandard, FaultType, LeadSet, LeadWear};
    let mut charger = Charger {
        leads: Some(LeadSet::single(ConnectorStandard::Nacs)),
        ..default()
    };
    charger.connectors.heads[0].latch = LeadWear::URGENT;
    assert_eq!(status(&charger, false).0, "Cable · Replace soon");
    charger.is_charging = true;
    assert_eq!(status(&charger, false).0, "Status: Charging");
    charger.is_charging = false;
    charger.current_fault = Some(FaultType::CableDamage);
    assert_eq!(status(&charger, true).0, "Cable · Cut");
}
