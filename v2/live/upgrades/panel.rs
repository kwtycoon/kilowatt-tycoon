use super::super::hud::PhotoCrop;
use super::*;
use bevy::ui::FocusPolicy;
use deck::money;
use kilowatt_tycoon::ui::input::{Button, Interaction};
use std::collections::HashMap;

const NIGHT: Color = Color::srgb_u8(10, 21, 35);
const TILE: Color = Color::srgb_u8(23, 38, 56);
const HOVER: Color = Color::srgb_u8(39, 60, 83);
const LINE: Color = Color::srgb_u8(52, 74, 97);
const DIM: Color = Color::srgb_u8(177, 196, 216);
const PAPER: Color = Color::srgb_u8(242, 247, 253);
const MINT: Color = Color::srgb_u8(116, 233, 176);
const GOLD: Color = Color::srgb_u8(255, 202, 79);
const ORANGE: Color = Color::srgb_u8(255, 152, 125);

#[derive(Resource)]
pub(super) struct Art {
    font: Handle<Font>,
    icons: HashMap<&'static str, Handle<Image>>,
    server: AssetServer,
}

pub(super) fn load(mut commands: Commands, server: Res<AssetServer>) {
    let icons = [
        "growth", "battery", "wrench", "shield", "close", "upgrade", "check", "clock", "lock",
        "next", "prev", "down",
    ]
    .into_iter()
    .map(|key| (key, server.load(format!("kw://v2/art/icons/{key}.png"))))
    .collect();
    commands.insert_resource(Art {
        font: server.load("kw://v2/art/Lato-Bold.ttf"),
        icons,
        server: server.clone(),
    });
}

impl Art {
    // Only fetch the open group's banners. Selecting a card reuses its handle.
    fn photo(&self, offer: &Offer) -> ImageNode {
        ImageNode::new(
            self.server
                .load(format!("kw://v2/art/upgrades/{}.jpg", offer.art)),
        )
    }

    fn label(&self, text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(text),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }
    fn icon(&self, name: &str, size: f32, color: Color) -> impl Bundle {
        self.picture(&self.icons[name], size, color)
    }
    fn picture(&self, handle: &Handle<Image>, size: f32, color: Color) -> impl Bundle {
        (
            ImageNode::new(handle.clone()).with_color(color),
            Node {
                width: px(size),
                height: px(size),
                flex_shrink: 0.,
                ..default()
            },
            Pickable::IGNORE,
        )
    }
}

#[derive(Component)]
pub(super) enum Live {
    Balance(f32),
    Shortfall(f32),
    Remaining,
}

#[derive(Component)]
pub(super) enum Style {
    Normal,
    Quiet,
    Main,
    Secondary,
    Link,
}

/// A hint may outlive a site switch or a change of renderer.
#[derive(Component)]
pub(super) struct Advice {
    site: SiteId,
    upgrade: UpgradeId,
    dismiss_tip: bool,
}

fn row(h: f32, gap: f32) -> Node {
    Node {
        height: px(h),
        align_items: AlignItems::Center,
        column_gap: px(gap),
        flex_shrink: 0.,
        ..default()
    }
}

fn column(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(gap),
        ..default()
    }
}

fn section(group: Group) -> (&'static str, &'static str, &'static str) {
    match group {
        Group::Demand => (
            "Demand & pricing",
            "Attract drivers and adjust rates",
            "growth",
        ),
        Group::Power => ("Power", "Protect the grid and manage storage", "battery"),
        Group::Maintenance => ("Maintenance", "Find faults and speed up repairs", "wrench"),
        Group::Security => ("Security", "Block hacks and stop attacks", "shield"),
    }
}

fn fill() -> Node {
    Node {
        width: percent(100),
        ..default()
    }
}

pub(super) fn spawn(commands: &mut Commands, art: &Art, page: &Page, site: &SiteState) {
    // Match the other station drawers. Keep the rest of the site visible,
    // and expose at most one category or a single purchase confirmation.
    commands
        .spawn((
            Gallery,
            Sheet,
            Name::new("Station upgrades"),
            GlobalZIndex(405),
            Node {
                border_radius: BorderRadius::all(px(15)),
                position_type: PositionType::Absolute,
                top: px(84),
                left: px(16),
                width: px(380),
                padding: UiRect::all(px(14)),
                border: UiRect::all(px(1)),
                ..column(6.)
            },
            FocusPolicy::Block,
            Interaction::None,
            BackgroundColor(NIGHT),
            BorderColor::all(LINE),
            BoxShadow::new(Color::BLACK.with_alpha(0.35), px(0), px(5), px(2), px(14)),
        ))
        .with_children(|drawer| {
            drawer
                .spawn(Node {
                    width: percent(100),
                    justify_content: JustifyContent::SpaceBetween,
                    ..row(40., 4.)
                })
                .with_children(|bar| {
                    if page.focus.is_some() {
                        bar.spawn((
                            Button,
                            Control::Back,
                            Name::new("Back to upgrades"),
                            Style::Quiet,
                            Node {
                                border_radius: BorderRadius::all(px(8)),
                                padding: UiRect::horizontal(px(7)),
                                ..row(36., 6.)
                            },
                        ))
                        .with_children(|button| {
                            button.spawn(art.icon("prev", 17., DIM));
                            button.spawn(art.label("Upgrades", 17., PAPER));
                        });
                    } else {
                        bar.spawn((
                            art.label("Upgrades", 23., PAPER),
                            Node {
                                margin: UiRect::left(px(5)),
                                ..default()
                            },
                        ));
                    }
                    if page.focus.is_none() {
                        let installed = page.offers().filter(|&(_, s)| s == Status::Owned).count();
                        if installed > 0 {
                            bar.spawn((
                                art.label(format!("{installed} installed"), 14., MINT),
                                Node {
                                    margin: UiRect {
                                        left: Val::Auto,
                                        right: px(10),
                                        ..default()
                                    },
                                    ..default()
                                },
                            ));
                        }
                    }
                    bar.spawn((
                        Button,
                        Control::Close,
                        Name::new("Close upgrades"),
                        Style::Normal,
                        Node {
                            border_radius: BorderRadius::all(px(9)),
                            width: px(34),
                            justify_content: JustifyContent::Center,
                            ..row(34., 0.)
                        },
                    ))
                    .with_child(art.icon("close", 21., PAPER));
                });
            if let Some(id) = page.focus {
                let index = ALL.iter().position(|&n| n == id).unwrap();
                let mut offer = Offer::for_id(id);
                if page.connected && id == UpgradeId::SmartLoadShedding {
                    offer.tip =
                        "Follow transformer temperature and charging power in the Power report.";
                }
                detail(
                    drawer,
                    art,
                    &offer,
                    page.status[index],
                    site,
                    page.restriction,
                );
                return;
            }
            for group in Group::ALL {
                let mut offers = page
                    .offers()
                    .filter(|&(id, _)| Group::of(id) == group)
                    .peekable();
                if offers.peek().is_none() {
                    continue;
                }
                let expanded = page.group == Some(group);
                let (title, description, icon) = section(group);
                drawer
                    .spawn((
                        Button,
                        Name::new(title),
                        Control::Expand(group),
                        Style::Quiet,
                        Node {
                            border_radius: BorderRadius::all(px(9)),
                            width: percent(100),
                            padding: UiRect::horizontal(px(7)),
                            ..row(if expanded { 48. } else { 62. }, 12.)
                        },
                    ))
                    .with_children(|b| {
                        b.spawn(art.icon(icon, 24., GOLD));
                        b.spawn((
                            Node {
                                flex_grow: 1.,
                                ..column(3.)
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|title_node| {
                            title_node.spawn(art.label(title, 17.5, PAPER));
                            if !expanded {
                                title_node.spawn(art.label(description, 14., DIM));
                            }
                        });
                        b.spawn(art.icon(if expanded { "down" } else { "next" }, 17., DIM));
                    });
                if expanded {
                    for (id, status) in offers {
                        listing(drawer, art, &Offer::for_id(id), status);
                    }
                }
            }
        });
}

/// Focal points are authored on the 1136px masters.
fn thumbnail(id: UpgradeId) -> PhotoCrop {
    use UpgradeId::*;
    let center = match id {
        DemandBoost | OemOptimize => 638.,
        CyberFirewall | AgenticSoc => 694.,
        DynamicPricing | OemDetect => 604.,
        _ => 568.,
    };
    PhotoCrop::new(84. / 76., center / 1136.)
}

fn listing(parent: &mut ChildSpawnerCommands, art: &Art, offer: &Offer, status: Status) {
    let id = offer.id;
    parent
        .spawn((
            Listing,
            Name::new(id.display_name()),
            Button,
            Control::Preview(id),
            Style::Normal,
            Node {
                border_radius: BorderRadius::all(px(11)),
                width: percent(100),
                padding: UiRect::horizontal(px(8)),
                border: UiRect::all(px(1)),
                ..row(94., 12.)
            },
        ))
        .with_children(|card| {
            card.spawn((
                art.photo(offer),
                thumbnail(id),
                Node {
                    border_radius: BorderRadius::all(px(7)),
                    width: px(84),
                    height: px(76),
                    flex_shrink: 0.,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            card.spawn((
                Node {
                    flex_grow: 1.,
                    ..column(5.)
                },
                Pickable::IGNORE,
            ))
            .with_children(|words| {
                words.spawn(art.label(id.display_name(), 16., PAPER));
                words.spawn(art.label(offer.summary, 14., DIM));
                words
                    .spawn((row(22., 8.), Pickable::IGNORE))
                    .with_children(|line| offer_status(line, art, id, status));
            });
        });
}

fn offer_status(line: &mut ChildSpawnerCommands, art: &Art, id: UpgradeId, status: Status) {
    let (icon, text, tint) = match status {
        Status::Owned => (Some("check"), "Installed".to_owned(), MINT),
        Status::Active => (Some("clock"), "Active".to_owned(), MINT),
        other => (
            None,
            money(SiteUpgrades::get_cost(id)),
            match other {
                Status::Unaffordable => ORANGE,
                Status::Locked(_) => DIM,
                _ => GOLD,
            },
        ),
    };
    line.spawn((
        Node {
            border_radius: BorderRadius::all(px(6)),
            padding: UiRect::horizontal(px(7)),
            ..row(22., 4.)
        },
        BackgroundColor(tint.with_alpha(0.13)),
        Pickable::IGNORE,
    ))
    .with_children(|badge| {
        if let Some(icon) = icon {
            badge.spawn(art.icon(icon, 14., tint));
        }
        badge.spawn(art.label(text, 14., tint));
    });
    match status {
        Status::Active => {
            line.spawn((art.label("", 14., MINT), Live::Remaining));
        }
        Status::Available => {
            let term = if id == UpgradeId::DemandBoost {
                "4 game hours"
            } else {
                "Permanent"
            };
            line.spawn(art.label(term, 13.5, DIM));
        }
        Status::Unaffordable => {
            line.spawn((
                art.label("", 13.5, ORANGE),
                Live::Shortfall(SiteUpgrades::get_cost(id)),
            ));
        }
        Status::Locked(required) => {
            line.spawn(art.icon("lock", 13., GOLD));
            line.spawn(art.label(format!("Needs {}", required.display_name()), 13., GOLD));
        }
        Status::Owned => {}
    }
}

fn detail(
    parent: &mut ChildSpawnerCommands,
    art: &Art,
    offer: &Offer,
    status: Status,
    site: &SiteState,
    restriction: Option<&str>,
) {
    let id = offer.id;
    parent.spawn((
        art.photo(offer),
        Node {
            border_radius: BorderRadius::all(px(9)),
            width: percent(100),
            height: px(141),
            flex_shrink: 0.,
            margin: UiRect::top(px(6)),
            ..default()
        },
        Pickable::IGNORE,
    ));
    parent
        .spawn(Node {
            width: percent(100),
            padding: UiRect::axes(px(4), px(10)),
            ..column(12.)
        })
        .with_children(|body| {
            body.spawn((
                Name::new("Reading/Upgrade/Title"),
                art.label(id.display_name(), 22., PAPER),
                fill(),
            ));
            body.spawn((art.label(offer.detail, 16., PAPER), fill()));
            body.spawn((
                Node {
                    border_radius: BorderRadius::all(px(8)),
                    padding: UiRect::axes(px(12), px(10)),
                    width: percent(100),
                    ..column(8.)
                },
                BackgroundColor(TILE),
            ))
            .with_children(|facts| {
                for (key, value) in offer.facts(site) {
                    facts
                        .spawn(Node {
                            width: percent(100),
                            justify_content: JustifyContent::SpaceBetween,
                            ..row(21., 4.)
                        })
                        .with_children(|line| {
                            line.spawn(art.label(key, 15., DIM));
                            line.spawn((
                                Name::new(format!("Reading/Upgrade/{key}")),
                                art.label(value, 16., PAPER),
                            ));
                        });
                }
            });
            match status {
                Status::Locked(prerequisite) => {
                    body.spawn((
                        art.label(
                            format!(
                                "Requires {} first ({}).",
                                prerequisite.display_name(),
                                money(SiteUpgrades::get_cost(prerequisite))
                            ),
                            15.,
                            GOLD,
                        ),
                        fill(),
                    ));
                }
                Status::Available | Status::Unaffordable => {
                    body.spawn((art.label(offer.tip, 15., DIM), fill()));
                }
                _ => {}
            }
        });
    action(parent, art, id, status, site.id, restriction);
}

fn action(
    parent: &mut ChildSpawnerCommands,
    art: &Art,
    id: UpgradeId,
    status: Status,
    site: SiteId,
    restriction: Option<&str>,
) {
    use UpgradeId::*;
    let verb = if id == DemandBoost {
        "Activate"
    } else {
        "Install"
    };
    let cost = SiteUpgrades::get_cost(id);
    let primary =
        matches!(status, Status::Locked(_)) || status == Status::Available && restriction.is_none();
    // A prerequisite opens its own comparison. No button buys a bundle.
    let (label, control, caption) = match status {
        Status::Available => {
            if let Some(reason) = restriction {
                (format!("{reason}   ·   {}", money(cost)), None, "")
            } else {
                (
                    format!("{verb}   ·   {}", money(cost)),
                    Some(Control::Install(id)),
                    "",
                )
            }
        }
        Status::Locked(required) => (
            format!("View {}", required.display_name()),
            Some(Control::Preview(required)),
            "Required first",
        ),
        Status::Active => ("Blitz active".to_owned(), None, ""),
        Status::Owned => {
            let (title, link) = match id {
                OemDetect => ("View Optimize", Control::Preview(OemOptimize)),
                CyberFirewall => ("View Agentic SOC", Control::Preview(AgenticSoc)),
                DynamicPricing => ("Open pricing", Control::Page(Tab::StrategyPricing)),
                AdvancedPowerManagement => ("Power controls", Control::Page(Tab::StrategyPower)),
                Marketing => ("View Demand Blitz", Control::Preview(DemandBoost)),
                SmartLoadShedding => ("Power report", Control::Page(Tab::StatsPower)),
                _ => ("Operations", Control::Page(Tab::StatsOperations)),
            };
            (title.to_owned(), Some(link), "Installed at this station")
        }
        Status::Unaffordable => (format!("Need {}", money(cost)), None, ""),
    };
    let (text, color, live) = match status {
        Status::Available => ("", DIM, Some(Live::Balance(cost))),
        Status::Active => ("", MINT, Some(Live::Remaining)),
        Status::Unaffordable => ("", ORANGE, Some(Live::Shortfall(cost))),
        Status::Owned => (caption, MINT, None),
        Status::Locked(_) => ("", GOLD, None),
    };
    if status != Status::Active {
        let mut b = parent.spawn((
            Node {
                border_radius: BorderRadius::all(px(9)),
                width: percent(100),
                padding: UiRect::horizontal(px(10)),
                justify_content: JustifyContent::Center,
                ..row(46., 5.)
            },
            BackgroundColor(TILE),
        ));
        if let Some(action) = control {
            b.insert((
                Button,
                action,
                if primary {
                    Style::Main
                } else {
                    Style::Secondary
                },
            ));
            if let Control::Install(upgrade_id) = action {
                b.insert((
                    ui::UpgradeButton { upgrade_id },
                    ui::UpgradeStation(site),
                    Name::new(format!("{verb} {}", id.display_name())),
                ));
            } else {
                b.insert(Name::new(label.clone()));
            }
        }
        b.with_child((
            Name::new("Reading/Upgrade/Action"),
            art.label(
                label,
                17.5,
                if primary {
                    NIGHT
                } else if control.is_some() {
                    PAPER
                } else {
                    DIM
                },
            ),
        ));
    }
    if live.is_some() || !text.is_empty() {
        parent
            .spawn(Node {
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..row(28., 6.)
            })
            .with_children(|line| {
                if status == Status::Active {
                    line.spawn(art.icon("clock", 17., MINT));
                }
                let mut reading = line.spawn((
                    Name::new("Reading/Upgrade/Balance"),
                    art.label(text, 15., color),
                ));
                if let Some(live) = live {
                    reading.insert(live);
                }
            });
    }
}

pub(super) fn refresh(
    game: Res<GameState>,
    sites: Res<MultiSiteManager>,
    mut readings: Query<(&Live, &mut Text)>,
) {
    let Some(site) = sites.active_site() else {
        return;
    };
    for (kind, mut text) in &mut readings {
        let value = match *kind {
            Live::Balance(cost) => format!("{} after purchase", money(game.cash - cost)),
            Live::Shortfall(cost) => format!("{} short", money((cost - game.cash).ceil())),
            Live::Remaining => format!(
                "{} remaining",
                site.site_upgrades.demand_boost_time_remaining_display()
            ),
        };
        if **text != value {
            **text = value;
        }
    }
}

/// Reuse the engine's visibility logic for the two locked strategy overlays.
/// The original content and interaction are restored when returning to 2D.
#[derive(Component)]
pub(super) struct Original {
    label: String,
    font: FontSize,
    color: Color,
    background: Color,
    corners: BorderRadius,
}

#[allow(clippy::type_complexity)]
pub(super) fn links(
    mode: Res<ViewMode>,
    mut commands: Commands,
    mut overlays: Query<(
        Entity,
        &Children,
        &ui::UpgradeLock,
        Option<&Original>,
        &mut BackgroundColor,
        &mut Node,
    )>,
    mut labels: Query<(&mut Text, &mut TextFont, &mut TextColor)>,
) {
    for (e, children, lock, saved, mut bg, mut node) in &mut overlays {
        if mode.compact == saved.is_some() {
            continue;
        }
        let Some(&label) = children.first() else {
            continue;
        };
        let Ok((mut text, mut font, mut color)) = labels.get_mut(label) else {
            continue;
        };
        if let Some(original) = saved {
            **text = original.label.clone();
            font.font_size = original.font;
            color.0 = original.color;
            bg.0 = original.background;
            node.border_radius = original.corners;
            commands
                .entity(e)
                .remove::<(Original, Button, Interaction, Control, Style, Name)>();
        } else {
            commands.entity(e).insert((
                Original {
                    label: text.to_string(),
                    font: font.font_size,
                    color: color.0,
                    background: bg.0,
                    corners: node.border_radius,
                },
                Button,
                Name::new(format!("View {}", lock.offer.name)),
                Control::Preview(lock.offer.id),
                Style::Link,
            ));
            node.border_radius = BorderRadius::all(px(8));
            **text = format!(
                "{}  ·  {}\nView {}  ›",
                lock.action,
                money(lock.offer.cost),
                lock.offer.name
            );
            font.font_size = FontSize::Px(14.5);
            color.0 = GOLD;
        }
    }
}

pub(super) fn add_advice(
    mode: Res<ViewMode>,
    mut commands: Commands,
    art: Res<Art>,
    hints: Query<(Entity, &ui::UpgradeHint, Has<ui::TipToast>), Added<ui::UpgradeHint>>,
    sites: Res<MultiSiteManager>,
) {
    use UpgradeId::*;
    for (e, hint, tip) in &hints {
        if mode.connected && !hint.upgrade.available_in_connected_play() {
            continue;
        }
        let Some(site) = sites.get_site(hint.site) else {
            continue;
        };
        let upgrade = match hint.upgrade {
            CyberFirewall if site.site_upgrades.has_cyber_firewall => AgenticSoc,
            id => id,
        };
        commands.entity(e).with_children(|toast| {
            toast
                .spawn((
                    Button,
                    Advice {
                        site: site.id,
                        upgrade,
                        dismiss_tip: tip,
                    },
                    Control::Preview(upgrade),
                    Style::Link,
                    Node {
                        border_radius: BorderRadius::all(px(8)),
                        width: percent(100),
                        justify_content: JustifyContent::Center,
                        ..row(37., 6.)
                    },
                ))
                .with_children(|link| {
                    link.spawn(art.icon("upgrade", 19., GOLD));
                    link.spawn(art.label(format!("View {}", upgrade.display_name()), 15., GOLD));
                    link.spawn(art.icon("next", 16., GOLD));
                });
        });
    }
}

pub(super) fn advice_visibility(
    mut commands: Commands,
    mode: Res<ViewMode>,
    nav: Res<ui::NavigationState>,
    sites: Res<MultiSiteManager>,
    mut hints: Query<(&Advice, &ChildOf, &mut Node, &Interaction)>,
) {
    for (hint, parent, mut node, click) in &mut hints {
        let site = sites.active_site().filter(|s| s.id == hint.site);
        if hint.dismiss_tip && *click == Interaction::Pressed && showing(&mode, &nav) {
            // Only close the tip that was followed. Leave live warnings,
            // achievements and unrelated messages visible.
            commands.entity(parent.parent()).try_despawn();
            continue;
        }
        let show = mode.compact
            && !showing(&mode, &nav)
            && mode.photo.is_none()
            && site.is_some_and(|s| {
                !s.site_upgrades.is_purchased(hint.upgrade)
                    && !(hint.upgrade == UpgradeId::DemandBoost
                        && s.site_upgrades.is_demand_boost_active())
            });
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
}

pub(super) fn highlight(
    mut controls: Query<(&Interaction, &Style, &mut BackgroundColor, &mut BorderColor)>,
) {
    for (state, style, mut bg, mut border) in &mut controls {
        let over = *state != Interaction::None;
        let (fill, edge) = match style {
            Style::Quiet => (if over { TILE } else { Color::NONE }, Color::NONE),
            Style::Normal if over => (HOVER, LINE),
            Style::Normal => (TILE, Color::NONE),
            Style::Main => (if over { GOLD.mix(&PAPER, 0.3) } else { GOLD }, GOLD),
            Style::Secondary | Style::Link => (if over { HOVER } else { LINE }, LINE),
        };
        bg.set_if_neq(BackgroundColor(fill));
        border.set_if_neq(BorderColor::all(edge));
    }
}
