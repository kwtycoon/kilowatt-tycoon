//! Read-only presentation of the core's settled company report. The shared
//! state machine still owns settlement, transitions and cleanup.
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*, ui::FocusPolicy};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{
        Account, AchievementSnapshot, AchievementState, CharacterKind, DailyFinancials,
        ExpenseCategory, GameClock, GameResult, GameState, PlayerProfile,
    },
    returns::ReturnVisits,
    save::checkpoint_day_end,
    states::{
        AppState, DayEndContinueButton, DayEndScrollBody, DayEndUI, GameOverButton, GameOverUI,
        day_end::{
            CustomSummaryUi, helpers,
            report::{DayEndReport, prepare_day_end_report},
        },
    },
    weekly::{Weekly, WeeklyChoice, WeeklyRecords, settle},
};
use rust_decimal::{Decimal, prelude::ToPrimitive};

use super::deck::money;

pub(super) const INK: Color = Color::srgb_u8(10, 22, 36);
pub(super) const SLATE: Color = Color::srgb_u8(24, 40, 58);
pub(super) const LINE: Color = Color::srgb_u8(60, 80, 100);
pub(super) const IVORY: Color = Color::srgb_u8(250, 248, 238);
pub(super) const BODY: Color = Color::srgb_u8(192, 207, 222);
pub(super) const MINT: Color = Color::srgb_u8(116, 233, 176);
pub(super) const GOLD: Color = Color::srgb_u8(255, 202, 79);
const CORAL: Color = Color::srgb_u8(255, 141, 127);

pub(super) fn install(app: &mut App) {
    app.insert_resource(CustomSummaryUi)
        .add_systems(
            OnEnter(AppState::DayEnd),
            day.after(prepare_day_end_report)
                .after(settle)
                .after(checkpoint_day_end),
        )
        .add_systems(OnEnter(AppState::GameOver), game_over)
        .add_systems(
            Update,
            (controls, scrollbar)
                .run_if(in_state(AppState::DayEnd).or_else(in_state(AppState::GameOver))),
        );
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Overview,
    Finances,
    Operations,
    Fleet,
}

#[derive(Component, Clone, Copy)]
pub(super) enum Control {
    Tab(Page),
    Continue,
}

#[derive(Component)]
struct Thumb;

pub(super) fn amount(value: f32) -> String {
    // Match the HUD's thousands separators while retaining statement cents.
    let cents = (f64::from(value) * 100.).round() as i64;
    let sign = if cents < 0 { "-" } else { "" };
    let n = cents.unsigned_abs();
    format!("{sign}{}.{:02}", money((n / 100) as f32), n % 100)
}

fn gain(value: f32) -> Color {
    if value < -0.004 {
        CORAL
    } else if value > 0.004 {
        MINT
    } else {
        IVORY
    }
}

pub(super) fn row(gap: f32) -> Node {
    Node {
        width: percent(100),
        align_items: AlignItems::Center,
        column_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}

pub(super) fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}

fn half() -> Node {
    Node {
        flex_grow: 1.,
        flex_basis: px(0),
        min_width: px(0),
        ..column(7.)
    }
}

pub(super) fn columns(
    p: &mut ChildSpawnerCommands,
    left: impl FnOnce(&mut ChildSpawnerCommands),
    right: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn(Node {
        align_items: AlignItems::Stretch,
        ..row(24.)
    })
    .with_children(|p| {
        p.spawn(half()).with_children(left);
        p.spawn((
            Node {
                width: px(1),
                ..default()
            },
            BackgroundColor(LINE),
        ));
        p.spawn(half()).with_children(right);
    });
}

fn divider(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Node {
            height: px(1),
            margin: UiRect::vertical(px(2)),
            ..row(0.)
        },
        BackgroundColor(LINE),
    ));
}

pub(super) struct Style<'a> {
    server: &'a AssetServer,
    font: Handle<Font>,
}

impl<'a> Style<'a> {
    pub(super) fn new(server: &'a AssetServer) -> Self {
        Self {
            server,
            font: server.load("kw://v2/art/Lato-Bold.ttf"),
        }
    }

    pub(super) fn text(
        &self,
        p: &mut ChildSpawnerCommands,
        label: impl Into<String>,
        size: f32,
        color: Color,
    ) {
        p.spawn((
            Text::new(label),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        ));
    }

    pub(super) fn icon(&self, p: &mut ChildSpawnerCommands, icon: &str, size: f32, color: Color) {
        p.spawn((
            ImageNode::new(self.server.load(format!("kw://v2/art/icons/{icon}.png")))
                .with_color(color),
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        ));
    }

    pub(super) fn line(
        &self,
        p: &mut ChildSpawnerCommands,
        label: &str,
        value: impl ToString,
        color: Color,
    ) {
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            ..row(12.)
        })
        .with_children(|p| {
            self.text(p, label, 16., BODY);
            self.text(p, value.to_string(), 16., color);
        });
    }

    fn dollars(&self, p: &mut ChildSpawnerCommands, label: &str, n: f32) {
        self.line(p, label, amount(n), gain(n));
    }

    pub(super) fn section(&self, p: &mut ChildSpawnerCommands, label: &str) {
        p.spawn(Node {
            margin: UiRect::bottom(px(4)),
            ..row(0.)
        })
        .with_children(|p| self.text(p, label, 19., IVORY));
    }

    fn note(&self, p: &mut ChildSpawnerCommands, note: impl Into<String>) {
        self.text(p, note, 14., BODY);
    }

    fn title(
        &self,
        p: &mut ChildSpawnerCommands,
        caption: impl Into<String>,
        cash: Decimal,
        icon: &str,
        color: Color,
        title: impl Into<String>,
    ) {
        p.spawn(Node {
            padding: UiRect::axes(px(28), px(21)),
            ..row(16.)
        })
        .with_children(|p| {
            p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(13)),
                    width: px(50),
                    height: px(50),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(color.with_alpha(0.10)),
            ))
            .with_children(|p| self.icon(p, icon, 27., color));
            p.spawn(Node {
                flex_grow: 1.,
                ..column(2.)
            })
            .with_children(|p| {
                self.text(p, title, 30., IVORY);
                self.note(p, caption);
            });
            p.spawn(Node {
                align_items: AlignItems::End,
                ..column(3.)
            })
            .with_children(|p| {
                self.text(p, "CASH ON HAND", 12., BODY);
                self.text(
                    p,
                    kilowatt_tycoon::ui::statement_dollars(cash),
                    23.,
                    if cash < Decimal::ZERO { CORAL } else { IVORY },
                );
            });
        });
    }

    fn tab(&self, p: &mut ChildSpawnerCommands, page: Page, title: &str) {
        p.spawn((
            Button,
            Control::Tab(page),
            Node {
                height: px(43),
                padding: UiRect::horizontal(px(18)),
                align_items: AlignItems::Center,
                border: UiRect::bottom(px(3)),
                ..default()
            },
        ))
        .with_children(|p| self.text(p, title, 16., BODY));
    }

    fn action(&self, p: &mut ChildSpawnerCommands, marker: impl Component, label: &str, key: &str) {
        p.spawn((
            Button,
            marker,
            Name::new(label.to_owned()),
            Control::Continue,
            Node {
                border_radius: BorderRadius::all(px(9)),
                height: px(46),
                padding: UiRect::horizontal(px(18)),
                column_gap: px(14),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(MINT),
        ))
        .with_children(|p| {
            self.text(p, label, 18., INK);
            p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(5)),
                    padding: UiRect::axes(px(7), px(3)),
                    border: UiRect::all(px(1)),
                    ..default()
                },
                BorderColor::all(INK.with_alpha(0.33)),
                Pickable::IGNORE,
            ))
            .with_children(|p| self.text(p, key, 13., INK));
        });
    }
}

fn shell(
    commands: &mut Commands,
    owner: impl Component,
    width: f32,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    commands
        .spawn((
            owner,
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            FocusPolicy::Block,
            Interaction::None,
            BackgroundColor(Color::srgba(0.01, 0.03, 0.06, 0.56)),
            GlobalZIndex(1100),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(18)),
                    width: px(width),
                    max_width: percent(94),
                    max_height: percent(92),
                    border: UiRect::all(px(1)),
                    overflow: Overflow::clip(),
                    ..column(0.)
                },
                BackgroundColor(INK),
                BorderColor::all(LINE),
                BoxShadow::new(Color::BLACK.with_alpha(0.45), px(0), px(12), px(1), px(36)),
            ))
            .with_children(content);
        });
}

pub(super) fn footer(
    p: &mut ChildSpawnerCommands,
    content: impl FnOnce(&mut ChildSpawnerCommands),
) {
    p.spawn((
        Node {
            padding: UiRect::axes(px(28), px(16)),
            border: UiRect::top(px(1)),
            justify_content: JustifyContent::SpaceBetween,
            ..row(16.)
        },
        BorderColor::all(LINE),
    ))
    .with_children(content);
}

fn page(p: &mut ChildSpawnerCommands, page: Page, content: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        page,
        Node {
            display: if page == Page::Overview {
                Display::Flex
            } else {
                Display::None
            },
            padding: UiRect::axes(px(28), px(24)),
            width: percent(100),
            ..column(21.)
        },
    ))
    .with_children(content);
}

fn period(clock: &GameClock) -> String {
    format!(
        "Year {}   /   Month {}     ·     All stations",
        clock.year, clock.month
    )
}

// Always in view, including on shorter screens and itemized report tabs.
fn update_line(p: &mut ChildSpawnerCommands, ui: &Style, icon: &str, note: String) {
    p.spawn((
        Node {
            padding: UiRect::axes(px(28), px(11)),
            ..row(10.)
        },
        BackgroundColor(MINT.with_alpha(0.075)),
    ))
    .with_children(|p| {
        ui.icon(p, icon, 19., MINT);
        ui.text(p, note, 17., MINT);
    });
}

#[allow(clippy::too_many_arguments)]
fn day(
    mut commands: Commands,
    server: Res<AssetServer>,
    report: Res<DayEndReport>,
    clock: Res<GameClock>,
    game: Res<GameState>,
    profile: Res<PlayerProfile>,
    badges: Res<AchievementState>,
    snapshot: Option<Res<AchievementSnapshot>>,
    visits: Res<ReturnVisits>,
    weekly: Res<Weekly>,
    records: Res<WeeklyRecords>,
) {
    let ui = Style::new(&server);
    let r = &*report;
    // Use the same snapshot as the report, including less frequent income
    // and expense accounts. No transaction or daily rollover happens here.
    let record = game
        .daily_history
        .records
        .last()
        .expect("day settled before summary");
    let fleet = !r.fleet_contracts.is_empty();
    shell(&mut commands, DayEndUI, 804., |p| {
        if let Some(event) = weekly.challenge() {
            let mode = if event.choice == WeeklyChoice::Current {
                "Weekly challenge"
            } else {
                "Practice"
            };
            ui.title(
                p,
                format!("{mode}   ·   Day {} of 3   ·   {}", r.day, event.week),
                game.ledger.cash_balance(),
                "trophy",
                GOLD,
                event.title,
            );
            update_line(p, &ui, "trophy", weekly.outcome());
        } else {
            ui.title(
                p,
                period(&clock),
                game.ledger.cash_balance(),
                "reports",
                MINT,
                format!("Day {} complete", r.day),
            );
            if let Some(note) = visits.report() {
                update_line(p, &ui, "clock", note);
            }
        }
        p.spawn((
            Node {
                padding: UiRect::horizontal(px(12)),
                border: UiRect::bottom(px(1)),
                ..row(5.)
            },
            BorderColor::all(LINE),
        ))
        .with_children(|p| {
            ui.tab(p, Page::Overview, "Overview");
            ui.tab(p, Page::Finances, "Income & costs");
            ui.tab(p, Page::Operations, "Operations");
            if fleet {
                ui.tab(p, Page::Fleet, "Fleet contracts");
            }
        });
        // Header, tabs and footer stay in reach on every page. Reuse the
        // core's touch and wheel scrolling for longer itemized statements.
        p.spawn(Node {
            height: px(if r.top_badge_data.is_some() { 474 } else { 378 }),
            min_height: px(0),
            ..default()
        })
        .with_children(|p| {
            p.spawn((
                DayEndScrollBody,
                ScrollPosition::default(),
                Node {
                    overflow: Overflow::scroll_y(),
                    flex_direction: FlexDirection::Column,
                    width: percent(100),
                    min_height: px(0),
                    ..default()
                },
            ))
            .with_children(|p| {
                page(p, Page::Overview, |p| {
                    overview(
                        p,
                        &ui,
                        r,
                        profile.character,
                        &badges,
                        snapshot.as_deref(),
                        weekly.finished(),
                    );
                });
                page(p, Page::Finances, |p| {
                    finances(p, &ui, r, &record.financials)
                });
                page(p, Page::Operations, |p| operations(p, &ui, r));
                if fleet {
                    page(p, Page::Fleet, |p| contracts(p, &ui, r));
                }
            });
            p.spawn((
                Thumb,
                Node {
                    border_radius: BorderRadius::all(px(2)),
                    position_type: PositionType::Absolute,
                    right: px(6),
                    width: px(4),
                    ..default()
                },
                BackgroundColor(BODY.with_alpha(0.48)),
                Pickable::IGNORE,
            ));
        });
        footer(p, |p| {
            if let Some(event) = weekly.challenge() {
                if weekly.result_error().is_some() {
                    super::menu::checkpoint::mount(p);
                } else if weekly.finished() {
                    if event.choice == WeeklyChoice::Current
                        && let Some(best) = records.best(event)
                    {
                        ui.note(
                            p,
                            format!(
                                "Personal best   ·   {}/{} on time   ·   {}",
                                best.served,
                                event.target,
                                amount(best.profit)
                            ),
                        );
                    } else {
                        ui.note(p, "Practice complete. Your company is unchanged.");
                    }
                } else {
                    ui.note(p, format!("Day {} of 3   ·   Build mode", r.day + 1));
                }
            } else {
                super::menu::checkpoint::mount(p);
            }
            let label = if weekly.finished() {
                "Return to menu"
            } else {
                "Continue"
            };
            ui.action(p, DayEndContinueButton, label, "Enter");
        });
    });
}

pub(super) fn highlights(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    metrics: [(&str, &str, String, Color); 3],
) {
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(12)),
            padding: UiRect::axes(px(20), px(17)),
            ..row(17.)
        },
        BackgroundColor(SLATE),
    ))
    .with_children(|p| {
        for (i, (icon, label, value, color)) in metrics.into_iter().enumerate() {
            if i > 0 {
                p.spawn((
                    Node {
                        width: px(1),
                        height: px(50),
                        ..default()
                    },
                    BackgroundColor(LINE),
                ));
            }
            p.spawn(half()).with_children(|p| {
                p.spawn(row(8.)).with_children(|p| {
                    ui.icon(p, icon, 17., if icon == "star" { GOLD } else { BODY });
                    ui.text(p, label, 15., BODY);
                });
                ui.text(p, value, 28., color);
            });
        }
    });
}

fn overview(
    p: &mut ChildSpawnerCommands,
    ui: &Style,
    r: &DayEndReport,
    character: Option<CharacterKind>,
    badges: &AchievementState,
    snapshot: Option<&AchievementSnapshot>,
    weekly_final: bool,
) {
    highlights(
        p,
        ui,
        [
            (
                "coins",
                "Net profit",
                amount(r.net_profit),
                gain(r.net_profit),
            ),
            (
                "zap",
                "Sessions completed",
                r.sessions_delta.to_string(),
                IVORY,
            ),
            (
                "star",
                "Reputation",
                format!("{}   ({:+})", r.reputation, r.reputation_delta),
                IVORY,
            ),
        ],
    );

    columns(
        p,
        |p| {
            ui.line(p, "Total income", amount(r.total_income), IVORY);
            ui.line(p, "Operating costs", amount(-r.total_expenses), IVORY);
            divider(p);
            ui.dollars(p, "Operating profit", r.operating_profit);
            ui.line(p, "Rent and upgrades", amount(-r.total_fixed), IVORY);
        },
        |p| {
            ui.line(
                p,
                "Chargers online",
                format!("{} / {}", r.chargers_online, r.chargers_total),
                IVORY,
            );
            ui.line(
                p,
                "Failed sessions",
                r.sessions_failed_today,
                if r.sessions_failed_today > 0 {
                    GOLD
                } else {
                    IVORY
                },
            );
            divider(p);
            if r.fleet_contracts.is_empty() {
                ui.line(p, "Technician dispatches", r.dispatches_delta, IVORY);
                ui.line(p, "Energy costs", amount(-r.total_energy), IVORY);
            } else {
                for contract in &r.fleet_contracts {
                    let label = if contract.vehicles_spawned_today == 0 {
                        format!("{} retainer", contract.def.company_name)
                    } else {
                        format!(
                            "{}   ·   {}/{}",
                            contract.def.company_name,
                            contract.vehicles_charged_today,
                            contract.def.vehicles_per_day
                        )
                    };
                    ui.dollars(
                        p,
                        &label,
                        contract.retainer_earned() - contract.penalties_today(),
                    );
                }
            }
        },
    );

    if r.destroyed_transformers > 0 || r.pending_cable_thefts > 0 {
        p.spawn(row(10.)).with_children(|p| {
            ui.icon(p, "warning", 18., GOLD);
            let mut issues = Vec::new();
            if r.destroyed_transformers > 0 {
                issues.push(format!(
                    "Transformers destroyed   {}",
                    r.destroyed_transformers
                ));
            }
            if r.pending_cable_thefts > 0 {
                issues.push(format!(
                    "Stolen cables   {}   ({} in parts)",
                    r.pending_cable_thefts,
                    amount(r.pending_cable_cost)
                ));
            }
            ui.text(p, issues.join("     ·     "), 16., GOLD);
        });
    }

    if let Some((badge, _)) = &r.top_badge_data {
        p.spawn((
            Node {
                border_radius: BorderRadius::all(px(11)),
                padding: UiRect::axes(px(16), px(12)),
                border: UiRect::all(px(1)),
                ..row(14.)
            },
            BackgroundColor(GOLD.with_alpha(0.055)),
            BorderColor::all(GOLD.with_alpha(0.25)),
        ))
        .with_children(|p| {
            p.spawn((
                ImageNode::new(
                    ui.server
                        .load(format!("kw://v2/art/awards/{}.png", badge.badge())),
                ),
                Node {
                    width: px(64),
                    height: px(64),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            p.spawn(Node {
                flex_grow: 1.,
                flex_shrink: 1.,
                ..column(3.)
            })
            .with_children(|p| {
                ui.text(
                    p,
                    format!("{} badge unlocked", badge.tier().short_label()),
                    14.,
                    GOLD,
                );
                ui.text(p, badge.name(), 20., IVORY);
                ui.note(p, badge.earned());
                if let Some(snapshot) = snapshot {
                    let mut others = badges.newly_unlocked_since(&snapshot.unlocked_at_day_start);
                    others.retain(|other| other != badge);
                    if !others.is_empty() {
                        let names: Vec<_> = others.iter().map(|b| b.name()).collect();
                        ui.note(p, format!("Also earned   {}", names.join("   ·   ")));
                    }
                }
            });
            ui.text(
                p,
                format!(
                    "{} / {} badges",
                    badges.unlocked_count(),
                    badges.total_count()
                ),
                15.,
                BODY,
            );
        });
    }

    p.spawn(row(14.)).with_children(|p| {
        let title = if let Some(kind) = character {
            p.spawn((
                ImageNode::default(),
                super::operators::Portrait(kind),
                Node {
                    border_radius: BorderRadius::all(px(10)),
                    width: px(64),
                    height: px(64),
                    flex_shrink: 0.,
                    ..default()
                },
            ));
            format!(
                "{}    ·    {}",
                kind.display_name(),
                super::welcome::bio(kind).0
            )
        } else {
            "Operator tip".to_owned()
        };
        p.spawn(Node {
            flex_shrink: 1.,
            min_width: px(0),
            ..column(4.)
        })
        .with_children(|p| {
            ui.text(p, title, 15., IVORY);
            let tip = if weekly_final {
                format!("“{}”", r.pro_tip_text)
            } else {
                operator_tip(r, character)
            };
            ui.text(p, tip, 15., BODY);
        });
    });
}

// A profitable fleet can post a net loss on the day a new site is rented.
// The per-kWh comparison alone excludes retainers and fixed costs.
fn operator_tip(r: &DayEndReport, character: Option<CharacterKind>) -> String {
    if r.destroyed_transformers > 0 {
        return "“Check the transformers before we reopen. We lost equipment to a fire today.”"
            .into();
    }
    if r.pending_cable_thefts > 0 {
        return format!(
            "“Replacement cables cost {} before labour and warranty. Find the chargers in Operations.”",
            amount(r.pending_cable_cost)
        );
    }
    if r.sessions_delta > 0 {
        if r.operating_profit > 0.004 && r.net_profit < -0.004 {
            let item = match (r.rent > 0., r.upgrades > 0.) {
                (true, true) => "rent and upgrades",
                (true, false) => "rent",
                _ => "upgrades",
            };
            return format!(
                "“Our {} operating profit couldn't cover the {} we spent on {item} today.”",
                amount(r.operating_profit),
                amount(r.total_fixed)
            );
        }
        if r.total_energy > r.charging_revenue + 0.004 {
            return format!(
                "“The grid bill exceeded charging sales by {}. Check the energy margin under Operations.”",
                amount(r.total_energy - r.charging_revenue)
            );
        }
    }
    // Let the operator speak to their own specialty using this day's
    // actual results. Recurring maintenance alone implies no repair job.
    match character {
        _ if r.sessions_delta == 0 => "“No completed sessions today. Check that a working charger matches the vehicles at this station.”".into(),
        _ if r.chargers_online < r.chargers_total => format!(
            "“We closed with {} of {} chargers online. Check Operations before opening tomorrow.”",
            r.chargers_online, r.chargers_total
        ),
        Some(CharacterKind::Ant) => format!(
            "“{} sessions completed and {} failed. We finished with all {} chargers online.”",
            r.sessions_delta, r.sessions_failed_today, r.chargers_online
        ),
        Some(CharacterKind::Mallard) => format!(
            "“We earned {} in charging sales per visit. Our reputation finished at {} out of 100.”",
            amount(r.revenue_per_session), r.reputation
        ),
        Some(CharacterKind::Raccoon) => format!(
            "“Today's demand charge was {}. After the grid bill we kept {} from charging.”",
            amount(r.demand_charge), amount(r.charging_revenue - r.total_energy)
        ),
        None => r.pro_tip_text.clone(),
    }
}

fn energy_note(revenue: f32, energy: f32, bill: f32) -> &'static str {
    if revenue + 0.004 < energy {
        "Charging sales fell short of energy costs even before demand charges."
    } else if revenue + 0.004 < bill {
        "Demand charges erased the margin. Check the peak on the Energy chart."
    } else if revenue < 0.005 {
        "No charging sales today."
    } else {
        "This margin includes demand charges. Fleet retainers and other income appear separately."
    }
}

fn service_note(r: &DayEndReport) -> &'static str {
    if r.pending_cable_thefts > 0 {
        "Use Operations to locate chargers waiting for replacement cables."
    } else if r.destroyed_transformers > 0 {
        "Replace destroyed transformers under Build → Power."
    } else if r.chargers_online < r.chargers_total {
        "Open Operations to inspect the offline units before starting another day."
    } else if r.dispatches_delta > 0 || r.repair_parts + r.repair_labor > 0.004 {
        "See Income & costs for repair expenses and recoveries."
    } else if r.chargers_total > 0 {
        "All chargers were online at closing. No technician dispatches today."
    } else {
        "Install a charger under Build → Chargers."
    }
}

fn finances(p: &mut ChildSpawnerCommands, ui: &Style, r: &DayEndReport, f: &DailyFinancials) {
    columns(
        p,
        |p| {
            ui.section(p, "Income");
            for &account in Account::ALL_INCOME {
                if f.get(account) != 0. || account == Account::Charging {
                    ui.line(p, account.display_label(), amount(f.get(account)), IVORY);
                }
            }
            ui.dollars(p, "Total income", r.total_income);
            divider(p);
            ui.section(p, "Profit");
            ui.line(p, "Operating costs", amount(-r.total_expenses), IVORY);
            ui.dollars(p, "Operating profit", r.operating_profit);
            ui.line(p, "Fixed costs", amount(-r.total_fixed), IVORY);
            ui.dollars(p, "Net profit", r.net_profit);
            ui.note(
                p,
                "Your score uses operating profit, before rent and upgrades.",
            );
            if f.capex != 0. || f.capex_refund != 0. {
                divider(p);
                ui.section(p, "Equipment");
                ui.line(p, "Purchases", amount(-f.capex), IVORY);
                ui.line(p, "Refunds", amount(f.capex_refund), IVORY);
                ui.note(
                    p,
                    "Buying or selling equipment changes cash without affecting profit.",
                );
            }
        },
        |p| {
            for (name, group) in [
                ("Energy", ExpenseCategory::Energy),
                ("Operations", ExpenseCategory::Operations),
                ("Fixed costs", ExpenseCategory::Fixed),
            ] {
                ui.section(p, name);
                for &account in Account::ALL_EXPENSES {
                    if account.expense_category() == Some(group) && f.get(account) != 0. {
                        let sign = if account.is_contra() { 1. } else { -1. };
                        ui.line(
                            p,
                            account.display_label(),
                            amount(sign * f.get(account)),
                            IVORY,
                        );
                    }
                }
                ui.dollars(
                    p,
                    &format!("Total {}", name.to_lowercase()),
                    -f.category_total(group),
                );
                if group != ExpenseCategory::Fixed {
                    divider(p);
                }
            }
            ui.dollars(p, "All costs", -(r.total_expenses + r.total_fixed));
        },
    );
}

fn operations(p: &mut ChildSpawnerCommands, ui: &Style, r: &DayEndReport) {
    columns(
        p,
        |p| {
            ui.section(p, "Energy margin");
            ui.line(p, "Charging revenue", amount(r.charging_revenue), IVORY);
            ui.line(p, "Grid energy", amount(-r.energy_cost), IVORY);
            ui.line(p, "Demand charge", amount(-r.demand_charge), IVORY);
            ui.dollars(p, "Net energy margin", r.charging_revenue - r.total_energy);
            ui.line(
                p,
                "Revenue / imported kWh",
                amount(r.revenue_per_imported_kwh),
                IVORY,
            );
            ui.line(
                p,
                "Revenue / delivered kWh",
                amount(r.avg_sell_price_kwh),
                IVORY,
            );
            ui.line(p, "Cost / imported kWh", amount(r.avg_buy_price_kwh), IVORY);
            ui.note(
                p,
                energy_note(r.charging_revenue, r.energy_cost, r.total_energy),
            );
            divider(p);
            ui.section(p, "Per session");
            if r.sessions_delta > 0 {
                ui.line(p, "Charging revenue", amount(r.revenue_per_session), IVORY);
                ui.line(p, "Grid energy", amount(-r.cost_per_session), IVORY);
                ui.dollars(p, "Margin", r.revenue_per_session - r.cost_per_session);
                if r.fleet_contracts
                    .iter()
                    .any(|c| c.vehicles_charged_today > 0)
                {
                    ui.note(p, "Fleet rates are fixed. Daily retainers appear separately under Income & costs.");
                } else {
                    ui.note(
                        p,
                        helpers::unit_economy_verdict(r.revenue_per_session, r.cost_per_session),
                    );
                }
            } else {
                ui.note(p, "No completed sessions today.");
            }
            if r.has_solar
                || r.battery_export_revenue > 0.
                || r.best_spike.is_some()
                || r.grid_event_import_surcharge > 0.
            {
                divider(p);
                ui.section(p, "Exports and grid events");
                if r.battery_export_revenue > 0. {
                    ui.line(
                        p,
                        "Battery exports",
                        amount(r.battery_export_revenue),
                        IVORY,
                    );
                }
                ui.line(p, "Solar exports", amount(r.solar_export_revenue), IVORY);
                ui.note(
                    p,
                    "Event rates at the selected station are included in the totals.",
                );
                ui.line(p, "Event revenue", amount(r.grid_event_revenue), IVORY);
                ui.line(
                    p,
                    "Import surcharge",
                    amount(-r.grid_event_import_surcharge),
                    IVORY,
                );
                if let Some((name, factor)) = r.best_spike {
                    ui.line(p, name, format!("{factor:.1}x export"), GOLD);
                }
            }
        },
        |p| {
            ui.section(p, "Service");
            ui.line(p, "Sessions completed", r.sessions_delta, IVORY);
            ui.line(p, "Sessions failed", r.sessions_failed_today, IVORY);
            ui.line(p, "Technician dispatches", r.dispatches_delta, IVORY);
            ui.line(
                p,
                "Chargers online",
                format!("{} / {}", r.chargers_online, r.chargers_total),
                IVORY,
            );
            if r.pending_cable_thefts > 0 {
                ui.line(
                    p,
                    "Cable repairs pending",
                    format!(
                        "{}   ({} in parts)",
                        r.pending_cable_thefts,
                        amount(r.pending_cable_cost)
                    ),
                    GOLD,
                );
            }
            if r.destroyed_transformers > 0 {
                ui.line(p, "Transformers destroyed", r.destroyed_transformers, GOLD);
            }
            ui.note(p, service_note(r));
            let meter = r.energy;
            if meter.seconds > 0. {
                divider(p);
                ui.section(p, "Energy flow");
                for (name, kwh) in [
                    ("Grid import", meter.imported),
                    ("Solar generation", meter.solar),
                    ("Battery at opening", meter.opening_storage),
                    ("Vehicles billed", meter.settled),
                    ("Vehicles unbilled", meter.unbilled_kwh()),
                    ("Service tests", meter.service),
                    ("Charger losses", meter.cabinet_loss),
                    ("Storage losses", meter.storage_loss),
                    ("Solar curtailed", meter.curtailed),
                    ("Solar to grid", meter.solar_export),
                    ("Battery to grid", meter.battery_export),
                    ("Battery at close", meter.closing_storage),
                ] {
                    if kwh >= 0.005 {
                        ui.line(p, name, format!("{kwh:.2} kWh"), IVORY);
                    }
                }
            }
            divider(p);
            ui.section(p, "Reputation");
            for (name, delta) in r.reputation_breakdown.iter_nonzero() {
                ui.line(p, name, format!("{delta:+}"), gain(delta as f32));
            }
            ui.line(
                p,
                "Net change",
                format!("{:+}", r.reputation_delta),
                gain(r.reputation_delta as f32),
            );
            ui.line(p, "Reputation", format!("{} / 100", r.reputation), IVORY);
            ui.note(
                p,
                helpers::reputation_insight(
                    r.reputation_delta,
                    r.sessions_delta,
                    r.sessions_failed_today,
                    r.chargers_online,
                    r.chargers_total,
                ),
            );
        },
    );
}

fn contracts(p: &mut ChildSpawnerCommands, ui: &Style, r: &DayEndReport) {
    for contract in &r.fleet_contracts {
        let remaining = contract.breaches_remaining();
        p.spawn(column(11.)).with_children(|p| {
            ui.section(p, &contract.def.company_name);
            columns(
                p,
                |p| {
                    let (status, color) = if contract.terminated {
                        ("Terminated", CORAL)
                    } else if contract.vehicles_spawned_today == 0 {
                        ("Active · No dispatches", BODY)
                    } else {
                        ("Active", MINT)
                    };
                    ui.line(p, "Status", status, color);
                    ui.line(
                        p,
                        "Vehicles charged",
                        format!(
                            "{} / {}",
                            contract.vehicles_charged_today, contract.def.vehicles_per_day
                        ),
                        IVORY,
                    );
                    ui.line(p, "Missed vehicles", contract.vehicles_missed_today, IVORY);
                    if !contract.terminated {
                        ui.line(
                            p,
                            "Breaches until termination",
                            remaining,
                            if remaining <= 3 { CORAL } else { IVORY },
                        );
                    }
                },
                |p| {
                    ui.line(
                        p,
                        "Retainer earned",
                        amount(contract.retainer_earned()),
                        IVORY,
                    );
                    ui.line(p, "Penalties", amount(-contract.penalties_today()), IVORY);
                    divider(p);
                    ui.dollars(
                        p,
                        "Contract payout",
                        contract.retainer_earned() - contract.penalties_today(),
                    );
                },
            );
            if contract.terminated || contract.vehicles_missed_today > 0 {
                ui.note(
                    p,
                    helpers::fleet_insight(
                        contract.vehicles_missed_today,
                        remaining,
                        contract.terminated,
                    ),
                );
            } else if contract.vehicles_charged_today == contract.def.vehicles_per_day {
                ui.note(p, "Every scheduled vehicle received a charge today.");
            }
            if !contract.terminated {
                divider(p);
                columns(
                    p,
                    |p| super::contracts::schedule(p, ui, &contract.def),
                    |p| {
                        ui.section(p, contract.def.site_archetype.display_name());
                        ui.line(
                            p,
                            "Price per kWh",
                            amount(contract.def.contracted_price_per_kwh),
                            IVORY,
                        );
                        ui.line(
                            p,
                            "Penalty per miss",
                            amount(-contract.def.penalty_per_miss),
                            IVORY,
                        );
                        ui.line(
                            p,
                            "Termination fee",
                            amount(-contract.def.termination_fine),
                            IVORY,
                        );
                    },
                );
            }
        });
    }
    ui.note(
        p,
        "Active contracts earn retainers even at other stations. Penalties count toward operating costs.",
    );
}

fn game_over(
    mut commands: Commands,
    server: Res<AssetServer>,
    game: Res<GameState>,
    clock: Res<GameClock>,
    weekly: Res<Weekly>,
) {
    let ui = Style::new(&server);
    let (title, icon, color) = match game.result {
        GameResult::Won => ("You won", "trophy", GOLD),
        GameResult::LostBankruptcy => ("Out of cash", "wallet", CORAL),
        GameResult::LostReputation => ("Reputation lost", "star", CORAL),
        GameResult::LostTimeout => ("Time’s up", "alert", GOLD),
        GameResult::InProgress => ("Run complete", "reports", MINT),
    };
    let net = game.ledger.net_revenue_f32();
    shell(&mut commands, GameOverUI, 752., |p| {
        let caption = weekly.challenge().map_or_else(
            || period(&clock),
            |event| format!("{}   ·   {}", event.title, event.week),
        );
        ui.title(p, caption, game.ledger.cash_balance(), icon, color, title);
        p.spawn(Node {
            padding: UiRect::new(px(28), px(28), px(4), px(25)),
            ..column(22.)
        })
        .with_children(|p| {
            highlights(
                p,
                &ui,
                [
                    ("coins", "Net profit", amount(net), gain(net)),
                    (
                        "zap",
                        "Sessions completed",
                        game.sessions_completed.to_string(),
                        IVORY,
                    ),
                    (
                        "star",
                        "Reputation",
                        format!("{} / 100", game.reputation),
                        IVORY,
                    ),
                ],
            );
            columns(
                p,
                |p| {
                    ui.section(p, "Company totals");
                    ui.line(p, "Revenue", amount(game.ledger.gross_revenue_f32()), IVORY);
                    ui.line(
                        p,
                        "Expenses",
                        amount(-game.ledger.total_expenses().to_f32().unwrap_or_default()),
                        IVORY,
                    );
                    let theft = game
                        .ledger
                        .account_balance(Account::CableTheft)
                        .to_f32()
                        .unwrap_or_default();
                    if theft > 0. {
                        ui.line(p, "Including cable theft", amount(-theft), CORAL);
                    }
                },
                |p| {
                    ui.section(p, "Network");
                    ui.line(
                        p,
                        "Energy delivered",
                        format!("{:.1} kWh", game.total_energy_delivered_kwh),
                        GOLD,
                    );
                    ui.line(p, "Sessions failed", game.sessions_failed, IVORY);
                    ui.line(p, "Tickets resolved", game.tickets_resolved, IVORY);
                },
            );
        });
        footer(p, |p| {
            if weekly.active() {
                ui.note(p, "Attempt ended. Your company is unchanged.");
                ui.action(p, GameOverButton::PlayAgain, "Return to menu", "Space");
            } else {
                ui.note(p, format!("Run ended on day {}", clock.day));
                ui.action(p, GameOverButton::PlayAgain, "Play again", "Space");
            }
        });
    });
}

fn controls(
    changed: Query<(&Control, &Interaction), Changed<Interaction>>,
    mut buttons: Query<(
        &Control,
        &Interaction,
        &Children,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut labels: Query<&mut TextColor>,
    mut pages: Query<(&Page, &mut Node)>,
    mut scroll: Query<&mut ScrollPosition, With<DayEndScrollBody>>,
) {
    if changed.is_empty() {
        return;
    }
    let choice = changed
        .iter()
        .find_map(|(control, interaction)| match control {
            Control::Tab(page) if *interaction == Interaction::Pressed => Some(*page),
            _ => None,
        });
    if choice.is_some() {
        for mut pos in &mut scroll {
            pos.y = 0.;
        }
    }
    let mut active = Page::Overview;
    for (page, mut node) in &mut pages {
        if let Some(chosen) = choice {
            node.display = if *page == chosen {
                Display::Flex
            } else {
                Display::None
            };
        }
        if node.display != Display::None {
            active = *page;
        }
    }
    for (control, interaction, children, mut bg, mut border) in &mut buttons {
        let hover = *interaction != Interaction::None;
        bg.0 = match control {
            Control::Tab(page) => {
                let selected = *page == active;
                *border = BorderColor::all(if selected { MINT } else { Color::NONE });
                for child in children.iter() {
                    let Ok(mut label) = labels.get_mut(child) else {
                        continue;
                    };
                    label.0 = if selected {
                        MINT
                    } else if hover {
                        IVORY
                    } else {
                        BODY
                    };
                }
                if hover { SLATE } else { Color::NONE }
            }
            Control::Continue => match interaction {
                Interaction::Pressed => Color::srgb_u8(79, 196, 152),
                Interaction::Hovered => Color::srgb_u8(157, 248, 202),
                Interaction::None => MINT,
            },
        };
    }
}

fn scrollbar(
    viewport: Query<(&ComputedNode, &ScrollPosition), With<DayEndScrollBody>>,
    mut thumb: Query<&mut Node, With<Thumb>>,
) {
    let (Ok((area, scroll)), Ok(mut node)) = (viewport.single(), thumb.single_mut()) else {
        return;
    };
    let height = area.size().y;
    let content = area.content_size().y;
    if content <= height + 1. {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    }
    let size = percent(100. * height / content);
    let top = percent(100. * scroll.y / (area.inverse_scale_factor() * content));
    if node.display != Display::Flex || node.height != size || node.top != top {
        node.display = Display::Flex;
        node.height = size;
        node.top = top;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_advice_tracks_the_displayed_margin_after_demand_charges() {
        assert!(energy_note(620.51, 320.68, 662.84).contains("erased"));
        assert!(energy_note(11., 12., 15.).contains("before demand"));
        assert!(energy_note(0., 0., 0.).contains("No charging"));
        assert!(energy_note(30., 22., 27.).contains("includes demand"));
    }

    #[test]
    fn dollars_retain_statement_cents_and_avoid_negative_zero() {
        assert_eq!(amount(-0.003), "$0.00");
        assert_eq!(amount(-0.01), "-$0.01");
        assert_eq!(amount(8_142.66), "$8,142.66");
        assert_eq!(amount(-1_234_567.5), "-$1,234,567.50");
    }

    #[test]
    fn changing_sections_resets_scroll_and_keeps_the_continue_action() {
        let mut app = App::new();
        app.add_systems(Update, controls);
        let world = app.world_mut();
        let body = world
            .spawn((DayEndScrollBody, ScrollPosition::default()))
            .id();
        let panel = world.spawn((Page::Overview, Node::default())).id();
        let detail = world
            .spawn((
                Page::Finances,
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        let tab = world
            .spawn((Button, Control::Tab(Page::Finances)))
            .with_child(Text::new("Income & costs"))
            .id();
        let button = world
            .spawn((Button, Control::Continue, DayEndContinueButton))
            .with_child(Text::new("Continue"))
            .id();
        app.update();
        let world = app.world_mut();
        world.get_mut::<ScrollPosition>(body).unwrap().y = 132.;
        *world.get_mut::<Interaction>(tab).unwrap() = Interaction::Pressed;
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Node>(panel).unwrap().display, Display::None);
        assert_eq!(world.get::<Node>(detail).unwrap().display, Display::Flex);
        assert_eq!(world.get::<ScrollPosition>(body).unwrap().y, 0.);
        assert_eq!(world.get::<Node>(button).unwrap().display, Display::Flex);
        assert!(world.get::<DayEndContinueButton>(button).is_some());
    }
}
