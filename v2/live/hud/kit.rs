//! Inline options for a selected charger. The exact same Kit is copied
//! to the placement preview, the purchase and its installed equipment.
use super::*;
use crate::live::ViewMode;
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{BuildState, GameState},
    states::AppState,
    systems::{
        build_placement_system,
        garage::{Kit, Wiring},
        world_input_enabled,
    },
};

pub(super) const HEIGHT: f32 = 105.;
#[derive(Component)]
pub(super) struct Options;
#[derive(Component, Copy, Clone, Debug, Eq, PartialEq)]
pub(in crate::live) enum Pick {
    Wiring(Wiring),
    Finish(u8),
    Swivel,
}
#[derive(Component)]
struct Summary;
#[derive(Component)]
struct Quote(BuildTool);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Kit>()
        .add_systems(PostUpdate, classic_switch.before(UiSystems::Prepare))
        .add_systems(
            Update,
            choose
                .before(build_placement_system)
                .run_if(in_state(AppState::Playing))
                .run_if(world_input_enabled),
        )
        .add_systems(OnEnter(AppState::Loading), |mut kit: ResMut<Kit>| {
            *kit = default();
        })
        .add_systems(PostUpdate, paint.after(controls).before(UiSystems::Prepare));
}

// The 2D panel cycles through kits. In the 3D drawer the expanded
// charger card already includes every available wiring option.
fn classic_switch(mode: Res<ViewMode>, mut switches: Query<&mut Node, With<ui::SelectWiring>>) {
    let display = if mode.flat {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut switches {
        if node.display != display {
            node.display = display;
        }
    }
}

fn choose(
    mut kit: ResMut<Kit>,
    build: Res<BuildState>,
    mode: Res<ViewMode>,
    buttons: Query<(&Pick, &Interaction), Changed<Interaction>>,
) {
    if mode.flat {
        return;
    }
    if !Wiring::choices(build.selected_tool).contains(&kit.wiring) {
        kit.wiring = Wiring::Original;
    }
    if !build.selected_tool.is_charger() {
        kit.set_if_neq(default());
        return;
    }
    for (item, interaction) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        match *item {
            Pick::Wiring(w) => kit.wiring = w,
            Pick::Finish(i) => kit.finish = i,
            Pick::Swivel => kit.swivel = !kit.swivel,
        }
        break;
    }
}
fn amount(cost: i32) -> String {
    if cost % 1000 == 0 {
        format!("\u{24}{}k", cost / 1000)
    } else {
        kilowatt_tycoon::ui::whole_dollars(cost as f32)
    }
}

pub(super) fn mount(
    row: &mut ChildSpawnerCommands,
    font: &Handle<Font>,
    tool: BuildTool,
    price: Entity,
) {
    row.commands().entity(price).insert(Quote(tool));
    let label = |text: &str, size: f32, color: Color| {
        (
            Text::new(text.to_owned()),
            TextColor(color),
            TextFont {
                font: font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextLayout::default().with_no_wrap(),
            Managed,
            Pickable::IGNORE,
        )
    };
    let item = |w| Node {
        width: px(w),
        height: px(30.),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        border: UiRect::all(px(2.)),
        ..default()
    };
    row.spawn((
        Options,
        Managed,
        Name::new("Charger options"),
        Node {
            border_radius: BorderRadius::all(px(7.)),
            position_type: PositionType::Absolute,
            display: Display::None,
            left: px(6.),
            right: px(6.),
            bottom: px(6.),
            padding: UiRect::axes(px(9.), px(6.)),
            flex_direction: FlexDirection::Column,
            row_gap: px(4.),
            ..default()
        },
        BackgroundColor(INK),
    ))
    .with_children(|q| {
        q.spawn((
            Managed,
            Node {
                align_items: AlignItems::Center,
                column_gap: px(6.),
                ..default()
            },
        ))
        .with_children(|r| {
            r.spawn(label("Finish", 13., PAPER));
            for (i, (name, tint)) in [
                ("Factory", Color::srgb_u8(215, 220, 221)),
                ("Teal", Color::srgb_u8(16, 151, 143)),
                ("Orange", Color::srgb_u8(226, 94, 28)),
            ]
            .into_iter()
            .enumerate()
            {
                r.spawn((
                    Button,
                    Managed,
                    Pick::Finish(i as u8),
                    Name::new(name),
                    Node {
                        border_radius: BorderRadius::MAX,
                        ..item(30.)
                    },
                    BackgroundColor(INK),
                    BorderColor::all(LINE),
                ))
                .with_child((
                    Node {
                        border_radius: BorderRadius::MAX,
                        width: px(18.),
                        height: px(18.),
                        ..default()
                    },
                    Managed,
                    BackgroundColor(tint),
                    Pickable::IGNORE,
                ));
            }
            let price = Kit {
                wiring: Default::default(),
                finish: 0,
                swivel: true,
            }
            .price(tool)
                - tool.cost();
            r.spawn((
                Button,
                Managed,
                Pick::Swivel,
                Name::new("Fit swivel guides"),
                Node {
                    border_radius: BorderRadius::all(px(6.)),
                    flex_grow: 1.,
                    ..item(113.)
                },
                BackgroundColor(BUTTON),
                BorderColor::all(LINE),
            ))
            .with_child(label(&format!("Swivel   +\u{24}{price}"), 13., PAPER));
        });
        q.spawn((
            Managed,
            Node {
                column_gap: px(5.),
                ..default()
            },
        ))
        .with_children(|r| {
            for &w in Wiring::choices(tool) {
                let name = w.label(tool);
                let cost = Kit {
                    wiring: w,
                    ..default()
                }
                .wiring_price(tool);
                let title = if cost == 0 {
                    name.to_owned()
                } else {
                    format!("{name} +{}", amount(cost))
                };
                r.spawn((
                    Button,
                    Managed,
                    Pick::Wiring(w),
                    Name::new(name),
                    Node {
                        border_radius: BorderRadius::all(px(6.)),
                        flex_grow: 1.,
                        ..item(if w == Wiring::Mixed {
                            124.
                        } else if cost > 0 {
                            93.
                        } else {
                            54.
                        })
                    },
                    BackgroundColor(BUTTON),
                    BorderColor::all(LINE),
                ))
                .with_child(label(&title, 12., PAPER));
            }
        });
        q.spawn((
            Summary,
            Name::new("Reading/Build/Kit"),
            label("", 12.5, DIM),
        ));
    });
}

#[allow(clippy::type_complexity)]
fn paint(
    kit: Res<Kit>,
    build: Res<BuildState>,
    game: Res<GameState>,
    mut controls: Query<(&Pick, &Interaction, &mut BorderColor, &mut BackgroundColor)>,
    mut labels: Query<
        (&mut Text, &mut TextColor, Option<&Quote>),
        Or<(With<Summary>, With<Quote>)>,
    >,
) {
    for (item, i, mut edge, mut fill) in &mut controls {
        let active = match *item {
            Pick::Wiring(w) => w == kit.wiring,
            Pick::Finish(j) => j == kit.finish,
            Pick::Swivel => kit.swivel,
        };
        edge.set_if_neq(BorderColor::all(if active {
            MINT
        } else if *i != Interaction::None {
            PAPER
        } else {
            LINE
        }));
        fill.set_if_neq(BackgroundColor(if active {
            Color::srgb_u8(21, 71, 67)
        } else if *i != Interaction::None {
            HOVER
        } else {
            BUTTON
        }));
    }
    for (mut text, mut color, quote) in &mut labels {
        if let Some(q) = quote {
            let price = if build.selected_tool == q.0 {
                kit.price(q.0)
            } else {
                q.0.cost()
            };
            text.set_if_neq(Text::new(amount(price)));
        } else {
            let funds = game.can_afford_build(kit.price(build.selected_tool));
            let name = ["Factory", "Teal", "Orange"][kit.finish.min(2) as usize];
            let note = if !funds {
                "Insufficient funds for this kit"
            } else if kit.swivel {
                "30% less latch wear, 45% less wave flex"
            } else {
                "Swivels reduce wear and wave flex"
            };
            text.set_if_neq(Text::new(format!("{name}   ·   {note}")));
            color.set_if_neq(TextColor(if !funds {
                WARNING
            } else if kit.swivel {
                MINT
            } else {
                DIM
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_kit_keeps_every_dollar_of_the_quote_visible() {
        assert_eq!(amount(40000), "$40k");
        assert_eq!(amount(40170), "$40,170");
        assert_eq!(amount(3085), "$3,085");
    }
}
