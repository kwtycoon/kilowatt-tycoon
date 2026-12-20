//! The company, challenge and operator picker share the same setup screen.
//! Only the core loads or replaces a company, including after a restart.
use super::*;
use crate::live::preview::site::catalog;
use crate::live::{deck::money, operators::Portrait};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::SiteArchetype,
    save::{CompanySaves, SaveAction, SaveStatus, SaveSummary},
    weekly::{Weekly, WeeklyChoice, WeeklyRecords},
};

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Page {
    #[default]
    Home,
    Replace,
    Challenge(WeeklyChoice),
    Explore,
}

#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
enum ButtonAction {
    Resume,
    New,
    Confirm,
    Weekly,
    Explore,
    Sample(usize),
    Older,
    Newer,
    Play,
    Back,
    Menu,
}

pub(super) fn install(app: &mut App) {
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        PreUpdate,
        from_launcher
            .after(super::navigate)
            .run_if(in_state(AppState::Playing))
            .run_if(resource_exists::<SetupStep>),
    );
    app.init_resource::<Page>()
        .add_systems(OnEnter(AppState::Loading), |mut page: ResMut<Page>| {
            *page = Page::Home;
        })
        .add_systems(
            PreUpdate,
            interact
                .after(UiSystems::Focus)
                .before(super::navigate)
                .run_if(in_state(AppState::Playing))
                .run_if(resource_exists::<SetupStep>),
        );
}

// A browser storage key is only a hint. Wait for the save plugin to read
// both generations. A stale choice must land on the ordinary review screen
// and can never authorize replacing a company.
#[cfg(target_arch = "wasm32")]
#[allow(clippy::too_many_arguments)]
fn from_launcher(
    mut commands: Commands,
    saves: Res<CompanySaves>,
    mut requests: MessageWriter<SaveAction>,
    mut profile: ResMut<PlayerProfile>,
    mut tutorial: ResMut<TutorialState>,
    roots: Query<Entity, With<states::CharacterSetupUI>>,
) {
    use wasm_bindgen::prelude::*;
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = takeLaunchChoice)]
        fn take_choice() -> Option<String>;
        #[wasm_bindgen(js_name = launchChoiceHandled)]
        fn handled(accepted: bool);
    }
    let Some(choice) = take_choice() else { return };
    if choice == "continue" && saves.show_continue && saves.summary.is_some() {
        requests.write(SaveAction::Continue);
        handled(true);
    } else if saves.summary.is_none()
        && matches!(saves.status, SaveStatus::Idle | SaveStatus::Disabled)
        && let Some((id, name)) = choice.split_once(':')
        && let Some(operator) = CharacterKind::all()
            .into_iter()
            .find(|k| k.call_sign() == id)
        && !name.trim().is_empty()
        && name.chars().count() <= 20
        && !name.chars().any(char::is_control)
    {
        profile.character = Some(operator);
        profile.name = name.trim().to_owned();
        states::finish_character_setup(&mut commands, &roots, &mut tutorial);
        handled(true);
    } else {
        handled(false);
    }
}

pub(super) fn storage_warning(saves: &CompanySaves) -> Option<String> {
    matches!(saves.status, SaveStatus::Recovered | SaveStatus::Failed(_))
        .then(|| saves.note())
        .flatten()
}

fn button(p: &mut ChildSpawnerCommands, face: &Face, choice: ButtonAction, title: &str, key: &str) {
    let tone = match choice {
        ButtonAction::Resume | ButtonAction::Play => Control::Primary,
        ButtonAction::Confirm => Control::Danger,
        _ => Control::Secondary,
    };
    let name = title.trim_start_matches("← ").trim_end_matches(" →");
    action(
        p,
        face,
        tone,
        title,
        key,
        (choice, Name::new(name.to_owned())),
    );
}

pub(super) fn picker_action(p: &mut ChildSpawnerCommands, face: &Face, saves: &CompanySaves) {
    if saves.summary.is_some() {
        button(p, face, ButtonAction::Menu, "Back to company", "");
    } else {
        button(p, face, ButtonAction::Explore, "Explore sites", "");
    }
}

pub(super) fn present(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    page: Page,
    saves: &CompanySaves,
    records: &WeeklyRecords,
    weekly_menu: bool,
) {
    let slot = saves.summary.as_ref().filter(|_| saves.show_continue);
    match (page, slot) {
        (Page::Explore, _) => explore(p, face, assets),
        (Page::Challenge(choice), _) => challenge(p, face, assets, choice, records),
        (Page::Replace, Some(summary)) => confirm(p, face, assets, summary),
        (Page::Home, Some(summary)) => company(p, face, assets, summary, saves, weekly_menu),
        _ => choose(p, face, assets, saves),
    }
}

fn explore(p: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer) {
    #[cfg(target_arch = "wasm32")]
    crate::live::web_assets::show_location_photos();
    p.spawn(panel(1218.)).with_children(|body| {
        body.spawn(spread()).with_children(|header| {
            header.spawn(column(5.)).with_children(|intro| {
                intro.spawn(label(face, "Explore sites", 34., PAPER));
                intro.spawn(label(
                    face,
                    "Pick a site to play a practice shift. Your company and scores stay unchanged.",
                    18.,
                    BODY,
                ));
            });
            button(header, face, ButtonAction::Back, "Back", "Esc");
        });
        for (group, title) in [(true, "Everyday charging"), (false, "Special sites")] {
            body.spawn(column(12.)).with_children(|section| {
                section.spawn(label(face, title, 20., MINT));
                section.spawn(spread()).with_children(|cards| {
                    for (i, site) in catalog()
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| s.adaptive == group)
                    {
                        cards
                            .spawn((
                                Button,
                                ButtonAction::Sample(i),
                                Control::Secondary,
                                Name::new(site.name.clone()),
                                Node {
                                    border_radius: BorderRadius::all(px(14.)),
                                    width: px(276),
                                    height: px(248),
                                    border: UiRect::all(px(2)),
                                    ..column(0.)
                                },
                                surface(RAISED),
                            ))
                            .with_children(|card| {
                                card.spawn((
                                    ImageNode::new(assets.load(format!(
                                        "kw://v2/live/locations/{}.jpg",
                                        site.photo
                                    ))),
                                    crate::live::hud::PhotoCrop::new(272. / 133., 0.5),
                                    Node {
                                        border_radius: BorderRadius::top(px(12)),
                                        width: px(272),
                                        height: px(133),
                                        min_height: px(0),
                                        flex_shrink: 0.,
                                        ..default()
                                    },
                                    Pickable::IGNORE,
                                ));
                                card.spawn((
                                    Node {
                                        padding: UiRect::all(px(14)),
                                        ..column(5.)
                                    },
                                    Pickable::IGNORE,
                                ))
                                .with_children(|info| {
                                    info.spawn(label(face, &site.name, 21., PAPER));
                                    info.spawn(label(face, &site.description, 16., BODY));
                                    info.spawn((
                                        Node {
                                            margin: UiRect::top(px(6)),
                                            ..spread()
                                        },
                                        Pickable::IGNORE,
                                    ))
                                    .with_children(|line| {
                                        line.spawn(label(
                                            face,
                                            format!("{} chargers", site.sample),
                                            16.,
                                            DIM,
                                        ));
                                        line.spawn(label(
                                            face,
                                            format!("{}  ·  Play  →", i + 1),
                                            16.,
                                            MINT,
                                        ));
                                    });
                                });
                            });
                    }
                });
            });
        }
    });
}

// Use the same campaign photography as the locations drawer. The operator
// portrait below the image is a live render of the selected character.
fn station(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    site: &str,
    archetype: SiteArchetype,
    operator: CharacterKind,
) {
    let file = &catalog()
        .iter()
        .find(|layout| layout.map == archetype)
        .expect("every campaign property has an Explore photo")
        .photo;
    p.spawn((
        Node {
            border_radius: BorderRadius::all(px(14.)),
            width: px(348),
            flex_shrink: 0.,
            ..column(0.)
        },
        surface(RAISED),
    ))
    .with_children(|card| {
        card.spawn((
            ImageNode::new(assets.load(format!("kw://v2/live/locations/{file}.jpg"))),
            Node {
                border_radius: BorderRadius::top(px(14)),
                width: px(348),
                height: px(174),
                ..default()
            },
            Pickable::IGNORE,
        ));
        card.spawn(Node {
            padding: UiRect::all(px(19)),
            flex_grow: 1.,
            justify_content: JustifyContent::SpaceEvenly,
            ..column(16.)
        })
        .with_children(|info| {
            info.spawn(row(8.)).with_children(|line| {
                line.spawn(icon(assets, "pin", 22., AMBER));
                line.spawn(label(face, site, 21., PAPER));
            });
            info.spawn((
                Node {
                    height: px(1),
                    ..default()
                },
                BackgroundColor(LINE),
            ));
            info.spawn(row(14.)).with_children(|line| {
                line.spawn((
                    ImageNode::default(),
                    Portrait(operator),
                    Node {
                        border_radius: BorderRadius::all(px(12)),
                        width: px(68),
                        height: px(68),
                        ..default()
                    },
                ));
                line.spawn(column(5.)).with_children(|name| {
                    name.spawn(label(face, operator.display_name(), 19., PAPER));
                    name.spawn(label(face, benefit(operator).1, 15., BODY));
                });
            });
        });
    });
}

fn split() -> impl Bundle {
    (
        Node {
            border_radius: BorderRadius::all(px(20.)),
            width: px(960),
            padding: UiRect::all(px(30)),
            border: UiRect::all(px(1)),
            column_gap: px(32),
            align_items: AlignItems::Stretch,
            ..default()
        },
        surface(NAVY),
        BoxShadow::new(Color::BLACK.with_alpha(0.39), px(0), px(16), px(0), px(54)),
    )
}

fn details() -> Node {
    Node {
        flex_grow: 1.,
        flex_basis: px(0),
        min_width: px(0),
        justify_content: JustifyContent::SpaceBetween,
        ..column(21.)
    }
}

fn company(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    saved: &SaveSummary,
    saves: &CompanySaves,
    weekly_menu: bool,
) {
    p.spawn(split()).with_children(|panel| {
        station(
            panel,
            face,
            assets,
            &saved.site,
            saved.archetype,
            saved.operator,
        );
        panel.spawn(details()).with_children(|content| {
            content.spawn(column(9.)).with_children(|head| {
                head.spawn(row(7.)).with_children(|title| {
                    title.spawn(icon(assets, "zap", 22., AMBER));
                    let date = if saved.year == 1 && saved.month == 1 {
                        format!("DAY {}", saved.day)
                    } else {
                        format!(
                            "YEAR {}   /   MONTH {}   /   DAY {}",
                            saved.year, saved.month, saved.day
                        )
                    };
                    title.spawn(label(
                        face,
                        format!("{date}     ·     BUILD MODE"),
                        16.,
                        AMBER,
                    ));
                });
                head.spawn(label(
                    face,
                    format!("Welcome back, {}", saved.company),
                    32.,
                    PAPER,
                ));
                let sites = if saved.sites == 1 {
                    "station"
                } else {
                    "stations"
                };
                head.spawn(label(
                    face,
                    format!(
                        "{} on hand    ·    {} {sites}",
                        money(saved.cash),
                        saved.sites
                    ),
                    18.,
                    BODY,
                ));
            });
            content.spawn(column(8.)).with_children(|note| {
                if let Some(offer) = &saved.offer {
                    note.spawn(label(face, offer, 20., MINT));
                }
                if let Some(warning) = storage_warning(saves) {
                    note.spawn(label(face, warning, 16., CORAL));
                } else {
                    note.spawn(label(
                        face,
                        "No time passed while you were away.",
                        16.,
                        BODY,
                    ));
                }
            });
            content.spawn(column(12.)).with_children(|buttons| {
                button(
                    buttons,
                    face,
                    ButtonAction::Resume,
                    "Continue company",
                    "Enter",
                );
                buttons.spawn(spread()).with_children(|line| {
                    button(line, face, ButtonAction::New, "New game", "");
                    button(line, face, ButtonAction::Explore, "Explore sites", "");
                });
                if weekly_menu {
                    button(buttons, face, ButtonAction::Weekly, "Weekly challenge", "");
                }
            });
        });
    });
}

fn confirm(p: &mut ChildSpawnerCommands, face: &Face, assets: &AssetServer, saved: &SaveSummary) {
    p.spawn(panel(676.)).with_children(|p| {
        heading(p, face, assets, 0, "Start a new company?");
        p.spawn(label(
            face,
            format!(
                "Your first new save will replace {}’s day {} at {}. You can go back until you finish setting up the new company.",
                saved.company, saved.day, saved.site
            ),
            19., BODY,
        ));
        p.spawn(spread()).with_children(|p| {
            button(p, face, ButtonAction::Back, "Keep company", "Esc");
            button(p, face, ButtonAction::Confirm, "Start new game", "");
        });
    });
}

fn challenge(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    choice: WeeklyChoice,
    records: &WeeklyRecords,
) {
    let event = Weekly::preview(choice);
    let current = choice == WeeklyChoice::Current;
    p.spawn(split()).with_children(|p| {
        station(p, face, assets, event.site, event.archetype, event.operator);
        p.spawn(details()).with_children(|p| {
            p.spawn(column(10.)).with_children(|top| {
                top.spawn(spread()).with_children(|line| {
                    line.spawn(row(7.)).with_children(|title| {
                        title.spawn(icon(assets, "trophy", 23., AMBER));
                        title.spawn(label(face, if current { "WEEKLY CHALLENGE" } else { "PRACTICE" }, 15., AMBER));
                    });
                    line.spawn(label(face, &event.week, 16., BODY));
                });
                top.spawn(label(face, event.title, 31., PAPER));
                top.spawn(label(face, format!("3 days    ·    {} budget    ·    {} departures", money(event.starting_cash as f32), event.target), 17., MINT));
                top.spawn(label(face, event.description, 18., BODY));
            });
            p.spawn(column(8.)).with_children(|rules| {
                rules.spawn(label(face, "Fully charge as many vehicles as possible on time. Operating profit breaks ties.", 17., PAPER));
                if let Some(best) = records.best(&event) {
                    rules.spawn(label(face, format!("Personal best    ·    {}/{} on time    ·    {}", best.served, event.target, super::super::summary::amount(best.profit)), 16., MINT));
                }
                rules.spawn(label(face, if current {
                    "Only your best result counts. Your company stays separate."
                } else {
                    "Practice leaves your records and your company unchanged."
                }, 15., BODY));
            });
            p.spawn(column(12.)).with_children(|actions| {
                actions.spawn(spread()).with_children(|line| {
                    if choice != WeeklyChoice::Practice(Weekly::PRACTICE_WEEKS) {
                        button(line, face, ButtonAction::Older, "← Previous week", "");
                    }
                    if !current {
                        button(line, face, ButtonAction::Newer, "Next week →", "");
                    }
                });
                actions.spawn(spread()).with_children(|line| {
                    button(line, face, ButtonAction::Back, "Back", "Esc");
                    button(line, face, ButtonAction::Play, if current { "Start challenge" } else { "Start practice" }, "Enter");
                });
            });
        });
    });
}

fn browse(choice: WeeklyChoice, older: bool) -> WeeklyChoice {
    let offset = match choice {
        WeeklyChoice::Current => 0,
        WeeklyChoice::Practice(n) => n,
    };
    let index = if older {
        offset.saturating_add(1).min(Weekly::PRACTICE_WEEKS)
    } else {
        offset.saturating_sub(1)
    };
    if index == 0 {
        WeeklyChoice::Current
    } else {
        WeeklyChoice::Practice(index)
    }
}

#[allow(clippy::too_many_arguments)]
fn interact(
    mut commands: Commands,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut page: ResMut<Page>,
    step: Res<SetupStep>,
    saves: Res<CompanySaves>,
    mut requests: MessageWriter<SaveAction>,
    #[cfg(target_arch = "wasm32")] mut resuming: Local<bool>,
    controls: Query<(&ButtonAction, &Interaction), Changed<Interaction>>,
    roots: Query<Entity, With<states::CharacterSetupUI>>,
) {
    if *step != SetupStep::CharacterSelection {
        return;
    }
    #[cfg(target_arch = "wasm32")]
    if *resuming {
        if crate::live::web_assets::station_ready() {
            *resuming = false;
            if saves.show_continue {
                requests.write(SaveAction::Continue);
            }
        }
        return;
    }
    use ButtonAction::*;
    let press = controls
        .iter()
        .find_map(|(c, i)| (*i == Interaction::Pressed).then_some(*c));
    let choice = if press.is_some() {
        press
    } else if *page != Page::Home && keys.clear_just_pressed(KeyCode::Escape) {
        Some(Back)
    } else if *page == Page::Explore {
        use KeyCode::*;
        [
            Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8,
        ]
        .into_iter()
        .position(|key| keys.clear_just_pressed(key))
        .map(Sample)
    } else if matches!(*page, Page::Challenge(_)) && keys.clear_just_pressed(KeyCode::ArrowLeft) {
        Some(Older)
    } else if matches!(*page, Page::Challenge(_)) && keys.clear_just_pressed(KeyCode::ArrowRight) {
        Some(Newer)
    } else if (*page != Page::Home || saves.show_continue)
        && (keys.clear_just_pressed(KeyCode::Enter)
            || keys.clear_just_pressed(KeyCode::NumpadEnter))
    {
        Some(match *page {
            Page::Home => Resume,
            // Destructive confirmation always takes an explicit click.
            Page::Replace => Back,
            Page::Challenge(_) => Play,
            Page::Explore => return,
        })
    } else {
        None
    };
    let Some(choice) = choice else { return };
    let next = match (*page, choice) {
        (Page::Explore, Sample(i)) => {
            let Some(layout) = catalog().get(i) else {
                return;
            };
            layout.explore(&mut commands);
            Some(SaveAction::Explore)
        }
        (Page::Home, Resume) if saves.show_continue => Some(SaveAction::Continue),
        (Page::Replace, Confirm) => Some(SaveAction::New),
        (Page::Challenge(week), Play) => Some(SaveAction::Weekly(week)),
        (Page::Home, Menu) => Some(SaveAction::Menu),
        _ => None,
    };
    if let Some(next) = next {
        // Restoring the save can be expensive even before the first 3D
        // frame. Acknowledge the actual press and paint before restoration.
        #[cfg(target_arch = "wasm32")]
        if matches!(next, SaveAction::Continue) && !crate::live::web_assets::station_ready() {
            *resuming = true;
            return;
        }
        requests.write(next);
        return;
    }
    let next = match (*page, choice) {
        (Page::Home, Explore) => Page::Explore,
        (Page::Home, Weekly) => Page::Challenge(WeeklyChoice::Current),
        (Page::Home, New) => Page::Replace,
        (Page::Challenge(week), Older | Newer) => Page::Challenge(browse(week, choice == Older)),
        (_, Back) => Page::Home,
        _ => return,
    };
    if page.set_if_neq(next) {
        for root in &roots {
            commands.entity(root).try_despawn();
        }
        commands.spawn((states::CharacterSetupUI, Node::default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher() -> App {
        let mut app = App::new();
        app.init_resource::<Page>()
            .init_resource::<SetupStep>()
            .init_resource::<CompanySaves>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<SaveAction>()
            .add_systems(Update, interact);
        app
    }

    fn press(app: &mut App, choice: ButtonAction) {
        app.world_mut().spawn((choice, Interaction::Pressed));
        app.update();
    }

    fn requests(app: &mut App) -> Vec<SaveAction> {
        app.world_mut()
            .resource_mut::<Messages<SaveAction>>()
            .drain()
            .collect()
    }

    #[test]
    fn enter_belongs_to_the_operator_picker_until_a_company_is_available() {
        let mut app = launcher();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert!(requests(&mut app).is_empty());
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Enter)
        );

        app.world_mut().resource_mut::<CompanySaves>().show_continue = true;
        app.update();
        assert!(matches!(
            requests(&mut app).as_slice(),
            [SaveAction::Continue]
        ));
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Enter)
        );
    }

    #[test]
    fn explore_from_either_home_only_starts_a_sample_on_a_card_press() {
        for i in 0..catalog().len() {
            let mut app = launcher();
            app.world_mut().resource_mut::<CompanySaves>().show_continue = i % 2 == 0;
            press(&mut app, ButtonAction::Explore);
            assert_eq!(*app.world().resource::<Page>(), Page::Explore);
            assert!(requests(&mut app).is_empty());
            press(&mut app, ButtonAction::Back);
            assert_eq!(*app.world().resource::<Page>(), Page::Home);
            press(&mut app, ButtonAction::Explore);
            press(&mut app, ButtonAction::Sample(i));
            assert!(matches!(
                requests(&mut app).as_slice(),
                [SaveAction::Explore]
            ));
        }
    }

    #[test]
    fn starting_over_requires_an_explicit_second_choice() {
        let mut app = launcher();
        app.world_mut().resource_mut::<CompanySaves>().show_continue = true;
        press(&mut app, ButtonAction::New);
        assert_eq!(*app.world().resource::<Page>(), Page::Replace);
        assert!(requests(&mut app).is_empty());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert_eq!(*app.world().resource::<Page>(), Page::Home);
        assert!(requests(&mut app).is_empty());
        press(&mut app, ButtonAction::New);
        press(&mut app, ButtonAction::Confirm);
        assert!(matches!(requests(&mut app).as_slice(), [SaveAction::New]));
    }

    #[test]
    fn reviewing_old_weeks_keeps_the_company_untouched() {
        let mut app = launcher();
        press(&mut app, ButtonAction::Weekly);
        press(&mut app, ButtonAction::Older);
        press(&mut app, ButtonAction::Older);
        press(&mut app, ButtonAction::Newer);
        assert!(requests(&mut app).is_empty());
        press(&mut app, ButtonAction::Play);
        assert!(matches!(
            requests(&mut app).as_slice(),
            [SaveAction::Weekly(WeeklyChoice::Practice(1))]
        ));
    }

    #[test]
    fn practice_pager_stops_at_both_ends() {
        let mut choice = WeeklyChoice::Current;
        assert_eq!(browse(choice, false), choice);
        for i in 1..=Weekly::PRACTICE_WEEKS {
            choice = browse(choice, true);
            assert_eq!(choice, WeeklyChoice::Practice(i));
        }
        assert_eq!(browse(choice, true), choice);
        for _ in 0..Weekly::PRACTICE_WEEKS {
            choice = browse(choice, false);
        }
        assert_eq!(choice, WeeklyChoice::Current);
    }
}
