//! Native presentation of the normal first-play flow. Keep the game's
//! card/submit/tutorial buttons and the original editable name entities.
use super::ViewMode;
use bevy::{
    prelude::*,
    ui::{FocusPolicy, UiSystems},
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{
        CharacterKind, CharacterPerk, MultiSiteManager, PlayerProfile, TutorialState, TutorialStep,
    },
    states::{self, AppState, SetupStep},
    ui,
};

pub(super) mod assistance;
mod briefing;
mod home;

const NAVY: Color = Color::srgb_u8(10, 22, 36);
const RAISED: Color = Color::srgb_u8(24, 40, 58);
const HOVER: Color = Color::srgb_u8(34, 55, 75);
const LINE: Color = Color::srgb_u8(60, 80, 100);
const INK: Color = Color::srgb_u8(9, 39, 38);
const PAPER: Color = Color::srgb_u8(250, 248, 238);
const BODY: Color = Color::srgb_u8(192, 207, 222);
const DIM: Color = Color::srgb_u8(152, 174, 196);
const MINT: Color = Color::srgb_u8(116, 233, 176);
const AMBER: Color = Color::srgb_u8(255, 202, 79);
const CORAL: Color = Color::srgb_u8(255, 148, 130);

#[derive(Resource)]
struct Face(Handle<Font>);

#[derive(Component)]
enum Control {
    Card(CharacterKind),
    Primary,
    Secondary,
    Submit,
    Danger,
}

#[derive(Component)]
struct Back;

#[derive(Component)]
struct Turn(KeyCode);

#[derive(Component)]
struct Selected(CharacterKind);

#[derive(Component)]
enum NameLabel {
    Count,
    Tip,
}

#[derive(Component)]
struct Coach;

pub(super) fn install(app: &mut App, connected: bool) {
    briefing::install(app, connected);
    assistance::install(app);
    let font = app
        .world()
        .resource::<AssetServer>()
        .load("kw://v2/art/Lato-Bold.ttf");
    app.insert_resource(Face(font));
    if connected {
        // The connected company owns the shift. Only the trapped driver's
        // assistance card and its button highlights are shared with solo.
        app.add_systems(PostUpdate, refresh.before(UiSystems::Prepare));
        return;
    }
    home::install(app);
    app.add_systems(
        PreUpdate,
        navigate
            .after(UiSystems::Focus)
            .run_if(in_state(AppState::Playing)),
    )
    .add_systems(
        PostUpdate,
        (
            launch,
            setup.before(super::operators::Portraits),
            tutorial,
            position_guide,
            refresh,
        )
            .chain()
            .before(UiSystems::Prepare),
    );
}

fn row(gap: f32) -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: px(gap),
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
fn spread() -> Node {
    Node {
        width: percent(100),
        justify_content: JustifyContent::SpaceBetween,
        ..row(14.)
    }
}
fn label(face: &Face, content: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(content),
        TextFont {
            font: face.0.clone().into(),
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    )
}
fn icon(assets: &AssetServer, id: &str, size: f32, color: Color) -> impl Bundle {
    (
        ImageNode::new(assets.load(format!("kw://v2/art/icons/{id}.png"))).with_color(color),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    )
}
fn benefit(kind: CharacterKind) -> (&'static str, String) {
    match kind.perk() {
        CharacterPerk::UtilityInsider {
            demand_charge_multiplier: m,
        } => (
            "zap",
            format!("{:.0}% lower demand charges", 100. * (1. - m)),
        ),
        CharacterPerk::CustomerMagnet {
            demand_multiplier: m,
        } => (
            "star",
            format!("{:.0}% more walk-in customers", 100. * (m - 1.)),
        ),
        CharacterPerk::EfficiencyFreak {
            downtime_multiplier: m,
        } => (
            "wrench",
            format!("Repair work {:.0}% faster", 100. * (1. - m)),
        ),
    }
}
fn surface(color: Color) -> impl Bundle {
    (BackgroundColor(color), BorderColor::all(LINE))
}
fn overlay() -> impl Bundle {
    (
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
        BackgroundColor(NAVY.with_alpha(0.59)),
        GlobalZIndex(1800),
    )
}
fn panel(width: f32) -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(px(20.)),
            width: px(width),
            max_width: percent(96),
            padding: UiRect::all(px(32)),
            border: UiRect::all(px(1)),
            ..column(24.)
        },
        surface(NAVY),
        BoxShadow::new(Color::BLACK.with_alpha(0.39), px(0), px(16), px(0), px(54)),
    )
}
fn heading(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    stage: usize,
    title: &str,
) {
    parent.spawn(column(12.)).with_children(|head| {
        head.spawn(spread()).with_children(|line| {
            line.spawn(row(7.)).with_children(|brand| {
                brand.spawn(icon(assets, "zap", 21., AMBER));
                brand.spawn(label(face, "KILOWATT TYCOON", 15., AMBER));
            });
            if stage > 0 {
                line.spawn(row(7.)).with_children(|steps| {
                    steps.spawn(label(face, format!("Step {stage} of 3"), 15., BODY));
                    for n in 1..=3 {
                        steps.spawn((
                            Node {
                                border_radius: BorderRadius::MAX,
                                width: px(26),
                                height: px(5),
                                ..default()
                            },
                            BackgroundColor(if n <= stage { MINT } else { LINE }),
                        ));
                    }
                });
            }
        });
        head.spawn(label(face, title, 37., PAPER));
    });
}

fn action(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    control: Control,
    title: &str,
    key: &str,
    tag: impl Bundle,
) {
    let (fg, bg) = match control {
        Control::Secondary => (PAPER, RAISED),
        Control::Danger => (INK, CORAL),
        _ => (INK, MINT),
    };
    parent
        .spawn((
            Button,
            tag,
            control,
            Node {
                border_radius: BorderRadius::all(px(11.)),
                height: px(55),
                padding: UiRect::horizontal(px(21)),
                border: UiRect::all(px(1)),
                justify_content: JustifyContent::Center,
                ..row(18.)
            },
            surface(bg),
        ))
        .with_children(|button| {
            button.spawn(label(face, title, 19., fg));
            if !key.is_empty() {
                button
                    .spawn((
                        Node {
                            border_radius: BorderRadius::all(px(5)),
                            padding: UiRect::axes(px(7), px(3)),
                            border: UiRect::all(px(1)),
                            ..default()
                        },
                        BorderColor::all(fg.with_alpha(0.34)),
                        Pickable::IGNORE,
                    ))
                    .with_child(label(face, key, 14., fg));
            }
        });
}

// Replace the minimal loading indicator with the game's measured asset progress.
fn launch(
    mut commands: Commands,
    face: Res<Face>,
    assets: Res<AssetServer>,
    roots: Query<Entity, Added<states::LoadingScreenUI>>,
) {
    for root in &roots {
        commands
            .entity(root)
            .despawn_children()
            .insert((
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..column(24.)
                },
                BackgroundColor(NAVY),
            ))
            .with_children(|screen| {
                screen.spawn(row(14.)).with_children(|title| {
                    title.spawn(icon(&assets, "zap", 66., AMBER));
                    title.spawn(label(&face, "Kilowatt Tycoon", 62., PAPER));
                });
                screen
                    .spawn((
                        Node {
                            border_radius: BorderRadius::MAX,
                            width: px(454),
                            height: px(6),
                            ..default()
                        },
                        BackgroundColor(RAISED),
                    ))
                    .with_child((
                        states::LoadingProgressBar,
                        Node {
                            border_radius: BorderRadius::MAX,
                            width: px(0),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(MINT),
                    ));
                screen.spawn(label(&face, "Preparing your station", 18., BODY));
            });
    }
}

pub(super) fn bio(kind: CharacterKind) -> (&'static str, &'static str) {
    match kind {
        CharacterKind::Ant => ("Fleet dispatcher", "“We saved six minutes. Take five.”"),
        CharacterKind::Mallard => (
            "Roadside café owner",
            "He can sell a $9 latte in a blackout.",
        ),
        CharacterKind::Raccoon => (
            "Former utility engineer",
            "He can hear a demand spike coming.",
        ),
    }
}

fn card(parent: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer, kind: CharacterKind) {
    let (symbol, effect) = benefit(kind);
    let (background, bio) = bio(kind);
    parent
        .spawn((
            Button,
            states::CharacterCard { kind },
            Control::Card(kind),
            Name::new(format!("Choose {}", kind.display_name())),
            Node {
                border_radius: BorderRadius::all(px(13.)),
                width: px(310),
                border: UiRect::all(px(1)),
                ..column(0.)
            },
            surface(RAISED),
        ))
        .with_children(|card| {
            card.spawn((
                ImageNode::default(),
                super::operators::Portrait(kind),
                bevy::ui::RelativeCursorPosition::default(),
                Node {
                    border_radius: BorderRadius::top(px(12)),
                    width: percent(100),
                    height: px(284),
                    flex_shrink: 0.,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|picture| {
                #[cfg(target_arch = "wasm32")]
                super::operators::cover(picture, assets, kind);
                picture
                    .spawn((
                        Selected(kind),
                        Node {
                            border_radius: BorderRadius::all(px(7)),
                            position_type: PositionType::Absolute,
                            display: Display::None,
                            top: px(12),
                            right: px(12),
                            padding: UiRect::axes(px(12), px(5)),
                            ..default()
                        },
                        BackgroundColor(MINT),
                        Pickable::IGNORE,
                    ))
                    .with_child((
                        Name::new(format!("Reading/Operator/{kind:?}")),
                        label(face, "Selected", 15., INK),
                    ));
            });
            card.spawn(Node {
                padding: UiRect::all(px(18)),
                flex_grow: 1.,
                ..column(9.)
            })
            .with_children(|info| {
                info.spawn(column(3.)).with_children(|identity| {
                    identity.spawn(label(face, kind.display_name(), 24., PAPER));
                    identity.spawn(label(face, background, 16., DIM));
                });
                info.spawn((
                    label(face, bio, 16., BODY),
                    Node {
                        min_height: px(29),
                        flex_grow: 1.,
                        ..default()
                    },
                ));
                info.spawn((
                    Node {
                        border: UiRect::top(px(1)),
                        padding: UiRect::top(px(13)),
                        ..row(10.)
                    },
                    BorderColor::all(LINE),
                ))
                .with_children(|perk| {
                    perk.spawn(icon(assets, symbol, 26., AMBER));
                    perk.spawn(column(3.)).with_children(|text| {
                        text.spawn(label(face, kind.perk().name(), 17., AMBER));
                        text.spawn(label(face, effect, 16., PAPER));
                    });
                });
            });
        });
}

fn choose(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    saves: &kilowatt_tycoon::save::CompanySaves,
) {
    parent.spawn(panel(1032.)).with_children(|panel| {
        heading(panel, face, assets, 1, "Choose your operator");
        if let Some(warning) = home::storage_warning(saves) {
            panel.spawn(label(face, warning, 16., CORAL));
        }
        panel
            .spawn(Node {
                align_items: AlignItems::Stretch,
                ..spread()
            })
            .with_children(|cards| {
                for kind in CharacterKind::all() {
                    card(cards, face, assets, kind);
                }
            });
        panel.spawn(spread()).with_children(|actions| {
            actions.spawn(row(10.)).with_children(|hint| {
                for (glyph, key) in [("←", KeyCode::ArrowLeft), ("→", KeyCode::ArrowRight)] {
                    hint.spawn((
                        Button,
                        Turn(key),
                        Name::new(if key == KeyCode::ArrowLeft {
                            "Previous operator"
                        } else {
                            "Next operator"
                        }),
                        Control::Secondary,
                        Node {
                            border_radius: BorderRadius::all(px(6.)),
                            width: px(42),
                            height: px(39),
                            border: UiRect::all(px(1)),
                            justify_content: JustifyContent::Center,
                            ..row(0.)
                        },
                        surface(RAISED),
                    ))
                    .with_child(label(face, glyph, 20., PAPER));
                }
                hint.spawn(label(face, "Switch operator", 16., BODY));
            });
            home::picker_action(actions, face, saves);
            action(
                actions,
                face,
                Control::Primary,
                "Continue",
                "Enter",
                states::NextButton,
            );
        });
    });
}

// Reparent the original text and caret. This preserves the random suggestion,
// keyboard layout, cursor timer, character limit and name validation.
fn name(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    kind: CharacterKind,
    field: [Entity; 2],
) {
    parent.spawn(panel(656.)).with_children(|panel| {
        heading(panel, face, assets, 2, "Name your operator");
        panel.spawn(row(16.)).with_children(|row| {
            row.spawn((
                ImageNode::default(),
                super::operators::Portrait(kind),
                Node {
                    border_radius: BorderRadius::all(px(11)),
                    width: px(86),
                    height: px(86),
                    ..default()
                },
            ));
            row.spawn(column(6.)).with_children(|title| {
                title.spawn(label(face, kind.display_name(), 23., PAPER));
                title.spawn(label(
                    face,
                    format!("{}   ·   {}", kind.perk().name(), benefit(kind).1),
                    17.,
                    AMBER,
                ));
            });
        });
        panel.spawn(column(10.)).with_children(|entry| {
            entry.spawn(spread()).with_children(|caption| {
                caption.spawn(label(face, "Operator name", 18., PAPER));
                caption.spawn((NameLabel::Count, label(face, "", 15., DIM)));
            });
            entry
                .spawn((
                    Node {
                        border_radius: BorderRadius::all(px(11)),
                        width: percent(100),
                        height: px(62),
                        border: UiRect::all(px(1)),
                        padding: UiRect::horizontal(px(16)),
                        ..row(1.)
                    },
                    BackgroundColor(RAISED),
                    BorderColor::all(MINT),
                ))
                .add_children(&field);
            entry.spawn((NameLabel::Tip, label(face, "", 16., BODY)));
        });
        panel.spawn(spread()).with_children(|actions| {
            action(actions, face, Control::Secondary, "Back", "Esc", Back);
            action(
                actions,
                face,
                Control::Submit,
                "Continue",
                "Enter",
                states::StartButton,
            );
        });
    });
}

/// Only the isolated return check opts into the weekly challenge menu.
#[derive(Resource)]
pub(super) struct WeeklyMenu;

#[allow(clippy::too_many_arguments)]
fn setup(
    mut commands: Commands,
    face: Res<Face>,
    assets: Res<AssetServer>,
    profile: Res<PlayerProfile>,
    step: Option<Res<SetupStep>>,
    page: Res<home::Page>,
    saves: Res<kilowatt_tycoon::save::CompanySaves>,
    records: Res<kilowatt_tycoon::weekly::WeeklyRecords>,
    weekly_menu: Option<Res<WeeklyMenu>>,
    added: Query<(Entity, Option<&Children>), Added<states::CharacterSetupUI>>,
    text: Query<Entity, With<states::NameInputText>>,
    caret: Query<Entity, With<states::BlinkingCursor>>,
) {
    let (Some(step), Some(kind)) = (step, profile.character) else {
        return;
    };
    for (root, old) in &added {
        #[cfg(target_arch = "wasm32")]
        commands.entity(root).insert(
            ImageNode::new(assets.load("kw://v2/live/locations/first-street.jpg"))
                .with_mode(NodeImageMode::Stretch)
                .with_color(Color::srgb(0.37, 0.43, 0.50)),
        );
        commands
            .entity(root)
            .insert(overlay())
            .with_children(|screen| match *step {
                SetupStep::CharacterSelection => {
                    home::present(
                        screen,
                        &face,
                        &assets,
                        *page,
                        &saves,
                        &records,
                        weekly_menu.is_some(),
                    );
                }
                SetupStep::NameInput => name(
                    screen,
                    &face,
                    &assets,
                    kind,
                    [text.single().unwrap(), caret.single().unwrap()],
                ),
            });
        if let Some(old) = old {
            for e in old.iter() {
                commands.entity(e).try_despawn();
            }
        }
    }
}

// Send keyboard choices to exactly the buttons the core game consumes.
// The single extra transition (Back) retains the in-progress profile.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn navigate(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut step: Option<ResMut<SetupStep>>,
    profile: Res<PlayerProfile>,
    tutorial: Res<TutorialState>,
    root: Query<Entity, With<states::CharacterSetupUI>>,
    mut controls: Query<
        (
            &mut Interaction,
            Option<&states::CharacterCard>,
            Has<states::NextButton>,
            Has<Back>,
            Has<ui::TutorialSkipButton>,
        ),
        (With<Control>, Without<Turn>),
    >,
    turns: Query<(&Turn, &Interaction), Changed<Interaction>>,
) {
    use KeyCode::*;
    match step.as_deref_mut() {
        Some(SetupStep::CharacterSelection) => {
            let all = CharacterKind::all();
            let index = all
                .iter()
                .position(|k| Some(*k) == profile.character)
                .unwrap_or_default();
            let turn = turns
                .iter()
                .find_map(|(turn, press)| (*press == Interaction::Pressed).then_some(turn.0));
            let submit = keys.any_just_pressed([Enter, NumpadEnter]);
            let left = keys.just_pressed(ArrowLeft)
                || turn == Some(ArrowLeft)
                || (keys.just_pressed(Tab) && keys.any_pressed([ShiftLeft, ShiftRight]));
            let pick = if submit {
                keys.clear_just_pressed(Enter);
                keys.clear_just_pressed(NumpadEnter);
                None
            } else if left {
                Some((index + all.len() - 1) % all.len())
            } else if keys.any_just_pressed([ArrowRight, Tab]) || turn == Some(ArrowRight) {
                Some((index + 1) % all.len())
            } else {
                [Digit1, Digit2, Digit3]
                    .iter()
                    .position(|&key| keys.just_pressed(key))
            };
            for (mut press, card, next, ..) in &mut controls {
                if (next && submit) || card.is_some_and(|c| pick.is_some_and(|i| c.kind == all[i]))
                {
                    *press = Interaction::Pressed;
                }
            }
        }
        Some(current @ SetupStep::NameInput) => {
            if keys.just_pressed(Escape)
                || controls
                    .iter()
                    .any(|(press, _, _, back, ..)| back && *press == Interaction::Pressed)
            {
                keys.clear_just_pressed(Escape);
                *current = SetupStep::CharacterSelection;
                for e in &root {
                    commands.entity(e).try_despawn();
                }
                commands.spawn((states::CharacterSetupUI, Node::default()));
            }
        }
        None if tutorial.current_step == Some(TutorialStep::Welcome)
            && keys.just_pressed(Escape) =>
        {
            // A skip should not also pause the station.
            keys.clear_just_pressed(Escape);
            for (mut press, _, _, _, skip) in &mut controls {
                if skip {
                    *press = Interaction::Pressed;
                }
            }
        }
        _ => {}
    }
}

fn welcome(
    parent: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    profile: &PlayerProfile,
    sites: &MultiSiteManager,
) {
    parent.spawn(panel(674.)).with_children(|panel| {
        heading(
            panel,
            face,
            assets,
            3,
            &format!("Welcome, {}!", profile.name),
        );
        if let Some(site) = sites.active_site() {
            panel
                .spawn((
                    Node {border_radius: BorderRadius::all(px(12.)),
                        padding: UiRect::all(px(18)),
                        border: UiRect::all(px(1)),
                        ..row(14.)
                    },
                    surface(RAISED),
                ))
                .with_children(|summary| {
                    summary.spawn(icon(assets, "pin", 32., AMBER));
                    summary.spawn(column(3.)).with_children(|station| {
                        station.spawn(label(face, &site.name, 22., PAPER));
                        station.spawn(label(
                            face,
                            format!(
                                "Your first station   ·   {} charging bays",
                                site.grid.get_parking_bays().len()
                            ),
                            16.,
                            BODY,
                        ));
                    });
                });
        }
        use super::garage::shift;
        if sites.active_site().is_some_and(shift::available) {
            panel.spawn((Node {border_radius: BorderRadius::all(px(12.)),
                padding: UiRect::all(px(16)),
                border: UiRect::all(px(1)),
                ..row(14.)
            }, surface(INK))).with_children(|choice| {
                choice.spawn(Node { flex_grow: 1., flex_basis: px(0), ..column(5.) }).with_children(|copy| {
                    copy.spawn(label(face, "Take over a working station", 19., MINT));
                    copy.spawn(label(face, format!(
                        "Buy 4 DC bays and a transformer for ${}k. Fix the damaged charger yourself or hire a technician.",
                        shift::price() / 1000
                    ), 16., PAPER));
                });
                action(choice, face, Control::Primary, "Service shift", "J",
                    (shift::ServiceShift, Name::new("Open a company on service shift")));
            });
        }
        panel.spawn(label(face, "Or build from scratch, on your own or with a guided first day.", 17., BODY));
        panel.spawn(spread()).with_children(|buttons| {
            action(
                buttons,
                face,
                Control::Secondary,
                "Skip tutorial",
                "Esc",
                ui::TutorialSkipButton,
            );
            action(
                buttons,
                face,
                Control::Primary,
                "Start tutorial",
                "Enter",
                ui::TutorialNextButton,
            );
        });
    });
}

fn finish(parent: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer) {
    parent.spawn(panel(650.)).with_children(|panel| {
        heading(panel, face, assets, 0, "Your station is up and running");
        let message = "Between days, select the station name to rent another site or switch \
            locations. Only the selected station receives new drivers.";
        panel.spawn(label(face, message, 20., BODY));
        panel
            .spawn(Node {
                justify_content: JustifyContent::FlexEnd,
                ..row(0.)
            })
            .with_children(|actions| {
                action(
                    actions,
                    face,
                    Control::Primary,
                    "Return to station",
                    "Enter",
                    ui::TutorialDoneButton,
                );
            });
    });
}

fn guide(parent: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer, step: TutorialStep) {
    let (symbol, title, body) = match step {
        TutorialStep::PlaceCharger => (
            "hammer",
            "Install a charger",
            "In Build, choose a charger. Point at a marked space to preview it, then click to install. Level 2 works without a transformer.",
        ),
        TutorialStep::PlaceTransformer => (
            "zap",
            "Connect fast chargers",
            "Open Power in Build. Choose a transformer and place it on a free 2 × 2 area.",
        ),
        TutorialStep::StartDay => (
            "play",
            "Open for business",
            "Select Start day to let drivers in. You can keep building while the station is open.",
        ),
        TutorialStep::FixCharger => (
            "wrench",
            "Repair a charger",
            "Select the charger with the red warning, then choose Soft reboot to bring it back online.",
        ),
        _ => return,
    };
    parent
        .spawn((
            Node {
                border_radius: BorderRadius::all(px(14.)),
                width: px(436),
                border: UiRect::all(px(1)),
                padding: UiRect::axes(px(20), px(17)),
                ..column(10.)
            },
            surface(NAVY.with_alpha(0.97)),
            Interaction::None,
            FocusPolicy::Block,
            BoxShadow::new(Color::BLACK.with_alpha(0.22), px(0), px(6), px(0), px(22)),
        ))
        .with_children(|panel| {
            panel.spawn(spread()).with_children(|line| {
                line.spawn(row(7.)).with_children(|title| {
                    title.spawn(icon(assets, symbol, 20., AMBER));
                    title.spawn(label(
                        face,
                        format!("TUTORIAL   ·   {} / 4", step.step_number().unwrap()),
                        14.,
                        AMBER,
                    ));
                });
                line.spawn((
                    Button,
                    Control::Secondary,
                    ui::TutorialSkipButton,
                    Node {
                        border_radius: BorderRadius::all(px(7.)),
                        padding: UiRect::axes(px(11), px(6)),
                        border: UiRect::all(px(1)),
                        ..default()
                    },
                    surface(RAISED),
                ))
                .with_child(label(face, "Skip tutorial", 14., BODY));
            });
            panel.spawn(label(face, title, 23., PAPER));
            panel.spawn(label(face, body, 17., BODY));
        });
}

#[allow(clippy::too_many_arguments)]
fn tutorial(
    mut commands: Commands,
    face: Res<Face>,
    assets: Res<AssetServer>,
    state: Res<TutorialState>,
    profile: Res<PlayerProfile>,
    sites: Res<MultiSiteManager>,
    modal: Query<Entity, With<ui::TutorialOverlayRoot>>,
    pointer: Query<Entity, With<ui::TutorialPointerRoot>>,
    mut last: Local<Option<TutorialStep>>,
) {
    if *last == state.current_step {
        return;
    }
    let (Ok(full), Ok(hint)) = (modal.single(), pointer.single()) else {
        return;
    };
    *last = state.current_step;
    // Drop the previous step's buttons too. None of its controls should be
    // present (even hidden) when the next step accepts input.
    commands
        .entity(full)
        .despawn_children()
        .insert(Visibility::Hidden);
    commands
        .entity(hint)
        .despawn_children()
        .insert(Visibility::Hidden);
    let Some(step) = state.current_step else {
        return;
    };
    if step.shows_modal() {
        commands
            .entity(full)
            .insert((overlay(), Visibility::Inherited))
            .with_children(|parent| {
                if step == TutorialStep::Welcome {
                    welcome(parent, &face, &assets, &profile, &sites);
                } else {
                    finish(parent, &face, &assets);
                }
            });
    } else {
        commands
            .entity(hint)
            .insert((Coach, GlobalZIndex(390), Visibility::Inherited))
            .with_children(|parent| guide(parent, &face, &assets, step));
    }
}

fn position_guide(
    mode: Res<ViewMode>,
    state: Res<TutorialState>,
    mut hint: Query<&mut Node, With<Coach>>,
) {
    if !state.current_step.is_some_and(|step| step.shows_pointer()) {
        return;
    }
    for mut root in &mut hint {
        root.left = px(if mode.drawer || mode.locations {
            412.
        } else {
            16.
        });
        // The starter site's transformer locations run along the bottom
        // edge of the lot. Keep both corners available for placement.
        if state.current_step == Some(TutorialStep::PlaceTransformer) {
            root.top = px(86);
            root.bottom = Val::Auto;
        } else {
            root.top = Val::Auto;
            root.bottom = px(86);
        }
    }
}

#[allow(clippy::type_complexity)]
fn refresh(
    face: Res<Face>,
    profile: Res<PlayerProfile>,
    mut buttons: Query<(
        &Control,
        &Interaction,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
    mut fields: Query<
        (
            &mut TextColor,
            &mut TextFont,
            Option<&states::PlaceholderCycler>,
        ),
        Or<(With<states::NameInputText>, With<states::BlinkingCursor>)>,
    >,
    mut labels: Query<(&NameLabel, &mut Text)>,
    mut badges: Query<(&Selected, &mut Node)>,
) {
    for (badge, mut node) in &mut badges {
        let display = if Some(badge.0) == profile.character {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (control, interaction, mut bg, mut edge) in &mut buttons {
        let hot = *interaction != Interaction::None;
        let regular = if hot { HOVER } else { RAISED };
        let stroke = if hot { BODY } else { LINE };
        let (color, border) = match control {
            Control::Card(kind) if Some(*kind) == profile.character => {
                (Color::srgb_u8(20, 53, 55), MINT)
            }
            Control::Card(_) | Control::Secondary => (regular, stroke),
            Control::Danger => {
                let fill = if hot {
                    Color::srgb_u8(255, 181, 158)
                } else {
                    CORAL
                };
                (fill, fill)
            }
            Control::Submit if profile.name.trim().is_empty() => (DIM, LINE),
            Control::Submit | Control::Primary => {
                let fill = if hot {
                    Color::srgb_u8(156, 249, 202)
                } else {
                    MINT
                };
                (fill, fill)
            }
        };
        bg.set_if_neq(BackgroundColor(color));
        edge.set_if_neq(BorderColor::all(border));
    }
    let mut suggestion = false;
    for (mut color, mut font, cycler) in &mut fields {
        let tint = match cycler {
            None => MINT,
            Some(c) if c.active => {
                suggestion = true;
                DIM
            }
            _ => PAPER,
        };
        color.set_if_neq(TextColor(tint));
        if font.font != FontSource::from(&face.0) {
            font.font = face.0.clone().into();
            font.font_size = FontSize::Px(23.);
        }
    }
    for (field, mut text) in &mut labels {
        let label = match field {
            NameLabel::Count if suggestion => "Suggestion".into(),
            NameLabel::Count if profile.name.trim().is_empty() => "Name required".into(),
            NameLabel::Count => format!("{} / 20", profile.name.chars().count()),
            NameLabel::Tip if suggestion => "Type your own name or keep the suggestion.".into(),
            NameLabel::Tip => "Choose a name up to 20 characters long.".into(),
        };
        text.set_if_neq(Text::new(label));
    }
}
