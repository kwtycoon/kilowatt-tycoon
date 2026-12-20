//! A presentation pass over the original management UI. The game owns all
//! entities, interactions, state, visibility and screen-space layout.
use bevy::{
    prelude::*,
    ui::{UiGlobalTransform, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{BuildTool, ImageAssets, StrategyControl},
    ui,
};

mod cards;
mod crop;
pub(super) use crop::PhotoCrop;
pub(super) mod kit;
mod listing;
pub(super) use listing::{addon_tile, listing};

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

/// Product photography must be able to regenerate an empty catalog
/// without first loading its output textures into the hidden drawer.
#[derive(Resource)]
pub(super) struct Photographing;

#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub(super) struct WorldLabels;

pub(super) fn install(app: &mut App) {
    app.add_systems(Last, super::connector_icon::draw);
    kit::install(app);
    let font = app
        .world()
        .resource::<AssetServer>()
        .load("kw://v2/art/Lato-Bold.ttf");
    app.insert_resource(HudFont(font)).add_systems(
        PostUpdate,
        (
            prepare.run_if(not(resource_exists::<Photographing>)),
            cards::expand,
            crop::frame_photos,
            cards::specifications,
            palette,
            controls,
            captions,
            keep_grip_visible.before(ui::present_notices),
            clear_sightline
                .pipe(super::meters::labels)
                .after(super::sync_camera)
                .in_set(WorldLabels),
        )
            .chain()
            .before(UiSystems::Prepare),
    );
}

/// Routine marketing hints can cover the hands in a close-up. Keep
/// service calls and station alerts available throughout a visit.
fn keep_grip_visible(
    mode: Res<super::ViewMode>,
    mut stack: Query<(&mut ui::NoticeHistory, &mut Node), With<ui::ToastContainer>>,
) {
    for (mut history, mut node) in &mut stack {
        let tips = !mode.flat && mode.follow.enabled;
        let cards = mode.photo.is_some() || mode.portrait.is_some();
        if history.hide_tips != tips || history.hide_cards != cards {
            history.hide_tips = tips;
            history.hide_cards = cards;
        }
        let top = px(if mode.flat || !mode.compact {
            142.
        } else {
            82.
        });
        if node.top != top {
            node.top = top;
        }
    }
}

pub(super) fn marker_bounds(node: &Node, has_stem: bool) -> Option<Rect> {
    if node.display == Display::None {
        return None;
    }
    let (Val::Px(x), Val::Px(y), Val::Px(w), Val::Px(h)) =
        (node.left, node.top, node.width, node.height)
    else {
        return None;
    };
    // The 40 px service pin also has a 24 px leader. Both scale on touch.
    let height = if has_stem { h * 1.6 } else { h };
    Some(Rect::from_corners(
        vec2(x, y) - 4.,
        vec2(x + w, y + height) + 4.,
    ))
}

/// Projected controls have first choice of space. Show the most relevant
/// comments next, then let the power meters use the remaining room.
#[allow(clippy::type_complexity)]
fn clear_sightline(
    (mode, orbit): (Res<super::ViewMode>, Single<&super::Orbit>),
    selected: Res<kilowatt_tycoon::resources::SelectedChargerEntity>,
    drivers: Query<&kilowatt_tycoon::components::DriverEmotion>,
    markers: Res<super::effects::MarkerAreas>,
    alerts: Query<(&ComputedNode, &UiGlobalTransform), With<ui::ToastContainer>>,
    pins: Query<
        (&Node, Has<super::welcome::assistance::LotPin>),
        (
            Or<(
                With<super::welcome::assistance::LotPin>,
                With<super::host::Visit>,
            )>,
            Without<ui::SpeechBubble>,
            Without<ui::TechnicianSpeechBubble>,
        ),
    >,
    mut bubbles: Query<
        (
            Entity,
            &mut Node,
            Option<&ui::SpeechBubble>,
            Option<&ui::TechnicianSpeechBubble>,
        ),
        Or<(With<ui::SpeechBubble>, With<ui::TechnicianSpeechBubble>)>,
    >,
) -> Vec<Rect> {
    use kilowatt_tycoon::components::EmotionMood;
    if mode.flat {
        return Vec::new();
    }
    let mut occupied: Vec<_> = pins
        .iter()
        .filter_map(|(node, stem)| marker_bounds(node, stem))
        .collect();
    occupied.extend(markers.0.values().copied());
    // The notification stack moves left when the inspector opens. Its
    // actual layout includes multi-line tips and upgrade shortcuts.
    for (node, transform) in &alerts {
        if !node.is_empty() {
            let scale = node.inverse_scale_factor();
            occupied.push(Rect::from_center_size(
                transform.translation * scale,
                node.size() * scale + 8.,
            ));
        }
    }
    let quiet = mode.detail.is_some()
        || mode.follow.enabled
        || mode.manage
        || mode.locations
        || mode.drawer
        || mode.view_controls
        || mode.photo.is_some()
        || (selected.0.is_some() && orbit.distance < 14.);
    let wide = orbit.distance > orbit.fit * 0.70;
    let mut visible = Vec::new();
    for (id, mut node, bubble, tech) in &mut bubbles {
        if node.display == Display::None {
            continue;
        }
        let (rank, when) = if let Some(job) = tech {
            (2, job.spawn_time)
        } else if let Some(bubble) = bubble {
            if let Some(face) = markers.0.get(&bubble.driver_entity) {
                // Keep the entire two-line speech bubble above its face.
                node.left = px(face.center().x - 60.);
                node.top = px(face.min.y - 66.);
            }
            let problem = drivers.get(bubble.driver_entity).is_ok_and(|d| {
                d.reason.is_frustration_reason()
                    || matches!(d.mood, EmotionMood::Frustrated | EmotionMood::Angry)
            });
            (u8::from(problem), bubble.spawn_time)
        } else {
            continue;
        };
        if quiet || (wide && rank == 0) {
            node.display = Display::None;
        } else if let (Val::Px(x), Val::Px(y)) = (node.left, node.top) {
            visible.push((rank, when, id, vec2(x, y)));
        }
    }
    // The newest actionable speech wins at each projected location.
    visible.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    let mut shown = 0;
    for (_, _, id, at) in visible {
        let bounds = Rect::from_corners(at - 4., at + vec2(124., 61.));
        if shown >= 2 || occupied.iter().any(|r| !r.intersect(bounds).is_empty()) {
            bubbles.get_mut(id).unwrap().1.display = Display::None;
        } else {
            occupied.push(bounds);
            shown += 1;
        }
    }
    occupied
}

#[test]
fn map_controls_keep_speech_and_meters_clear_of_their_hit_area() {
    use bevy::ecs::system::RunSystemOnce;
    use kilowatt_tycoon::resources::SelectedChargerEntity;

    let mut world = World::new();
    world.init_resource::<super::ViewMode>();
    world.init_resource::<SelectedChargerEntity>();
    world.init_resource::<super::effects::MarkerAreas>();
    // Routine speech is intentionally hidden in the wide overview.
    world.spawn(super::Orbit {
        distance: 30.,
        ..default()
    });
    let marker = Node {
        left: px(200.),
        top: px(120.),
        width: px(116.),
        height: px(36.),
        ..default()
    };
    let hero = world.spawn((super::host::Visit, marker)).id();
    world.spawn((
        ui::ToastContainer,
        ComputedNode {
            size: vec2(200., 120.),
            inverse_scale_factor: 0.5,
            ..default()
        },
        UiGlobalTransform::from(bevy::math::Affine2::from_translation(vec2(1400., 300.))),
    ));
    let mut speech = |x| {
        world
            .spawn((
                ui::TechnicianSpeechBubble {
                    technician_entity: hero,
                    spawn_time: 1.,
                },
                Node {
                    left: px(x),
                    top: px(134.),
                    ..default()
                },
            ))
            .id()
    };
    let over_button = speech(112.);
    let over_tip = speech(600.);
    let clear = speech(400.);
    let face = Rect::from_center_size(vec2(926., 268.), Vec2::splat(46.));
    world
        .resource_mut::<super::effects::MarkerAreas>()
        .0
        .insert(hero, face);
    let driver = world
        .spawn((
            ui::SpeechBubble {
                driver_entity: hero,
                spawn_time: 0.,
                display_text: "Charging".into(),
            },
            Node {
                left: px(830.),
                top: px(240.),
                ..default()
            },
        ))
        .id();
    let reserved = world.run_system_once(clear_sightline).unwrap();
    let speech = world.get::<Node>(driver).unwrap();
    assert_eq!(speech.display, Display::Flex);
    assert_eq!(speech.left, px(face.center().x - 60.));
    assert_eq!(speech.top, px(face.min.y - 66.));
    assert_eq!(
        world.get::<Node>(over_button).unwrap().display,
        Display::None
    );
    assert_eq!(world.get::<Node>(clear).unwrap().display, Display::Flex);
    assert_eq!(world.get::<Node>(over_tip).unwrap().display, Display::None);
    assert!(reserved.contains(&face));
    assert_eq!(reserved.len(), 5);
    for point in [vec2(310., 155.), vec2(460., 150.), vec2(700., 150.)] {
        assert!(reserved.iter().any(|r| r.contains(point)));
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
pub(super) struct Product {
    small: Handle<Image>,
    large: Handle<Image>,
}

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
        node.border_radius = BorderRadius::all(px(9.));
        node.padding = UiRect::axes(px(8.), px(6.));
        node.border = UiRect::all(px(1.));
        commands
            .entity(entity)
            .insert((
                BackgroundColor(INK.with_alpha(0.95)),
                BorderColor::all(accent.with_alpha(0.75)),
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
                face.font = font.0.clone().into();
                face.font_size = FontSize::Px(12.5);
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
    roots: Query<(), With<ui::HudRoot>>,
    parents: Query<&ChildOf>,
    sidebar: Query<(), With<ui::SidebarRoot>>,
    nav: Query<(), With<ui::TopNavRoot>>,
    sites: Query<(), With<ui::SiteTabsContainer>>,
    tools: Query<&ui::BuildToolButton>,
    info: Query<(), With<ui::AmenityInfoButton>>,
    secondary: Query<(), With<ui::SecondaryTabButton>>,
    speed: Query<(), With<ui::SpeedButton>>,
    mut nodes: Query<
        (
            Entity,
            &mut Node,
            &mut BackgroundColor,
            &mut BorderColor,
            Option<&mut TextFont>,
            Option<&mut Text>,
            Option<&mut ImageNode>,
            Has<Button>,
            Has<ui::BuildToolButtonText>,
            Has<ui::SecondaryTabRow>,
            Has<ui::SiteTab>,
            Has<ui::BuildInfraPanel>,
            Has<ui::AmenityInfoHelpText>,
        ),
        Added<Node>,
    >,
) {
    for (
        e,
        mut node,
        mut bg,
        mut edge,
        typeface,
        text,
        image,
        button,
        tool_text,
        tab_row,
        site,
        power_tools,
        expanded_help,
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
        } else if power_tools {
            // Keep all seven power tools in reach at 900p.
            node.row_gap = px(6.);
        } else if info.contains(e) {
            // Preserve the core's nested info target. Give it its own lane
            // so the price, the title and the affordance never overlap.
            node.position_type = PositionType::Absolute;
            node.right = px(4.);
            node.width = px(32.);
            node.height = px(32.);
            node.border_radius = BorderRadius::all(px(7.));
            bg.0 = BUTTON;
        } else if button && bg.0 != Color::NONE {
            node.border_radius = BorderRadius::all(px(7.));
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
            font_style.font = font.0.clone().into();
            if tool_text
                && let Ok(row) = tools.get(parent)
                && let Some(mut text) = text
            {
                let tool = row.tool;
                **text = listing::title(tool);
                if tool.cost() > 0 {
                    node.margin.bottom = px(18);
                }
                font_style.font_size = FontSize::Px(if tool.is_charger() || tool.is_amenity() {
                    16.5
                } else {
                    15.
                });
            } else if expanded_help {
                node.margin = UiRect::axes(px(5.), px(7.));
                font_style.font_size = FontSize::Px(13.5);
            } else if secondary.contains(parent) {
                font_style.font_size = FontSize::Px(13.);
            } else if parents
                .iter_ancestors(e)
                .any(|p| sidebar.contains(p) || sites.contains(p))
            {
                if let FontSize::Px(size) = &mut font_style.font_size {
                    *size = match *size {
                        f if f <= 10. => 11.5,
                        f if f <= 13. => f + 1.5,
                        f => f,
                    };
                }
            } else if parents.iter_ancestors(e).any(|p| nav.contains(p))
                && let FontSize::Px(size) = &mut font_style.font_size
            {
                *size = size.max(14.);
            }
        }
        if let Some(mut image) = image {
            let old = &image.image;
            let replacement = if info.contains(parent) {
                node.width = px(18.);
                node.height = px(18.);
                commands.entity(e).insert(Pickable::IGNORE);
                Some(("help", PAPER))
            } else if old == &images.icon_cash {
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
    node.height = px(39.);
    node.flex_shrink = 0.;
    node.border = UiRect::all(px(1.));
    if tool.cost() == 0 {
        return;
    }
    node.justify_content = JustifyContent::Start;
    node.padding = UiRect::horizontal(px(12.));
    commands.entity(e).insert(cards::Card::new(tool));
    commands.entity(e).with_children(|row| {
        if let Some(entry) = listing(tool) {
            let small = assets.load(entry.thumbnail);
            let large = assets.load(entry.image);
            row.spawn((
                Name::new(entry.name),
                ImageNode::new(small.clone()),
                Product { small, large },
                Node {
                    position_type: PositionType::Absolute,
                    left: px(5.),
                    ..default()
                },
                Pickable::IGNORE,
            ));
            for (text, extra) in [(entry.benefit, false), (entry.specification, true)] {
                let mut line = row.spawn((
                    Detail,
                    Name::new(format!(
                        "Reading/Build/{tool:?}/{}",
                        if extra { "Spec" } else { "Benefit" }
                    )),
                    Text::new(text),
                    TextLayout::default().with_no_wrap(),
                    TextColor(DIM),
                    TextFont {
                        font: font.clone().into(),
                        font_size: FontSize::Px(13.5),
                        ..default()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
                if extra {
                    line.insert(cards::Specification(tool));
                }
            }
        }
        let cost = tool.cost();
        let price = if cost % 1000 == 0 {
            format!("${}k", cost / 1000)
        } else {
            format!("${cost}")
        };
        let sticker = row
            .spawn((
                Price,
                Name::new(format!("Reading/Build/{tool:?}/Price")),
                Text::new(price),
                TextLayout::default().with_no_wrap(),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(15.),
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .id();
        if tool.is_charger() {
            kit::mount(row, font, tool, sticker);
        }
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
        &mut BackgroundColor,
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
    for mut bg in &mut surfaces {
        if bg.0 == Color::srgb(0.196, 0.804, 0.196) || bg.0 == Color::srgba(1., 1., 1., 0.2) {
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
    session: Option<Res<kilowatt_tycoon::network::Session>>,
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
            Option<&StrategyControl>,
            Has<ui::MinusButton>,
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
    let restricted = ui::station_restriction(session.as_deref()).is_some();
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
        adjustment,
        decrease,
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
        } else if let Some(setting) = adjustment {
            // Keep the reading and its help text at full contrast.
            if restricted
                || sites
                    .active_site()
                    .is_none_or(|s| setting.check(s, decrease).is_err())
            {
                muted = true;
                tint = MUTED;
            }
        } else if nav || badge {
            fill = PANEL;
            tint = DIM;
        } else {
            // Keep game-specific colors on upgrade and info controls.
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
