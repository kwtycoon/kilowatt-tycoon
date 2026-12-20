//! Strategy panels: Summary, Pricing, Power, OPEX

use super::{SecondaryNav, colors, panel::*};
use crate::resources::{GameState, ImageAssets, MultiSiteManager, UpgradeId, UpgradeInfo};
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;

// ============ Panel Markers ============

#[derive(Component)]
pub struct PricePanel;

#[derive(Component)]
pub struct PowerStrategyPanel;

#[derive(Component)]
pub struct RecipePanel;

#[derive(Component)]
pub struct SummaryPanel;

// ============ Label Components ============

#[derive(Component)]
pub(crate) enum RunningCost {
    WarrantyPremium,
    WarrantyCoverage,
    Amenities,
    Buildings,
    HourlyTotal,
    CompanyExpenses,
}

#[derive(Component)]
pub struct SummaryCashLabel;

#[derive(Component)]
pub struct SummaryRevenueLabel;

#[derive(Component)]
pub struct SummaryRepLabel;

#[derive(Component)]
pub struct SummarySessionsLabel;

/// Container for session icons and numbers (rebuilt dynamically)
#[derive(Component)]
pub struct SessionsValueContainer;

#[derive(Component)]
pub struct SummaryUptimeLabel;

// ============ Dynamic Pricing Labels ============

#[derive(Component)]
pub(super) struct PriceTab(pub u8);

#[derive(Component)]
pub(super) enum PriceDetail {
    Basis,
    Example,
    Idle,
    Advertisers,
}

#[derive(Component)]
pub struct EffectivePriceLabel;

// ============ Lock Overlay Markers ============

/// The same offer controls visibility, classic text and the 3D preview button.
#[derive(Component)]
pub struct UpgradeLock {
    pub offer: UpgradeInfo,
    pub action: &'static str,
}

/// Marker for the hacked-pricing overlay (shown during active PriceSlash attack)
#[derive(Component)]
pub struct HackedPricingOverlay;

/// Marker for the hacked-power overlay (shown during active TransformerOverload attack)
#[derive(Component)]
pub struct HackedPowerOverlay;

/// Marker for the effective-price indicator row (visible only when upgrade purchased)
#[derive(Component)]
pub struct EffectivePriceRow;

// ============ Spawn Functions ============

/// Spawn all strategy panels
pub fn spawn_strategy_panels(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_summary_panel(parent, image_assets);
    spawn_price_panel(parent, image_assets);
    spawn_power_strategy_panel(parent, image_assets);
    spawn_opex_panel(parent, image_assets);
}

fn spawn_summary_panel(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_panel_container(parent, SecondaryNav::StatsSummary, SummaryPanel, true).with_children(
        |panel| {
            // Header with icon
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(6.0),
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|header| {
                    header.spawn((
                        ImageNode::new(image_assets.icon_dashboard.clone()),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new("OVERVIEW"),
                        TextFont {
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            spawn_labeled_row(panel, "Cash:", "$0.00", SummaryCashLabel);
            spawn_labeled_row(panel, "Net Revenue:", "$0.00", SummaryRevenueLabel);
            spawn_labeled_row(panel, "Reputation:", "50", SummaryRepLabel);

            // Sessions row with icons (custom structure for icon support)
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    width: Val::Percent(100.0),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        Text::new("Sessions:"),
                        TextFont {
                            font_size: FontSize::Px(12.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_SECONDARY),
                    ));
                    // Value container that gets rebuilt with icons
                    row.spawn((
                        Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        SessionsValueContainer,
                    ));
                });

            spawn_separator(panel);

            spawn_labeled_row(panel, "Est. Uptime:", "85%", SummaryUptimeLabel);

            panel.spawn((
                Text::new("Monitor your station's key performance indicators."),
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(colors::TEXT_SECONDARY),
            ));
        },
    );
}

fn spawn_upgrade_lock(panel: &mut ChildSpawnerCommands, id: UpgradeId, action: &'static str) {
    let offer = id.info();
    let label = format!(
        "{} · {} in Upgrades\n{}.",
        offer.name,
        crate::ui::whole_dollars(offer.cost),
        offer.description
    );
    panel
        .spawn((
            Node {
                width: percent(100),
                padding: UiRect::all(px(8)),
                margin: UiRect::bottom(px(8)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.1, 0.1, 0.1, 0.8)),
            UpgradeLock { offer, action },
        ))
        .with_child((
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::srgb(0.9, 0.7, 0.3)),
        ));
}

fn spawn_price_panel(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_panel_container(parent, SecondaryNav::StrategyPricing, PricePanel, false).with_children(
        |panel| {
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
                        ImageNode::new(image_assets.icon_cash.clone()),
                        Node {
                            width: Val::Px(20.0),
                            height: Val::Px(20.0),
                            ..default()
                        },
                    ));
                    header.spawn((
                        Text::new("PRICING"),
                        TextFont {
                            font_size: FontSize::Px(16.0),
                            ..default()
                        },
                        TextColor(colors::TEXT_PRIMARY),
                    ));
                });

            super::sliders::pricing(panel, image_assets);
            spawn_upgrade_lock(panel, UpgradeId::DynamicPricing, "Unlock 3 pricing modes");

            // Hacked overlay - absolute positioned over all controls
            panel
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(0.0),
                        left: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.4, 0.0, 0.75)),
                    FocusPolicy::Block,
                    ZIndex(10),
                    HackedPricingOverlay,
                ))
                .with_children(|overlay| {
                    overlay.spawn((
                        Text::new("HACKED"),
                        TextFont {
                            font_size: FontSize::Px(22.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.1, 1.0, 0.1)),
                    ));
                    overlay.spawn((
                        Text::new("PRICE OVERRIDE ACTIVE"),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::srgb(0.7, 1.0, 0.7)),
                    ));
                });
        },
    );
}

/// Power strategy panel - power density and battery controls
fn spawn_power_strategy_panel(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_panel_container(parent, SecondaryNav::StrategyPower, PowerStrategyPanel, false)
        .with_children(|panel| {
            // Header with icon
            panel.spawn((SidebarHeading, Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            })).with_children(|header| {
                header.spawn((
                    ImageNode::new(image_assets.icon_power.clone()),
                    Node {
                        width: Val::Px(20.0),
                        height: Val::Px(20.0),
                        ..default()
                    },
                ));
                header.spawn((
                    Text::new("POWER CONTROLS"),
                    TextFont { font_size: FontSize::Px(16.0), ..default() },
                    TextColor(colors::TEXT_PRIMARY),
                ));
            });

            #[cfg(feature = "v2")]
            super::grid_import::spawn(panel);

            spawn_upgrade_lock(panel, UpgradeId::AdvancedPowerManagement, "Unlock power and battery controls");

            spawn_slider_control(
                panel, "Charging power", "100%",
                StrategyControl::PowerDensity, image_assets,
                Some("Higher power speeds up charging but increases heat and demand charges."),
            );

            spawn_slider_control(
                panel, "Battery mode", "Peak Shaving",
                StrategyControl::BessMode, image_assets,
                Some("Peak Shaving limits demand spikes. TOU Arbitrage shifts use to cheaper hours. Grid Export sells at high rates. Backup saves energy for outages. Manual leaves the battery idle."),
            );

            spawn_slider_control(
                panel, "Peak shaving threshold", "65%",
                StrategyControl::PeakShaveThreshold, image_assets,
                Some("In Peak Shaving mode, the battery discharges when demand rises above this share of station capacity."),
            );

            spawn_slider_control(
                panel, "Solar exports", "Never",
                StrategyControl::SolarExportPolicy, image_assets,
                Some("Excess Only sells surplus solar after charging the battery. Max Export sells it first. In Never mode, extra solar goes unused."),
            );

            // Hacked overlay - absolute positioned over all controls
            panel.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: Val::Px(0.0),
                    left: Val::Px(0.0),
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    display: Display::None,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.5, 0.2, 0.0, 0.75)),
                FocusPolicy::Block,
                ZIndex(10),
                HackedPowerOverlay,
            )).with_children(|overlay| {
                overlay.spawn((
                    Text::new("HACKED"),
                    TextFont { font_size: FontSize::Px(22.0), ..default() },
                    TextColor(Color::srgb(1.0, 0.6, 0.1)),
                ));
                overlay.spawn((
                    Text::new("OVERLOAD IN PROGRESS"),
                    TextFont { font_size: FontSize::Px(13.0), ..default() },
                    TextColor(Color::srgb(1.0, 0.85, 0.6)),
                ));
            });
        });
}

/// OPEX panel - operations and maintenance controls
fn spawn_opex_panel(parent: &mut ChildSpawnerCommands, image_assets: &ImageAssets) {
    spawn_panel_container(parent, SecondaryNav::StrategyOpex, RecipePanel, false)
        .with_children(|panel| {
            // Header with icon
            panel.spawn((SidebarHeading, Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                ..default()
            })).with_children(|header| {
                header.spawn((
                    ImageNode::new(image_assets.icon_briefcase.clone()),
                    Node {
                        width: Val::Px(20.0),
                        height: Val::Px(20.0),
                        ..default()
                    },
                ));
                header.spawn((
                    Text::new("RUNNING COSTS"),
                    TextFont { font_size: FontSize::Px(16.0), ..default() },
                    TextColor(colors::TEXT_PRIMARY),
                ));
            });

            // Maintenance
            spawn_slider_control(panel, "Maintenance per hour", "$10", StrategyControl::Maintenance, image_assets, None);

            // Warranty tier selector
            spawn_slider_control(panel, "Warranty", "None", StrategyControl::WarrantyTier, image_assets, None);

            spawn_labeled_row(panel, "Warranty premium", "$0/mo", RunningCost::WarrantyPremium);
            panel.spawn((
                Text::default(),
                TextFont { font_size: FontSize::Px(12.0), ..default() },
                TextColor(colors::TEXT_SECONDARY),
                Name::new("Reading/Warranty coverage"),
                RunningCost::WarrantyCoverage,
            ));
            spawn_separator(panel);
            spawn_labeled_row(panel, "Amenities", "$0/hr", RunningCost::Amenities);
            panel.spawn((
                Text::default(),
                TextFont { font_size: FontSize::Px(12.0), ..default() },
                TextColor(colors::TEXT_SECONDARY),
                Name::new("Reading/Services"),
                RunningCost::Buildings,
            ));
            spawn_labeled_row(panel, "Station service costs", "$10/hr", RunningCost::HourlyTotal);
            panel.spawn((
                Text::new("Includes maintenance, amenities and the hourly share of warranty premiums. See the ledger for energy, rent and other expenses."),
                TextFont { font_size: FontSize::Px(11.0), ..default() },
                TextColor(colors::TEXT_SECONDARY),
            ));
            spawn_separator(panel);
            spawn_labeled_row(panel, "Company operating expenses to date", "$0", RunningCost::CompanyExpenses);
        });
}

// ============ Update Systems ============

/// Keep cost previews on the same basis as utility billing, including
/// warranty premiums for just the chargers that belong to this station.
pub(crate) fn update_running_costs(
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    chargers: Query<(
        &crate::components::Charger,
        &crate::components::BelongsToSite,
    )>,
    mut readings: Query<(&RunningCost, &mut Text)>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    let strategy = &site.service_strategy;
    let warranty = strategy.hourly_warranty_cost_for_chargers(
        chargers
            .iter()
            .filter(|(_, owner)| owner.site_id == site.id)
            .map(|(charger, _)| (charger.charger_type, charger.rated_power_kw)),
    );
    let amenities = strategy.amenity_cost_per_hour();
    let total = strategy.hourly_maintenance_cost() + amenities + warranty;
    for (label, mut text) in &mut readings {
        let value = match label {
            RunningCost::WarrantyPremium => format!("${:.0}/mo", warranty * 720.),
            RunningCost::WarrantyCoverage => strategy.warranty_tier.description().into(),
            RunningCost::Amenities => format!("${amenities:.0}/hr"),
            RunningCost::Buildings if amenities == 0. => {
                "Add driver services in Build → Amenities.".into()
            }
            RunningCost::Buildings => strategy.amenity_name(),
            RunningCost::HourlyTotal => format!("${total:.2}/hr"),
            RunningCost::CompanyExpenses => crate::ui::statement_dollars(game.ledger.total_opex()),
        };
        text.set_if_neq(Text::new(value));
    }
}

pub fn update_summary_panel_values(
    mut commands: Commands,
    game_state: Res<GameState>,
    multi_site: Res<MultiSiteManager>,
    image_assets: Res<ImageAssets>,
    mut cash: Query<&mut Text, With<SummaryCashLabel>>,
    mut revenue: Query<&mut Text, (With<SummaryRevenueLabel>, Without<SummaryCashLabel>)>,
    mut rep: Query<
        &mut Text,
        (
            With<SummaryRepLabel>,
            Without<SummaryCashLabel>,
            Without<SummaryRevenueLabel>,
        ),
    >,
    sessions_container: Query<Entity, With<SessionsValueContainer>>,
    children_query: Query<&Children>,
    mut uptime: Query<
        &mut Text,
        (
            With<SummaryUptimeLabel>,
            Without<SummaryCashLabel>,
            Without<SummaryRevenueLabel>,
            Without<SummaryRepLabel>,
        ),
    >,
) {
    for mut text in &mut cash {
        **text = format!("${:.0}", game_state.cash);
    }
    for mut text in &mut revenue {
        let display_revenue = {
            let rounded = game_state.ledger.net_revenue_f32().round();
            if rounded == 0.0 { 0.0 } else { rounded }
        };
        **text = format!("${display_revenue:.0}");
    }
    for mut text in &mut rep {
        **text = format!("{}", game_state.reputation);
    }

    // Rebuild sessions display with icons
    for container_entity in &sessions_container {
        // Clear existing children
        if let Ok(children) = children_query.get(container_entity) {
            for &child in children {
                commands.entity(child).try_despawn();
            }
        }

        // Rebuild with icons: [success_icon] completed / [fault_icon] failed
        let completed = game_state.sessions_completed;
        let failed = game_state.sessions_failed;

        commands.entity(container_entity).with_children(|parent| {
            // Completed count with success icon
            parent.spawn((
                ImageNode::new(image_assets.icon_success.clone()),
                Node {
                    width: Val::Px(12.0),
                    height: Val::Px(12.0),
                    ..default()
                },
            ));
            parent.spawn((
                Text::new(format!("{completed}")),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(0.3, 0.8, 0.3)),
            ));

            // Separator
            parent.spawn((
                Text::new(" / "),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(colors::TEXT_SECONDARY),
            ));

            // Failed count with fault icon
            parent.spawn((
                ImageNode::new(image_assets.icon_fault.clone()),
                Node {
                    width: Val::Px(12.0),
                    height: Val::Px(12.0),
                    ..default()
                },
            ));
            parent.spawn((
                Text::new(format!("{failed}")),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.4, 0.4)),
            ));
        });
    }

    for mut text in &mut uptime {
        // Get active site data
        let uptime_pct = if let Some(site_state) = multi_site.active_site() {
            site_state.site_upgrades.estimated_uptime_percent()
        } else {
            85.0 // Default base uptime
        };
        **text = format!("{uptime_pct:.0}%");
    }
}

// ============ Lock Overlay Systems ============

pub fn update_upgrade_locks(
    sites: Res<MultiSiteManager>,
    mut locks: Query<(&UpgradeLock, &mut Node)>,
) {
    let active = sites.active_site();
    for (lock, mut node) in &mut locks {
        let unlocked = active.is_some_and(|site| site.site_upgrades.is_purchased(lock.offer.id));
        let display = if unlocked {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
    }
}

// ============ Hack Overlay Systems ============

/// Toggle hack overlay visibility based on active hacker effects.
pub fn update_hack_overlay_visibility(
    multi_site: Res<MultiSiteManager>,
    mut pricing_overlay: Query<
        &mut Node,
        (With<HackedPricingOverlay>, Without<HackedPowerOverlay>),
    >,
    mut power_overlay: Query<&mut Node, (With<HackedPowerOverlay>, Without<HackedPricingOverlay>)>,
) {
    let Some(site) = multi_site.active_site() else {
        return;
    };

    let price_hacked = site
        .service_strategy
        .pricing
        .hacker_price_override
        .is_some();
    let power_hacked = site.hacker_overload_remaining_secs > 0.0;

    for mut node in &mut pricing_overlay {
        node.display = if price_hacked {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut node in &mut power_overlay {
        node.display = if power_hacked {
            Display::Flex
        } else {
            Display::None
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{BelongsToSite, Charger};
    use crate::resources::{
        AmenityType, MultiSiteManager, SiteArchetype, SiteId, SiteState, WarrantyTier,
    };

    #[test]
    fn running_costs_cover_the_viewed_stations_amenities_and_warranty_only() {
        let mut sites = MultiSiteManager::default();
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            50.,
            1,
            (12, 12),
        );
        let strategy = &mut site.service_strategy;
        strategy.maintenance_investment = 10.;
        strategy.amenity_counts[AmenityType::WifiRestrooms.index()] = 1;
        strategy.warranty_tier = WarrantyTier::Standard;
        sites.viewed_site_id = Some(id);
        sites.owned_sites.insert(id, site);

        let mut app = App::new();
        app.init_resource::<GameState>()
            .insert_resource(sites)
            .add_systems(Update, update_running_costs);
        for station in [id, SiteId(2)] {
            app.world_mut()
                .spawn((Charger::default(), BelongsToSite::new(station)));
        }
        app.world_mut()
            .resource_mut::<GameState>()
            .ledger
            .record_expense(
                1.29,
                crate::resources::Account::Maintenance,
                "Site maintenance",
            );
        let readings = [
            (RunningCost::CompanyExpenses, "$1.29"),
            (RunningCost::Amenities, "$5/hr"),
            (RunningCost::WarrantyPremium, "$60/mo"),
            (RunningCost::HourlyTotal, "$15.08/hr"),
        ]
        .map(|(kind, expected)| {
            (
                app.world_mut().spawn((kind, Text::default())).id(),
                expected,
            )
        });
        app.update();
        for (entity, expected) in readings {
            assert_eq!(app.world().get::<Text>(entity).unwrap().0, expected);
        }
    }
}
