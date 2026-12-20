//! Classic view controls. Both renderers send the same commands, read the
//! same local slot, and use the same booking and weekly challenge state.
use super::*;
use crate::states::{DayEndContinueButton, day_end::CustomSummaryUi};
use crate::ui::hud::format_with_commas;
use crate::ui::input::{Button, Interaction};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    ui::{FocusPolicy, UiSystems},
};

const DARK: Color = Color::srgb_u8(22, 30, 42);
const PANEL: Color = Color::srgb_u8(33, 44, 61);
const TEXT: Color = Color::srgb_u8(235, 242, 247);
const MUTED: Color = Color::srgb_u8(183, 201, 219);
const MINT: Color = Color::srgb_u8(116, 233, 176);
const GOLD: Color = Color::srgb_u8(255, 202, 79);

#[derive(Resource, Clone, Copy, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    Home,
    ConfirmNew,
    Weekly(WeeklyChoice),
    ConfirmLeave,
    ConfirmSave,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Action {
    Proceed,
    New,
    Home,
    Replace,
    Back,
    Resume,
    Menu,
    Leave,
    Discard,
    Save,
    RetryScore,
    Overwrite,
    Week(WeeklyChoice),
    Start(WeeklyChoice),
    Accept(SiteId),
    Skip(SiteId),
    Toggle,
}

#[derive(Component)]
struct Overlay;

#[derive(Component)]
pub(crate) struct ReportActions;

#[derive(Component)]
struct Style(bool);

#[derive(Resource, Default)]
struct Folded(bool);

pub(super) fn install(app: &mut App) {
    app.init_resource::<Panel>()
        .init_resource::<Folded>()
        .add_systems(
            PreUpdate,
            click
                .after(UiSystems::Focus)
                .run_if(not(resource_exists::<CustomSummaryUi>)),
        )
        .add_systems(
            PostUpdate,
            (draw, report_bar)
                .before(UiSystems::Prepare)
                .run_if(not(resource_exists::<CustomSummaryUi>)),
        )
        .add_systems(OnExit(AppState::Paused), |mut panel: ResMut<Panel>| {
            *panel = Panel::Home
        })
        .add_systems(OnExit(AppState::DayEnd), reset)
        .add_systems(OnEnter(AppState::Loading), reset);
}

fn reset(mut panel: ResMut<Panel>, mut folded: ResMut<Folded>) {
    *panel = Panel::Home;
    folded.0 = false;
}

fn click(
    mut panel: ResMut<Panel>,
    mut folded: ResMut<Folded>,
    state: Res<State<AppState>>,
    mut next: ResMut<NextState<AppState>>,
    mut buttons: Query<(&Interaction, &Action, &Style, &mut BackgroundColor), Changed<Interaction>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut messages: MessageWriter<SaveAction>,
    mut visits: ResMut<ReturnVisits>,
    saves: Res<CompanySaves>,
    setup: Option<Res<SetupStep>>,
) {
    let mut action = None;
    for (press, intent, style, mut bg) in &mut buttons {
        if *press == Interaction::Pressed {
            action = Some(*intent);
        }
        bg.0 = tone(style.0, *press != Interaction::None);
    }
    if *panel != Panel::Home && keys.clear_just_pressed(KeyCode::Escape) {
        action = Some(Action::Back);
    }
    if matches!(*panel, Panel::ConfirmSave | Panel::ConfirmLeave) {
        for key in [KeyCode::Enter, KeyCode::Space, KeyCode::KeyR] {
            if keys.clear_just_pressed(key) {
                action = Some(Action::Back);
            }
        }
    }
    if saves.show_continue
        && !saves.garage_only
        && setup.is_some()
        && *panel == Panel::Home
        && (keys.clear_just_pressed(KeyCode::Enter)
            || keys.clear_just_pressed(KeyCode::NumpadEnter))
    {
        action = Some(Action::Proceed);
    }
    let Some(action) = action else { return };
    let request = match action {
        Action::Proceed => SaveAction::Continue,
        Action::New => {
            *panel = Panel::ConfirmNew;
            return;
        }
        Action::Home => SaveAction::Menu,
        Action::Replace => SaveAction::New,
        Action::Back => {
            *panel = Panel::Home;
            return;
        }
        Action::Resume => {
            next.set(AppState::Playing);
            return;
        }
        Action::Leave => {
            *panel = Panel::ConfirmLeave;
            return;
        }
        Action::Discard => SaveAction::Discard,
        Action::Menu => SaveAction::Menu,
        Action::Overwrite => {
            *panel = Panel::ConfirmSave;
            return;
        }
        Action::Save => SaveAction::Save,
        Action::RetryScore => SaveAction::RetryScore,
        Action::Week(w) => {
            *panel = Panel::Weekly(w);
            return;
        }
        Action::Start(w) => SaveAction::Weekly(w),
        Action::Accept(site) => {
            if visits.accept(site) {
                folded.0 = true;
            }
            return;
        }
        Action::Skip(site) => {
            visits.skip(site);
            return;
        }
        Action::Toggle => {
            folded.0 = !folded.0;
            return;
        }
    };
    if *state.get() != AppState::Loading {
        // A new game or weekly run rechecks the save in Loading. Returning
        // home here exposes the previous company's Continue button for a
        // frame, just as the next press would be lost. Loading resets it.
        if !matches!(request, SaveAction::New | SaveAction::Weekly(_)) {
            *panel = Panel::Home;
        }
        messages.write(request);
    }
}

fn tone(primary: bool, hover: bool) -> Color {
    match (primary, hover) {
        (true, true) => Color::srgb_u8(166, 248, 206),
        (true, false) => MINT,
        (false, true) => Color::srgb_u8(72, 96, 119),
        _ => Color::srgb_u8(51, 69, 89),
    }
}

/// Bevy's embedded monospace face has a limited glyph set. Keep the same
/// shared copy as the full 3D typeface with printable punctuation.
pub(crate) fn plain(s: &str) -> String {
    s.replace('·', "/")
        .replace(['–', '−'], "-")
        .replace('…', "...")
        .replace('’', "'")
}

fn label(p: &mut ChildSpawnerCommands, s: impl AsRef<str>, size: f32, color: Color) {
    p.spawn((
        Text::new(plain(s.as_ref())),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
        Pickable::IGNORE,
    ));
}

fn button(p: &mut ChildSpawnerCommands, title: &str, action: Action, main: bool) {
    p.spawn((
        Button,
        Name::new(title.to_owned()),
        action,
        Style(main),
        Node {
            border_radius: BorderRadius::all(px(7)),
            min_height: px(46),
            padding: UiRect::horizontal(px(15)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(tone(main, false)),
    ))
    .with_children(|p| label(p, title, 17., if main { DARK } else { TEXT }));
}

fn row() -> Node {
    Node {
        column_gap: px(9),
        row_gap: px(8),
        align_items: AlignItems::Center,
        flex_wrap: FlexWrap::Wrap,
        ..default()
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Place {
    #[default]
    Hidden,
    Modal,
    Top,
    Lot,
}

#[derive(Default, PartialEq, Eq)]
struct Content {
    place: Place,
    portrait: Option<CharacterKind>,
    heading: String,
    fold_button: Option<&'static str>,
    title: String,
    info: String,
    note: String,
    actions: Vec<(&'static str, Action)>,
}

fn save_choice(saves: &CompanySaves) -> (&'static str, Action) {
    if saves.needs_confirmation_save() {
        ("Replace save...", Action::Overwrite)
    } else if matches!(saves.status, SaveStatus::Failed(_)) {
        ("Retry save", Action::Save)
    } else {
        ("Save now", Action::Save)
    }
}

fn home(panel: Panel, saves: &CompanySaves, records: &WeeklyRecords) -> Content {
    let mut c = Content {
        place: Place::Modal,
        ..default()
    };
    if let Panel::Weekly(choice) = panel {
        let scenario = Weekly::preview(choice);
        let offset = match choice {
            WeeklyChoice::Current => 0,
            WeeklyChoice::Practice(n) => n,
        };
        c.heading = format!(
            "{}   /   {}",
            if offset == 0 {
                "WEEKLY CHALLENGE"
            } else {
                "PRACTICE"
            },
            scenario.week
        );
        c.title = scenario.title.into();
        c.portrait = Some(scenario.operator);
        c.info = format!(
            "{}   ·   ${}   ·   3 days\n\n{}",
            scenario.site,
            format_with_commas(i64::from(scenario.starting_cash)),
            scenario.description
        );
        c.note = if offset > 0 {
            "Practice leaves your record and company untouched.".into()
        } else if let Some(best) = records.best(&scenario) {
            format!(
                "Best on this device   ·   {}/{} on time   ·   {}${:.2}",
                best.served,
                scenario.target,
                if best.profit < 0. { "-" } else { "" },
                best.profit.abs()
            )
        } else {
            format!(
                "Get {} departures out on time. Profit breaks ties.",
                scenario.target
            )
        };
        c.actions.push((
            if offset == 0 {
                "Start challenge"
            } else {
                "Start practice"
            },
            Action::Start(choice),
        ));
        if offset < Weekly::PRACTICE_WEEKS {
            c.actions.push((
                "Previous week",
                Action::Week(WeeklyChoice::Practice(offset + 1)),
            ));
        }
        if offset > 0 {
            c.actions.push((
                "Next week",
                Action::Week(if offset == 1 {
                    WeeklyChoice::Current
                } else {
                    WeeklyChoice::Practice(offset - 1)
                }),
            ));
        }
        c.actions.push(("Back", Action::Back));
    } else if let Some(s) = saves.summary.as_ref().filter(|_| saves.show_continue) {
        if panel == Panel::ConfirmNew {
            c.heading = "NEW COMPANY".into();
            c.title = format!("Replace {}?", s.company);
            c.info="The first save for the new company will replace your existing company. Your badges stay with you.".into();
            c.actions = vec![
                ("Keep company", Action::Back),
                ("Start new game", Action::Replace),
            ];
        } else {
            c.portrait = Some(s.operator);
            c.heading = format!(
                "WELCOME BACK   /   YEAR {}   MONTH {}   DAY {}",
                s.year, s.month, s.day
            );
            c.title = s.company.clone();
            c.info = format!(
                "{}   /   {}\n${} on hand   /   {}\n\n{}",
                s.operator.display_name(),
                s.site,
                format_with_commas(s.cash.round() as i64),
                if s.sites == 1 {
                    "1 station".into()
                } else {
                    format!("{} stations", s.sites)
                },
                s.offer
                    .as_deref()
                    .unwrap_or("Your station is ready. No time passed while you were away.")
            );
            c.note = saves.note().unwrap_or_default();
            c.actions = vec![
                ("Continue company", Action::Proceed),
                ("New game", Action::New),
            ];
            if saves.garage_only {
                c.note = "Open the game in 3D to resume the Garage job.".to_owned();
                c.actions.retain(|(_, action)| *action != Action::Proceed);
            }
        }
    } else {
        if matches!(saves.status, SaveStatus::Failed(_)) {
            c.note = saves.note().unwrap_or_default();
        }
        if saves.summary.is_some() {
            c.actions.push(("Back to company", Action::Home));
        }
        c.place = if c.actions.is_empty() && c.note.is_empty() {
            Place::Hidden
        } else {
            Place::Top
        };
    }
    c
}

fn pause(panel: Panel, saves: &CompanySaves, week: &Weekly, open: bool) -> Content {
    let mut c = Content {
        place: Place::Modal,
        heading: "KILOWATT TYCOON".to_owned(),
        title: "Paused".to_owned(),
        ..default()
    };
    if panel == Panel::ConfirmLeave {
        c.title = if week.active() {
            "End this attempt?"
        } else {
            "Leave this shift?"
        }
        .into();
        c.info = if week.active() {
            "Your company is safe. This attempt will end.".into()
        } else if let Some(save) = &saves.summary {
            format!(
                "You will return to {} before opening on day {}. Unsaved progress will be lost.",
                save.company, save.day
            )
        } else {
            "There is no saved checkpoint. Leaving now will lose this company.".into()
        };
        let leave = if week.active() {
            "End attempt"
        } else if open {
            "Leave shift"
        } else {
            "Leave unsaved"
        };
        c.actions = vec![("Keep playing", Action::Back), (leave, Action::Discard)];
    } else if panel == Panel::ConfirmSave {
        c.title = "Replace the unreadable save?".into();
        c.actions = vec![("Cancel", Action::Back), ("Replace", Action::Save)];
    } else {
        c.info = if week.active() {
            week.progress()
        } else if open && matches!(saves.status, SaveStatus::Saved) {
            "Continue company returns to the start of today's shift.".into()
        } else {
            saves
                .note()
                .unwrap_or_else(|| "The station clock is stopped.".into())
        };
        c.actions.push(("Resume", Action::Resume));
        if !open && !week.active() && saves.status != SaveStatus::Disabled {
            c.actions.push(save_choice(saves));
        }
        let confirm = open
            || week.active()
            || matches!(saves.status, SaveStatus::Failed(_) | SaveStatus::Disabled);
        c.actions.push((
            if week.active() {
                "Leave challenge"
            } else {
                "Company menu"
            },
            if confirm { Action::Leave } else { Action::Menu },
        ));
    }
    c
}

fn lot(
    open: bool,
    sites: &MultiSiteManager,
    visits: &ReturnVisits,
    week: &Weekly,
    folded: bool,
) -> Content {
    let mut c = Content {
        place: Place::Lot,
        ..default()
    };
    let Some(site) = sites.viewed_site_id else {
        return Content::default();
    };
    if let Some(challenge) = week.challenge() {
        c.heading = week.progress();
        if !folded && !open {
            c.info = challenge.description.into();
        }
    } else if open {
        let Some(info) = visits.progress(site) else {
            return Content::default();
        };
        c.heading = info;
    } else if let Some(job) = visits.card(site) {
        c.heading = job.title;
        if !folded {
            c.info = job.detail;
            if !job.action.is_empty() {
                c.actions.push((job.action, Action::Accept(site)));
            }
            if job.can_skip {
                c.actions.push(("Skip job", Action::Skip(site)));
            }
        }
    } else {
        return Content::default();
    };
    if !open {
        c.fold_button = Some(if folded { "Review" } else { "Hide" });
    }
    c
}

fn draw(
    mut commands: Commands,
    mut previous: Local<Content>,
    old: Query<Entity, With<Overlay>>,
    state: Res<State<AppState>>,
    step: Option<Res<SetupStep>>,
    tutorial: Res<TutorialState>,
    panel: Res<Panel>,
    saves: Res<CompanySaves>,
    records: Res<WeeklyRecords>,
    week: Res<Weekly>,
    build: Res<BuildState>,
    sites: Res<MultiSiteManager>,
    visits: Res<ReturnVisits>,
    folded: Res<Folded>,
    art: Option<Res<ImageAssets>>,
) {
    let content = match *state.get() {
        AppState::Paused => pause(*panel, &saves, &week, build.is_open),
        AppState::Playing if step.as_deref() == Some(&SetupStep::CharacterSelection) => {
            home(*panel, &saves, &records)
        }
        AppState::Playing if step.is_none() && !tutorial.is_active() => {
            lot(build.is_open, &sites, &visits, &week, folded.0)
        }
        _ => Content::default(),
    };
    if *previous == content {
        return;
    }
    for entity in &old {
        commands.entity(entity).try_despawn();
    }
    *previous = content;
    let c = &*previous;
    if c.place == Place::Hidden {
        return;
    }
    let modal = c.place == Place::Modal;
    let mut pos = Node {
        position_type: PositionType::Absolute,
        ..default()
    };
    match c.place {
        Place::Modal => {
            pos.width = percent(100);
            pos.height = percent(100);
            pos.justify_content = JustifyContent::Center;
            pos.align_items = AlignItems::Center;
        }
        Place::Top => {
            pos.right = px(20);
            pos.top = px(18);
        }
        Place::Lot => {
            // Keep the card's text clear of the web protocol drawer handle.
            pos.right = px(if cfg!(target_arch = "wasm32") { 86 } else { 24 });
            pos.bottom = px(22);
        }
        _ => {}
    }
    commands
        .spawn((
            Overlay,
            pos,
            Interaction::None,
            FocusPolicy::Block,
            BackgroundColor(if modal && step.is_some() {
                DARK
            } else if modal {
                Color::srgba(0.024, 0.043, 0.066, 0.82)
            } else {
                Color::NONE
            }),
            GlobalZIndex(if c.place == Place::Lot { 16 } else { 1500 }),
        ))
        .with_children(|p| {
            if modal
                && step.is_some()
                && let Some(art) = art.as_deref()
            {
                p.spawn((
                    ImageNode::new(art.splash_background.clone()),
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: percent(100),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            p.spawn((
                Node {
                    border_radius: BorderRadius::all(px(12)),
                    width: match c.place {
                        Place::Modal => px(698),
                        Place::Lot => px(398),
                        _ => Val::Auto,
                    },
                    max_width: percent(96),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(if modal { 22 } else { 11 }),
                    padding: UiRect::all(px(if modal { 32 } else { 16 })),
                    ..default()
                },
                BackgroundColor(if c.place == Place::Top { DARK } else { PANEL }),
            ))
            .with_children(|p| {
                if let (Some(character), Some(art)) = (c.portrait, art.as_deref()) {
                    let avatar = match character {
                        CharacterKind::Ant => &art.character_main_ant,
                        CharacterKind::Mallard => &art.character_main_mallard,
                        CharacterKind::Raccoon => &art.character_main_raccoon,
                    };
                    p.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: px(20),
                        ..default()
                    })
                    .with_children(|p| {
                        p.spawn((
                            ImageNode::new(avatar.clone()),
                            Node {
                                border_radius: BorderRadius::all(px(10)),
                                width: px(96),
                                height: px(96),
                                flex_shrink: 0.,
                                ..default()
                            },
                        ));
                        p.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: px(10),
                            ..default()
                        })
                        .with_children(|p| {
                            label(p, &c.heading, 17., MINT);
                            label(p, &c.title, 32., TEXT);
                        });
                    });
                } else {
                    if let Some(toggle) = c.fold_button {
                        // Leave the footer for Take booking and Skip. On narrow
                        // displays a third control can wrap past the screen.
                        p.spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: px(10),
                            ..default()
                        })
                        .with_children(|p| {
                            p.spawn(Node {
                                flex_direction: FlexDirection::Column,
                                flex_basis: px(0),
                                flex_grow: 1.,
                                min_width: px(0),
                                ..default()
                            })
                            .with_children(|p| label(p, &c.heading, 18., MINT));
                            button(p, toggle, Action::Toggle, false);
                        });
                    } else if !c.heading.is_empty() {
                        label(p, &c.heading, 18., MINT);
                    }
                    if !c.title.is_empty() {
                        label(p, &c.title, 32., TEXT);
                    }
                }
                if !c.info.is_empty() {
                    label(p, &c.info, if modal { 20. } else { 17. }, TEXT);
                }
                if !c.note.is_empty() {
                    label(
                        p,
                        &c.note,
                        17.,
                        if matches!(saves.status, SaveStatus::Failed(_)) {
                            GOLD
                        } else {
                            MUTED
                        },
                    );
                }
                if !c.actions.is_empty() {
                    p.spawn(row()).with_children(|p| {
                        for (i, (name, a)) in c.actions.iter().enumerate() {
                            button(
                                p,
                                name,
                                *a,
                                i == 0 && (modal || matches!(a, Action::Accept(_))),
                            );
                        }
                    });
                }
            });
        });
}

fn report_bar(
    mut commands: Commands,
    mut roots: Query<(Entity, Ref<ReportActions>)>,
    saves: Res<CompanySaves>,
    week: Res<Weekly>,
    panel: Res<Panel>,
) {
    for (id, root) in &mut roots {
        if !root.is_added() && !saves.is_changed() && !panel.is_changed() && !week.is_changed() {
            continue;
        }
        commands
            .entity(id)
            .despawn_related::<Children>()
            .with_children(|p| {
                if *panel == Panel::ConfirmLeave {
                    label(p, "Leave without saving this day?", 16., GOLD);
                } else if week.active() {
                    label(
                        p,
                        week.result_error().unwrap_or(if week.new_best() {
                            "New personal best"
                        } else {
                            "Your company is unchanged."
                        }),
                        14.,
                        if week.result_error().is_some() {
                            GOLD
                        } else {
                            MINT
                        },
                    );
                } else if let Some(text) = saves.note() {
                    label(
                        p,
                        text,
                        14.,
                        if matches!(saves.status, SaveStatus::Failed(_)) {
                            GOLD
                        } else {
                            MINT
                        },
                    );
                }
                p.spawn(row()).with_children(|p| {
                    if *panel == Panel::ConfirmLeave {
                        button(p, "Cancel", Action::Back, true);
                        button(p, "Leave unsaved", Action::Discard, false);
                        return;
                    }
                    if *panel == Panel::ConfirmSave {
                        button(p, "Cancel", Action::Back, true);
                        button(p, "Replace unreadable save", Action::Save, false);
                        return;
                    }
                    if week.result_error().is_some() {
                        button(p, "Retry score", Action::RetryScore, false);
                    }
                    if !week.active() && saves.status != SaveStatus::Disabled {
                        if matches!(saves.status, SaveStatus::Failed(_)) {
                            button(p, "Leave...", Action::Leave, false);
                        }
                        let (title, action) = if matches!(saves.status, SaveStatus::Failed(_)) {
                            save_choice(&saves)
                        } else {
                            ("Company menu", Action::Menu)
                        };
                        button(p, title, action, false);
                    }
                    let title = if week.finished() {
                        "Return to menu"
                    } else {
                        "Continue"
                    };
                    p.spawn((
                        Button,
                        DayEndContinueButton,
                        Name::new(title),
                        Node {
                            border_radius: BorderRadius::all(px(7)),
                            height: px(40),
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(px(20)),
                            ..default()
                        },
                        BackgroundColor(MINT),
                    ))
                    .with_children(|p| label(p, title, 16., DARK));
                });
            });
    }
}

#[cfg(test)]
#[test]
fn fresh_picker_has_no_empty_panel_but_keeps_storage_warnings() {
    let records = WeeklyRecords::default();
    let mut saves = CompanySaves::default();
    let picker = home(Panel::Home, &saves, &records);
    assert!(picker.place == Place::Hidden);
    assert!(picker.actions.is_empty());

    saves.status = SaveStatus::Failed("Storage unavailable".into());
    let warning = home(Panel::Home, &saves, &records);
    assert!(warning.place == Place::Top);
    assert_eq!(warning.note, "Storage unavailable");
    assert!(warning.actions.is_empty());
}

#[cfg(test)]
#[test]
fn confirming_replacement_does_not_offer_continue_before_the_save_is_rechecked() {
    let mut app = App::new();
    app.insert_resource(Panel::ConfirmNew)
        .insert_resource(State::new(AppState::Playing))
        .insert_resource(SetupStep::CharacterSelection)
        .init_resource::<Folded>()
        .init_resource::<NextState<AppState>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ReturnVisits>()
        .init_resource::<CompanySaves>()
        .add_message::<SaveAction>()
        .add_systems(PreUpdate, click);
    app.world_mut().spawn((
        Interaction::Pressed,
        Action::Replace,
        Style(false),
        BackgroundColor::default(),
    ));
    app.update();
    let world = app.world_mut();
    assert!(*world.resource::<Panel>() == Panel::ConfirmNew);
    let mut messages = world.resource_mut::<Messages<SaveAction>>();
    let mut requests = messages.drain();
    assert!(matches!(requests.next(), Some(SaveAction::New)));
    assert!(requests.next().is_none());
}
