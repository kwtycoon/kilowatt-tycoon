//! Operations keeps active faults, the repair queue and equipment health together.

use crate::ui::input::{Button, Interaction};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

use crate::components::charger::{Charger, ChargerState};
use crate::components::{BelongsToSite, SeveredCable};
use crate::resources::{
    ImageAssets, MultiSiteManager, PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, SelectedChargerEntity,
    SiteState, TechStatus, TechnicianLocation, TechnicianState,
};
use crate::ui::connector_status::{Condition, Severity};
use crate::ui::sidebar::{PanelContent, SecondaryNav, colors};
use kwt_engine::rf::LinkState;

// ============ Panel Components ============

#[derive(Component)]
pub struct OperationsPanel;

#[derive(Component)]
pub struct OperationsContent;

#[derive(Component)]
pub struct FaultRow(pub Entity);

/// A click has resolved to an installed local unit. Both inspector entry
/// points can now close the drawer and focus the same selection.
#[derive(Message)]
pub struct UnitInspected(pub Entity);

#[cfg(feature = "v2")]
mod shared;
#[cfg(feature = "v2")]
use shared::FaultLink;

#[derive(Clone, Copy)]
enum Target {
    Local(Entity),
    #[cfg(feature = "v2")]
    Other(FaultLink),
}

type Fault<'a> = (Target, &'a Charger, Option<&'a str>);

/// Browsing equipment is local and can target a healthy bay. A fault
/// shortcut must still point to an active issue when it is pressed.
#[derive(Component)]
pub struct ServiceUnit;

pub(super) fn install_inspection(app: &mut App) {
    app.add_message::<UnitInspected>();
    #[cfg(feature = "v2")]
    app.add_systems(
        Update,
        (shared::follow, shared::follow_notice)
            .chain()
            .in_set(crate::systems::GameSystemSet::UiUpdate)
            .before(handle_fault_row_clicks)
            .run_if(resource_exists::<crate::network::Session>)
            .run_if(crate::states::is_game_visible),
    );
}

// ============ Spawn Functions ============

/// Spawn the operations panel
pub fn spawn_operations_panel(parent: &mut ChildSpawnerCommands, _image_assets: &ImageAssets) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                display: Display::None, // Hidden by default
                ..default()
            },
            PanelContent(SecondaryNav::StatsOperations),
            OperationsPanel,
        ))
        .with_children(|panel| {
            // Content container that gets rebuilt each frame
            panel.spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    ..default()
                },
                OperationsContent,
            ));
        });
}

/// Update the operations panel with current data
pub fn update_operations_panel(
    mut commands: Commands,
    content_query: Query<Entity, With<OperationsContent>>,
    #[cfg(feature = "v2")] session: Option<Res<crate::network::Session>>,
    children_query: Query<&Children>,
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    cut: Query<(), With<SeveredCable>>,
    tech_state: Res<TechnicianState>,
    multi_site: Res<MultiSiteManager>,
    navigation: Res<super::NavigationState>,
    image_assets: Res<ImageAssets>,
) {
    let garage = navigation.secondary == super::SecondaryNav::Garage;
    if !garage && navigation.secondary != super::SecondaryNav::StatsOperations {
        return;
    }
    let Ok(content_entity) = content_query.single() else {
        return;
    };

    // Clear existing content
    if let Ok(children) = children_query.get(content_entity) {
        let to_despawn: Vec<Entity> = children.to_vec();
        for child in to_despawn {
            commands.entity(child).try_despawn();
        }
    }

    // Collect faulted chargers
    let mut faulted: Vec<Fault> = chargers
        .iter()
        .filter(|(_, c, _)| (c.fault_discovered && c.current_fault.is_some()) || c.rack_degraded())
        .map(|(e, c, owner)| {
            let other = (Some(owner.site_id) != multi_site.viewed_site_id).then(|| {
                multi_site
                    .get_site(owner.site_id)
                    .map_or("Other site", |s| s.name.as_str())
            });
            (Target::Local(e), c, other)
        })
        .collect();
    #[cfg(feature = "v2")]
    if !garage && let Some(session) = session.as_deref() {
        shared::other_faults(session, multi_site.viewed_site_id, &mut faulted);
    }

    // Show local faults first, then the rest of the network.
    faulted.sort_by_key(|(_, c, other)| {
        (
            other.is_some(),
            match c.state() {
                ChargerState::Offline => 0,
                ChargerState::Warning => 1,
                _ => 2,
            },
        )
    });

    let (units, health) = chargers
        .iter()
        .filter(|(_, _, owner)| Some(owner.site_id) == multi_site.viewed_site_id)
        .fold((0_usize, 0.), |(n, sum), (_, charger, _)| {
            (n + 1, sum + charger.health)
        });

    commands.entity(content_entity).with_children(|parent| {
        if garage {
            spawn_technician_section(parent, &tech_state, &multi_site, &image_assets);
            let mut bays = chargers
                .iter()
                .filter(|(_, _, owner)| Some(owner.site_id) == multi_site.viewed_site_id)
                .collect::<Vec<_>>();
            bays.sort_by_key(|(e, c, _)| {
                (
                    !tech_state.is_charger_queued(*e),
                    c.current_fault.is_none() && !c.rack_degraded(),
                    std::cmp::Reverse(
                        Condition::worst(c, cut.contains(*e))
                            .map_or(Severity::Normal, |(_, state)| state.severity),
                    ),
                    c.id.as_str(),
                )
            });
            spawn_service_list(parent, &bays, &tech_state, &image_assets, &cut);
            return;
        }
        spawn_faults_section(parent, &faulted, &tech_state, &image_assets, &cut);
        spawn_technician_section(parent, &tech_state, &multi_site, &image_assets);
        if let Some(site) = multi_site.active_site() {
            spawn_equipment_section(parent, site, units, health, &image_assets);
            let rf = &site.rf_environment;
            let coverage = rf.coverage();
            let title = coverage
                .pad
                .and_then(|position| {
                    chargers.iter().find(|(_, charger, owner)| {
                        owner.site_id == site.id && charger.grid_position == Some(position)
                    })
                })
                .map_or_else(
                    || "Radio · lot centre".to_owned(),
                    |(_, charger, _)| format!("Weakest link · {}", charger.id),
                );
            spawn_rf_stats_section(parent, &title, coverage, site);
        }
    });
}

// ============ Section Builders ============

fn spawn_technician_section(
    parent: &mut ChildSpawnerCommands,
    tech_state: &TechnicianState,
    multi_site: &MultiSiteManager,
    image_assets: &ImageAssets,
) {
    let location_text = tech_state.current_location_name(multi_site);
    let status_text = tech_state.eta_string();
    let queue_count = tech_state.queue_len();

    // Status color based on technician state
    let status_color = match tech_state.status() {
        TechStatus::Idle => Color::srgb(0.3, 0.8, 0.3), // Green - available
        TechStatus::EnRoute => Color::srgb(0.5, 0.8, 1.0), // Blue - traveling
        TechStatus::WaitingAtSite => Color::srgb(0.8, 0.7, 0.3),
        TechStatus::WalkingOnSite => Color::srgb(0.5, 0.8, 1.0),
        TechStatus::Repairing => Color::srgb(1.0, 0.8, 0.2), // Yellow - working
        TechStatus::LeavingSite => Color::srgb(0.7, 0.7, 0.7),
    };

    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(6.0)),
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.1, 0.15, 0.2)),
        ))
        .with_children(|section| {
            section
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        ImageNode::new(image_assets.icon_technician.clone()),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new("Technician"),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            // Status row
            spawn_stat_row(section, "Status", &status_text, status_color);

            if tech_state.status() != TechStatus::Idle || tech_state.current_site_id.is_some() {
                spawn_stat_row(section, "Location", &location_text, colors::TEXT_SECONDARY);
            }

            // Queue row (if any queued)
            if queue_count > 0 {
                spawn_stat_row(
                    section,
                    "Queue",
                    &format!("{queue_count} pending"),
                    Color::srgb(1.0, 0.7, 0.3),
                );
            }

            // Progress bar if en route or repairing
            if tech_state.status() == TechStatus::EnRoute {
                spawn_progress_bar(
                    section,
                    tech_state.travel_progress(),
                    Color::srgb(0.3, 0.8, 1.0),
                );
            } else if tech_state.status() == TechStatus::Repairing
                && tech_state.repair_remaining().unwrap_or(0.0) > 0.0
            {
                // Calculate repair progress (we don't have total, so show time remaining)
                let repair_mins =
                    (tech_state.repair_remaining().unwrap_or(0.0) / 60.0).ceil() as i32;
                spawn_stat_row(
                    section,
                    "Repair ETA",
                    &format!("{repair_mins}m remaining"),
                    Color::srgb(1.0, 0.8, 0.2),
                );
            }
        });
}

fn spawn_equipment_section(
    parent: &mut ChildSpawnerCommands,
    site: &crate::resources::SiteState,
    units: usize,
    total_health: f32,
    image_assets: &ImageAssets,
) {
    let protected = site.grid.protected_charger_count();
    let oem_tier = site.site_upgrades.oem_tier;
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(6.0)),
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.12, 0.15)),
        ))
        .with_children(|section| {
            section
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        ImageNode::new(image_assets.icon_plug.clone()),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new("Station equipment"),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            let demand = &site.demand_state.connectors;
            spawn_stat_row(
                section,
                "Walk-in demand",
                "Visits / no match",
                colors::TEXT_PRIMARY,
            );
            for (i, inlet) in crate::resources::ConnectorDemand::ORDER
                .into_iter()
                .enumerate()
            {
                let misses = demand.missed[i];
                spawn_stat_row(
                    section,
                    inlet.name(),
                    &format!("{} / {misses}", demand.arrivals[i]),
                    if misses > 0 {
                        Color::srgb(1., 0.65, 0.29)
                    } else {
                        colors::TEXT_SECONDARY
                    },
                );
            }
            spawn_stat_row(
                section,
                "Chargers",
                &units.to_string(),
                colors::TEXT_PRIMARY,
            );
            if units > 0 {
                let mean = total_health * 100. / units as f32;
                spawn_stat_row(
                    section,
                    "Average health",
                    &format!("{mean:.0}%"),
                    colors::TEXT_PRIMARY,
                );
                spawn_stat_row(
                    section,
                    "Under PV canopies",
                    &format!("{protected} of {units}"),
                    colors::TEXT_PRIMARY,
                );
                if protected > 0 {
                    let reduction = (1.0 - PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER) * 100.0;
                    spawn_stat_row(
                        section,
                        "Random faults under cover",
                        &format!("−{reduction:.0}%"),
                        colors::TYCOON_GREEN,
                    );
                }
            }
            if oem_tier != crate::resources::OemTier::None {
                spawn_stat_row(
                    section,
                    "Fault automation",
                    oem_tier.display_name(),
                    colors::TYCOON_GREEN,
                );
            }
        });
}

fn spawn_faults_section(
    parent: &mut ChildSpawnerCommands,
    faulted: &[Fault],
    tech_state: &TechnicianState,
    image_assets: &ImageAssets,
    cut: &Query<(), With<SeveredCable>>,
) {
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(6.0)),
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(if faulted.is_empty() {
                Color::srgb(0.07, 0.18, 0.18)
            } else {
                Color::srgb(0.20, 0.12, 0.13)
            }),
        ))
        .with_children(|section| {
            if faulted.is_empty() {
                section.spawn((
                    Text::new("No active faults"),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(colors::TYCOON_GREEN),
                ));
                return;
            }
            section
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        ImageNode::new(image_assets.icon_fault.clone()),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new(format!("Active faults  ·  {}", faulted.len())),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            // Show compact fault list
            for &fault in faulted {
                spawn_cabinet_row(section, fault, false, tech_state, image_assets, cut);
            }
        });
}

// ============ Helper Functions ============

/// A backup can go anywhere on the lot. A weak local signal needs a
/// transmitter near the affected charger, with a clear path to it.
pub fn connection_advice(site: &SiteState, link: LinkState) -> Option<String> {
    let rf = &site.rf_environment;
    let problem = if rf.internet_down {
        if rf.booster_count() > 0 {
            return Some("Main and backup internet are down. Both reconnect automatically.".into());
        }
        "Internet reconnects automatically."
    } else {
        match link {
            LinkState::Online => return None,
            LinkState::Weak => "Weak Wi-Fi.",
            LinkState::Offline => "Wi-Fi lost. The charger retries automatically.",
        }
    };
    let help = if !site.grid.has_booster_space() {
        "Free one tile for an RF booster."
    } else if rf.internet_down {
        "Add an RF booster for backup."
    } else {
        "Place an RF booster near the charger."
    };
    Some(format!(
        "{problem} {help} {}",
        SecondaryNav::BuildSecurity.nav_path()
    ))
}

fn spawn_rf_stats_section(
    parent: &mut ChildSpawnerCommands,
    title: &str,
    coverage: crate::resources::rf::RfCoverage,
    site: &SiteState,
) {
    let rf = &site.rf_environment;
    const BAD: Color = Color::srgb(1.0, 0.4, 0.3);
    const FAIR: Color = Color::srgb(0.8, 0.8, 0.3);
    const GOOD: Color = Color::srgb(0.3, 0.9, 0.3);
    let reading = coverage.weakest;
    let quality_color = match reading.bars() {
        0 | 1 => BAD,
        2 => FAIR,
        _ => GOOD,
    };

    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(6.0)),
                width: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(10.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.12, 0.15)),
        ))
        .with_children(|section| {
            section
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(8.0),
                    align_items: AlignItems::Center,
                    margin: UiRect::bottom(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        Text::new(title),
                        TextFont {
                            font_size: FontSize::Px(14.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            spawn_stat_row(
                section,
                "Received signal",
                &format!("{:.1} dBm", reading.signal_dbm),
                colors::TEXT_PRIMARY,
            );
            spawn_stat_row(
                section,
                "Noise + interference",
                &format!("{:.1} dBm", reading.noise_dbm),
                colors::TEXT_SECONDARY,
            );
            if rf.internet_down {
                spawn_stat_row(section, "Site internet", "Down", BAD);
            }
            let state = rf.link(coverage.pad);
            if let Some(advice) = connection_advice(site, state) {
                section.spawn((
                    Text::new(advice),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(FAIR),
                ));
            }
            spawn_stat_row(
                section,
                "Link quality (SINR)",
                &format!("{:.1} dB", reading.sinr_db()),
                quality_color,
            );
            if reading.blocked_db >= 0.05 {
                spawn_stat_row(
                    section,
                    "Signal blocked",
                    &format!("{:.1} dB loss", reading.blocked_db),
                    Color::srgb(1., 0.78, 0.36),
                );
            }
            if coverage.total > 0 {
                let color = match state {
                    LinkState::Online => GOOD,
                    LinkState::Weak => FAIR,
                    LinkState::Offline => BAD,
                };
                spawn_stat_row(section, "Connection", state.label(), color);
                let online = rf.online();
                spawn_stat_row(
                    section,
                    "Chargers connected",
                    &format!("{online} of {}", coverage.total),
                    if online == coverage.total { GOOD } else { BAD },
                );
                spawn_stat_row(
                    section,
                    "Chargers above 20 dB",
                    &format!("{} of {}", coverage.above_target, coverage.total),
                    quality_color,
                );
            }

            if rf.booster_count() > 0 {
                spawn_stat_row(
                    section,
                    "RF boosters",
                    &format!("{} active", rf.booster_count()),
                    colors::TEXT_SECONDARY,
                );
            } else {
                spawn_stat_row(section, "RF boosters", "None", Color::srgb(0.5, 0.5, 0.5));
            }

            if site.grid.restaurants() > 0 {
                spawn_stat_row(section, "Staff", "On-site", Color::srgb(0.3, 0.8, 0.3));
            }
        });
}

fn spawn_stat_row(parent: &mut ChildSpawnerCommands, label: &str, value: &str, value_color: Color) {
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
                TextColor(Color::srgb(0.6, 0.6, 0.6)),
            ));
            row.spawn((
                Text::new(value),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(value_color),
            ));
        });
}

fn spawn_progress_bar(parent: &mut ChildSpawnerCommands, progress: f32, fill_color: Color) {
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(Val::Px(3.0)),
                width: Val::Percent(100.0),
                height: Val::Px(6.0),
                margin: UiRect::top(Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.2, 0.2, 0.2)),
        ))
        .with_children(|bar_bg| {
            bar_bg.spawn((
                Node {
                    border_radius: BorderRadius::all(Val::Px(3.0)),
                    width: Val::Percent(progress * 100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(fill_color),
            ));
        });
}

fn spawn_service_list(
    parent: &mut ChildSpawnerCommands,
    bays: &[(Entity, &Charger, &BelongsToSite)],
    tech: &TechnicianState,
    assets: &ImageAssets,
    cut: &Query<(), With<SeveredCable>>,
) {
    let prompt = if bays.is_empty() {
        "Install a charger to start service"
    } else {
        "Select a charger to inspect it or arrange service"
    };
    parent.spawn((
        Text::new(prompt),
        TextFont {
            font_size: FontSize::Px(14.),
            ..default()
        },
        TextColor(colors::TEXT_PRIMARY),
    ));
    for &(entity, c, _) in bays {
        spawn_cabinet_row(
            parent,
            (Target::Local(entity), c, None),
            true,
            tech,
            assets,
            cut,
        );
    }
}

fn cabinet_status(charger: &Charger, severed: bool) -> (String, Color) {
    if let Some(alert) = Condition::alert(charger, severed) {
        return alert;
    }
    let reason = match charger.current_fault.filter(|_| charger.fault_discovered) {
        // A restart in progress or a lost link, beside the fault's own name.
        Some(fault) => match crate::ui::fault_text::condition(charger) {
            Some(condition) => format!("{} · {condition}", fault.display_name()),
            None => fault.display_name().to_string(),
        },
        None if charger.rack_degraded() => crate::ui::fault_text::reduced_power(charger),
        None if charger.idle.is_some_and(|i| i.end.is_none()) => "Plugged in after charge".into(),
        None if charger.connectors.engaged.is_some() && !charger.is_charging => "Plugged in".into(),
        None => format!(
            "{} · {:.0}% health",
            charger.state().display_name(),
            charger.health * 100.
        ),
    };
    let color = match charger.state() {
        ChargerState::Offline => Color::srgb(1.0, 0.3, 0.3),
        ChargerState::Warning => Color::srgb(1.0, 0.8, 0.2),
        _ => Color::srgb(0.7, 0.7, 0.7),
    };
    (reason, color)
}

fn spawn_cabinet_row(
    parent: &mut ChildSpawnerCommands,
    (target, charger, other_site): Fault,
    service: bool,
    tech_state: &TechnicianState,
    image_assets: &ImageAssets,
    cut: &Query<(), With<SeveredCable>>,
) {
    let severed = matches!(target, Target::Local(e) if cut.contains(e));
    let (reason, status_color) = cabinet_status(charger, severed);
    let (queued, is_being_serviced) = match target {
        Target::Local(e) => (
            tech_state.is_charger_queued(e),
            tech_state.active_charger() == Some(e),
        ),
        #[cfg(feature = "v2")]
        Target::Other(link) => (link.queued, link.active),
    };
    let reason = if queued {
        format!("{reason} · Service booked")
    } else {
        reason
    };

    let mut button = parent.spawn((
        Node {
            border_radius: BorderRadius::all(Val::Px(6.0)),
            width: Val::Percent(100.0),
            padding: UiRect::new(Val::Px(8.0), Val::Px(8.0), Val::Px(6.0), Val::Px(6.0)),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(if service {
            Color::srgb(0.10, 0.15, 0.2)
        } else {
            Color::srgb(0.18, 0.12, 0.12)
        }),
    ));
    // Multiple subscriptions can share a layout and its default name.
    let station = other_site.map(|name| match target {
        Target::Local(_) => name.to_owned(),
        #[cfg(feature = "v2")]
        Target::Other(link) => format!("{name} #{}", link.id.location.0),
    });
    let can_open = match target {
        Target::Local(e) if other_site.is_none() => {
            button.insert((
                Button,
                FaultRow(e),
                Name::new(format!("Inspect {}", charger.name)),
            ));
            if service {
                button.insert(ServiceUnit);
            }
            true
        }
        // A solo player cannot leave the open shift to inspect another lot.
        Target::Local(_) => false,
        #[cfg(feature = "v2")]
        Target::Other(link) => {
            button.insert((
                Button,
                link,
                Name::new(format!(
                    "Inspect {} at {}",
                    charger.name,
                    station.as_deref().unwrap_or_default()
                )),
            ));
            true
        }
    };
    button.with_children(|row| {
        // Charger ID and fault name
        row.spawn((
            Text::new(match station {
                Some(name) => format!("{name} · {} · {reason}", charger.id),
                None => format!("{} · {reason}", charger.name),
            }),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(status_color),
        ));

        if can_open {
            row.spawn((
                Text::new("Inspect"),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(colors::TEXT_PRIMARY),
            ));
        }
        // Service indicator icon (technician is working on this charger)
        if is_being_serviced {
            row.spawn((
                ImageNode::new(image_assets.icon_technician.clone()),
                Node {
                    width: Val::Px(14.0),
                    height: Val::Px(14.0),
                    ..default()
                },
            ));
        }
    });
}

/// Read before the operations contents are rebuilt for the current frame.
pub fn handle_fault_row_clicks(
    mut selected: ResMut<SelectedChargerEntity>,
    mut inspected: MessageWriter<UnitInspected>,
    rows: Query<(&Interaction, &FaultRow, Has<ServiceUnit>), Changed<Interaction>>,
    chargers: Query<(&Charger, &BelongsToSite)>,
    sites: Res<MultiSiteManager>,
) {
    for (interaction, row, service) in &rows {
        if *interaction == Interaction::Pressed
            && let Ok((charger, owner)) = chargers.get(row.0)
            && Some(owner.site_id) == sites.viewed_site_id
            && (service
                || (charger.fault_discovered && charger.current_fault.is_some())
                || charger.rack_degraded())
        {
            selected.0 = Some(row.0);
            inspected.write(UnitInspected(row.0));
        }
    }
}

#[cfg(test)]
#[test]
fn radio_help_distinguishes_site_internet_from_one_chargers_wifi() {
    use crate::resources::{SiteArchetype, SiteGrid, SiteId, TileContent};
    let mut site = SiteState::new(
        SiteId(1),
        SiteArchetype::GasStation,
        "Test".into(),
        500.,
        1.,
        1,
        (10, 10),
    );
    site.grid = SiteGrid::new(1, 1);
    site.grid.entry_pos = (0, 0);
    assert_eq!(connection_advice(&site, LinkState::Online), None);
    assert!(
        connection_advice(&site, LinkState::Offline)
            .unwrap()
            .contains("Free one tile")
    );
    site.grid = SiteGrid::new(10, 10);
    site.grid.set_tile_content(5, 5, TileContent::Grass);
    for link in [LinkState::Weak, LinkState::Offline] {
        let advice = connection_advice(&site, link).unwrap();
        assert!(advice.contains("Wi-Fi") && advice.contains("near the charger"));
        assert!(advice.contains(&SecondaryNav::BuildSecurity.nav_path()));
    }
    site.rf_environment.internet_down = true;
    let advice = connection_advice(&site, LinkState::Offline).unwrap();
    assert!(advice.contains("automatically") && advice.contains("backup"));
    assert!(!advice.contains("Wi-Fi"));
}

#[cfg(test)]
#[test]
fn service_rows_prioritize_the_fault_then_the_most_worn_installed_lead() {
    use crate::components::{ConnectorStandard::*, FaultType, LeadSet, LeadWear};
    let mut charger = Charger {
        leads: Some(LeadSet::dual(Ccs1, Nacs)),
        ..default()
    };
    assert!(cabinet_status(&charger, false).0.contains("health"));
    charger.connectors.heads[1].latch = LeadWear::URGENT;
    assert_eq!(cabinet_status(&charger, false).0, "Cable B · Replace soon");
    charger.current_fault = Some(FaultType::CableDamage);
    charger.fault_discovered = true;
    charger.connectors.damaged_head = Some(0);
    assert_eq!(cabinet_status(&charger, true).0, "Cable A · Cut");
    assert_eq!(cabinet_status(&charger, false).0, "Cable A · Damaged");
    charger.current_fault = Some(FaultType::GroundFault);
    assert_eq!(
        cabinet_status(&charger, false).0,
        FaultType::GroundFault.display_name()
    );
    charger.current_fault = Some(FaultType::PaymentError);
    charger.link = kwt_engine::rf::LinkState::Offline;
    assert_eq!(
        cabinet_status(&charger, false).0,
        "Payment Error · No connection"
    );
    charger.link = Default::default();
    charger.current_fault = Some(FaultType::GroundFault);
    charger.current_fault = None;
    charger.fit_new_lead(1);
    assert!(cabinet_status(&charger, false).0.contains("health"));
}
