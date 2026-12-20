//! Connector choices and a separate customization page. The same Kit is copied
//! to the placement preview, the purchase and its installed equipment.
use super::*;
use crate::live::{ViewMode, connector_icon::Plug, control::ButtonFace};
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
#[derive(Resource, Default)]
pub(in crate::live) struct Customizing(pub Option<BuildTool>);
#[derive(Component)]
struct Page {
    tool: BuildTool,
    customizing: bool,
}
#[derive(Component, Copy, Clone, Debug, Eq, PartialEq)]
pub(in crate::live) enum Pick {
    Customize,
    Wiring(Wiring),
    Finish(u8),
    Swivel,
}
#[derive(Component)]
struct Summary;
#[derive(Component)]
struct CustomizeLabel;
#[derive(Component)]
struct Quote(BuildTool);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Kit>()
        .init_resource::<Customizing>()
        .add_systems(PostUpdate, classic_switch.before(UiSystems::Prepare))
        .add_systems(
            Update,
            choose
                .before(build_placement_system)
                .run_if(in_state(AppState::Playing))
                .run_if(world_input_enabled),
        )
        .add_systems(
            OnEnter(AppState::Loading),
            |mut kit: ResMut<Kit>, mut page: ResMut<Customizing>| {
                *kit = default();
                page.0 = None;
            },
        )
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
    mut page: ResMut<Customizing>,
    build: Res<BuildState>,
    mode: Res<ViewMode>,
    buttons: Query<(&Pick, &Interaction), Changed<Interaction>>,
) {
    if let Some(tool) = page.0
        && (mode.flat || (mode.compact && !mode.drawer) || tool != build.selected_tool)
    {
        page.0 = None;
    }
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
            Pick::Customize => page.0 = page.0.is_none().then_some(build.selected_tool),
            Pick::Wiring(w)
                if page.0.is_none() && Wiring::choices(build.selected_tool).contains(&w) =>
            {
                kit.wiring = w
            }
            Pick::Finish(i) if page.0.is_some() => kit.finish = i,
            Pick::Swivel if page.0.is_some() => kit.swivel = !kit.swivel,
            _ => continue,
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
        border: ButtonFace::border(),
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
        // The two pages use the same footprint so the selected model and
        // every other charger stay put while the player edits the kit.
        let page = |customizing| {
            (
                Managed,
                Page { tool, customizing },
                Node {
                    display: if customizing {
                        Display::None
                    } else {
                        Display::Flex
                    },
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4.),
                    ..default()
                },
            )
        };
        let line = || {
            (
                Managed,
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(5.),
                    ..default()
                },
            )
        };
        let navigation = |name: &'static str| {
            (
                Button,
                Managed,
                Pick::Customize,
                Name::new(name),
                Node {
                    border_radius: BorderRadius::all(px(6.)),
                    width: percent(100.),
                    ..item(0.)
                },
                ButtonFace::STANDARD.paint(Interaction::None),
            )
        };
        q.spawn(page(false)).with_children(|main| {
            main.spawn(line()).with_children(|r| {
                let choices = Wiring::choices(tool);
                for &w in choices {
                    let name = w.label(tool);
                    let kit = Kit {
                        wiring: w,
                        ..default()
                    };
                    let cost = kit.wiring_price(tool);
                    let leads = w.configure(tool.charger_model().unwrap()).lead_set();
                    let multiple = choices.len() > 1;
                    let mut option = r.spawn((
                        Managed,
                        Node {
                            height: px(44.),
                            flex_grow: if w == Wiring::Mixed { 1.55 } else { 1. },
                            flex_basis: px(0.),
                            min_width: px(0.),
                            border: if multiple {
                                ButtonFace::border()
                            } else {
                                UiRect::ZERO
                            },
                            column_gap: px(if multiple && leads.b.is_some() {
                                1.
                            } else {
                                4.
                            }),
                            border_radius: BorderRadius::all(px(6.)),
                            ..item(0.)
                        },
                    ));
                    if multiple {
                        option.insert((
                            Button,
                            Pick::Wiring(w),
                            Name::new(name),
                            ButtonFace::STANDARD.paint(Interaction::None),
                        ));
                    }
                    option.with_children(|slot| {
                        let size = if !multiple || leads.b.is_none() {
                            32.
                        } else if leads.mixed() {
                            23.
                        } else {
                            19.
                        };
                        for head in 0..leads.count() {
                            slot.spawn((Managed, Plug(leads.standard(head)).icon(size)));
                        }
                        slot.spawn((
                            Managed,
                            Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_children(|words| {
                            let title = if !multiple && leads.b.is_some() {
                                format!("2 × {name}")
                            } else {
                                name.to_owned()
                            };
                            let mut standard = words.spawn(label(&title, 12., PAPER));
                            if !multiple {
                                standard
                                    .insert(Name::new(format!("Reading/Build/{tool:?}/Connector")));
                            }
                            if cost != 0 {
                                words.spawn(label(&format!("+{}", amount(cost)), 12., GOLD));
                            }
                        });
                    });
                }
            });
            main.spawn(navigation("Customize charger"))
                .with_child((CustomizeLabel, label("Customize charger   ›", 13., PAPER)));
        });
        q.spawn(page(true)).with_children(|details| {
            details.spawn(line()).with_children(|r| {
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
                .with_child(label(
                    &format!("Swivel   +\u{24}{price}"),
                    13.,
                    PAPER,
                ));
            });
            details.spawn((
                Summary,
                Name::new("Reading/Build/Kit"),
                label("", 12.5, DIM),
            ));
            details
                .spawn(navigation("Back to connectors"))
                .with_child(label("‹   Back to connectors", 13., PAPER));
        });
    });
}

#[allow(clippy::type_complexity)]
fn paint(
    kit: Res<Kit>,
    build: Res<BuildState>,
    game: Res<GameState>,
    page: Res<Customizing>,
    mut pages: Query<(&Page, &mut Node)>,
    mut controls: Query<(&Pick, &Interaction, &mut BorderColor, &mut BackgroundColor)>,
    mut labels: Query<
        (
            &mut Text,
            &mut TextColor,
            Option<&Quote>,
            Has<CustomizeLabel>,
        ),
        Or<(With<Summary>, With<Quote>, With<CustomizeLabel>)>,
    >,
) {
    for (view, mut node) in &mut pages {
        let show = (page.0 == Some(view.tool)) == view.customizing;
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (item, i, mut edge, mut fill) in &mut controls {
        let active = match *item {
            Pick::Customize => false,
            Pick::Wiring(w) => w == kit.wiring,
            Pick::Finish(j) => j == kit.finish,
            Pick::Swivel => kit.swivel,
        };
        let face = if active {
            ButtonFace::SERVICE
        } else {
            ButtonFace::STANDARD
        };
        let (bg, border) = face.paint(*i);
        edge.set_if_neq(border);
        fill.set_if_neq(bg);
    }
    for (mut text, mut color, quote, customize) in &mut labels {
        if let Some(q) = quote {
            let price = if build.selected_tool == q.0 {
                kit.price(q.0)
            } else {
                q.0.cost()
            };
            text.set_if_neq(Text::new(amount(price)));
        } else {
            let funds = game.can_afford_build(kit.price(build.selected_tool));
            if customize {
                let message = if !funds {
                    "Customize   ·   Insufficient funds   ›"
                } else if kit.finish != 0 || kit.swivel {
                    "Edit customization   ›"
                } else {
                    "Customize charger   ›"
                };
                text.set_if_neq(Text::new(message));
                color.set_if_neq(TextColor(if funds { PAPER } else { WARNING }));
                continue;
            }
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
    fn customization_opens_without_purchases_and_resets_on_a_model_change() {
        let mut app = App::new();
        app.init_resource::<Kit>()
            .init_resource::<Customizing>()
            .init_resource::<BuildState>()
            .init_resource::<ViewMode>()
            .add_systems(Update, choose);
        let press = |app: &mut App, pick| {
            let button = app.world_mut().spawn((pick, Interaction::Pressed)).id();
            app.update();
            app.world_mut().despawn(button);
        };
        press(&mut app, Pick::Swivel);
        press(&mut app, Pick::Customize);
        assert_eq!(*app.world().resource::<Kit>(), Kit::default());
        press(&mut app, Pick::Swivel);
        press(&mut app, Pick::Finish(2));
        press(&mut app, Pick::Wiring(Wiring::Nacs));
        press(&mut app, Pick::Customize);
        let chosen = *app.world().resource::<Kit>();
        assert_eq!(
            chosen,
            Kit {
                finish: 2,
                swivel: true,
                wiring: Wiring::Original
            }
        );
        assert_eq!(chosen.price(BuildTool::ChargerL2), 3085);
        press(&mut app, Pick::Customize);
        app.world_mut().resource_mut::<BuildState>().selected_tool = BuildTool::ChargerDCFC150;
        app.update();
        assert_eq!(app.world().resource::<Customizing>().0, None);
        assert_eq!(*app.world().resource::<Kit>(), chosen);
    }

    #[test]
    fn a_kit_keeps_every_dollar_of_the_quote_visible() {
        assert_eq!(amount(40000), "$40k");
        assert_eq!(amount(40170), "$40,170");
        assert_eq!(amount(3085), "$3,085");
    }
}
