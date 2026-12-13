//! A presentation pass over the original management UI. The game owns all
//! entities, interactions, state, visibility and screen-space layout.
use bevy::{prelude::*, ui::UiSystems};
use kilowatt_tycoon::{
    resources::{BuildTool, ImageAssets},
    ui,
};

const INK: Color = Color::srgb_u8(13, 22, 34);
const PANEL: Color = Color::srgb_u8(19, 31, 47);
const STRIP: Color = Color::srgb_u8(24, 38, 56);
const BUTTON: Color = Color::srgb_u8(37, 55, 76);
const HOVER: Color = Color::srgb_u8(48, 72, 98);
const LINE: Color = Color::srgb_u8(51, 70, 93);
const PAPER: Color = Color::srgb_u8(239, 246, 254);
const DIM: Color = Color::srgb_u8(171, 190, 211);
const MUTED: Color = Color::srgb_u8(130, 147, 168);
const GOLD: Color = Color::srgb_u8(255, 196, 66);
const MINT: Color = Color::srgb_u8(108, 227, 178);
const WARNING: Color = Color::srgb_u8(255, 131, 115);

pub(super) fn install(app: &mut App) {
    let font = app
        .world()
        .resource::<AssetServer>()
        .load("kw://v2/art/Lato-Bold.ttf");
    app.insert_resource(HudFont(font)).add_systems(
        PostUpdate,
        (prepare, palette, controls, captions, clear_sightline)
            .chain()
            .before(UiSystems::Prepare),
    );
}

/// The core projects the bubbles again in Update on every frame. At
/// inspection distances, leave the screen and the handoff unobstructed.
#[allow(clippy::type_complexity)]
fn clear_sightline(
    mode: Res<super::ViewMode>,
    orbit: Single<&super::Orbit>,
    selected: Res<kilowatt_tycoon::resources::SelectedChargerEntity>,
    mut bubbles: Query<&mut Node, Or<(With<ui::SpeechBubble>, With<ui::TechnicianSpeechBubble>)>>,
) {
    if !mode.flat
        && (mode.meter.is_some()
            || mode.follow.enabled
            || (selected.0.is_some() && orbit.distance < 14.))
    {
        for mut node in &mut bubbles {
            node.display = Display::None;
        }
    }
}

#[derive(Resource)]
struct HudFont(Handle<Font>);

#[derive(Component)]
pub(super) struct Managed;
#[derive(Component)]
pub(super) struct Price;
#[derive(Component)]
pub(super) struct Detail;
#[derive(Component)]
pub(super) struct Product;
#[derive(Component)]
struct Notice(Color);

// The projection systems own the bubble position and rely on its 120px
// width. Keep the original anchor for both drivers and technicians.
#[allow(clippy::type_complexity)]
fn captions(
    mut commands: Commands,
    font: Res<HudFont>,
    mut bubbles: Query<
        (
            Entity,
            &mut Node,
            &Children,
            Has<ui::TechnicianSpeechBubble>,
        ),
        Or<(Added<ui::SpeechBubble>, Added<ui::TechnicianSpeechBubble>)>,
    >,
    mut labels: Query<(&mut TextFont, &mut TextColor, &mut TextLayout)>,
) {
    for (entity, mut node, children, tech) in &mut bubbles {
        let accent = if tech { GOLD } else { DIM };
        node.padding = UiRect::axes(px(8.), px(6.));
        node.border = UiRect::all(px(1.));
        commands
            .entity(entity)
            .insert((
                BackgroundColor(INK.with_alpha(0.95)),
                BorderColor::all(accent.with_alpha(0.75)),
                BorderRadius::all(px(9.)),
            ))
            .with_child((
                Node {
                    position_type: PositionType::Absolute,
                    bottom: px(-4.),
                    width: px(7.),
                    height: px(7.),
                    ..default()
                },
                UiTransform::from_rotation(Rot2::degrees(45.)),
                BackgroundColor(accent),
                Pickable::IGNORE,
            ));
        for child in children.iter() {
            if let Ok((mut face, mut text, mut layout)) = labels.get_mut(child) {
                face.font = font.0.clone();
                face.font_size = 12.5;
                text.0 = if tech { GOLD } else { PAPER };
                layout.justify = Justify::Center;
            }
        }
    }
}

fn icon(assets: &AssetServer, name: &str) -> Handle<Image> {
    assets.load(format!("kw://v2/art/icons/{name}.png"))
}

// Style new descendants as they're created, including the rebuilt site and
// navigation tabs. Never touch world labels, other screens or modal dialogs.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn prepare(
    mut commands: Commands,
    assets: Res<AssetServer>,
    font: Res<HudFont>,
    images: Res<ImageAssets>,
    roots: Query<(), Or<(With<ui::HudRoot>, With<ui::ToastContainer>)>>,
    parents: Query<&ChildOf>,
    sidebar: Query<(), With<ui::SidebarRoot>>,
    nav: Query<(), With<ui::TopNavRoot>>,
    sites: Query<(), With<ui::SiteTabsContainer>>,
    toasts: Query<(), With<ui::ToastNotification>>,
    tools: Query<&ui::BuildToolButton>,
    secondary: Query<(), With<ui::SecondaryTabButton>>,
    speed: Query<(), With<ui::SpeedButton>>,
    mut nodes: Query<
        (
            Entity,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut BorderRadius,
            Option<&mut TextFont>,
            Option<&mut Text>,
            Option<&mut ImageNode>,
            Has<Button>,
            Has<ui::BuildToolButtonText>,
            Has<ui::SecondaryTabRow>,
            Has<ui::SiteTab>,
        ),
        Added<Node>,
    >,
) {
    for (
        e,
        mut node,
        mut bg,
        mut edge,
        mut radius,
        typeface,
        text,
        image,
        button,
        tool_text,
        tab_row,
        site,
    ) in &mut nodes
    {
        if !parents.iter_ancestors(e).any(|p| roots.contains(p)) {
            continue;
        }
        commands.entity(e).insert(Managed);
        if sidebar.contains(e) {
            bg.0 = PANEL;
            node.row_gap = px(8.);
            node.padding = UiRect::axes(px(14.), px(12.));
        } else if nav.contains(e) {
            bg.0 = STRIP;
            node.border = UiRect::bottom(px(1.));
            *edge = BorderColor::all(LINE);
        } else if sites.contains(e) {
            bg.0 = INK.with_alpha(0.94);
            node.padding = UiRect::axes(px(14.), px(8.));
            node.column_gap = px(8.);
        } else if bg.0 == Color::srgb(0.1, 0.4, 0.1) {
            bg.0 = INK;
            node.border = UiRect::bottom(px(1.));
            *edge = BorderColor::all(LINE);
        } else if tab_row {
            node.column_gap = px(4.);
            node.margin = UiRect::ZERO;
        } else if toasts.contains(e) {
            let c = bg.0.to_srgba();
            let accent = if c.blue > c.red {
                Color::srgb_u8(112, 192, 255)
            } else if c.red > 0.65 && c.green < 0.5 {
                WARNING
            } else if c.green > c.red {
                MINT
            } else {
                GOLD
            };
            commands.entity(e).insert(Notice(accent));
            node.border = UiRect::left(px(3.));
            node.padding = UiRect::axes(px(14.), px(12.));
            node.width = px(340.);
            bg.0 = PANEL.with_alpha(0.96);
            *radius = BorderRadius::all(px(9.));
        } else if button && bg.0 != Color::NONE {
            *radius = BorderRadius::all(px(7.));
            if let Ok(tool) = tools.get(e) {
                build_row(&mut commands, &assets, &font.0, e, &mut node, tool.tool);
            } else if site {
                node.padding = UiRect::axes(px(14.), px(6.));
                node.border = UiRect::all(px(1.));
            } else if speed.contains(e) {
                node.min_width = px(40.);
                node.height = px(34.);
            } else if secondary.contains(e) {
                node.height = px(35.);
            } else if node.border == UiRect::all(px(2.)) {
                node.border = UiRect::all(px(1.));
            }
        }
        let Some(parent) = parents.get(e).ok().map(ChildOf::parent) else {
            continue;
        };
        if let Some(mut font_style) = typeface {
            font_style.font = font.0.clone();
            if tool_text
                && let Ok(row) = tools.get(parent)
                && let Some(mut text) = text
            {
                let tool = row.tool;
                **text = tool
                    .display_name()
                    .replace("kW", " kW")
                    .replace("kVA", " kVA")
                    .replace("+Ads", "+ Ads");
                if tool.is_charger() {
                    node.margin.bottom = px(19);
                    if tool == BuildTool::ChargerL2 {
                        **text = "Level 2  ·  11.5 kW".into();
                    }
                }
                if tool == BuildTool::Sell {
                    **text = "Sell equipment".into();
                }
                font_style.font_size = if tool.is_charger() { 16.5 } else { 14.5 };
            } else if secondary.contains(parent) {
                font_style.font_size = 13.;
            } else if parents
                .iter_ancestors(e)
                .any(|p| sidebar.contains(p) || sites.contains(p))
            {
                font_style.font_size = match font_style.font_size {
                    f if f <= 10. => 11.5,
                    f if f <= 13. => f + 1.5,
                    f => f,
                };
            } else if parents.iter_ancestors(e).any(|p| nav.contains(p)) {
                font_style.font_size = font_style.font_size.max(14.);
            }
        }
        if let Some(mut image) = image {
            let old = &image.image;
            let replacement = if old == &images.icon_cash {
                if parents.iter_ancestors(e).any(|p| nav.contains(p)) {
                    Some(("coins", PAPER))
                } else {
                    Some(("wallet", MINT))
                }
            } else if old == &images.icon_power {
                Some(("zap", GOLD))
            } else if old == &images.icon_reputation || old == &images.icon_star_filled {
                Some(("star", GOLD))
            } else if old == &images.icon_fault {
                Some(("warning", DIM))
            } else if old == &images.icon_briefcase {
                Some(("pin", PAPER))
            } else if old == &images.icon_ledger {
                Some(("ledger", DIM))
            } else if old == &images.icon_medal_gold {
                Some(("trophy", GOLD))
            } else if old == &images.icon_plug {
                Some(("hammer", GOLD))
            } else if old == &images.icon_dashboard {
                Some(("reports", PAPER))
            } else {
                None
            };
            if let Some((name, tint)) = replacement {
                image.image = icon(&assets, name);
                image.color = tint;
            }
        }
    }
}

// Keep the original button and its label. The product image and price are
// passive children so clicking anywhere in the row selects the same tool.
fn build_row(
    commands: &mut Commands,
    assets: &AssetServer,
    font: &Handle<Font>,
    e: Entity,
    node: &mut Node,
    tool: BuildTool,
) {
    node.height = px(if tool.is_charger() { 64. } else { 39. });
    node.flex_shrink = 0.;
    node.border = UiRect::all(px(1.));
    if tool.cost() == 0 {
        return;
    }
    node.justify_content = JustifyContent::Start;
    node.padding = UiRect::axes(px(14.), px(0.));
    commands.entity(e).with_children(|row| {
        if let Some((model, help)) = super::equipment::catalog(tool) {
            node.padding.left = px(68);
            row.spawn((
                Product,
                ImageNode::new(assets.load(format!("kw://v2/art/charger/unit-{model}.png"))),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(6),
                    width: px(54),
                    height: px(54),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            row.spawn((
                Detail,
                Text::new(help),
                TextColor(DIM),
                TextFont {
                    font: font.clone(),
                    font_size: 13.5,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: px(68),
                    top: px(34),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        }
        let cost = tool.cost();
        let price = if cost % 1000 == 0 {
            format!("${}k", cost / 1000)
        } else {
            format!("${cost}")
        };
        row.spawn((
            Price,
            Text::new(price),
            TextFont {
                font: font.clone(),
                font_size: 15.,
                ..default()
            },
            Node {
                margin: UiRect::left(Val::Auto),
                ..default()
            },
            Pickable::IGNORE,
        ));
    });
}

// Some game labels and controls are recolored each simulation frame. Map
// only known palette entries, leaving warnings, special badges and fades intact.
#[allow(clippy::type_complexity)]
fn palette(
    mut labels: Query<
        (
            &mut TextColor,
            &Text,
            Has<ui::CashLabel>,
            Has<ui::PowerTotalLabel>,
            Has<ui::PlayerScoreLabel>,
            Has<ui::ChargerStatusLabel>,
        ),
        With<Managed>,
    >,
    mut surfaces: Query<
        (&mut BackgroundColor, &mut BorderColor, Option<&Notice>),
        (With<Managed>, Without<Button>, Changed<BackgroundColor>),
    >,
) {
    for (mut color, text, cash, power, score, faults) in &mut labels {
        let c = color.0;
        let tint = if cash {
            if text.starts_with("$-") {
                WARNING
            } else {
                MINT
            }
        } else if score {
            DIM
        } else if power {
            PAPER
        } else if faults {
            if text.starts_with("0/") {
                PAPER
            } else {
                WARNING
            }
        } else if c == Color::srgb(0.7, 0.85, 0.7) || c == Color::srgb(0.6, 0.6, 0.6) {
            DIM
        } else if c == Color::srgb(0.4, 0.4, 0.4) {
            MUTED
        } else if c == Color::srgb(0.9, 0.4, 0.4) || c == Color::srgb(0.9, 0.3, 0.3) {
            WARNING
        } else if c == Color::srgb(0.9, 0.7, 0.4) {
            GOLD
        } else if c == Color::srgb(0.196, 0.804, 0.196)
            || c == Color::srgb(0.4, 0.9, 0.4)
            || c == Color::srgb(0.3, 0.9, 0.3)
            || c == Color::srgb(0.3, 0.8, 0.3)
        {
            MINT
        } else {
            continue;
        };
        color.set_if_neq(TextColor(tint));
    }
    for (mut bg, mut edge, notice) in &mut surfaces {
        if let Some(notice) = notice {
            *edge = BorderColor::all(notice.0.with_alpha(bg.0.alpha()));
        } else if bg.0 == Color::srgb(0.196, 0.804, 0.196) || bg.0 == Color::srgba(1., 1., 1., 0.2)
        {
            bg.0 = LINE;
        } else if bg.0 == Color::srgb(0.2, 0.25, 0.2) {
            bg.0 = BUTTON;
        } else if bg.0 == Color::srgb(0.4, 0.8, 0.4) {
            bg.0 = GOLD;
        }
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn controls(
    mut buttons: Query<
        (
            &Interaction,
            &Children,
            &mut BackgroundColor,
            &mut BorderColor,
            Has<ui::PrimaryNavButton>,
            Has<ui::BeveledBorder>,
            Has<ui::SecondaryTabButton>,
            Has<ui::SpeedButton>,
            Has<ui::AchievementBadgeButton>,
            Has<ui::BuildToolButton>,
            Option<&ui::SiteTab>,
            Option<&ui::StartDayPulseTimer>,
        ),
        (With<Button>, With<Managed>),
    >,
    mut labels: Query<(&mut TextColor, Has<Price>, Has<Detail>), Without<Button>>,
    mut icons: Query<&mut ImageNode, Without<Product>>,
    sites: Res<kilowatt_tycoon::resources::MultiSiteManager>,
    build: Res<kilowatt_tycoon::resources::BuildState>,
) {
    for (
        interaction,
        children,
        mut bg,
        mut edge,
        primary,
        nav,
        secondary,
        speed,
        badge,
        tool,
        site,
        start,
    ) in &mut buttons
    {
        let original = bg.0;
        let mut tint = PAPER;
        let mut stroke = LINE;
        let mut fill = BUTTON;
        let mut muted = false;
        if let Some(site) = site {
            if sites.viewed_site_id == Some(site.site_id) {
                fill = BUTTON;
                stroke = GOLD;
                tint = GOLD;
            } else if build.is_open {
                fill = STRIP;
                muted = true;
                tint = MUTED;
            }
        } else if let Some(pulse) = start {
            let c = original.to_srgba();
            if c.red > c.green && c.green < 0.42 {
                fill = WARNING;
                muted = true;
            } else if c.blue > c.green {
                fill = MINT;
            } else if build.is_open {
                fill = GOLD;
            } else {
                fill = MINT;
                stroke = MINT.with_alpha(
                    0.65 + 0.35 * (pulse.timer.fraction() * std::f32::consts::TAU).sin(),
                );
            }
            tint = INK;
        } else if primary || secondary || speed || tool {
            if original == Color::srgb(0.15, 0.18, 0.15) {
                fill = STRIP;
                stroke = STRIP;
                tint = MUTED;
                muted = true;
            } else if original == Color::srgb(0.25, 0.65, 0.25)
                || original == Color::srgb(0.3, 0.7, 0.3)
                || original == Color::srgb(0.7, 0.5, 0.1)
                || original == GOLD
            {
                fill = GOLD;
                stroke = GOLD;
                tint = INK;
            }
        } else if nav || badge {
            fill = PANEL;
            tint = DIM;
        } else {
            // Keep game-specific colors on upgrade, info and slider controls.
            if original == Color::srgb(0.25, 0.35, 0.25) || original == BUTTON || original == HOVER
            {
                bg.set_if_neq(BackgroundColor(if *interaction == Interaction::None {
                    BUTTON
                } else {
                    HOVER
                }));
            } else if original == Color::srgb(0.15, 0.18, 0.15) {
                bg.0 = INK;
            }
            continue;
        }
        if !muted && *interaction != Interaction::None {
            if tint == INK {
                fill = fill.mix(&PAPER, 0.22);
            } else {
                fill = HOVER;
                stroke = DIM;
            }
        }
        bg.set_if_neq(BackgroundColor(fill));
        edge.set_if_neq(BorderColor::all(stroke));
        for child in children.iter() {
            if let Ok((mut text, price, detail)) = labels.get_mut(child) {
                if site.is_some() && text.0 == MINT {
                    continue;
                }
                let color = if price && tint == PAPER {
                    MINT
                } else if detail && tint == PAPER {
                    DIM
                } else {
                    tint
                };
                text.set_if_neq(TextColor(color));
            } else if (tool || start.is_some() || primary)
                && let Ok(mut icon) = icons.get_mut(child)
            {
                let color = if tool && tint == PAPER { GOLD } else { tint };
                if icon.color != color {
                    icon.color = color;
                }
            }
        }
    }
}
