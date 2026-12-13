//! Review recent events or inspect a collectible without leaving the lot.
//! A history row never carries a mutable station action.
use super::*;
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Component, Clone, Copy)]
pub(in crate::live) struct Open(pub RecordsPage);

#[derive(Component)]
pub(super) struct Unread;

#[derive(Component)]
pub(super) struct Tile(Color);

fn icon(server: &AssetServer, name: &str, size: f32, colour: Color) -> impl Bundle {
    (
        ImageNode::new(server.load(format!("kw://v2/art/icons/{name}.png"))).with_color(colour),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn medal(server: &AssetServer, kind: AchievementKind, size: f32, earned: bool) -> impl Bundle {
    (
        ImageNode::new(server.load(format!("kw://v2/art/awards/{}.png", kind.badge()))).with_color(
            if earned {
                Color::WHITE
            } else {
                Color::srgba(0.74, 0.82, 0.94, 0.65)
            },
        ),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    )
}

pub(in crate::live) fn bell(row: &mut ChildSpawnerCommands, server: &AssetServer) {
    row.spawn((
        Button,
        Name::new("Notifications"),
        Open(RecordsPage::Notifications),
        Tile(Color::NONE),
        Node {
            border_radius: BorderRadius::all(px(9)),
            width: px(40),
            height: px(40),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        BackgroundColor(Color::NONE),
    ))
    .with_children(|p| {
        p.spawn(icon(server, "bell", 25., PAPER));
        p.spawn((
            Unread,
            Pickable::IGNORE,
            Node {
                border_radius: BorderRadius::MAX,
                display: Display::None,
                position_type: PositionType::Absolute,
                top: px(4),
                right: px(5),
                width: px(12),
                height: px(12),
                border: UiRect::all(px(2)),
                ..default()
            },
            BackgroundColor(GOLD),
            BorderColor::all(INK),
        ));
    });
}

pub(super) fn switch_page(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    server: &AssetServer,
    page: RecordsPage,
) {
    let (name, glyph, to, colour) = if page == RecordsPage::Notifications {
        ("Achievements", "trophy", RecordsPage::Collection, GOLD)
    } else {
        ("Notifications", "bell", RecordsPage::Notifications, MINT)
    };
    p.spawn((
        Button,
        Open(to),
        Name::new(name),
        Tile(RAISED),
        Node {
            border_radius: BorderRadius::all(px(9)),
            height: px(38),
            column_gap: px(7),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(14)),
            ..default()
        },
        BackgroundColor(RAISED),
    ))
    .with_children(|p| {
        p.spawn(icon(server, glyph, 20., colour));
        p.spawn(face.text(name, 15., PAPER));
    });
}

pub(super) fn navigate(
    pressed: Query<(&Interaction, &Open), Changed<Interaction>>,
    mut state: ResMut<ui::AchievementModalState>,
    mut feed: Query<&mut NoticeHistory>,
    mut dots: Query<&mut Node, With<Unread>>,
) {
    for (interaction, target) in &pressed {
        if *interaction == Interaction::Pressed {
            state.show(target.0);
        }
    }
    let unread = feed.single_mut().is_ok_and(|mut feed| {
        if state.is_open && state.page == RecordsPage::Notifications && feed.unread() > 0 {
            feed.read_all();
        }
        feed.unread() > 0
    });
    let display = if unread { Display::Flex } else { Display::None };
    for mut n in &mut dots {
        if n.display != display {
            n.display = display;
        }
    }
}

pub(super) fn highlight(
    mut buttons: Query<(&Interaction, &Tile, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (interaction, Tile(base), mut bg) in &mut buttons {
        bg.0 = match interaction {
            Interaction::Pressed => base.mix(&MINT, 0.22),
            Interaction::Hovered => base.mix(&PAPER, 0.1),
            Interaction::None => *base,
        }
    }
}

fn tier(kind: AchievementKind) -> Color {
    match kind.tier() {
        AchievementTier::Bronze => Color::srgb_u8(255, 179, 126),
        AchievementTier::Silver => Color::srgb_u8(186, 218, 246),
        AchievementTier::Gold => GOLD,
    }
}

fn tint(kind: AchievementKind) -> Color {
    use AchievementKind::*;
    match kind {
        PlugAndPlay | HamsterWheelTech => MINT,
        LemonadeStand | TheGoldenBean => GOLD,
        PowerBaron | MadScientist => Color::srgb_u8(194, 159, 255),
        DinosaurTears | OopsTooManyPlugs => RED,
        FleetPerfection | OnePointTwentyOneGigawatts => Color::srgb_u8(107, 193, 255),
    }
}

fn selected(
    page: RecordsPage,
    badges: &AchievementState,
    log: Option<&NoticeHistory>,
) -> AchievementKind {
    if let RecordsPage::Badge(kind) = page {
        return kind;
    }
    log.and_then(|log| log.recent().iter().find_map(|e| e.kind.badge()))
        .or_else(|| {
            AchievementKind::ALL
                .iter()
                .copied()
                .find(|&k| !badges.is_unlocked(k) && k != AchievementKind::DinosaurTears)
        })
        .unwrap_or(AchievementKind::PlugAndPlay)
}

fn metric(kind: AchievementKind, progress: AchievementProgress) -> Option<(f32, String)> {
    let AchievementProgress::Count(value, goal) = progress else {
        return None;
    };
    let current = value.max(0.).min(goal as f32);
    let whole = current.floor() as u32;
    let text = match kind {
        AchievementKind::LemonadeStand => format!("${whole} / ${goal}"),
        AchievementKind::OnePointTwentyOneGigawatts => format!("{whole} / 1,000 kWh"),
        AchievementKind::PowerBaron => format!("{whole} / {goal} station types"),
        AchievementKind::FleetPerfection => format!("{whole} / {goal} charges"),
        _ => format!("{whole} / {goal} session"),
    };
    Some((current / goal as f32, text))
}

#[derive(Component)]
pub(super) struct ProgressFill;
#[derive(Component)]
pub(super) struct ProgressValue(AchievementKind);

// The company keeps operating while this sheet is open. Change only the
// selected goal's readout so the player keeps their scroll and hover state.
pub(super) fn update_progress(
    game: Res<GameState>,
    sites: Res<MultiSiteManager>,
    mut text: Query<(&ProgressValue, &mut Text)>,
    mut fill: Query<&mut Node, With<ProgressFill>>,
) {
    let Ok((ProgressValue(kind), mut label)) = text.single_mut() else {
        return;
    };
    let ctx = AchievementContext {
        game_state: &game,
        multi_site: &sites,
    };
    if let Some((fraction, current)) = metric(*kind, kind.progress(&ctx)) {
        if **label != current {
            **label = current;
        }
        if let Ok(mut node) = fill.single_mut() {
            let width = percent(fraction * 100.);
            if node.width != width {
                node.width = width;
            }
        }
    }
}

fn feature(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    server: &AssetServer,
    kind: AchievementKind,
    earned: bool,
    context: &AchievementContext,
) {
    let accent = tint(kind);
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(15)),
            padding: UiRect::axes(px(20), px(13)),
            border: UiRect::all(px(1)),
            ..row(21.)
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::new(INK.mix(&accent, 0.22), percent(0)),
            ColorStop::new(RAISED, percent(61)),
        ])),
        BorderColor::all(LINE.mix(&accent, 0.25)),
    ))
    .with_children(|p| {
        p.spawn(medal(server, kind, 138., true));
        p.spawn(col_grow(7.)).with_children(|info| {
            info.spawn(row(7.)).with_children(|r| {
                let (mark, status, colour) = if earned {
                    ("check", "EARNED", MINT)
                } else {
                    ("lock", "LOCKED", BODY)
                };
                r.spawn(icon(server, mark, 18., colour));
                r.spawn(face.text(status, 13., colour));
                r.spawn(face.text("·", 15., BODY));
                r.spawn(face.text(kind.tier().short_label().to_uppercase(), 13., tier(kind)));
            });
            info.spawn(face.text(kind.name(), 28., PAPER));
            info.spawn(face.text(
                if earned {
                    kind.earned()
                } else {
                    kind.description()
                },
                17.,
                PAPER,
            ));
            if earned {
                info.spawn(face.text(kind.quote(), 15., BODY));
            } else if let Some((fraction, label)) = metric(kind, kind.progress(context)) {
                info.spawn(row(13.)).with_children(|r| {
                    r.spawn(Node {
                        width: percent(46),
                        ..default()
                    })
                    .with_children(|p| face.bar(p, fraction, accent, ProgressFill));
                    r.spawn((face.text(label, 15., BODY), ProgressValue(kind)));
                });
            }
        });
    });
}

fn col_grow(gap: f32) -> Node {
    Node {
        flex_grow: 1.,
        flex_basis: px(0.),
        min_width: px(0),
        ..col(gap)
    }
}

pub(super) fn collection(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    server: &AssetServer,
    badges: &AchievementState,
    page: RecordsPage,
    history: Option<&NoticeHistory>,
    context: &AchievementContext,
) {
    let selected = selected(page, badges, history);
    scroll(p, 15., |p| {
        feature(
            p,
            face,
            server,
            selected,
            badges.is_unlocked(selected),
            context,
        );
        p.spawn(row(14.)).with_children(|r| {
            r.spawn(face.text("Collection", 19., PAPER));
            r.spawn(fill())
                .with_children(|p| face.bar(p, badges.progress(), MINT, ()));
            r.spawn(face.text(
                format!(
                    "{} / {} earned",
                    badges.unlocked_count(),
                    badges.total_count()
                ),
                16.,
                MINT,
            ));
        });
        for kinds in AchievementKind::ALL.chunks(5) {
            p.spawn(row(11.)).with_children(|r| {
                for &kind in kinds {
                    let earned = badges.is_unlocked(kind);
                    let active = kind == selected;
                    let colour = tint(kind);
                    let bg = if active {
                        INK.mix(&colour, 0.16)
                    } else if earned {
                        INK.mix(&colour, 0.074)
                    } else {
                        RAISED
                    };
                    r.spawn((
                        Button,
                        Open(RecordsPage::Badge(kind)),
                        Name::new(kind.name()),
                        Tile(bg),
                        Node {
                            border_radius: BorderRadius::all(px(13)),
                            height: px(158),
                            padding: UiRect::axes(px(4), px(9)),
                            border: UiRect::all(px(2)),
                            align_items: AlignItems::Center,
                            ..col_grow(4.)
                        },
                        BorderColor::all(if active { colour } else { Color::NONE }),
                        BackgroundColor(bg),
                    ))
                    .with_children(|card| {
                        card.spawn(medal(server, kind, 94., earned));
                        card.spawn((
                            face.text(
                                kind.name(),
                                15.5,
                                if active || earned { PAPER } else { BODY },
                            ),
                            TextLayout::default().with_justify(Justify::Center),
                        ));
                        let (mark, shade) = if earned {
                            ("check", MINT)
                        } else {
                            ("lock", BODY.with_alpha(0.67))
                        };
                        card.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                top: px(6),
                                right: px(6),
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(icon(server, mark, 18., shade));
                    });
                }
            });
        }
    });
}

pub(super) fn notifications(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    server: &AssetServer,
    log: Option<&NoticeHistory>,
) {
    let Some(log) = log.filter(|h| !h.recent().is_empty()) else {
        p.spawn(Node {
            padding: UiRect::vertical(px(50)),
            align_items: AlignItems::Center,
            ..col(12.)
        })
        .with_children(|p| {
            p.spawn(icon(server, "bell", 44., MINT));
            p.spawn(face.text("All caught up", 24., PAPER));
            p.spawn(face.text(
                "Station alerts, tips and new achievements will appear here as you play.",
                16.,
                BODY,
            ));
        });
        return;
    };
    p.spawn(face.text("Recent activity this session", 16., BODY));
    scroll(p, 8., |p| {
        for notice in log.recent() {
            let accent = notice.kind.accent();
            let mut line = p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(11)),
                    padding: UiRect::axes(px(16), px(13)),
                    ..row(13.)
                },
                BackgroundColor(RAISED),
            ));
            if let Some(award) = notice.kind.badge() {
                line.insert((
                    Button,
                    Tile(RAISED),
                    Open(RecordsPage::Badge(award)),
                    Name::new(award.name()),
                ));
            }
            line.with_children(|line| {
                if let Some(award) = notice.kind.badge() {
                    line.spawn(medal(server, award, 50., true));
                } else {
                    line.spawn((
                        Node {
                            border_radius: BorderRadius::all(px(12)),
                            width: px(50),
                            height: px(50),
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::Center,
                            flex_shrink: 0.,
                            ..default()
                        },
                        BackgroundColor(accent.with_alpha(0.08)),
                        Pickable::IGNORE,
                    ))
                    .with_child(icon(server, notice.kind.icon(), 28., accent));
                }
                line.spawn((col_grow(4.), Pickable::IGNORE))
                    .with_children(|p| {
                        p.spawn((row(8.), Pickable::IGNORE)).with_children(|meta| {
                            meta.spawn(face.text(notice.kind.label().to_uppercase(), 12., accent));
                            let site = notice.station.as_deref().unwrap_or("");
                            meta.spawn((face.text(site, 13., BODY), fill()));
                            meta.spawn(face.text(
                                format!("Day {}   ·   {}", notice.day, notice.when),
                                13.,
                                BODY,
                            ));
                        });
                        if !notice.title.is_empty() {
                            p.spawn(face.text(&notice.title, 18., PAPER));
                        }
                        if !notice.detail.is_empty() {
                            p.spawn(face.text(&notice.detail, 15., BODY));
                        }
                    });
                if notice.kind.badge().is_some() {
                    line.spawn(icon(server, "next", 20., GOLD));
                }
            });
        }
    });
}
