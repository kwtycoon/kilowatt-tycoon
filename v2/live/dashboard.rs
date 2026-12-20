//! The live report reflects completed transactions. Settled days reuse the
//! same net-profit calculation as the full closing statement.
use super::{ViewMode, deck, summary::amount};
use bevy::{prelude::*, ui::UiSystems};
use kilowatt_tycoon::ui::input::Button;
use kilowatt_tycoon::{
    resources::*,
    ui::{self, SecondaryNav},
};

const MINT: Color = Color::srgb_u8(116, 233, 176);
const GOLD: Color = Color::srgb_u8(255, 202, 79);
const PAPER: Color = Color::srgb_u8(246, 249, 251);
const DIM: Color = Color::srgb_u8(172, 196, 218);
const COST: Color = Color::srgb_u8(255, 147, 128);
const SLATE: Color = Color::srgb_u8(32, 50, 69);

#[derive(Component, Clone, Copy, Debug)]
enum Field {
    Day,
    Income,
    Visits,
    Missed,
    Energy,
    Uptime,
    Stations,
    Completed,
    Revenue,
    Cash,
    Latest,
    Tick(usize),
}
impl Field {
    fn reading(self) -> impl Bundle {
        (self, Name::new(format!("Reading/Reports/{self:?}")))
    }
}

#[derive(Component)]
struct Bar(usize);

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (mount, refresh)
            .chain()
            .after(super::hud::controls)
            .after(deck::layout)
            .before(UiSystems::Prepare),
    );
}

fn mount(
    mut commands: Commands,
    assets: Res<AssetServer>,
    panels: Query<Entity, Added<ui::SummaryPanel>>,
) {
    let font = assets.load("kw://v2/art/Lato-Bold.ttf");
    let text = |value: &str, size, color| {
        (
            Text::new(value),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    };
    let spread = || Node {
        width: percent(100),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    };
    let col = || Node {
        width: percent(100),
        flex_direction: FlexDirection::Column,
        row_gap: px(9),
        ..default()
    };
    for root in &panels {
        // The parent is the actual Summary panel. Preserve it so the normal
        // navigation state and 2D / 3D transitions share this view.
        commands
            .entity(root)
            .despawn_children()
            .with_children(|panel| {
                panel
                    .spawn((
                        Node {
                            border_radius: BorderRadius::all(px(12)),
                            padding: UiRect::all(px(15)),
                            ..col()
                        },
                        BackgroundColor(SLATE),
                    ))
                    .with_children(|today| {
                        today.spawn(spread()).with_children(|heading| {
                            heading.spawn(text("Income so far", 17., PAPER));
                            heading.spawn((text("", 14., GOLD), Field::Day.reading()));
                        });
                        today.spawn((text("", 28., MINT), Field::Income.reading()));
                        for (caption, field) in [
                            ("Completed visits", Field::Visits),
                            ("Failed visits", Field::Missed),
                            ("Energy delivered", Field::Energy),
                            ("Estimated uptime", Field::Uptime),
                        ] {
                            today.spawn(spread()).with_children(|r| {
                                r.spawn(text(caption, 15., DIM));
                                r.spawn((text("", 15., PAPER), field.reading()));
                            });
                        }
                    });
                panel
                    .spawn(Node {
                        margin: UiRect::vertical(px(6)),
                        ..col()
                    })
                    .with_children(|history| {
                        history.spawn(spread()).with_children(|r| {
                            r.spawn(text("Daily net profit", 17., PAPER));
                            r.spawn((text("", 14., DIM), Field::Latest.reading()));
                        });
                        // A common zero line keeps loss days below gains.
                        history
                            .spawn(Node {
                                width: percent(100),
                                height: px(98),
                                justify_content: JustifyContent::SpaceEvenly,
                                ..default()
                            })
                            .with_children(|chart| {
                                chart.spawn((
                                    Node {
                                        position_type: PositionType::Absolute,
                                        top: px(38),
                                        width: percent(100),
                                        height: px(1),
                                        ..default()
                                    },
                                    BackgroundColor(DIM.with_alpha(0.35)),
                                ));
                                for i in 0..7 {
                                    chart
                                        .spawn(Node {
                                            height: percent(100),
                                            width: percent(14),
                                            justify_content: JustifyContent::Center,
                                            ..default()
                                        })
                                        .with_children(|slot| {
                                            slot.spawn((
                                                Bar(i),
                                                Node {
                                                    border_radius: BorderRadius::all(px(4)),
                                                    position_type: PositionType::Absolute,
                                                    top: px(37),
                                                    width: px(25),
                                                    height: px(2),
                                                    ..default()
                                                },
                                                BackgroundColor(SLATE),
                                            ));
                                            slot.spawn((
                                                text("", 13., DIM),
                                                Field::Tick(i).reading(),
                                                Node {
                                                    position_type: PositionType::Absolute,
                                                    bottom: px(0),
                                                    ..default()
                                                },
                                            ));
                                        });
                                }
                            });
                    });
                panel.spawn(col()).with_children(|all| {
                    all.spawn(text("Company totals", 17., PAPER));
                    for (caption, field) in [
                        ("Stations", Field::Stations),
                        ("Completed visits", Field::Completed),
                        ("Net income", Field::Revenue),
                        ("Available cash", Field::Cash),
                    ] {
                        all.spawn(spread()).with_children(|r| {
                            r.spawn(text(caption, 15., DIM));
                            r.spawn((text("", 15., PAPER), field.reading()));
                        });
                    }
                });
                panel
                    .spawn(Node {
                        margin: UiRect::top(px(8)),
                        ..spread()
                    })
                    .with_children(|buttons| {
                        for (name, glyph, action) in [
                            ("Ledger", "ledger", deck::Action::Cash),
                            ("Achievements", "trophy", deck::Action::Rating),
                        ] {
                            let mut b = buttons.spawn((
                                Button,
                                Name::new(format!("Reports {name}")),
                                action,
                                Node {
                                    border_radius: BorderRadius::all(px(9)),
                                    width: percent(49),
                                    height: px(39),
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    column_gap: px(7),
                                    border: UiRect::all(px(1)),
                                    ..default()
                                },
                                BorderColor::all(DIM.with_alpha(0.35)),
                                BackgroundColor(SLATE),
                            ));
                            if action == deck::Action::Cash {
                                b.insert(ui::LedgerButton);
                            } else {
                                b.insert(ui::AchievementBadgeButton);
                            }
                            b.with_children(|button| {
                                button.spawn((
                                    ImageNode::new(
                                        assets.load(format!("kw://v2/art/icons/{glyph}.png")),
                                    )
                                    .with_color(GOLD),
                                    Node {
                                        width: px(18),
                                        height: px(18),
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                button.spawn(text(name, 15., PAPER));
                            });
                        }
                    });
            });
    }
}

fn chart(values: &[DailyRecord], connected: bool) -> [Option<(u32, f32)>; 7] {
    let start = values.len().saturating_sub(7);
    std::array::from_fn(|i| {
        let index = start + i;
        values.get(index).map(|r| {
            // Each connected record closes one company day. Its calendar
            // date can be any day of the month, including across a restart.
            let day = if connected { index as u32 + 1 } else { r.day };
            (day, r.net_profit())
        })
    })
}

#[allow(clippy::too_many_arguments)]
fn refresh(
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    sites: Res<MultiSiteManager>,
    clock: Res<GameClock>,
    game: Res<GameState>,
    session: Option<Res<kilowatt_tycoon::network::Session>>,
    mut fields: Query<(&Field, &mut Text, &mut TextColor)>,
    mut bars: Query<(&Bar, &mut Node, &mut BackgroundColor)>,
) {
    if nav.secondary != SecondaryNav::StatsSummary || (!mode.flat && !mode.drawer) {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let today = &game.daily_history.current_day;
    let history = chart(&game.daily_history.records, mode.connected);
    let max = history
        .iter()
        .flatten()
        .map(|t| t.1.abs())
        .fold(1., f32::max);
    let sign = |n: f32| if n < 0. { COST } else { MINT };
    for (key, mut text, mut tint) in &mut fields {
        let value = match key {
            Field::Day => format!("DAY {}", clock.day),
            Field::Income => amount(today.total_revenue()),
            Field::Visits => today.sessions.to_string(),
            Field::Missed => today.sessions_failed_today.to_string(),
            Field::Energy => format!("{:.1} kWh", site.energy_delivered_kwh_today),
            Field::Uptime => format!("{:.0}%", site.site_upgrades.estimated_uptime_percent()),
            Field::Stations if mode.connected => session
                .as_ref()
                .and_then(|s| s.displayed_frame())
                .map_or_else(|| "–".into(), |f| f.company.station_count.to_string()),
            Field::Stations => format!(
                "{} / {}",
                sites.owned_sites.len(),
                SiteArchetype::all_variants().len()
            ),
            Field::Completed => game.sessions_completed.to_string(),
            Field::Revenue => {
                let n = game.ledger.net_revenue();
                tint.set_if_neq(TextColor(if n.is_sign_negative() { COST } else { MINT }));
                ui::statement_dollars(n)
            }
            Field::Cash => ui::statement_dollars(game.ledger.cash_balance()),
            Field::Latest => {
                if let Some((day, profit)) = history.iter().flatten().next_back() {
                    tint.set_if_neq(TextColor(sign(*profit)));
                    format!("Day {day}   {}", amount(*profit))
                } else {
                    tint.set_if_neq(TextColor(DIM));
                    "Updates after closing".into()
                }
            }
            Field::Tick(i) => history[*i]
                .map(|(day, _)| format!("D{day}"))
                .unwrap_or_else(|| "–".into()),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    for (slot, mut node, mut bg) in &mut bars {
        let (y, h, tint) = if let Some((_, value)) = history[slot.0] {
            let height = (value.abs() / max * 35.).max(2.);
            (
                if value < 0. { 39. } else { 38. - height },
                height,
                sign(value),
            )
        } else {
            (37., 3., DIM.with_alpha(0.2))
        };
        node.top = px(y);
        node.height = px(h);
        bg.set_if_neq(BackgroundColor(tint));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn most_recent_seven_days_keep_loss_sign_and_expense_timing() {
        let visits: Vec<_> = (1..=9)
            .map(|day| DailyRecord {
                day,
                month: 1,
                year: 2026,
                site_id: SiteId(0),
                sessions: 0,
                sessions_failed_today: 0,
                dispatches: 0,
                reputation_change: 0,
                energy: Default::default(),
                financials: DailyFinancials {
                    charging_revenue: day as f32,
                    rent: 4.,
                    ..default()
                },
            })
            .collect();
        assert_eq!(chart(&[], false), [None; 7]);
        let series = chart(&visits, false);
        assert_eq!(series[0], Some((3, -1.)));
        assert_eq!(series[6], Some((9, 5.)));
        let mut visits = visits;
        visits[8].day = 1;
        assert_eq!(chart(&visits, true), series);
        assert_eq!(chart(&visits, false)[6], Some((1, 5.)));
    }
}
