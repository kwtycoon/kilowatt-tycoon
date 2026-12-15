//! Toast notification system for game events
//!
//! All toasts are children of a single `ToastContainer` flex column so Bevy's
//! layout engine stacks them automatically with correct spacing regardless of
//! each toast's rendered height.

use bevy::prelude::*;

use crate::events::{AchievementUnlockedEvent, ChargerFaultEvent, RepairFailedEvent};
use crate::resources::fleet::FleetContractTerminatedEvent;
use crate::resources::{GameClock, ImageAssets};

// ============ Components ============

/// Flex-column container that holds all toast entities. Positioned once in the
/// top-right corner; individual toasts use relative (default) positioning.
#[derive(Component)]
pub struct ToastContainer;

#[derive(Component)]
pub struct ToastNotification {
    pub created_at: f32,
    pub duration: f32,
}

/// A station-specific preview target for menus that support direct links.
/// Following the hint never spends money or changes the active station.
#[derive(Component)]
pub struct UpgradeHint {
    pub site: crate::resources::SiteId,
    pub upgrade: crate::resources::UpgradeId,
}

/// Real-time based toast notification (doesn't speed up with game time)
#[derive(Component)]
pub struct RealTimeToast {
    pub created_at_real: f32,
    pub duration_real: f32,
}

#[derive(Component)]
struct ToastText;

/// Consolidated fault toast that groups multiple charger faults into a single
/// card with an incrementing counter instead of spawning one toast per fault.
#[derive(Component)]
pub struct FaultToast {
    pub count: u32,
    pub latest_charger_id: String,
    pub latest_fault_name: String,
}

#[derive(Component)]
pub struct FaultToastText;

/// Marker on the "SELL NOW" button inside a grid event toast.
#[derive(Component)]
pub struct SellNowButton;

/// Marker on the active grid-event start toast so it can be replaced or
/// dismissed immediately when the event lifecycle changes.
#[derive(Component)]
pub struct GridEventToast;

/// Marker on gameplay tip toasts (max one visible at a time).
#[derive(Component)]
pub struct TipToast;

/// Marker on the "Don't show tips" button inside a tip toast.
#[derive(Component)]
pub struct DismissAllTipsButton;

// ============ Constants ============

const TOAST_DURATION_REAL: f32 = 5.0;
const TIP_TOAST_DURATION_REAL: f32 = 8.0;
const MAX_VISIBLE_TOASTS: usize = 3;

// ============ Container Setup ============

pub fn setup_toast_container(
    mut commands: Commands,
    existing: Query<Entity, With<ToastContainer>>,
) {
    if !existing.is_empty() {
        return;
    }
    commands.spawn((
        ToastContainer,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(142.0),
            right: Val::Px(20.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            align_items: AlignItems::FlexEnd,
            ..default()
        },
        ZIndex(9999),
        GlobalZIndex(9999),
    ));
}

// ============ Spawning Systems ============

/// Spawn or update a consolidated fault toast for charger faults.
///
/// Skips auto-remediated faults. Instead of one toast per charger, all faults
/// share a single card whose counter increments and whose timer resets on each
/// new fault so the player sees the running tally without toast spam.
pub fn spawn_fault_toasts(
    mut commands: Commands,
    mut fault_events: MessageReader<ChargerFaultEvent>,
    mut incidents: MessageReader<crate::events::HackerAttackEvent>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    mut existing_fault_toasts: Query<(Entity, &mut FaultToast, &mut RealTimeToast, &Children)>,
    mut fault_text_query: Query<&mut Text, With<FaultToastText>>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let container = *container;
    let cuts = incidents
        .read()
        .filter(|e| e.attack_type == crate::components::HackerAttackType::CableCut)
        .filter_map(|e| e.charger)
        .collect::<Vec<_>>();
    for event in fault_events.read() {
        // Cut leads and trapped drivers have their own actionable notices.
        // Retain ordinary wear faults, even at a site with a cut lead.
        if event.auto_remediated
            || event.fault_type == crate::components::FaultType::StuckConnector
            || (event.fault_type == crate::components::FaultType::CableDamage
                && cuts.contains(&event.charger_entity))
        {
            continue;
        }

        let fault_name = event.fault_type.display_name().to_string();

        if let Some((_, mut ft, mut rt, children)) = existing_fault_toasts.iter_mut().next() {
            ft.count += 1;
            ft.latest_charger_id = event.charger_id.clone();
            ft.latest_fault_name = fault_name;
            rt.created_at_real = time.elapsed_secs();

            let message = fault_toast_message(&ft);
            for child in children.iter() {
                if let Ok(mut text) = fault_text_query.get_mut(child) {
                    **text = message.clone();
                }
            }
        } else {
            let ft = FaultToast {
                count: 1,
                latest_charger_id: event.charger_id.clone(),
                latest_fault_name: fault_name,
            };
            let message = fault_toast_message(&ft);

            let toast_entity = spawn_fault_toast_entity(
                &mut commands,
                message,
                game_clock.game_time,
                time.elapsed_secs(),
                image_assets.icon_fault.clone(),
                ft,
            );
            commands.entity(container).add_child(toast_entity);
        }
    }
}

fn fault_toast_message(ft: &FaultToast) -> String {
    let number = ft
        .latest_charger_id
        .strip_prefix("chg_")
        .unwrap_or(&ft.latest_charger_id);
    if ft.count == 1 {
        format!("Charger {number}  ·  {}", ft.latest_fault_name)
    } else {
        format!("{} charger faults  ·  Latest at {number}", ft.count)
    }
}

fn spawn_fault_toast_entity(
    commands: &mut Commands,
    message: String,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
    fault_toast: FaultToast,
) -> Entity {
    let bg_color = Color::srgba(0.9, 0.4, 0.2, 0.95);
    commands
        .spawn((
            Node {
                width: Val::Px(300.0),
                padding: UiRect::all(Val::Px(15.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg_color),
            BorderRadius::all(Val::Px(8.0)),
            ToastNotification {
                created_at: game_time,
                duration: TOAST_DURATION_REAL * 10.0,
            },
            RealTimeToast {
                created_at_real: real_time,
                duration_real: TOAST_DURATION_REAL,
            },
            fault_toast,
        ))
        .with_children(|parent| {
            parent.spawn((
                ImageNode::new(icon),
                Node {
                    width: Val::Px(24.0),
                    height: Val::Px(24.0),
                    ..default()
                },
            ));

            parent.spawn((
                Text::new(message),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(Color::srgb(1.0, 1.0, 1.0)),
                ToastText,
                FaultToastText,
            ));
        })
        .id()
}

/// Spawn toast notifications for repair failures
pub fn spawn_repair_failed_toasts(
    mut commands: Commands,
    mut repair_failed_events: MessageReader<RepairFailedEvent>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let container = *container;
    for event in repair_failed_events.read() {
        let message = format!(
            "Repair failed on {}: {}",
            event.charger_id, event.failure_reason
        );

        let entity = spawn_toast_custom(
            &mut commands,
            message,
            game_clock.game_time,
            time.elapsed_secs(),
            image_assets.icon_fault.clone(),
            Color::srgba(0.95, 0.7, 0.2, 0.95),
        );
        commands.entity(container).add_child(entity);
    }
}

/// Spawn a toast when a fleet contract is terminated due to excessive breaches.
pub fn spawn_fleet_terminated_toasts(
    mut commands: Commands,
    mut terminated_events: MessageReader<FleetContractTerminatedEvent>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
    image_assets: Res<ImageAssets>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let container = *container;
    for event in terminated_events.read() {
        let message = format!(
            "Fleet contract terminated: {}\n{} breaches \u{2014} ${:.0} fine",
            event.company_name, event.breaches_total, event.termination_fine,
        );

        let entity = spawn_toast_custom(
            &mut commands,
            message,
            game_clock.game_time,
            time.elapsed_secs(),
            image_assets.icon_warning.clone(),
            Color::srgba(0.7, 0.2, 0.15, 0.95),
        );
        commands.entity(container).add_child(entity);
    }
}

const ACHIEVEMENT_TOAST_DURATION_REAL: f32 = 6.0;

/// Spawn a celebratory toast when an achievement is unlocked.
/// Uses real-time duration so it doesn't fly by at 30x game speed.
pub fn spawn_achievement_toasts(
    mut commands: Commands,
    mut unlock_events: MessageReader<AchievementUnlockedEvent>,
    game_clock: Res<GameClock>,
    image_assets: Res<ImageAssets>,
    time: Res<Time>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let container = *container;
    for event in unlock_events.read() {
        let kind = event.kind;

        let tier_color = kind.tier().color();
        let bg_color = {
            let [r, g, b, _] = tier_color.to_srgba().to_f32_array();
            Color::srgba(r * 0.6, g * 0.6, b * 0.6, 0.95)
        };

        let message = format!("Achievement Unlocked: {}\n{}", kind.name(), kind.quote());

        let entity = spawn_achievement_toast(
            &mut commands,
            message,
            game_clock.game_time,
            time.elapsed_secs(),
            image_assets.icon_star_filled.clone(),
            bg_color,
        );
        commands.entity(container).add_child(entity);
    }
}

fn spawn_achievement_toast(
    commands: &mut Commands,
    message: String,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
    bg_color: Color,
) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Px(340.0),
                padding: UiRect::all(Val::Px(15.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg_color),
            BorderRadius::all(Val::Px(8.0)),
            ToastNotification {
                created_at: game_time,
                duration: ACHIEVEMENT_TOAST_DURATION_REAL * 100.0,
            },
            RealTimeToast {
                created_at_real: real_time,
                duration_real: ACHIEVEMENT_TOAST_DURATION_REAL,
            },
        ))
        .with_children(|parent| {
            parent.spawn((
                ImageNode::new(icon),
                Node {
                    width: Val::Px(28.0),
                    height: Val::Px(28.0),
                    ..default()
                },
            ));

            parent.spawn((
                Text::new(message),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(Color::srgb(1.0, 1.0, 1.0)),
                ToastText,
            ));
        })
        .id()
}

const GRID_EVENT_TOAST_DURATION_REAL: f32 = 8.0;

/// Despawn any visible grid-event start toast.
pub fn dismiss_grid_event_toasts(
    commands: &mut Commands,
    existing_grid_event_toasts: &Query<Entity, With<GridEventToast>>,
) {
    for entity in existing_grid_event_toasts.iter() {
        commands.entity(entity).try_despawn();
    }
}

/// Spawn a prominent toast when a grid event starts.
/// Shows a fun headline plus import/export multipliers so the player sees opportunity and cost.
/// When `has_power_management` is true, includes a "SELL NOW" action button.
pub fn spawn_grid_event_toast(
    commands: &mut Commands,
    container: Entity,
    existing_grid_event_toasts: &Query<Entity, With<GridEventToast>>,
    event: crate::resources::GridEventType,
    weather: crate::resources::WeatherType,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
    has_power_management: bool,
) {
    dismiss_grid_event_toasts(commands, existing_grid_event_toasts);

    let name = event.name();
    let headline = event.headline(weather);
    let export_mult = event.export_multiplier();
    let import_mult = event.import_multiplier();
    let message =
        format!("{name}: {headline}\nExport {export_mult:.1}x | Import {import_mult:.1}x");

    let bg_color = Color::srgba(0.1, 0.55, 0.85, 0.95);

    let entity = commands
        .spawn((
            Node {
                width: Val::Px(320.0),
                padding: UiRect::all(Val::Px(15.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(bg_color),
            BorderRadius::all(Val::Px(8.0)),
            GridEventToast,
            ToastNotification {
                created_at: game_time,
                duration: GRID_EVENT_TOAST_DURATION_REAL * 100.0,
            },
            RealTimeToast {
                created_at_real: real_time,
                duration_real: GRID_EVENT_TOAST_DURATION_REAL,
            },
        ))
        .with_children(|parent| {
            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        ImageNode::new(icon),
                        Node {
                            width: Val::Px(24.0),
                            height: Val::Px(24.0),
                            ..default()
                        },
                    ));

                    row.spawn((
                        Text::new(message),
                        TextFont {
                            font_size: 14.0,
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 1.0, 1.0)),
                        ToastText,
                    ));
                });

            if has_power_management {
                parent
                    .spawn((
                        Button,
                        SellNowButton,
                        Node {
                            padding: UiRect::axes(Val::Px(16.0), Val::Px(6.0)),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            align_self: AlignSelf::FlexEnd,
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.78, 0.1)),
                        BorderRadius::all(Val::Px(4.0)),
                    ))
                    .with_child((
                        Text::new("SELL NOW"),
                        TextFont {
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.1, 0.1, 0.1)),
                    ));
            }
        })
        .id();

    commands.entity(container).add_child(entity);
}

/// Spawn a toast summarising a grid event that just ended.
pub fn spawn_grid_event_end_toast(
    commands: &mut Commands,
    container: Entity,
    message: &str,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
) {
    let entity = spawn_toast_custom(
        commands,
        message.to_string(),
        game_time,
        real_time,
        icon,
        Color::srgba(0.15, 0.55, 0.35, 0.95),
    );
    commands.entity(container).add_child(entity);
}

pub(crate) fn spawn_toast_custom(
    commands: &mut Commands,
    message: String,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
    bg_color: Color,
) -> Entity {
    commands
        .spawn((
            Node {
                width: Val::Px(300.0),
                padding: UiRect::all(Val::Px(15.0)),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(10.0),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(bg_color),
            BorderRadius::all(Val::Px(8.0)),
            ToastNotification {
                created_at: game_time,
                duration: TOAST_DURATION_REAL * 10.0,
            },
            RealTimeToast {
                created_at_real: real_time,
                duration_real: TOAST_DURATION_REAL,
            },
        ))
        .with_children(|parent| {
            parent.spawn((
                ImageNode::new(icon),
                Node {
                    width: Val::Px(24.0),
                    height: Val::Px(24.0),
                    ..default()
                },
            ));

            parent.spawn((
                Text::new(message),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(Color::srgb(1.0, 1.0, 1.0)),
                ToastText,
            ));
        })
        .id()
}

// ============ Update System ============

/// Expire, cap, and fade toasts. Stacking is handled by the flex container.
pub fn update_toasts(
    mut commands: Commands,
    mut toast_query: Query<(
        Entity,
        &ToastNotification,
        Option<&RealTimeToast>,
        &mut BackgroundColor,
        &Children,
    )>,
    mut text_query: Query<&mut TextColor>,
    mut image_query: Query<&mut ImageNode>,
    game_clock: Res<GameClock>,
    time: Res<Time>,
) {
    let mut active_toasts: Vec<(Entity, f32, f32)> = Vec::new();

    for (entity, toast, real_time_toast, _, _) in &toast_query {
        let (age, duration) = if let Some(rt_toast) = real_time_toast {
            let age_real = time.elapsed_secs() - rt_toast.created_at_real;
            (age_real, rt_toast.duration_real)
        } else {
            let age_game = game_clock.game_time - toast.created_at;
            (age_game, toast.duration)
        };

        if age >= duration {
            commands.entity(entity).try_despawn();
        } else {
            active_toasts.push((entity, age, duration));
        }
    }

    // Sort by age (oldest first)
    active_toasts.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

    // Cap visible toasts -- drop the oldest when over the limit
    while active_toasts.len() > MAX_VISIBLE_TOASTS {
        let (entity, _, _) = active_toasts.remove(0);
        commands.entity(entity).try_despawn();
    }

    // Fade out animation in the last 1 second
    for &(entity, age, duration) in &active_toasts {
        let fade_duration = 1.0;
        let time_remaining = duration - age;
        if time_remaining < fade_duration {
            let alpha = (time_remaining / fade_duration).clamp(0.0, 1.0);

            if let Ok((_, _, _, mut bg_color, children)) = toast_query.get_mut(entity) {
                bg_color.0.set_alpha(alpha * 0.95);

                for child in children.iter() {
                    if let Ok(mut text_color) = text_query.get_mut(child) {
                        text_color.0.set_alpha(alpha);
                    }
                    if let Ok(mut image_node) = image_query.get_mut(child) {
                        image_node.color.set_alpha(alpha);
                    }
                }
            }
        }
    }
}

/// Handle toast clicks to dismiss
pub fn handle_toast_clicks(
    mut commands: Commands,
    toast_query: Query<Entity, With<ToastNotification>>,
    interaction_query: Query<
        &Interaction,
        (Changed<Interaction>, With<Button>, With<ToastNotification>),
    >,
) {
    for interaction in &interaction_query {
        if *interaction == Interaction::Pressed {
            for entity in &toast_query {
                commands.entity(entity).try_despawn();
            }
        }
    }
}

/// Handle SELL NOW button presses from grid event toasts.
/// Switches the active site to MaxExport + GridExport for maximum revenue.
/// Updates the button text/color to confirm the action was taken.
pub fn handle_sell_now_button(
    mut multi_site: ResMut<crate::resources::MultiSiteManager>,
    mut interaction_query: Query<
        (&Interaction, &Children, &mut BackgroundColor),
        (Changed<Interaction>, With<SellNowButton>),
    >,
    mut text_query: Query<(&mut Text, &mut TextColor)>,
) {
    for (interaction, children, mut bg) in &mut interaction_query {
        if *interaction == Interaction::Pressed {
            let Some(viewed_id) = multi_site.viewed_site_id else {
                continue;
            };
            let Some(site_state) = multi_site.owned_sites.get_mut(&viewed_id) else {
                continue;
            };
            site_state.service_strategy.solar_export_policy =
                crate::resources::SolarExportPolicy::MaxExport;
            site_state.bess_state.mode = crate::resources::site_energy::BessMode::GridExport;

            *bg = BackgroundColor(Color::srgb(0.2, 0.75, 0.3));
            for child in children.iter() {
                if let Ok((mut text, mut text_color)) = text_query.get_mut(child) {
                    **text = "[OK] SELLING".to_string();
                    *text_color = TextColor(Color::srgb(1.0, 1.0, 1.0));
                }
            }
        }
    }
}

// ============ Tip Toasts ============

const TIP_BG_COLOR: Color = Color::srgba(0.15, 0.45, 0.65, 0.95);

/// Spawn a gameplay tip toast with a "Don't show tips" dismiss button.
/// Despawns any existing tip toast first (max one at a time).
pub fn spawn_tip_toast(
    commands: &mut Commands,
    container: Entity,
    message: &str,
    game_time: f32,
    real_time: f32,
    icon: Handle<Image>,
    existing_tips: &Query<Entity, With<TipToast>>,
) -> Entity {
    for entity in existing_tips.iter() {
        commands.entity(entity).try_despawn();
    }

    let entity = commands
        .spawn((
            TipToast,
            Node {
                width: Val::Px(320.0),
                padding: UiRect::all(Val::Px(15.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(TIP_BG_COLOR),
            BorderRadius::all(Val::Px(8.0)),
            ToastNotification {
                created_at: game_time,
                duration: TIP_TOAST_DURATION_REAL * 100.0,
            },
            RealTimeToast {
                created_at_real: real_time,
                duration_real: TIP_TOAST_DURATION_REAL,
            },
        ))
        .with_children(|parent| {
            parent
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(10.0),
                    align_items: AlignItems::FlexStart,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        ImageNode::new(icon),
                        Node {
                            width: Val::Px(24.0),
                            height: Val::Px(24.0),
                            ..default()
                        },
                    ));

                    row.spawn((
                        Text::new(message),
                        TextFont {
                            font_size: 13.0,
                            ..default()
                        },
                        TextColor(Color::srgb(1.0, 1.0, 1.0)),
                        ToastText,
                    ));
                });

            parent
                .spawn((
                    Button,
                    DismissAllTipsButton,
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        align_self: AlignSelf::FlexEnd,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.15)),
                    BorderRadius::all(Val::Px(4.0)),
                ))
                .with_child((
                    Text::new("Don't show tips"),
                    TextFont {
                        font_size: 11.0,
                        ..default()
                    },
                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.7)),
                ));
        })
        .id();

    commands.entity(container).add_child(entity);
    entity
}

/// Handle "Don't show tips" button: sets `dismissed_all` and despawns the tip toast.
pub fn handle_dismiss_all_tips_button(
    mut commands: Commands,
    interaction_query: Query<&Interaction, (Changed<Interaction>, With<DismissAllTipsButton>)>,
    tip_toasts: Query<Entity, With<TipToast>>,
    mut tips_state: ResMut<crate::systems::gameplay_tips::GameplayTipsState>,
) {
    for interaction in &interaction_query {
        if *interaction == Interaction::Pressed {
            tips_state.dismissed_all = true;
            for entity in &tip_toasts {
                commands.entity(entity).try_despawn();
            }
        }
    }
}
