use super::{Action, Family, Service, View, Workshop, connector_quote, studio};
use crate::live::connector_status::{Condition, Severity};
use crate::live::control::ButtonFace;
use crate::live::inspect::{DIM, GOLD, INK, LINE, MINT, MUTED, PANEL, PAPER, TILE, WARNING};
use bevy::{
    prelude::*,
    ui::{FocusPolicy, RelativeCursorPosition},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    components::{Charger, LeadWear},
    resources::GameState,
    systems::ConnectorInspection,
};

pub(super) const WIDTH: u32 = 630;
pub(super) const HEIGHT: u32 = 476;
const DIALOG: Vec2 = vec2(1096., 660.);

#[derive(Component)]
pub(in crate::live) struct Viewport;

#[derive(Component)]
pub(in crate::live) struct Scrubber;

#[derive(Component)]
pub(in crate::live) struct Cycles;

#[derive(Component)]
pub(super) enum Timeline {
    Tray,
    Track,
    Sample,
    SampleTrack,
    Map(Family),
    Tag,
}

#[derive(Component)]
pub(super) struct Frame;

#[derive(Component, Clone, Copy, Debug)]
pub(super) enum Field {
    Title,
    Callout(usize, bool),
    Mode,
    Controls,
    Count,
    Condition,
    Summary,
    Contacts,
    Label(usize),
    Wear(usize),
    Housing,
    Latch,
    Impact,
    Tip,
    Detail,
    Status,
    Pay,
    Play,
    Position,
}

#[derive(Component)]
pub(super) struct Bar(usize);

fn row(width: Val, gap: f32) -> Node {
    Node {
        width,
        column_gap: px(gap),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        flex_shrink: 0.,
        ..default()
    }
}

fn column(width: f32, gap: f32) -> Node {
    Node {
        width: px(width),
        row_gap: px(gap),
        flex_shrink: 0.,
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

pub(super) fn text(font: &Handle<Font>, value: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(value),
        TextFont {
            font: font.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        TextLayout::default().with_no_wrap(),
        Pickable::IGNORE,
    )
}

fn field(font: &Handle<Font>, which: Field, size: f32) -> impl Bundle {
    (
        which,
        Name::new(format!("Reading/Bench/{which:?}")),
        text(font, "", size, PAPER),
    )
}

fn button(action: Action, width: f32, height: f32) -> impl Bundle {
    (
        Button,
        action,
        Name::new(format!("Bench {action:?}")),
        Node {
            border_radius: BorderRadius::all(px(8.)),
            width: if width > 0. { px(width) } else { auto() },
            height: px(height),
            flex_grow: f32::from(width <= 0.),
            flex_shrink: 0.,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: ButtonFace::border(),
            ..default()
        },
        ButtonFace::STANDARD.paint(Interaction::None),
    )
}

fn line() -> impl Bundle {
    (
        Node {
            height: px(1.),
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(LINE),
    )
}

fn contact(list: &mut ChildSpawnerCommands, font: &Handle<Font>, i: usize, w: &Workshop) {
    list.spawn((
        Button,
        Action::Pin(i),
        Name::new(format!("Bench Pin({i})")),
        Node {
            border_radius: BorderRadius::all(px(7.)),
            height: px(if w.cable() == Family::Mcs { 27. } else { 40. }),
            padding: UiRect::horizontal(px(12.)),
            border: ButtonFace::border(),
            ..row(percent(100.), 5.)
        },
        ButtonFace::STANDARD.paint(Interaction::None),
    ))
    .with_children(|r| {
        r.spawn((
            Node {
                width: px(50.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(field(font, Field::Label(i), 16.));
        r.spawn((
            Node {
                width: px(146.),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(text(
            font,
            w.cable().descriptions(w.model != 1)[i],
            15.,
            DIM,
        ));
        r.spawn((
            Node {
                border_radius: BorderRadius::all(px(4.)),
                width: px(74.),
                height: px(6.),
                ..default()
            },
            BackgroundColor(INK),
            Pickable::IGNORE,
        ))
        .with_child((
            Bar(i),
            Node {
                border_radius: BorderRadius::all(px(4.)),
                width: px(0.),
                height: percent(100.),
                ..default()
            },
            BackgroundColor(MINT),
            Pickable::IGNORE,
        ));
        r.spawn((
            Node {
                width: px(43.),
                justify_content: JustifyContent::End,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_child(field(font, Field::Wear(i), 15.));
    });
}

fn slider(parent: &mut ChildSpawnerCommands, kind: impl Component, track: Timeline, color: Color) {
    parent
        .spawn((
            kind,
            #[cfg(target_arch = "wasm32")]
            kilowatt_tycoon::systems::test_bridge::DragHandle(
                if matches!(track, Timeline::Track) {
                    "BenchTimeline"
                } else {
                    "BenchCycles"
                },
            ),
            RelativeCursorPosition::default(),
            Interaction::None,
            FocusPolicy::Block,
            Node {
                flex_grow: 1.,
                height: px(34.),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|hit| {
            hit.spawn((
                Node {
                    border_radius: BorderRadius::all(px(2.)),
                    width: percent(100.),
                    height: px(4.),
                    ..default()
                },
                BackgroundColor(LINE),
                Pickable::IGNORE,
            ))
            .with_children(|line| {
                line.spawn((
                    track,
                    Node {
                        border_radius: BorderRadius::all(px(2.)),
                        height: px(4.),
                        width: percent(0.),
                        ..default()
                    },
                    BackgroundColor(color),
                    Pickable::IGNORE,
                ))
                .with_child((
                    Node {
                        border_radius: BorderRadius::all(px(6.)),
                        position_type: PositionType::Absolute,
                        right: px(-6.),
                        top: px(-4.),
                        width: px(12.),
                        height: px(12.),
                        ..default()
                    },
                    BackgroundColor(PAPER),
                    Pickable::IGNORE,
                ));
            });
        });
}

fn viewer(parent: &mut ChildSpawnerCommands, font: &Handle<Font>, w: &Workshop) {
    let width = WIDTH as f32;
    parent.spawn(column(width, 12.)).with_children(|v| {
        v.spawn(row(percent(100.), 8.)).with_children(|r| {
            for (side, name, width) in [
                (View::Plug, "Plug", 65.),
                (View::Inlet, "Vehicle inlet", 104.),
                (View::Pinout, "Pinout", 70.),
                (View::Fit, "Fit test", 70.),
                (View::Section, "Cutaway", 84.),
            ] {
                r.spawn(button(Action::View(side), width, 35.))
                    .with_child(text(font, name, 15., PAPER));
            }
            r.spawn(Node {
                flex_grow: 1.,
                ..default()
            });
            r.spawn(button(Action::Playback, 72., 35.))
                .with_child(field(font, Field::Play, 14.));
            r.spawn(button(Action::Reset, 88., 35.))
                .with_child(text(font, "Reset view", 14., DIM));
        });
        v.spawn((
            Viewport,
            #[cfg(target_arch = "wasm32")]
            kilowatt_tycoon::systems::test_bridge::DragHandle("BenchViewport"),
            ImageNode::new(w.image.clone()),
            RelativeCursorPosition::default(),
            Interaction::None,
            FocusPolicy::Block,
            Node {
                border_radius: BorderRadius::all(px(12.)),
                width: px(width),
                height: px(HEIGHT as f32),
                flex_shrink: 0.,
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|image| {
            for &inlet in w.inlets() {
                super::pinout::mount(image, font, w.cable(), inlet);
            }
            image
                .spawn((
                    Timeline::Tag,
                    Node {
                        border_radius: BorderRadius::all(px(6.)),
                        position_type: PositionType::Absolute,
                        left: px(14.),
                        top: px(14.),
                        padding: UiRect::axes(px(11.), px(6.)),
                        ..default()
                    },
                    BackgroundColor(INK.with_alpha(0.91)),
                    Pickable::IGNORE,
                ))
                .with_child(field(font, Field::Detail, 14.));
            image
                .spawn((
                    Timeline::Tray,
                    Node {
                        border_radius: BorderRadius::all(px(8.)),
                        position_type: PositionType::Absolute,
                        left: px(14.),
                        right: px(14.),
                        bottom: px(14.),
                        height: px(36.),
                        padding: UiRect::horizontal(px(13.)),
                        ..row(auto(), 18.)
                    },
                    BackgroundColor(INK.with_alpha(0.92)),
                ))
                .with_children(|tray| {
                    slider(tray, Scrubber, Timeline::Track, MINT);
                    tray.spawn((
                        Node {
                            width: px(140.),
                            justify_content: JustifyContent::End,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_child(field(font, Field::Position, 14.));
                });
        });
        v.spawn(row(percent(100.), 5.)).with_children(|r| {
            r.spawn(field(font, Field::Controls, 14.));
            r.spawn(field(font, Field::Tip, 14.));
        });
    });
}

fn readings(parent: &mut ChildSpawnerCommands, font: &Handle<Font>, w: &Workshop, connected: bool) {
    parent
        .spawn(Node {
            height: px(556.),
            justify_content: JustifyContent::SpaceBetween,
            ..column(390., 8.)
        })
        .with_children(|right| {
            right.spawn(column(390., 6.)).with_children(|title| {
                title.spawn(row(percent(100.), 0.)).with_children(|r| {
                    r.spawn(field(font, Field::Title, 27.));
                    r.spawn(field(font, Field::Condition, 17.));
                });
                title.spawn(field(font, Field::Summary, 16.));
            });
            right.spawn(line());
            right.spawn(row(percent(100.), 0.)).with_children(|r| {
                r.spawn(field(font, Field::Contacts, 13.));
                r.spawn(text(font, "WEAR", 13., DIM));
            });
            right.spawn(column(390., 5.)).with_children(|list| {
                // Start with the energized pair, then earth and signal contacts.
                let order: &[usize] = match w.cable() {
                    Family::Mcs => &[6, 5, 2, 3, 4, 0, 1],
                    Family::Ccs1 => &[6, 5, 2, 3, 4],
                    _ => &[1, 0, 2, 3, 4],
                };
                for &i in order {
                    contact(list, font, i, w);
                }
            });
            right.spawn(row(percent(100.), 8.)).with_children(|r| {
                r.spawn(field(font, Field::Housing, 15.));
                r.spawn(field(font, Field::Latch, 15.));
            });
            right.spawn(line());
            right.spawn(column(390., 6.)).with_children(|info| {
                info.spawn(field(font, Field::Impact, 17.));
                info.spawn(field(font, Field::Status, 14.));
            });
            right.spawn(row(percent(100.), 8.)).with_children(|r| {
                r.spawn((
                    Timeline::Sample,
                    Node {
                        border_radius: BorderRadius::all(px(8.)),
                        height: px(43.),
                        padding: UiRect::axes(px(13.), px(0.)),
                        ..row(percent(100.), 16.)
                    },
                    BackgroundColor(INK),
                ))
                .with_children(|test| {
                    test.spawn(text(font, "Test cycles", 15., GOLD));
                    slider(test, Cycles, Timeline::SampleTrack, GOLD);
                    test.spawn(Node {
                        width: px(78.),
                        justify_content: JustifyContent::End,
                        ..default()
                    })
                    .with_child(field(font, Field::Count, 15.));
                });
                r.spawn(button(Action::Cancel, 88., 43.))
                    .with_child(text(font, "Cancel", 15., PAPER));
                if connected {
                    r.spawn(text(
                        font,
                        "Connector replacement is available in solo play.",
                        14.,
                        DIM,
                    ));
                } else {
                    r.spawn(button(Action::Replace, 0., 43.)).with_child(field(
                        font,
                        Field::Pay,
                        16.,
                    ));
                }
            });
        });
}

pub(super) fn mount(
    commands: &mut Commands,
    assets: &AssetServer,
    c: &Charger,
    w: Workshop,
    connected: bool,
) {
    let font = &assets.load("kw://v2/art/Lato-Bold.ttf");
    let id =
        c.id.strip_prefix("chg_")
            .map_or_else(|| c.name.clone(), |n| format!("Charger {n}"));
    commands
        .spawn((
            ConnectorInspection,
            Name::new("Connector inspection"),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.),
                height: percent(100.),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            // Notifications use 9999. Neither a toast nor its dismissal
            // button may obscure lead selection while the bench is open.
            GlobalZIndex(10_000),
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(Color::srgba(0.012, 0.029, 0.065, 0.78)),
        ))
        .with_children(|root| {
            root.spawn((
                Frame,
                Node {
                    border_radius: BorderRadius::all(px(18.)),
                    height: px(DIALOG.y),
                    padding: UiRect::all(px(24.)),
                    border: UiRect::all(px(1.)),
                    ..column(DIALOG.x, 18.)
                },
                BackgroundColor(PANEL),
                BorderColor::all(LINE),
                BoxShadow::new(
                    Color::BLACK.with_alpha(0.33),
                    px(0.),
                    px(12.),
                    px(0.),
                    px(34.),
                ),
            ))
            .with_children(|dialog| {
                dialog.spawn(row(percent(100.), 12.)).with_children(|top| {
                    top.spawn((
                        ImageNode {
                            color: GOLD,
                            ..ImageNode::new(assets.load("kw://v2/art/icons/plug.png"))
                        },
                        Node {
                            width: px(28.),
                            height: px(28.),
                            ..default()
                        },
                    ));
                    top.spawn(text(font, "Connector inspection", 24., PAPER));
                    top.spawn(text(
                        font,
                        &format!(
                            "  {id}    /    {}    /    {} kW",
                            w.cable().name(),
                            crate::live::inspect::power(c.rated_power_kw)
                        ),
                        16.,
                        DIM,
                    ));
                    top.spawn(Node {
                        flex_grow: 1.,
                        ..default()
                    });
                    if w.cable() == Family::J1772 {
                        for &inlet in w.inlets() {
                            top.spawn(button(Action::Inlet(inlet), 98., 36.))
                                .with_child(text(
                                    font,
                                    &format!("{} inlet", inlet.name()),
                                    15.,
                                    PAPER,
                                ));
                        }
                    } else if c.lead_count() > 1 {
                        for (i, name) in ["A   ·   Right", "B   ·   Left"].into_iter().enumerate()
                        {
                            let name = if c.lead_set().mixed() {
                                ["A · CCS1", "B · NACS"][i]
                            } else {
                                name
                            };
                            top.spawn(button(Action::Head(i), 98., 36.))
                                .with_child(text(font, name, 15., PAPER));
                        }
                    }
                    top.spawn(button(Action::Preview, 117., 36.))
                        .with_child(field(font, Field::Mode, 15.));
                    top.spawn(button(Action::Back, 118., 36.)).with_child(text(
                        font,
                        "Close    Esc",
                        15.,
                        DIM,
                    ));
                });
                dialog
                    .spawn(Node {
                        align_items: AlignItems::Start,
                        ..row(percent(100.), 24.)
                    })
                    .with_children(|main| {
                        viewer(main, font, &w);
                        readings(main, font, &w, connected);
                    });
            });
        })
        .insert(w);
}

fn heat(wear: f32) -> Color {
    if wear >= LeadWear::URGENT {
        WARNING
    } else if wear >= LeadWear::WORN {
        GOLD
    } else {
        MINT
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub(super) fn refresh(
    active: Query<&Workshop>,
    chargers: Query<(&Charger, Has<kilowatt_tycoon::components::SeveredCable>)>,
    game: Res<GameState>,
    service: Service,
    window: Single<&Window>,
    ui_scale: Res<UiScale>,
    mut frame: Query<&mut UiTransform, With<Frame>>,
    mut fields: Query<(&Field, &mut Text, &mut TextColor)>,
    mut bars: Query<(&Bar, &mut Node, &mut BackgroundColor), Without<Action>>,
    mut timeline: Query<(&Timeline, &mut Node), (Without<Action>, Without<Bar>)>,
    mut buttons: Query<(
        &Action,
        &Interaction,
        &mut Node,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    let Ok(w) = active.single() else { return };
    let Ok((c, cut)) = chargers.get(w.unit) else {
        return;
    };
    if w.head >= c.lead_count() || w.installed != Some(c.lead_set()) {
        return;
    }
    let scale = (window.size() / ui_scale.0 / (DIALOG + Vec2::splat(24.)))
        .min_element()
        .min(1.);
    if let Ok(mut t) = frame.single_mut() {
        t.set_if_neq(UiTransform::from_scale(Vec2::splat(scale)));
    }
    let lead = w.lead(c);
    let condition = if w.testing() {
        Condition::new(w.cable(), lead, None, false)
    } else {
        Condition::installed(c, w.head, cut)
    };
    let failed = condition.severity == Severity::Failed;
    let touching = studio::mating(w, lead);
    let mated = touching.iter().filter(|&&contact| contact).count();
    let quote = connector_quote(c, w.head, service.busy(w.unit), &game);
    let garage = service.needs_garage(w.unit, c);
    let wear = lead.wear();
    let dc = w.model != 1;
    let ccs = w.cable() == Family::Ccs1;
    let labels = w.cable().labels(dc);
    let descriptions = w.cable().descriptions(dc);
    let terminals = w.cable().terminals().len();
    let name = if w.head == 0 { "A" } else { "B" };
    for (part, mut node) in &mut timeline {
        match part {
            Timeline::Tray | Timeline::Sample | Timeline::Map(_) | Timeline::Tag => {
                let visible = match part {
                    Timeline::Tray => w.has_motion(),
                    Timeline::Sample => w.testing(),
                    Timeline::Map(inlet) => w.view == View::Pinout && w.inlet == *inlet,
                    _ => w.view != View::Pinout,
                };
                let display = if visible {
                    Display::Flex
                } else {
                    Display::None
                };
                if node.display != display {
                    node.display = display;
                }
            }
            Timeline::Track | Timeline::SampleTrack => {
                let fraction = if matches!(part, Timeline::Track) {
                    w.clock / studio::PERIOD
                } else {
                    w.preview.as_ref().map_or(0., |p| p.fraction())
                };
                let width = percent(100. * fraction);
                if node.width != width {
                    node.width = width;
                }
            }
        }
    }
    let mut hover = w.hot;
    for (action, i, mut node, mut fill, mut line) in &mut buttons {
        let shown = match action {
            Action::Playback => w.has_motion(),
            Action::Cancel => w.confirming,
            Action::Replace => !w.testing(),
            Action::Reset => w.view != View::Pinout,
            _ => true,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
        let selected = match *action {
            Action::Head(i) => i == w.head && !w.testing(),
            Action::Inlet(inlet) => w.inlet == inlet,
            Action::Preview => w.testing(),
            Action::View(side) => side == w.view,
            Action::Pin(index) => {
                if *i != Interaction::None {
                    hover = Some(index);
                }
                w.pin == Some(index) || (w.pin.is_none() && hover == Some(index))
            }
            _ => false,
        };
        let face = match action {
            Action::Replace if quote.is_err() && !garage => ButtonFace::Disabled,
            Action::Replace if w.confirming => ButtonFace::PRIMARY,
            Action::Replace => ButtonFace::SERVICE,
            _ if selected => ButtonFace::new(TILE.mix(&GOLD, 0.125), GOLD),
            Action::Pin(i) if touching[*i] => ButtonFace::SERVICE,
            _ => ButtonFace::STANDARD,
        };
        let (bg, edge) = face.paint(*i);
        fill.set_if_neq(bg);
        line.set_if_neq(edge);
    }
    for (bar, mut node, mut bg) in &mut bars {
        let v = lead.contacts[bar.0];
        let width = percent(v * 100.);
        if node.width != width {
            node.width = width;
        }
        bg.set_if_neq(BackgroundColor(heat(v)));
    }
    for (&key, mut text, mut tint) in &mut fields {
        let (value, color) = match key {
            Field::Controls
                if w.view == View::Pinout && matches!(w.cable(), Family::Mcs | Family::Nacs) =>
            {
                ("Mating faces     ·     Inlet lock".into(), DIM)
            }
            Field::Controls if w.view == View::Pinout => {
                ("Mating faces     ·     Latch at top".into(), DIM)
            }
            Field::Controls => ("Drag to rotate     ·     Scroll to zoom".into(), DIM),
            Field::Callout(i, empty) => (
                if empty {
                    "Empty".into()
                } else {
                    labels[i].into()
                },
                if hover.or(w.pin) == Some(i) {
                    GOLD
                } else if empty {
                    DIM
                } else {
                    PAPER
                },
            ),
            Field::Mode if w.testing() => ("End test".into(), GOLD),
            Field::Mode => ("Wear test".into(), MINT),
            Field::Count => (
                w.preview
                    .as_ref()
                    .map_or_else(String::new, |p| format!("{} / {}", lead.cycles, p.limit())),
                PAPER,
            ),
            Field::Title if w.testing() => (
                format!("Sample    ·    {}% wear", LeadWear::display_percent(wear)),
                GOLD,
            ),
            Field::Summary if let Some(test) = &w.preview => (
                format!(
                    "{} kWh per cycle    /    {:.0} kWh total",
                    test.kwh, lead.delivered_kwh
                ),
                DIM,
            ),
            Field::Title if failed => (format!("Lead {name}    ·    {}", w.cable().name()), PAPER),
            Field::Title => (
                format!(
                    "Lead {name}    ·    {}% wear",
                    LeadWear::display_percent(wear)
                ),
                PAPER,
            ),
            Field::Condition => (
                condition.label.into(),
                if failed { WARNING } else { heat(wear) },
            ),
            Field::Summary if lead.cycles == 1 => (
                format!("1 cycle     /     {:.1} kWh delivered", lead.delivered_kwh),
                DIM,
            ),
            Field::Summary
                if let Some(n) = lead.cycles_left()
                    && c.connectors.engaged != Some(w.head)
                    && n > 0 =>
            {
                (
                    format!(
                        "{} cycles   /   {:.1} kWh   /   ~{n} {} left",
                        lead.cycles,
                        lead.delivered_kwh,
                        if n == 1 { "cycle" } else { "cycles" }
                    ),
                    DIM,
                )
            }
            Field::Summary => (
                format!(
                    "{} cycles     /     {:.1} kWh delivered",
                    lead.cycles, lead.delivered_kwh
                ),
                DIM,
            ),
            Field::Contacts if w.has_motion() => (
                format!("CONTACTS MATED     {mated} / {terminals}"),
                if mated > 0 { MINT } else { DIM },
            ),
            Field::Contacts => ("PLUG CONTACTS".into(), DIM),
            Field::Label(i) => (
                labels[i].into(),
                if w.pin == Some(i) || hover == Some(i) {
                    GOLD
                } else if touching[i] {
                    MINT
                } else {
                    PAPER
                },
            ),
            Field::Wear(i) => (
                format!("{}%", LeadWear::display_percent(lead.contacts[i])),
                heat(lead.contacts[i]),
            ),
            Field::Housing if w.cable() == Family::Mcs => ("Release / shell / cooling".into(), DIM),
            Field::Latch if w.cable() == Family::Mcs => (
                format!(
                    "{}%  /  {}%  /  {}%",
                    LeadWear::display_percent(lead.latch),
                    LeadWear::display_percent(lead.shell),
                    LeadWear::display_percent(lead.cooling)
                ),
                heat(lead.cooling),
            ),
            Field::Housing if lead.flex > 0. => ("Latch  /  housing  /  wave flex".into(), DIM),
            Field::Housing if matches!(w.cable(), Family::Mcs | Family::Nacs) => {
                ("Release and housing".into(), DIM)
            }
            Field::Housing => ("Latch and housing".into(), DIM),
            Field::Latch if lead.flex > 0. => (
                format!(
                    "{}%  /  {}%  /  {:.1}%",
                    LeadWear::display_percent(lead.latch),
                    LeadWear::display_percent(lead.shell),
                    100. * lead.flex,
                ),
                if lead.flex >= LeadWear::WORN {
                    heat(lead.flex)
                } else {
                    PAPER
                },
            ),
            Field::Latch => (
                format!(
                    "{}%    /    {}%",
                    LeadWear::display_percent(lead.latch),
                    LeadWear::display_percent(lead.shell)
                ),
                DIM,
            ),
            Field::Impact if failed => ("Out of service    ·    Replace cable".into(), WARNING),
            Field::Impact => {
                let limit = lead.power_factor(c.lead_set().standard(w.head));
                let risk = lead.jam_multiplier();
                let rate = if limit >= 0.995 {
                    "Full power".to_owned()
                } else {
                    format!("{:.0}% less power", 100. * (1. - limit))
                };
                let jams = if risk < 1.005 {
                    "Normal jam risk".to_owned()
                } else {
                    format!("{risk:.2}× jam risk")
                };
                (
                    format!("{rate}     ·     {jams}"),
                    if limit >= 0.995 && risk < 1.005 {
                        MINT
                    } else {
                        GOLD
                    },
                )
            }
            Field::Status if w.confirming => (
                format!("Work on lead {name} in the garage? Parts are billed when fitted."),
                GOLD,
            ),
            Field::Status if w.bare_pin() => {
                ("The J1772 handle ends above the DC pins.".into(), DIM)
            }
            Field::Status if w.view == View::Section && ccs && w.pin.is_some_and(|i| i < 2) => {
                ("The AC pin enters an empty plastic well.".into(), DIM)
            }
            Field::Status if w.view == View::Section => {
                (studio::leaf_status(w, lead.contacts[w.pin.unwrap()]), MINT)
            }
            Field::Status if w.view == View::Fit => {
                let note = match mated {
                    0 => "Protective earth makes first contact.",
                    1 => "Only protective earth is touching.",
                    n if n == terminals => "All contacts touch. The sample is unpowered.",
                    _ if matches!(w.cable(), Family::Mcs | Family::Nacs) => {
                        "The inlet locks once the plug is seated."
                    }
                    _ => "The control pilot mates last and breaks first.",
                };
                (note.into(), DIM)
            }
            Field::Status if w.testing() => (
                "Drag the slider to age a sample. Your lead stays unchanged.".into(),
                DIM,
            ),
            Field::Status if failed && w.pin.is_none() => (
                "Reference plug only. Replace the cable to restore service.".into(),
                WARNING,
            ),
            Field::Status if lead.flex > 0. && w.pin.is_none() && wear < LeadWear::URGENT => {
                ("The moving boat flexes the cable at the grip.".into(), DIM)
            }
            Field::Status if c.connectors.engaged == Some(w.head) && w.pin.is_none() => (
                "Vehicle connected. Open Garage to manage this bay.".into(),
                DIM,
            ),
            Field::Status if ccs && w.pin.is_some_and(|i| i < 2) => {
                ("AC pin clearance only. This lead carries DC.".into(), DIM)
            }
            Field::Status if !dc && w.pin.is_some_and(|i| i >= 5) => {
                ("The J1772 cable leaves both DC pins unused.".into(), DIM)
            }
            Field::Status if w.pin == Some(2) => (
                "Protective earth mates first and separates last.".into(),
                DIM,
            ),
            Field::Status if w.cable() == Family::Mcs && w.pin.is_some() => (
                match w.pin {
                    Some(0 | 1) => "The Ethernet pair carries charging data.",
                    Some(3) => "Insertion detection reports a seated plug.",
                    Some(4) => "Charge enable signals readiness for power.",
                    _ => "The cooled lead carries the DC load.",
                }
                .into(),
                DIM,
            ),
            Field::Status if w.pin == Some(3) => (
                "The control pilot mates last and separates first.".into(),
                DIM,
            ),
            Field::Status if w.cable() == Family::Nacs && w.pin == Some(4) => (
                "Proximity reports plug presence to the vehicle.".into(),
                DIM,
            ),
            Field::Status if w.cable() == Family::Nacs && w.pin.is_some() => (
                "The same two poles carry AC or DC for each session.".into(),
                DIM,
            ),
            Field::Status if w.pin == Some(4) => (
                "Pressing the latch changes the proximity signal (PP).".into(),
                DIM,
            ),
            Field::Status if w.pin.is_some() => (
                "Load and mating cycles wear the power contacts.".into(),
                DIM,
            ),
            Field::Status if lead.issue(w.cable()) == Some("Cooling circuit") => (
                "Cooling wear limits power. Replace the cooled assembly.".into(),
                WARNING,
            ),
            Field::Status if lead.issue(w.cable()) == Some("Ethernet pair") => (
                "Worn data contacts. Replace the lead to restore communication.".into(),
                WARNING,
            ),
            Field::Status if wear >= LeadWear::URGENT => (
                "A worn-out lead needs a technician at 100%.".into(),
                WARNING,
            ),
            Field::Status if w.cable() == Family::Mcs => (
                "Cycles wear all seven contacts. Power heats the DC pair.".into(),
                DIM,
            ),
            Field::Status => (
                "Cycles wear the latch. Power delivery wears contacts.".into(),
                DIM,
            ),
            Field::Position => (studio::fit_status(w), PAPER),
            Field::Detail => match (w.view, w.pin.or(w.hot)) {
                (View::Section, _) => {
                    let i = w.pin.unwrap();
                    (
                        format!(
                            "{}    /    {}    ·    {}",
                            labels[i],
                            descriptions[i],
                            if w.bare_pin() {
                                "No socket"
                            } else {
                                studio::phase(w)
                            }
                        ),
                        GOLD,
                    )
                }
                (View::Fit, _) => {
                    let (pressed, _, _) = w.mechanism();
                    let latch = if matches!(w.cable(), Family::Mcs | Family::Nacs) {
                        if w.mechanism().1 && !pressed {
                            "Inlet locked"
                        } else {
                            "Inlet unlocked"
                        }
                    } else if pressed {
                        "Latch pressed"
                    } else {
                        "Latch at rest"
                    };
                    (
                        format!("{}    ·    {latch}", studio::phase(w)),
                        if pressed { GOLD } else { MINT },
                    )
                }
                (View::Pinout, _) => (String::new(), DIM),
                (View::Plug, Some(i)) if ccs && i < 2 => {
                    (format!("{}    /    Empty clearance hole", labels[i]), DIM)
                }
                (view, Some(i)) => {
                    let end = if view == View::Inlet { "Pin" } else { "Socket" };
                    (
                        format!("{end}    /    {}    ·    {}", labels[i], descriptions[i]),
                        GOLD,
                    )
                }
                (View::Plug, _) => (
                    format!("{}     /     Female sockets", c.connector_name()),
                    PAPER,
                ),
                (View::Inlet, _) => (
                    format!("{}     /     Male inlet pins", w.inlet.name()),
                    PAPER,
                ),
            },
            Field::Tip if w.view == View::Pinout => ("Select a contact".into(), MINT),
            Field::Tip if w.bare_pin() => ("Vehicle pin only".into(), DIM),
            Field::Tip if w.has_motion() => ("Drag the timeline to inspect the fit".into(), DIM),
            Field::Tip if w.pin.is_some() => ("Select again to zoom out".into(), GOLD),
            Field::Tip => ("Select a contact to inspect".into(), DIM),
            Field::Pay if garage => ("Open Garage".into(), MINT),
            Field::Pay => match quote {
                Ok(_) if w.confirming => ("Go to garage".into(), INK),
                Ok(cost) => (format!("Replace connector     ·     ${cost}"), MINT),
                Err("New connector") => ("No replacement needed".into(), MUTED),
                Err(reason) => (format!("Replace     ·     {reason}"), MUTED),
            },
            Field::Play => (if w.playing { "Pause" } else { "Play" }.into(), PAPER),
        };
        text.set_if_neq(Text::new(value));
        tint.set_if_neq(TextColor(color));
    }
}
