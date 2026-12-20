//! Station purchases. The classic list and the 3D gallery share one purchase
//! check, including the reviewed station, prerequisites and timed promotions.
use super::{SecondaryNav, colors, panel::spawn_panel_container};
use crate::resources::{GameState, ImageAssets, MultiSiteManager, SiteId, SiteUpgrades, UpgradeId};
use crate::ui::input::{Button, Interaction};
use bevy::prelude::*;

#[derive(Component)]
pub struct UpgradesPanel;

#[derive(Component)]
pub struct UpgradeButton {
    pub upgrade_id: UpgradeId,
}

/// A reviewed purchase belongs to the station shown in its preview.
#[derive(Component)]
pub struct UpgradeStation(pub SiteId);

#[derive(Component)]
pub struct UpgradeStatusText(UpgradeId);

#[derive(Component)]
pub struct UpgradeDescText(UpgradeId, &'static str);

pub use crate::resources::UpgradeStatus;

pub(super) fn spawn_upgrades_panel(
    parent: &mut ChildSpawnerCommands,
    art: &ImageAssets,
    connected: bool,
) {
    use UpgradeId::*;
    spawn_panel_container(parent, SecondaryNav::Upgrades, UpgradesPanel, false).with_children(
        |panel| {
            panel.spawn((
                Text::new("Station upgrades"),
                TextFont {
                    font_size: FontSize::Px(17.),
                    ..default()
                },
                TextColor(colors::TEXT_PRIMARY),
            ));
            panel.spawn((
                Text::new("Select an available upgrade to buy it for this station."),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..default()
                },
                TextColor(colors::TEXT_SECONDARY),
            ));
            for offer in SiteUpgrades::upgrade_info() {
                if connected && !offer.id.available_in_connected_play() {
                    continue;
                }
                let icon = match offer.id {
                    DemandBoost | Marketing => &art.icon_marketing,
                    DynamicPricing => &art.icon_cash,
                    AdvancedPowerManagement | SmartLoadShedding => &art.icon_power,
                    OemDetect | OemOptimize => &art.icon_technician,
                    CyberFirewall | AgenticSoc => &art.icon_shield_indicator,
                };
                panel
                    .spawn((
                        Button,
                        UpgradeButton {
                            upgrade_id: offer.id,
                        },
                        Node {
                            border_radius: BorderRadius::all(px(6)),
                            width: percent(100),
                            padding: UiRect::all(px(9)),
                            row_gap: px(5),
                            flex_shrink: 0.,
                            flex_direction: FlexDirection::Column,
                            ..default()
                        },
                        BackgroundColor(colors::BUTTON_NORMAL),
                    ))
                    .with_children(|card| {
                        card.spawn((
                            Node {
                                width: percent(100),
                                column_gap: px(6),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|line| {
                            line.spawn((
                                ImageNode::new(icon.clone()),
                                Node {
                                    width: px(18),
                                    height: px(18),
                                    flex_shrink: 0.,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            line.spawn((
                                Text::new(offer.name),
                                TextFont {
                                    font_size: FontSize::Px(12.),
                                    ..default()
                                },
                                TextColor(colors::TEXT_PRIMARY),
                                Node {
                                    margin: UiRect::right(Val::Auto),
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                            line.spawn((
                                Text::default(),
                                TextFont {
                                    font_size: FontSize::Px(12.),
                                    ..default()
                                },
                                TextColor(colors::TYCOON_GREEN),
                                UpgradeStatusText(offer.id),
                                Node {
                                    flex_shrink: 0.,
                                    ..default()
                                },
                                Pickable::IGNORE,
                            ));
                        });
                        card.spawn((
                            Text::new(offer.description),
                            TextFont {
                                font_size: FontSize::Px(11.),
                                ..default()
                            },
                            TextColor(colors::TEXT_SECONDARY),
                            UpgradeDescText(offer.id, offer.description),
                            Pickable::IGNORE,
                        ));
                    });
            }
        },
    );
}

pub fn handle_upgrade_purchases(
    mut feedback: Option<ResMut<crate::ui::ControlFeedback>>,
    #[cfg(feature = "v2")] mut station_input: crate::ui::StationInput,
    mut game_state: ResMut<GameState>,
    mut multi_site: ResMut<MultiSiteManager>,
    upgrade_buttons: Query<
        (&Interaction, &UpgradeButton, Option<&UpgradeStation>),
        Changed<Interaction>,
    >,
    mut oem_events: MessageWriter<crate::events::OemUpgradeEvent>,
) {
    let Some(site_id) = multi_site.viewed_site_id else {
        return;
    };
    for (interaction, upgrade_btn, station) in &upgrade_buttons {
        if *interaction != Interaction::Pressed || station.is_some_and(|s| s.0 != site_id) {
            continue;
        }
        let Some(site_state) = multi_site.active_site_mut() else {
            return;
        };
        let id = upgrade_btn.upgrade_id;
        #[cfg(feature = "v2")]
        if station_input.shared() {
            let _ = station_input.act(site_id, crate::network::Action::Upgrade { id });
            continue;
        }
        let upgrades = &mut site_state.site_upgrades;
        let previous_tier = upgrades.oem_tier;
        let purchase = upgrades.try_purchase(id, &mut game_state);
        if let Some(feedback) = &mut feedback {
            feedback.report(
                site_id,
                id.display_name(),
                purchase
                    .as_ref()
                    .map(|_| ())
                    .map_err(|_| "Upgrade unavailable"),
            );
        }
        let Ok(cost) = purchase else { continue };

        if previous_tier != upgrades.oem_tier {
            oem_events.write(crate::events::OemUpgradeEvent {
                site_id,
                new_tier: upgrades.oem_tier,
            });
        }

        info!("Purchased upgrade: {:?} for ${:.0}", id, cost);
    }
}

pub fn update_upgrade_button_states(
    nav: Res<super::NavigationState>,
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    mut buttons: Query<(&UpgradeButton, &mut BackgroundColor), Without<UpgradeStation>>,
    mut prices: Query<(&UpgradeStatusText, &mut Text, &mut TextColor)>,
    mut descriptions: Query<(&UpgradeDescText, &mut Text), Without<UpgradeStatusText>>,
) {
    use UpgradeStatus::*;
    if nav.secondary != super::SecondaryNav::Upgrades {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let status = |id| UpgradeStatus::at(&site.site_upgrades, id, game.cash);
    let mint = Color::srgb(0.4, 0.9, 0.75);
    let amber = Color::srgb(1., 0.76, 0.38);
    for (button, mut fill) in &mut buttons {
        fill.set_if_neq(BackgroundColor(match status(button.upgrade_id) {
            Active | Owned => Color::srgb(0.1, 0.3, 0.35),
            Locked(_) | Unaffordable => colors::BUTTON_DISABLED,
            Available => colors::BUTTON_NORMAL,
        }));
    }
    for (label, mut text, mut color) in &mut prices {
        let state = status(label.0);
        let (price, tint) = match state {
            Active => (
                site.site_upgrades.demand_boost_time_remaining_display(),
                mint,
            ),
            Owned => ("Installed".into(), mint),
            _ => {
                let amount = SiteUpgrades::get_cost(label.0);
                let value = if amount >= 1000. {
                    format!("${:.0}k", amount / 1000.)
                } else {
                    format!("${amount:.0}")
                };
                (value, if state == Available { mint } else { amber })
            }
        };
        text.set_if_neq(Text::new(price));
        color.set_if_neq(TextColor(tint));
    }
    for (label, mut text) in &mut descriptions {
        let detail = match status(label.0) {
            Locked(required) => format!("Needs {} first. {}", required.display_name(), label.1),
            Unaffordable => format!(
                "${:.0} short. {}",
                (SiteUpgrades::get_cost(label.0) - game.cash).ceil(),
                label.1
            ),
            _ => label.1.to_owned(),
        };
        text.set_if_neq(Text::new(detail));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{DEMAND_BOOST_DURATION_SECS, SiteArchetype, SiteState};

    fn lot(id: SiteId) -> SiteState {
        SiteState::new(
            id,
            SiteArchetype::ParkingLot,
            "Lot".into(),
            1000.,
            1.,
            1,
            (12, 12),
        )
    }

    #[test]
    fn strategy_links_follow_the_catalog_and_the_viewed_station() {
        use crate::ui::{UpgradeLock, spawn_strategy_panels, update_upgrade_locks, whole_dollars};
        use UpgradeId::*;

        let mut sites = MultiSiteManager::default();
        let pricing = SiteId(1);
        let power = SiteId(2);
        for (site, owned) in [(pricing, DynamicPricing), (power, AdvancedPowerManagement)] {
            let mut station = lot(site);
            station.site_upgrades = station.site_upgrades.preview(owned);
            sites.owned_sites.insert(site, station);
        }
        let mut app = App::new();
        app.insert_resource(sites)
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn_empty().with_children(|parent| {
                    spawn_strategy_panels(parent, &ImageAssets::default());
                });
            })
            .add_systems(Update, update_upgrade_locks);
        for (site, expected) in [
            (pricing, AdvancedPowerManagement),
            (power, DynamicPricing),
            (pricing, AdvancedPowerManagement),
        ] {
            app.world_mut()
                .resource_mut::<MultiSiteManager>()
                .viewed_site_id = Some(site);
            app.update();
            let world = app.world_mut();
            let mut locks = world.query::<(&UpgradeLock, &Node, &Children)>();
            assert_eq!(locks.iter(world).count(), 2);
            let mut visible = locks
                .iter(world)
                .filter(|(_, n, _)| n.display != Display::None);
            let (lock, _, children) = visible.next().unwrap();
            assert!(visible.next().is_none());
            assert_eq!(lock.offer.id, expected);
            let text = world.get::<Text>(children[0]).unwrap();
            assert!(text.contains(expected.display_name()));
            assert!(text.contains(&whole_dollars(SiteUpgrades::get_cost(expected))));
        }
    }

    #[test]
    fn a_purchase_rechecks_the_site_prerequisite_and_promotion_timer() {
        let mut sites = MultiSiteManager::default();
        let id = SiteId(1);
        sites.owned_sites.insert(id, lot(id));
        sites.viewed_site_id = Some(id);
        let mut app = App::new();
        app.insert_resource(sites)
            .init_resource::<GameState>()
            .add_message::<crate::events::OemUpgradeEvent>()
            .add_systems(Update, handle_upgrade_purchases);
        let press = |app: &mut App, upgrade_id, reviewed| {
            let before = app.world().resource::<GameState>().cash;
            let mut b = app
                .world_mut()
                .spawn((Interaction::Pressed, UpgradeButton { upgrade_id }));
            if let Some(site) = reviewed {
                b.insert(UpgradeStation(site));
            }
            let button = b.id();
            app.update();
            app.world_mut().despawn(button);
            before - app.world().resource::<GameState>().cash
        };
        use UpgradeId::*;
        assert_eq!(press(&mut app, AgenticSoc, Some(id)), 0.);
        assert_eq!(press(&mut app, Marketing, Some(SiteId(2))), 0.);
        assert_eq!(
            press(&mut app, DemandBoost, None),
            SiteUpgrades::get_cost(DemandBoost)
        );
        assert_eq!(press(&mut app, DemandBoost, None), 0.);
        assert_eq!(press(&mut app, DemandBoost, Some(id)), 0.);
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .active_site_mut()
            .unwrap()
            .site_upgrades
            .tick_demand_boost(DEMAND_BOOST_DURATION_SECS);
        assert_eq!(
            press(&mut app, DemandBoost, Some(id)),
            SiteUpgrades::get_cost(DemandBoost)
        );
        let game = app.world().resource::<GameState>();
        game.ledger.verify_cash(game.cash).unwrap();
    }
}
