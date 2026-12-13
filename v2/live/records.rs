//! Floating views of the core's player records. The host owns only drawing,
//! page selection and Escape. The core retains its button handlers, live
//! accounts, achievements, leaderboard retrieval and close lifecycle.
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*, ui::FocusPolicy};
use kilowatt_tycoon::{
    api::SupabaseConfig,
    resources::{
        Account, AchievementKind, AchievementState, AchievementTier, GameClock, GameState,
        ImageAssets, LeaderboardData, Ledger,
    },
    states::{self, AppState},
    systems::GameSystemSet,
    ui::{self, LedgerTab},
};
use rust_decimal::Decimal;

const INK: Color = Color::srgb_u8(10, 22, 36);
const RAISED: Color = Color::srgb_u8(24, 40, 58);
const LINE: Color = Color::srgb_u8(60, 80, 100);
const PAPER: Color = Color::srgb_u8(250, 248, 238);
const BODY: Color = Color::srgb_u8(192, 207, 222);
const MINT: Color = Color::srgb_u8(116, 233, 176);
const GOLD: Color = Color::srgb_u8(255, 202, 79);
const RED: Color = Color::srgb_u8(255, 141, 127);
const PAGE: usize = 12;

pub(super) fn install(app: &mut App) {
    app.insert_resource(ui::CustomRecordsUi)
        .add_systems(
            Update,
            keys.before(GameSystemSet::TimeUpdate)
                .before(GameSystemSet::BuildInput)
                .before(GameSystemSet::Input)
                .before(states::toggle_pause),
        )
        .add_systems(OnExit(AppState::Playing), close)
        .add_systems(
            Update,
            (render, hover)
                .chain()
                .after(GameSystemSet::UiUpdate)
                .run_if(in_state(AppState::Playing)),
        );
}

fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut ledger: ResMut<ui::LedgerModalState>,
    mut badges: ResMut<ui::AchievementModalState>,
    mut leaders: ResMut<ui::LeaderboardModalState>,
    state: Res<State<AppState>>,
) {
    let open = ledger.is_open || badges.is_open || leaders.is_open;
    if *state.get() != AppState::Playing || badges.is_open || leaders.is_open {
        keys.clear_just_pressed(KeyCode::KeyL);
    }
    if open && keys.clear_just_pressed(KeyCode::Escape) {
        ledger.close();
        badges.close();
        leaders.close();
        keys.clear_just_pressed(KeyCode::KeyL);
    }
}

// A day can end while the player is reading the ledger.
fn close(
    mut commands: Commands,
    mut ledger: ResMut<ui::LedgerModalState>,
    mut badges: ResMut<ui::AchievementModalState>,
    mut leaders: ResMut<ui::LeaderboardModalState>,
    panels: Query<Entity, With<Sheet>>,
) {
    ledger.close();
    badges.close();
    leaders.close();
    for e in &panels {
        commands.entity(e).try_despawn();
    }
}

#[derive(Component, PartialEq, Eq)]
enum Sheet {
    Ledger(LedgerTab, usize, usize),
    Badges(usize),
    Leaders(i64, u32),
}

#[derive(Component, Clone, Copy)]
enum ButtonKind {
    Close,
    Newer,
    Older,
    Tab(bool),
}

fn hover(
    mut buttons: Query<(&Interaction, &ButtonKind, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (interaction, kind, mut bg) in &mut buttons {
        bg.0 = match kind {
            ButtonKind::Tab(true) => MINT,
            _ if *interaction == Interaction::Pressed => LINE,
            _ if *interaction == Interaction::Hovered => Color::srgb_u8(42, 67, 88),
            _ => RAISED,
        };
    }
}

fn row(gap: f32) -> Node {
    Node {
        width: percent(100),
        column_gap: px(gap),
        align_items: AlignItems::Center,
        flex_shrink: 0.,
        ..default()
    }
}

fn col(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}

fn fill() -> Node {
    Node {
        flex_grow: 1.,
        min_width: px(0),
        flex_basis: px(0),
        ..default()
    }
}

struct Face(Handle<Font>);

impl Face {
    fn text(&self, label: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(label),
            TextFont {
                font: self.0.clone(),
                font_size: size,
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }

    fn button(
        &self,
        p: &mut ChildSpawnerCommands,
        kind: ButtonKind,
        label: &str,
        marker: impl Bundle,
    ) {
        let active = matches!(kind, ButtonKind::Tab(true));
        let close = matches!(kind, ButtonKind::Close);
        p.spawn((
            Button,
            kind,
            marker,
            Node {
                height: px(38),
                min_width: px(40),
                padding: UiRect::horizontal(px(if close { 10 } else { 18 })),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border: UiRect::all(px(1)),
                ..default()
            },
            BackgroundColor(if active { MINT } else { RAISED }),
            BorderRadius::all(px(9)),
            BorderColor::all(if active { MINT } else { LINE }),
        ))
        .with_child(self.text(
            label,
            if close { 23. } else { 16. },
            if active { INK } else { PAPER },
        ));
    }

    fn bar(&self, p: &mut ChildSpawnerCommands, progress: f32, color: Color) {
        p.spawn((
            Node {
                width: percent(100),
                height: px(6),
                ..default()
            },
            BackgroundColor(LINE),
            BorderRadius::MAX,
        ))
        .with_child((
            Node {
                width: percent(progress * 100.),
                height: percent(100),
                ..default()
            },
            BackgroundColor(color),
            BorderRadius::MAX,
        ));
    }

    fn heading(&self, p: &mut ChildSpawnerCommands, label: &str, stat: &str, tone: Color) {
        p.spawn((
            Node {
                padding: UiRect::axes(px(17), px(12)),
                justify_content: JustifyContent::SpaceBetween,
                ..row(8.)
            },
            BackgroundColor(RAISED),
            BorderRadius::all(px(10)),
        ))
        .with_children(|p| {
            p.spawn(self.text(label, 17., BODY));
            p.spawn(self.text(stat, 22., tone));
        });
    }
}

fn scroll(p: &mut ChildSpawnerCommands, gap: f32, rows: impl FnOnce(&mut ChildSpawnerCommands)) {
    p.spawn((
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            min_height: px(0),
            overflow: Overflow::scroll_y(),
            ..default()
        },
        ScrollPosition::default(),
    ))
    .with_children(|p| {
        p.spawn(Node {
            width: percent(100),
            ..col(gap)
        })
        .with_children(rows);
    });
}

impl Sheet {
    fn meta(&self) -> (&str, &str, Color, f32) {
        match self {
            Self::Ledger(..) => ("General ledger", "ledger", MINT, 844.),
            Self::Badges(_) => ("Achievements", "star", GOLD, 920.),
            Self::Leaders(..) => ("Leaderboard", "trophy", GOLD, 694.),
        }
    }

    fn frame(
        self,
        commands: &mut Commands,
        server: &AssetServer,
        body: impl FnOnce(&mut ChildSpawnerCommands, &Face),
    ) {
        let face = Face(server.load("kw://v2/art/Lato-Bold.ttf"));
        let mut overlay = commands.spawn((
            Node {
                width: percent(100),
                height: percent(100),
                position_type: PositionType::Absolute,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Interaction::None,
            FocusPolicy::Block,
            GlobalZIndex(2000),
            BackgroundColor(Color::srgba(0.01, 0.03, 0.06, 0.60)),
        ));
        match self {
            Self::Ledger(..) => overlay.insert(ui::LedgerModalUI),
            Self::Badges(_) => overlay.insert(ui::AchievementModalUI),
            Self::Leaders(..) => overlay.insert(ui::LeaderboardModalUI),
        };
        let (title, icon, tint, width) = self.meta();
        overlay.with_children(|p| {
            p.spawn((
                Node {
                    width: px(width),
                    max_width: percent(94),
                    max_height: percent(91),
                    padding: UiRect::all(px(28)),
                    border: UiRect::all(px(1)),
                    ..col(18.)
                },
                BorderRadius::all(px(18)),
                BorderColor::all(LINE),
                BackgroundColor(INK),
                BoxShadow::new(Color::BLACK.with_alpha(0.42), px(0), px(12), px(0), px(42)),
            ))
            .with_children(|p| {
                p.spawn(Node {
                    border: UiRect::bottom(px(1)),
                    padding: UiRect::bottom(px(18)),
                    ..row(14.)
                })
                .insert(BorderColor::all(LINE))
                .with_children(|p| {
                    p.spawn((
                        ImageNode::new(server.load(format!("kw://v2/art/icons/{icon}.png")))
                            .with_color(tint),
                        Node {
                            width: px(29),
                            height: px(29),
                            ..default()
                        },
                    ));
                    p.spawn((face.text(title, 30., PAPER), fill()));
                    p.spawn(face.text("Esc", 14., BODY));
                    let close = ButtonKind::Close;
                    match self {
                        Self::Ledger(..) => face.button(p, close, "×", ui::LedgerCloseButton),
                        Self::Badges(_) => face.button(p, close, "×", ui::AchievementCloseButton),
                        Self::Leaders(..) => face.button(p, close, "×", ui::LeaderboardCloseButton),
                    }
                });
                body(p, &face);
            });
        });
        overlay.insert(self);
    }
}

#[allow(clippy::too_many_arguments)]
fn render(
    mut commands: Commands,
    server: Res<AssetServer>,
    ledger: Res<ui::LedgerModalState>,
    badges: Res<ui::AchievementModalState>,
    leaders: Res<ui::LeaderboardModalState>,
    current: Query<(Entity, &Sheet)>,
    buttons: Query<(&Interaction, &ButtonKind), Changed<Interaction>>,
    game: Res<GameState>,
    awards: Res<AchievementState>,
    images: Res<ImageAssets>,
    data: Res<LeaderboardData>,
    service: Option<Res<SupabaseConfig>>,
    time: Res<Time>,
) {
    let panel = current.iter().next();
    let previous = panel.map(|(_, state)| state);
    if ledger.is_open {
        // Offset zero follows the newest activity. Stay anchored on older
        // transactions even if another payment arrives while reading.
        let count = game.ledger.transaction_count();
        let mut offset = match previous {
            Some(Sheet::Ledger(LedgerTab::Journal, old, start))
                if ledger.active_tab == LedgerTab::Journal && *start > 0 =>
            {
                start.saturating_add(count.saturating_sub(*old))
            }
            _ => 0,
        };
        for (interaction, kind) in &buttons {
            if *interaction != Interaction::Pressed {
                continue;
            }
            match kind {
                ButtonKind::Newer => offset = offset.saturating_sub(PAGE),
                ButtonKind::Older if offset + PAGE < count => offset += PAGE,
                _ => {}
            }
        }
        let view = Sheet::Ledger(ledger.active_tab, count, offset);
        if previous == Some(&view) {
            return;
        }
        if let Some((entity, _)) = panel {
            commands.entity(entity).try_despawn();
        }
        view.frame(&mut commands, &server, |p, ui| {
            p.spawn(row(8.)).with_children(|p| {
                for (tab, title) in [
                    (LedgerTab::Journal, "Journal"),
                    (LedgerTab::Balances, "Balances"),
                ] {
                    ui.button(
                        p,
                        ButtonKind::Tab(ledger.active_tab == tab),
                        title,
                        ui::LedgerTabButton { tab },
                    );
                }
                p.spawn(fill());
                p.spawn(ui.text("Cash on hand", 15., BODY));
                p.spawn(ui.text(usd(game.ledger.cash_balance()), 21., PAPER));
            });
            match ledger.active_tab {
                LedgerTab::Journal => journal(p, ui, &game.ledger, offset),
                LedgerTab::Balances => balances(p, ui, &game.ledger),
            }
        });
    } else if badges.is_open {
        let view = Sheet::Badges(awards.unlocked_count());
        if previous == Some(&view) {
            return;
        }
        if let Some((entity, _)) = panel {
            commands.entity(entity).try_despawn();
        }
        view.frame(&mut commands, &server, |p, ui| {
            achievements(p, ui, &awards, &images)
        });
    } else if leaders.is_open {
        let score = game.calculate_cumulative_score();
        let retry = if service.is_some() {
            data.retry_remaining_secs(time.elapsed_secs_f64()).ceil() as u32
        } else {
            0
        };
        let view = Sheet::Leaders(score, retry);
        if previous == Some(&view) && !data.is_changed() {
            return;
        }
        if let Some((entity, _)) = panel {
            commands.entity(entity).try_despawn();
        }
        view.frame(&mut commands, &server, |p, ui| {
            ranking(p, ui, &data, score, retry, service.is_some())
        });
    }
}

fn usd(n: Decimal) -> String {
    let sign = if n.is_sign_negative() && !n.is_zero() {
        "-"
    } else {
        ""
    };
    let raw = format!("{:.2}", n.abs());
    let mut out = format!("{sign}$");
    let stop = raw.find('.').unwrap_or(raw.len());
    for (i, ch) in raw.chars().enumerate() {
        if i > 0 && i < stop && (stop - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

struct Entry<'a> {
    date: String,
    description: &'a str,
    amount: Decimal,
    balance: Decimal,
}

// Work backwards from the cached cash balance, preserving exact cents
// across page breaks. Opening a long game only spawns one page of rows.
fn entries(ledger: &Ledger, offset: usize) -> impl Iterator<Item = Entry<'_>> {
    ledger
        .journal
        .iter()
        .rev()
        .scan(ledger.cash_balance(), |balance, txn| {
            let amount: Decimal = txn
                .postings
                .iter()
                .filter(|post| post.account.as_ref() == Account::Cash.beancount_name())
                .filter_map(|post| post.amount().map(|v| v.number))
                .sum();
            let entry = Entry {
                date: GameClock::ledger_date_label(txn.date),
                description: txn.narration.as_str(),
                amount,
                balance: *balance,
            };
            *balance -= amount;
            Some(entry)
        })
        .skip(offset)
        .take(PAGE)
}

fn transaction(
    p: &mut ChildSpawnerCommands,
    ui: &Face,
    row_data: [&str; 4],
    tint: Color,
    header: bool,
) {
    p.spawn((
        Node {
            min_height: px(38),
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::bottom(px(1)),
            ..row(16.)
        },
        BorderColor::all(LINE),
        BackgroundColor(if header { RAISED } else { INK }),
    ))
    .with_children(|p| {
        for (i, label) in row_data.into_iter().enumerate() {
            let align = if i > 1 { Justify::Right } else { Justify::Left };
            let color = if header || i == 0 {
                BODY
            } else if i == 2 {
                tint
            } else {
                PAPER
            };
            let cell = match i {
                1 => fill(),
                _ => Node {
                    width: px(if i == 0 { 68 } else { 134 }),
                    flex_shrink: 0.,
                    ..default()
                },
            };
            p.spawn((
                ui.text(label, if header { 14. } else { 16. }, color),
                cell,
                TextLayout::new_with_justify(align),
            ));
        }
    });
}

fn journal(p: &mut ChildSpawnerCommands, ui: &Face, ledger: &Ledger, offset: usize) {
    let count = ledger.transaction_count();
    p.spawn(col(0.)).with_children(|p| {
        transaction(
            p,
            ui,
            ["Date", "Description", "Amount", "Balance"],
            BODY,
            true,
        );
    });
    scroll(p, 0., |p| {
        if count == 0 {
            p.spawn(ui.text("No transactions yet.", 16., BODY));
        }
        for item in entries(ledger, offset) {
            transaction(
                p,
                ui,
                [
                    &item.date,
                    item.description,
                    &usd(item.amount),
                    &usd(item.balance),
                ],
                if item.amount.is_sign_negative() {
                    RED
                } else {
                    MINT
                },
                false,
            );
        }
    });
    if count == 0 {
        return;
    }
    p.spawn(row(10.)).with_children(|p| {
        let shown = if count == 1 {
            "1 transaction".to_owned()
        } else if count <= PAGE {
            format!("{count} transactions   ·   Newest first")
        } else {
            format!(
                "{}–{} of {count} transactions   ·   Newest first",
                offset + 1,
                (offset + PAGE).min(count)
            )
        };
        p.spawn((ui.text(shown, 15., BODY), fill()));
        if offset > 0 {
            ui.button(p, ButtonKind::Newer, "Newer", ());
        }
        if offset + PAGE < count {
            ui.button(p, ButtonKind::Older, "Older", ());
        }
    });
}

fn balances(p: &mut ChildSpawnerCommands, ui: &Face, ledger: &Ledger) {
    scroll(p, 3., |p| {
        for (section, accounts) in [
            ("Assets", &[Account::Cash, Account::Equipment][..]),
            ("Income", Account::ALL_INCOME),
            ("Expenses", Account::ALL_EXPENSES),
        ] {
            p.spawn((
                ui.text(section, 18., GOLD),
                Node {
                    margin: UiRect::vertical(px(6)),
                    ..default()
                },
            ));
            let mut any = false;
            for &account in accounts {
                let value = ledger.account_balance(account);
                let expense = account.expense_category().is_some();
                if (account.is_income() || expense) && value.is_zero() {
                    continue;
                }
                let signed = if account.is_income() || expense {
                    -value
                } else {
                    value
                };
                let tone = if signed.is_sign_negative() {
                    RED
                } else if account.is_income() || account.is_contra() {
                    MINT
                } else {
                    PAPER
                };
                p.spawn((
                    Node {
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::axes(px(14), px(7)),
                        ..row(10.)
                    },
                    BackgroundColor(RAISED),
                    BorderRadius::all(px(6)),
                ))
                .with_children(|p| {
                    p.spawn(ui.text(account.display_label(), 16., BODY));
                    p.spawn(ui.text(usd(signed), 16., tone));
                });
                any = true;
            }
            if !any {
                p.spawn(ui.text("No activity yet.", 15., BODY));
            }
        }
    });
    let (message, tint) = if ledger.is_balanced() {
        ("Balanced   ·   Debits equal credits", MINT)
    } else {
        ("Debits and credits do not match", RED)
    };
    p.spawn(ui.text(message, 16., tint));
}

fn achievements(
    p: &mut ChildSpawnerCommands,
    ui: &Face,
    awards: &AchievementState,
    images: &ImageAssets,
) {
    p.spawn(row(18.)).with_children(|p| {
        p.spawn(ui.text(
            format!(
                "{} of {} badges earned",
                awards.unlocked_count(),
                awards.total_count()
            ),
            18.,
            PAPER,
        ));
        p.spawn(fill())
            .with_children(|p| ui.bar(p, awards.progress(), MINT));
    });
    scroll(p, 3., |p| {
        for (tier, kinds) in AchievementKind::by_tier() {
            let (icon, tone) = match tier {
                AchievementTier::Bronze => {
                    (&images.icon_medal_bronze, Color::srgb_u8(239, 167, 113))
                }
                AchievementTier::Silver => (&images.icon_medal_silver, BODY),
                AchievementTier::Gold => (&images.icon_medal_gold, GOLD),
            };
            let earned = kinds
                .iter()
                .filter(|&&kind| awards.is_unlocked(kind))
                .count();
            p.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                margin: UiRect::new(px(0), px(0), px(5), px(3)),
                ..row(10.)
            })
            .with_children(|p| {
                p.spawn(ui.text(tier.label(), 14., tone));
                p.spawn(ui.text(format!("{earned} / {}", kinds.len()), 14., tone));
            });
            for kind in kinds {
                let won = awards.is_unlocked(kind);
                p.spawn((
                    Node {
                        padding: UiRect::axes(px(13), px(6)),
                        ..row(14.)
                    },
                    BackgroundColor(if won {
                        Color::srgb_u8(17, 49, 54)
                    } else {
                        RAISED
                    }),
                    BorderRadius::all(px(8)),
                ))
                .with_children(|p| {
                    p.spawn((
                        ImageNode::new(icon.clone()).with_color(if won {
                            Color::WHITE
                        } else {
                            BODY.with_alpha(0.53)
                        }),
                        Node {
                            width: px(32),
                            height: px(32),
                            flex_shrink: 0.,
                            ..default()
                        },
                    ));
                    p.spawn(Node {
                        width: percent(36),
                        ..col(1.)
                    })
                    .with_children(|p| {
                        p.spawn(ui.text(kind.name(), 17., PAPER));
                        p.spawn(ui.text(
                            kind.quote(),
                            13.,
                            if won {
                                MINT
                            } else {
                                Color::srgb_u8(161, 179, 202)
                            },
                        ));
                    });
                    p.spawn((ui.text(kind.description(), 15., BODY), fill()));
                    let (status, color) = if won {
                        ("Earned", MINT)
                    } else {
                        ("Locked", BODY)
                    };
                    p.spawn((
                        ui.text(status, 14., color),
                        Node {
                            width: px(57),
                            flex_shrink: 0.,
                            ..default()
                        },
                        TextLayout::new_with_justify(Justify::Right),
                    ));
                });
            }
        }
    });
}

fn ranking(
    p: &mut ChildSpawnerCommands,
    ui: &Face,
    data: &LeaderboardData,
    score: i64,
    retry: u32,
    online: bool,
) {
    ui.heading(
        p,
        "Your score",
        &usd(score.into()),
        if score < 0 { RED } else { MINT },
    );
    let note = if !online {
        "Online rankings are unavailable in this session. Your local score still updates at day end."
    } else {
        "Your score is the sum of daily operating profits, submitted at the end of each day."
    };
    p.spawn(ui.text(note, 15., BODY));
    if online && data.is_loading {
        p.spawn(ui.text("Loading rankings…", 16., BODY));
    }
    if online && let Some(message) = &data.error {
        let retry_info = if retry > 0 {
            format!("   ·   Retrying in {retry}s")
        } else {
            String::new()
        };
        p.spawn(ui.text(format!("{message}{retry_info}"), 15., GOLD));
    }
    let Some(leader) = data.entries.first() else {
        if online && !data.is_loading && data.error.is_none() {
            p.spawn(ui.text("No scores yet.", 16., BODY));
        }
        return;
    };
    let min = data
        .entries
        .iter()
        .map(|entry| entry.score)
        .min()
        .unwrap_or(leader.score);
    scroll(p, 6., |p| {
        for (i, entry) in data.entries.iter().enumerate() {
            let tone = match i {
                0 => GOLD,
                1 => PAPER,
                2 => Color::srgb_u8(240, 170, 115),
                _ => BODY,
            };
            let progress = ui::leaderboard_progress_fraction(entry.score, leader.score, min);
            p.spawn((
                Node {
                    padding: UiRect::axes(px(15), px(10)),
                    ..row(16.)
                },
                BackgroundColor(RAISED),
                BorderRadius::all(px(8)),
            ))
            .with_children(|p| {
                p.spawn((
                    ui.text(format!("#{}", i + 1), 17., tone),
                    Node {
                        width: px(42),
                        ..default()
                    },
                ));
                p.spawn((ui.text(&entry.player_name, 17., PAPER), fill()));
                p.spawn(Node {
                    width: px(120),
                    ..default()
                })
                .with_children(|p| ui.bar(p, progress, tone));
                p.spawn((
                    ui.text(
                        usd(entry.score.into()),
                        17.,
                        if entry.score < 0 { RED } else { MINT },
                    ),
                    Node {
                        width: px(160),
                        ..default()
                    },
                    TextLayout::new_with_justify(Justify::Right),
                ));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_page_retains_cents_and_running_cash() {
        let mut ledger = Ledger::with_opening_balance(1234.);
        ledger.record_expense(0.21, Account::Energy, "Meter");
        for _ in 0..PAGE {
            ledger.record_revenue(0.09, Account::Charging, "Session");
        }
        let latest = entries(&ledger, 0).collect::<Vec<_>>();
        assert_eq!(latest.len(), PAGE);
        assert_eq!(usd(latest[0].balance), "$1,234.87");
        let older = entries(&ledger, PAGE).collect::<Vec<_>>();
        assert_eq!(older.len(), 2);
        assert_eq!(older[0].description, "Meter");
        assert_eq!(usd(older[0].amount), "-$0.21");
        assert_eq!(usd(older[0].balance), "$1,233.79");
        assert_eq!(usd(older[1].balance), "$1,234.00");
        assert!(entries(&ledger, PAGE * 2).next().is_none());
    }

    #[test]
    fn escape_dismisses_an_open_sheet_once_then_reaches_pause() {
        let mut app = App::new();
        app.init_resource::<ui::LedgerModalState>()
            .init_resource::<ui::LeaderboardModalState>()
            .init_resource::<ui::AchievementModalState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(State::new(AppState::Playing))
            .add_systems(Update, keys);
        for i in 0..4 {
            let world = app.world_mut();
            match i {
                0 => world.resource_mut::<ui::LedgerModalState>().toggle(),
                1 => world.resource_mut::<ui::AchievementModalState>().open(),
                2 => world.resource_mut::<ui::LeaderboardModalState>().open(),
                _ => (),
            }
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Escape);
            app.update();
            let world = app.world_mut();
            assert!(!world.resource::<ui::LedgerModalState>().is_open);
            assert!(!world.resource::<ui::AchievementModalState>().is_open);
            assert!(!world.resource::<ui::LeaderboardModalState>().is_open);
            let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
            assert_eq!(keys.just_pressed(KeyCode::Escape), i == 3);
            keys.release(KeyCode::Escape);
        }
    }
}
