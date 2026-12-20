//! Grid usage, site capacity and tariffs in the station report.

use super::{SecondaryNav as Tab, colors, panel::*};
use crate::components::charger::Charger;
use crate::resources::ImageAssets;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;

// ============ Panel Marker ============

#[derive(Component)]
pub struct PowerPanel;

// ============ Label Components ============

#[derive(Component)]
pub enum PowerReading {
    GridDraw,
    PeakDemand,
    NetBill,
}

#[derive(Component)]
pub struct PowerTransformerLabel;

#[derive(Component)]
pub struct PowerSiteCapacityLabel;

#[derive(Component)]
pub struct PowerChargerCapacityLabel;

#[derive(Component)]
pub struct PowerThresholdBar;

#[derive(Component)]
pub struct PowerThresholdBarFill;

#[derive(Component)]
pub struct PowerThresholdReading;

#[derive(Component)]
pub struct PowerSolarLabel;

#[derive(Component)]
pub struct PowerBatteryLabel;

#[derive(Component)]
pub struct SolarBar;

#[derive(Component)]
pub struct SolarBarFill;

#[derive(Component)]
pub struct BatteryBar;

#[derive(Component)]
pub struct BatteryBarFill;

#[derive(Component)]
pub struct PowerSolarExportLabel;

#[derive(Component)]
pub struct PowerOffPeakRateLabel;

#[derive(Component)]
pub struct PowerOnPeakRateLabel;

#[derive(Component)]
pub struct PowerDemandChargeLabel;

// ============ Spawn Functions ============

/// Spawn the power stats panel
pub fn spawn_power_panel(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_panel_container(parent, Tab::StatsPower, PowerPanel, false).with_children(|panel| {
        // Header with icon
        panel
            .spawn((
                SidebarHeading,
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|header| {
                header.spawn((
                    ImageNode::new(image_assets.icon_power.clone()),
                    Node {
                        width: Val::Px(20.0),
                        height: Val::Px(20.0),
                        ..default()
                    },
                ));
                header.spawn((
                    Text::new("GRID & TARIFFS"),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_PRIMARY),
                ));
            });

        spawn_labeled_row(panel, "Grid draw", "0 kVA", PowerReading::GridDraw);
        spawn_labeled_row(panel, "Peak demand", "0 kW | $0", PowerReading::PeakDemand);

        // Progress bar for current load vs peak threshold
        panel
            .spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Px(20.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|bar_container| {
                // Bar background
                bar_container
                    .spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(100.0),
                            height: Val::Px(8.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.1)),
                        PowerThresholdBar,
                    ))
                    .with_child((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(0.0), // Will be updated dynamically
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.3, 0.9, 0.3)), // Green by default
                        PowerThresholdBarFill,
                    ));

                // Label below bar
                bar_container.spawn((
                    Text::default(),
                    Name::new("Reading/Demand average"),
                    PowerThresholdReading,
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_SECONDARY),
                ));
            });

        spawn_labeled_row(panel, "Transformer", "Not installed", PowerTransformerLabel);

        spawn_separator(panel);

        // Capacity section
        panel.spawn((
            Text::new("Capacity"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(colors::TEXT_PRIMARY),
        ));

        spawn_labeled_row(panel, "Station limit", "0 kVA", PowerSiteCapacityLabel);
        spawn_labeled_row(panel, "Charger capacity", "0 kW", PowerChargerCapacityLabel);

        spawn_separator(panel);

        // Resources section
        panel.spawn((
            Text::new("Generation and storage"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(colors::TEXT_PRIMARY),
        ));

        // Solar bar with generation indicator
        panel.spawn((
            Text::new("Solar output"),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(colors::TEXT_SECONDARY),
        ));
        panel
            .spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Px(20.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|bar_container| {
                // Bar background
                bar_container
                    .spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(100.0),
                            height: Val::Px(8.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.1)),
                        SolarBar,
                    ))
                    .with_child((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(0.0), // Will be updated dynamically
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(1.0, 0.8, 0.2)), // Yellow/orange for solar
                        SolarBarFill,
                    ));

                // Label below bar
                bar_container.spawn((
                    Text::new("0/0 kW"),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_SECONDARY),
                    Name::new("Reading/Solar output"),
                    PowerSolarLabel,
                ));
            });

        spawn_labeled_row(panel, "Grid exports", "--", PowerSolarExportLabel);

        // Battery bar with SOC and rate indicator
        panel.spawn((
            Text::new("Battery"),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(colors::TEXT_SECONDARY),
        ));
        panel
            .spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Px(20.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|bar_container| {
                // Bar background
                bar_container
                    .spawn((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(100.0),
                            height: Val::Px(8.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.1)),
                        BatteryBar,
                    ))
                    .with_child((
                        Node {
                            border_radius: BorderRadius::all(Val::Px(4.0)),
                            width: Val::Percent(50.0), // Start at 50% SOC
                            height: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.3, 0.7, 0.9)), // Blue for battery
                        BatteryBarFill,
                    ));

                // Label below bar
                bar_container.spawn((
                    Text::new("0/0 kWh (0%) | idle"),
                    TextFont {
                        font_size: FontSize::Px(10.0),
                        ..default()
                    },
                    TextColor(colors::TEXT_SECONDARY),
                    Name::new("Reading/Battery charge"),
                    PowerBatteryLabel,
                ));
            });

        spawn_separator(panel);

        // Utility rates section
        panel.spawn((
            Text::new("Utility rates"),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(colors::TEXT_PRIMARY),
        ));

        spawn_labeled_row(panel, "Off-peak", "$0.12/kWh", PowerOffPeakRateLabel);
        spawn_labeled_row(panel, "On-peak", "$0.28/kWh", PowerOnPeakRateLabel);
        spawn_labeled_row(panel, "Monthly demand", "$15/kW", PowerDemandChargeLabel);
        spawn_labeled_row(panel, "Net utility today", "$0.00", PowerReading::NetBill);
    });
}

// ============ Update Systems ============

/// Compare like-for-like meter readings. A momentary spike is not a new
/// billed peak until the rolling demand average reaches it.
pub fn update_power_threshold_bar(
    multi_site: Res<crate::resources::MultiSiteManager>,
    mut bars: Query<(&mut Node, &mut BackgroundColor), With<PowerThresholdBarFill>>,
    mut labels: Query<&mut Text, With<PowerThresholdReading>>,
) {
    let Some(site) = multi_site.active_site() else {
        return;
    };
    let meter = &site.utility_meter;
    let current = meter.current_avg_kw;
    let peak = meter.peak_demand_kw;
    let fraction = if peak > 0. {
        (current / peak).clamp(0., 1.)
    } else {
        0.
    };
    for (mut bar, mut color) in &mut bars {
        let width = percent(fraction * 100.);
        if bar.width != width {
            bar.width = width;
        }
        color.set_if_neq(BackgroundColor(if fraction >= 0.85 {
            Color::srgb(1., 0.78, 0.28)
        } else {
            colors::TYCOON_GREEN
        }));
    }
    for mut label in &mut labels {
        let minutes = site.site_energy_config.demand_window_seconds / 60.;
        let caption = if peak > 0. {
            format!(
                "{minutes:.0}-minute average  {current:.1} kW  ·  {:.0}% of peak",
                fraction * 100.
            )
        } else if current > 0. {
            format!("{minutes:.0}-minute average  {current:.1} kW  ·  First interval")
        } else {
            "No demand recorded yet".to_owned()
        };
        label.set_if_neq(Text::new(caption));
    }
}

/// Utility credits appear with the same sign and precision on both panels.
pub fn meter_amount(value: f32) -> String {
    let sign = if value <= -0.005 { "−" } else { "" };
    format!("{sign}${:.2}", value.abs())
}

/// Update basic power stats (grid draw, peak, bill and transformer)
#[allow(clippy::type_complexity)]
pub fn update_power_panel_basic(
    multi_site: Res<crate::resources::MultiSiteManager>,
    transformers: Query<&crate::components::power::Transformer>,
    mut readings: Query<(&PowerReading, &mut Text)>,
    mut transformer_label: Query<
        (&mut Text, &mut TextColor),
        (With<PowerTransformerLabel>, Without<PowerReading>),
    >,
) {
    let Some(site_state) = multi_site.active_site() else {
        return;
    };
    let meter = &site_state.utility_meter;
    for (key, mut text) in &mut readings {
        let value = match key {
            PowerReading::GridDraw => format!("{:.0} kVA", site_state.grid_import.current_kva),
            PowerReading::PeakDemand => {
                let peak = meter.closing_demand_kw();
                let estimate = if peak > meter.peak_demand_kw {
                    " est."
                } else {
                    ""
                };
                format!(
                    "{peak:.1} kW{estimate}  ·  {}/day",
                    meter_amount(meter.closing_demand_charge())
                )
            }
            PowerReading::NetBill => meter_amount(meter.net_bill()),
        };
        text.set_if_neq(Text::new(value));
    }

    // Transformer temp - find hottest transformer at this site
    let transformer_count = site_state.grid.transformer_count();
    let hottest_temp = transformers
        .iter()
        .filter(|t| t.site_id == site_state.id)
        .map(|t| t.current_temp_c)
        .fold(25.0_f32, |max, temp| max.max(temp));

    // Fallback: if no transformer entities exist yet, estimate temperature
    let temp = if transformers.iter().any(|t| t.site_id == site_state.id) {
        hottest_temp
    } else {
        // Estimate based on load (fallback for when station not yet open)
        let total_load = site_state.phase_loads.total_load();
        let capacity = site_state.effective_capacity_kva();
        let load_pct = if capacity > 0.0 {
            total_load / capacity
        } else {
            0.0
        };
        let heat_multiplier = site_state.service_strategy.target_power_density.powf(1.3);
        25.0 + (85.0 * load_pct * load_pct * heat_multiplier)
    };

    for (mut text, mut color) in &mut transformer_label {
        if transformer_count == 0 {
            **text = "Not installed".into();
            *color = TextColor(colors::TEXT_SECONDARY);
            continue;
        }
        // Show count if multiple transformers
        if transformer_count > 1 {
            **text = format!("{transformer_count} installed  ·  {temp:.0} °C max");
        } else {
            **text = format!("{temp:.0} °C");
        }

        if temp >= 90.0 {
            *color = TextColor(Color::srgb(1.0, 0.2, 0.2));
        } else if temp >= 75.0 {
            *color = TextColor(Color::srgb(1.0, 0.6, 0.2));
        } else {
            *color = TextColor(colors::TEXT_PRIMARY);
        }
    }
}

/// Update capacity information (site limit, charger capacity)
pub fn update_power_panel_capacity(
    multi_site: Res<crate::resources::MultiSiteManager>,
    chargers: Query<(&Charger, &crate::components::BelongsToSite)>,
    mut site_capacity: Query<&mut Text, With<PowerSiteCapacityLabel>>,
    mut charger_capacity: Query<
        &mut Text,
        (
            With<PowerChargerCapacityLabel>,
            Without<PowerSiteCapacityLabel>,
        ),
    >,
) {
    // Use the same temporary grid reductions as the Energy panel.
    let Some(site) = multi_site.active_site() else {
        return;
    };
    let site_limit_kva = site.dispatch_limit_kva();
    for mut text in &mut site_capacity {
        if site.grid.transformer_count() == 0 {
            **text = "No Transformer".to_string();
        } else {
            **text = format!("{site_limit_kva:.0} kVA");
        }
    }

    // Charger capacity (sum of all charger max output power - stays in kW)
    let total_charger_capacity: f32 = chargers
        .iter()
        .filter(|(_, owner)| Some(owner.site_id) == multi_site.viewed_site_id)
        .fold(0., |sum, (c, _)| sum + c.max_power_kw);
    for mut text in &mut charger_capacity {
        let constraint = multi_site
            .active_site()
            .map_or("", |s| s.supply_limit.label());
        if !constraint.is_empty() {
            **text = format!("{total_charger_capacity:.0} kW · {constraint}");
        } else {
            **text = format!("{total_charger_capacity:.0} kW");
        }
    }
}

/// Update resources information (solar, battery, utility rates)
#[allow(clippy::type_complexity)]
pub fn update_power_panel_resources(
    multi_site: Res<crate::resources::MultiSiteManager>,
    game_clock: Res<crate::resources::GameClock>,
    mut solar: Query<&mut Text, With<PowerSolarLabel>>,
    mut battery: Query<&mut Text, (With<PowerBatteryLabel>, Without<PowerSolarLabel>)>,
    mut off_peak_rate: Query<
        &mut Text,
        (
            With<PowerOffPeakRateLabel>,
            Without<PowerSolarLabel>,
            Without<PowerBatteryLabel>,
        ),
    >,
    mut on_peak_rate: Query<
        &mut Text,
        (
            With<PowerOnPeakRateLabel>,
            Without<PowerSolarLabel>,
            Without<PowerBatteryLabel>,
            Without<PowerOffPeakRateLabel>,
        ),
    >,
    mut demand_charge: Query<
        &mut Text,
        (
            With<PowerDemandChargeLabel>,
            Without<PowerSolarLabel>,
            Without<PowerBatteryLabel>,
            Without<PowerOffPeakRateLabel>,
            Without<PowerOnPeakRateLabel>,
            Without<PowerSolarExportLabel>,
        ),
    >,
    mut solar_export: Query<
        (&mut Text, &mut TextColor),
        (
            With<PowerSolarExportLabel>,
            Without<PowerSolarLabel>,
            Without<PowerBatteryLabel>,
            Without<PowerOffPeakRateLabel>,
            Without<PowerOnPeakRateLabel>,
            Without<PowerDemandChargeLabel>,
        ),
    >,
) {
    // Get active site data
    let Some(site_state) = multi_site.active_site() else {
        return;
    };

    // Solar label - use grid totals for installed check (available during build phase)
    for mut text in &mut solar {
        if site_state.grid.total_solar_kw > 0.0 {
            let current = site_state.solar_state.current_generation_kw;
            let peak = site_state.grid.total_solar_kw;
            **text = format!("{current:.0}/{peak:.0} kW");
        } else {
            **text = "Not installed".to_string();
        }
    }

    // Battery label with SOC and rate - use grid totals for installed check (available during build phase)
    for mut text in &mut battery {
        if site_state.grid.total_battery_kwh > 0.0 {
            let soc_kwh = site_state.bess_state.soc_kwh;
            let capacity = site_state.bess_state.capacity_kwh;
            let soc_pct = site_state.bess_state.soc_percent();
            let power = site_state.bess_state.current_power_kw;

            // Determine rate indicator
            let rate_str = if power > 0.1 {
                format!("-{power:.0} kW") // Discharging
            } else if power < -0.1 {
                let abs_power = power.abs();
                format!("+{abs_power:.0} kW") // Charging
            } else {
                "idle".to_string()
            };

            **text = format!("{soc_kwh:.0}/{capacity:.0} kWh ({soc_pct:.0}%) | {rate_str}");
        } else {
            **text = "Not installed".to_string();
        }
    }

    // Utility rates
    for mut text in &mut off_peak_rate {
        **text = format!("${:.2}/kWh", site_state.site_energy_config.off_peak_rate);
    }

    for mut text in &mut on_peak_rate {
        **text = format!("${:.2}/kWh", site_state.site_energy_config.on_peak_rate);
    }

    for mut text in &mut demand_charge {
        **text = format!(
            "${:.2}/kW",
            site_state.site_energy_config.demand_rate_per_kw
        );
    }

    // Solar export display with grid event feedback
    let export_mult = site_state.grid_events.current_export_multiplier();
    let has_events = site_state.challenge_level >= 2;
    let grid_event_active = site_state.grid_events.active_event.is_some();

    for (mut text, mut color) in &mut solar_export {
        use crate::resources::SolarExportPolicy;
        let export_kw = site_state.grid_import.export_kw;
        let policy = site_state.service_strategy.solar_export_policy;
        let base_export_rate = site_state
            .site_energy_config
            .current_export_rate(game_clock.game_time);
        let effective_export_rate = base_export_rate * export_mult;

        if (policy == SolarExportPolicy::Never || site_state.grid.total_solar_kw <= 0.0)
            && export_kw <= 0.
            && site_state.utility_meter.total_export_revenue <= 0.
        {
            **text = "--".to_string();
            *color = TextColor(Color::srgb(0.7, 0.7, 0.7));
        } else if export_kw > 0.1 && has_events {
            let revenue_per_hr = export_kw * effective_export_rate;
            if grid_event_active {
                **text = format!(
                    "{export_kw:.0} kW @ ${effective_export_rate:.2} ({export_mult:.1}x) - ${revenue_per_hr:.0}/hr"
                );
                *color = TextColor(Color::srgb(1.0, 0.78, 0.1));
            } else {
                **text = format!(
                    "{export_kw:.0} kW @ ${effective_export_rate:.2} - ${revenue_per_hr:.0}/hr"
                );
                *color = TextColor(Color::srgb(0.8, 0.8, 0.8));
            }
        } else if export_kw > 0.1 {
            let revenue = site_state.utility_meter.total_export_revenue;
            **text = format!("{export_kw:.0} kW (${revenue:.2})");
            *color = TextColor(Color::srgb(0.8, 0.8, 0.8));
        } else {
            let revenue = site_state.utility_meter.total_export_revenue;
            if revenue > 0.0 {
                **text = format!("0 kW (${revenue:.2})");
            } else {
                **text = "0 kW".to_string();
            }
            *color = TextColor(Color::srgb(0.7, 0.7, 0.7));
        }
    }
}

/// Update the solar bar fill width and color
pub fn update_solar_bar(
    multi_site: Res<crate::resources::MultiSiteManager>,
    mut fill_query: Query<(&mut Node, &mut BackgroundColor), With<SolarBarFill>>,
) {
    let Some(site_state) = multi_site.active_site() else {
        return;
    };

    // Check if solar is installed
    let peak_kw = site_state.grid.total_solar_kw;
    if peak_kw <= 0.0 {
        // No solar - hide bar
        for (mut node, _) in &mut fill_query {
            node.width = Val::Percent(0.0);
        }
        return;
    }

    let current_kw = site_state.solar_state.current_generation_kw;
    let percentage = (current_kw / peak_kw * 100.0).clamp(0.0, 100.0);

    // Color based on generation level - brighter yellow when generating more
    let color = if percentage > 50.0 {
        Color::srgb(1.0, 0.85, 0.1) // Bright yellow
    } else if percentage > 10.0 {
        Color::srgb(1.0, 0.7, 0.2) // Orange-yellow
    } else {
        Color::srgb(0.6, 0.5, 0.3) // Dim (night/low light)
    };

    for (mut node, mut bg_color) in &mut fill_query {
        node.width = Val::Percent(percentage);
        *bg_color = BackgroundColor(color);
    }
}

/// Update the battery bar fill width and color
pub fn update_battery_bar(
    multi_site: Res<crate::resources::MultiSiteManager>,
    mut fill_query: Query<(&mut Node, &mut BackgroundColor), With<BatteryBarFill>>,
) {
    let Some(site_state) = multi_site.active_site() else {
        return;
    };

    // Check if battery is installed
    let capacity_kwh = site_state.bess_state.capacity_kwh;
    if capacity_kwh <= 0.0 {
        // No battery - hide bar
        for (mut node, _) in &mut fill_query {
            node.width = Val::Percent(0.0);
        }
        return;
    }

    let soc_percent = site_state.bess_state.soc_percent();
    let power = site_state.bess_state.current_power_kw;

    // Color based on state:
    // - Blue when charging
    // - Green when discharging/standby
    // - Red when low (< 20%)
    let color = if soc_percent < 20.0 {
        Color::srgb(0.9, 0.3, 0.3) // Red - low battery
    } else if power < -0.1 {
        Color::srgb(0.3, 0.6, 0.9) // Blue - charging
    } else if power > 0.1 {
        Color::srgb(0.3, 0.9, 0.5) // Green - discharging
    } else {
        Color::srgb(0.4, 0.7, 0.8) // Cyan - standby
    };

    for (mut node, mut bg_color) in &mut fill_query {
        node.width = Val::Percent(soc_percent);
        *bg_color = BackgroundColor(color);
    }
}

// ============ Update Systems ============
