//! Shared checkpoint line on the pause sheet and the settled report.
//! Only a successful write can show a saved confirmation.
use super::*;
use kilowatt_tycoon::ui::input::{Button, Interaction};

#[derive(Component, Default)]
struct Strip {
    confirm: Option<Request>,
    saving: bool,
    rendered: Option<Line>,
}

#[derive(PartialEq)]
struct Line {
    text: String,
    warning: bool,
    buttons: [Option<(&'static str, Request)>; 2],
}

#[derive(Component, Clone, Copy, PartialEq)]
enum Request {
    Save,
    RetryScore,
    Menu,
    Cancel,
    Replace,
    Leave,
    Discard,
}

pub(in crate::live) fn mount(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Strip::default(),
        Node {
            min_height: px(42),
            min_width: px(0),
            flex_grow: 1.,
            align_items: AlignItems::Center,
            column_gap: px(10),
            ..default()
        },
    ));
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PreUpdate,
        cancel_confirmation
            .after(UiSystems::Focus)
            .run_if(any_match_filter::<With<Strip>>),
    )
    .add_systems(Update, interact.run_if(any_match_filter::<With<Strip>>))
    .add_systems(
        PostUpdate,
        draw.before(UiSystems::Prepare)
            .run_if(any_match_filter::<With<Strip>>),
    );
}

fn cancel_confirmation(
    mut strip: Single<&mut Strip>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    page: Res<Page>,
    state: Res<State<AppState>>,
) {
    if strip.confirm.is_none() {
        return;
    }
    // Pause and the daily report both own keyboard shortcuts. Dismiss the
    // confirmation first, without closing the entire screen underneath it.
    if *state.get() == AppState::Paused && *page != Page::Main {
        strip.confirm = None;
        return;
    }
    for key in [
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::KeyR,
    ] {
        if keys.clear_just_pressed(key) {
            strip.confirm = None;
        }
    }
}

fn interact(
    mut buttons: Query<(&Interaction, &Request, &mut BackgroundColor), Changed<Interaction>>,
    mut strip: Single<&mut Strip>,
    saves: Res<CompanySaves>,
    state: Res<State<AppState>>,
    mut requests: MessageWriter<SaveAction>,
) {
    for (press, request, mut bg) in &mut buttons {
        bg.0 = match (*request, *press) {
            (Request::Replace | Request::Discard, Interaction::None) => CORAL,
            (Request::Replace | Request::Discard, _) => Color::srgb_u8(255, 181, 158),
            (_, Interaction::None) => RAISED,
            _ => Color::srgb_u8(40, 63, 86),
        };
        if *press != Interaction::Pressed {
            continue;
        }
        match request {
            Request::RetryScore => {
                requests.write(SaveAction::RetryScore);
                strip.saving = true;
            }
            Request::Menu => {
                requests.write(SaveAction::Menu);
            }
            Request::Save if saves.needs_confirmation_save() => {
                strip.confirm = Some(Request::Replace);
            }
            Request::Cancel => strip.confirm = None,
            Request::Leave | Request::Discard => {
                if *state.get() != AppState::DayEnd
                    || !matches!(saves.status, SaveStatus::Failed(_))
                {
                    continue;
                }
                if *request == Request::Leave {
                    strip.confirm = Some(Request::Discard);
                } else if strip.confirm == Some(Request::Discard) {
                    requests.write(SaveAction::Discard);
                }
            }
            Request::Replace if strip.confirm != Some(Request::Replace) => {}
            Request::Save | Request::Replace => {
                requests.write(SaveAction::Save);
                strip.confirm = None;
                strip.saving = true;
            }
        }
    }
}

fn describe(strip: &Strip, saves: &CompanySaves, closing: bool, day: u32, open: bool) -> Line {
    let failed = matches!(saves.status, SaveStatus::Failed(_));
    let leave = closing && failed;
    let cancel = Some(("Cancel", Request::Cancel));
    // Keep the safe choice under the original click on both confirmations.
    if strip.confirm == Some(Request::Discard) && leave {
        return Line {
            text: format!("Leave without saving day {day}?"),
            warning: true,
            buttons: [Some(("Leave unsaved", Request::Discard)), cancel],
        };
    }
    if strip.confirm == Some(Request::Replace) {
        let replace = Some(("Replace", Request::Replace));
        return Line {
            text: "Overwrite the unreadable save?".into(),
            warning: true,
            buttons: if leave {
                [cancel, replace]
            } else {
                [replace, cancel]
            },
        };
    }
    if strip.saving {
        return Line {
            text: "Saving…".into(),
            warning: false,
            buttons: [None, None],
        };
    }
    let disabled = matches!(saves.status, SaveStatus::Disabled);
    let text = if !closing && open && !failed && !disabled {
        saves
            .summary
            .as_ref()
            .map(|saved| format!("Last save    ·    Day {} before opening", saved.day))
    } else {
        None
    }
    .or_else(|| saves.note())
    .unwrap_or_else(|| {
        if closing {
            format!("Day {}   ·   Build mode", day % 30 + 1)
        } else if disabled {
            "Saving disabled for this run.".into()
        } else {
            "Build mode   ·   Autosave on opening".into()
        }
    });
    let button = if disabled || (!closing && open) {
        None
    } else if saves.needs_confirmation_save() {
        Some(("Replace save…", Request::Save))
    } else if failed {
        Some(("Retry save", Request::Save))
    } else if closing {
        Some(("Company menu", Request::Menu))
    } else {
        Some(("Save now", Request::Save))
    };
    Line {
        text,
        warning: failed || matches!(saves.status, SaveStatus::Recovered),
        buttons: [button, leave.then_some(("Leave…", Request::Leave))],
    }
}

fn small_button(p: &mut ChildSpawnerCommands, skin: &Skin, title: &'static str, request: Request) {
    let danger = matches!(request, Request::Replace | Request::Discard);
    p.spawn((
        Button,
        request,
        Name::new(title),
        Node {
            border_radius: BorderRadius::all(px(9)),
            height: px(42),
            padding: UiRect::horizontal(px(14)),
            flex_shrink: 0.,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(if danger { CORAL } else { RAISED }),
    ))
    .with_child(skin.label(title, 16., if danger { INK } else { PAPER }));
}

fn draw(
    mut commands: Commands,
    mut bar: Single<(Entity, &mut Strip)>,
    saves: Res<CompanySaves>,
    assets: Res<AssetServer>,
    state: Res<State<AppState>>,
    (clock, build): (Res<GameClock>, Res<BuildState>),
    week: Res<Weekly>,
) {
    let (entity, strip) = &mut *bar;
    let closing = *state.get() == AppState::DayEnd;
    let line = if closing && week.active() {
        let error = week.result_error();
        Line {
            text: error
                .unwrap_or("Personal best saved on this device.")
                .into(),
            warning: error.is_some(),
            buttons: [error.map(|_| ("Retry score", Request::RetryScore)), None],
        }
    } else {
        describe(strip, &saves, closing, clock.day, build.is_open)
    };
    strip.saving = false;
    if strip.rendered.as_ref() == Some(&line) {
        return;
    }
    let skin = Skin {
        font: assets.load("kw://v2/art/Lato-Bold.ttf"),
        assets: &assets,
    };
    commands
        .entity(*entity)
        .despawn_children()
        .with_children(|p| {
            p.spawn((
                skin.label(&line.text, 15., if line.warning { CORAL } else { BODY }),
                Node {
                    min_width: px(0),
                    flex_grow: 1.,
                    flex_basis: px(0),
                    ..default()
                },
            ));
            for (title, action) in line.buttons.into_iter().flatten() {
                small_button(p, &skin, title, action);
            }
        });
    strip.rendered = Some(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_failure_offers_retry_at_closing_but_never_a_mid_shift_save() {
        let strip = Strip::default();
        let mut saves = CompanySaves::default();
        saves.status = SaveStatus::Failed("Device full".into());
        let failure = describe(&strip, &saves, true, 30, true);
        assert!(failure.warning);
        assert_eq!(failure.text, "Device full");
        assert!(matches!(
            failure.buttons,
            [
                Some(("Retry save", Request::Save)),
                Some(("Leave…", Request::Leave))
            ]
        ));
        assert!(describe(&strip, &saves, false, 30, true).buttons == [None, None]);
        saves.status = SaveStatus::Disabled;
        let disabled = describe(&strip, &saves, true, 30, true);
        assert!(disabled.text.starts_with("Day 1 "));
        assert!(disabled.buttons == [None, None]);
    }

    #[test]
    fn leaving_an_unsaved_report_requires_a_separate_confirmation() {
        let mut app = App::new();
        app.insert_resource(State::new(AppState::DayEnd))
            .init_resource::<CompanySaves>()
            .add_message::<SaveAction>()
            .add_systems(Update, interact);
        app.world_mut().resource_mut::<CompanySaves>().status =
            SaveStatus::Failed("Device full".into());
        app.world_mut().spawn(Strip::default());
        let click = |app: &mut App, action| {
            app.world_mut()
                .spawn((action, Interaction::Pressed, BackgroundColor::default()));
            app.update();
            app.world_mut()
                .resource_mut::<Messages<SaveAction>>()
                .drain()
                .collect::<Vec<_>>()
        };
        assert!(click(&mut app, Request::Discard).is_empty());
        assert!(click(&mut app, Request::Leave).is_empty());
        assert!(click(&mut app, Request::Cancel).is_empty());
        assert!(click(&mut app, Request::Discard).is_empty());
        assert!(click(&mut app, Request::Leave).is_empty());
        assert!(matches!(
            click(&mut app, Request::Discard).as_slice(),
            [SaveAction::Discard]
        ));
    }

    #[test]
    fn an_overwrite_confirmation_consumes_enter_before_the_report_can_advance() {
        let mut app = App::new();
        app.insert_resource(State::new(AppState::DayEnd))
            .init_resource::<Page>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, cancel_confirmation);
        let strip = app
            .world_mut()
            .spawn(Strip {
                confirm: Some(Request::Replace),
                ..default()
            })
            .id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Enter);
        app.update();
        assert!(app.world().get::<Strip>(strip).unwrap().confirm.is_none());
        assert!(
            !app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Enter)
        );
    }
}
