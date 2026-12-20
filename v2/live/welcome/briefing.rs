//! A single, collapsible line during a shift. An outstanding offer opens by
//! itself in build mode. The underlying lot stays usable while it is open.
use super::*;
use crate::live::{
    deck,
    garage::flow::{Choice, Notice, ServiceFlow},
    management::EnergyView,
};
use kilowatt_tycoon::ui::input::{Button, Interaction};
use kilowatt_tycoon::{
    resources::{BuildState, GameClock, SelectedChargerEntity, SiteId},
    returns::{ReturnVisits, VisitCard},
    systems::BlockingModal,
    weekly::Weekly,
};

#[derive(Component)]
struct Briefing;

#[derive(Component, Clone, Copy)]
enum Answer {
    Toggle,
    Accept(SiteId),
    Skip(SiteId),
}

#[derive(Resource, Default)]
struct Disclosure {
    at: Option<(SiteId, u32)>,
    expanded: bool,
}

#[derive(PartialEq)]
struct View {
    call: Option<assistance::Call>,
    service: Option<Notice>,
    flat: bool,
    site: SiteId,
    line: String,
    icon: &'static str,
    detail: Option<VisitCard>,
    expanded: bool,
}

pub(super) fn install(app: &mut App, connected: bool) {
    app.init_resource::<Disclosure>().add_systems(
        PostUpdate,
        (draw, assistance::track_pin)
            .chain()
            .after(deck::layout)
            .before(crate::live::hud::WorldLabels)
            .before(super::refresh),
    );
    if !connected {
        app.add_systems(
            OnEnter(AppState::Loading),
            |mut panel: ResMut<Disclosure>| {
                *panel = Disclosure::default();
            },
        )
        .add_systems(Update, respond.run_if(in_state(AppState::Playing)));
    }
}

fn respond(
    presses: Query<(&Interaction, &Answer), Changed<Interaction>>,
    mut visits: ResMut<ReturnVisits>,
    mut panel: ResMut<Disclosure>,
    sites: Res<MultiSiteManager>,
) {
    for (state, answer) in &presses {
        if *state != Interaction::Pressed {
            continue;
        }
        match *answer {
            Answer::Toggle => panel.expanded = !panel.expanded,
            Answer::Accept(site) if Some(site) == sites.viewed_site_id && visits.accept(site) => {
                panel.expanded = false;
            }
            Answer::Skip(site) if Some(site) == sites.viewed_site_id && visits.skip(site) => {
                panel.expanded = false;
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    state: Res<State<AppState>>,
    mode: Res<ViewMode>,
    setup: Option<Res<SetupStep>>,
    tutorial: Res<TutorialState>,
    modals: Query<(), BlockingModal>,
    (energy, selected): (Res<EnergyView>, Res<SelectedChargerEntity>),
    (sites, clock, build): (Res<MultiSiteManager>, Res<GameClock>, Res<BuildState>),
    (visits, flow): (Res<ReturnVisits>, Res<ServiceFlow>),
    calls: assistance::Calls,
    (weekly, session): (Res<Weekly>, Option<Res<kilowatt_tycoon::network::Session>>),
    mut panel: ResMut<Disclosure>,
    (face, assets, scale, window): (Res<Face>, Res<AssetServer>, Res<UiScale>, Single<&Window>),
    existing: Query<Entity, With<Briefing>>,
    mut toasts: Query<&mut Node, With<ui::ToastContainer>>,
    mut last: Local<Option<View>>,
) {
    let visible = *state.get() == AppState::Playing
        && setup.is_none()
        && !tutorial.current_step.is_some_and(|step| step.shows_modal())
        && modals.is_empty()
        && !energy.open
        && (selected.0.is_none() || mode.follow.enabled)
        && mode.photo.is_none()
        && (mode.flat
            || (!mode.manage
                && !mode.drawer
                && !mode.locations
                && !mode.view_controls
                && mode.portrait.is_none()));
    let next = sites.viewed_site_id.filter(|_| visible).and_then(|site| {
        let can_act = ui::station_restriction(session.as_deref()).is_none();
        if let Some(call) = calls.current(site, &mode, clock.day_ending, can_act) {
            return Some(View {
                call: Some(call),
                service: None,
                flat: mode.flat,
                site,
                line: String::new(),
                icon: "wrench",
                detail: None,
                expanded: false,
            });
        }
        if mode.connected
            || tutorial.is_active()
            || mode.follow.enabled
            || (!mode.flat && !mode.compact)
        {
            return None;
        }
        let service = (!mode.flat
            && !clock.in_service()
            && !clock.day_ending
            && build.selected_tool == kilowatt_tycoon::resources::BuildTool::Select)
            .then(|| flow.notice.clone())
            .flatten();
        if weekly.active() {
            return Some(View {
                call: None,
                service,
                flat: mode.flat,
                site,
                line: weekly.progress(),
                icon: "trophy",
                detail: None,
                expanded: false,
            });
        }
        let detail = visits.card(site);
        let line = visits
            .progress(site)
            .or_else(|| detail.as_ref().map(|c| c.title.clone()))
            .or_else(|| service.as_ref().map(|_| String::new()))?;
        if panel.at != Some((site, clock.day)) {
            panel.at = Some((site, clock.day));
            panel.expanded = !build.is_open && detail.as_ref().is_some_and(|v| v.pending);
        }
        let repair = detail
            .as_ref()
            .is_some_and(|job| job.recovery_pad.is_some());
        Some(View {
            call: None,
            service,
            flat: mode.flat,
            site,
            line,
            icon: if repair { "wrench" } else { "car" },
            expanded: panel.expanded && detail.is_some(),
            detail,
        })
    });
    if *last == next && !scale.is_changed() {
        return;
    }
    *last = next;
    for entity in &existing {
        commands.entity(entity).try_despawn();
    }
    // In portrait the job card spans the screen. Keep achievements and
    // operations alerts below it so they can't cover Watch or Dismiss.
    let narrow = window.width() < 540.
        && last
            .as_ref()
            .is_some_and(|v| v.service.is_some() && !v.expanded);
    for mut toast in &mut toasts {
        toast.margin.top = if narrow {
            px(132. / scale.0.max(0.1))
        } else {
            px(0)
        };
    }
    let Some(view) = last.as_ref() else { return };
    // Normal play fits the entire desktop HUD to the screen. A returning
    // phone player still needs a readable job and a tappable bay.
    let serving = view.service.is_some() && !view.expanded;
    let zoom = if serving {
        let minimum = if narrow { 1. } else { 0.8 };
        (minimum / scale.0.max(0.1)).max(1.)
    } else {
        1.
    };
    if !view.flat
        && !mode.follow.enabled
        && let Some(call) = &view.call
    {
        call.pin(&mut commands, &assets, Briefing);
    } else if !view.expanded
        && let Some(notice) = &view.service
    {
        let (glyph, color) = service_icon(notice);
        let unit = notice.marker();
        let pin = assistance::LotPin {
            driver: None,
            zoom,
            unit,
            operator: false,
        };
        let id = pin.spawn(&mut commands, &assets, Briefing, glyph, color);
        // Enabling a disabled bay requires the labelled button. A tap
        // near the charger should never start taking bookings by accident.
        if let Some(action @ (Choice::Open(_) | Choice::Watch(..))) = notice.primary {
            commands.entity(id).insert((
                Button,
                FocusPolicy::Block,
                action,
                Name::new(format!("Locate bay {:02}", notice.bay)),
            ));
        } else {
            commands.entity(id).insert(Pickable::IGNORE);
        }
    }
    commands
        .spawn((
            Briefing,
            Interaction::None,
            FocusPolicy::Block,
            GlobalZIndex(25),
            Node {
                border_radius: BorderRadius::all(px(14. * zoom)),
                position_type: PositionType::Absolute,
                top: px(if view.flat { 151 } else { 84 }),
                left: px(if view.flat {
                    364.
                } else if narrow {
                    8. * zoom
                } else {
                    16.
                }),
                width: if view.expanded {
                    px(402)
                } else if narrow {
                    px((window.width() / scale.0 - 16. * zoom).min(384. * zoom))
                } else {
                    Val::Auto
                },
                padding: UiRect::all(px(6. * zoom)),
                border: UiRect::all(px(zoom)),
                ..column(0.)
            },
            surface(NAVY.with_alpha(0.97)),
        ))
        .with_children(|p| {
            if let Some(call) = &view.call {
                call.draw(p, &face, &assets);
                return;
            }
            if !view.expanded
                && let Some(notice) = &view.service
            {
                service_row(p, &face, &assets, notice, zoom, narrow);
            }
            if view.line.is_empty() {
                return;
            }
            let mut head = p.spawn(Node {
                border_radius: BorderRadius::all(px(9.)),
                padding: UiRect::axes(px(12), px(10)),
                ..row(9.)
            });
            if view.detail.is_some() {
                head.insert((
                    Button,
                    Answer::Toggle,
                    Name::new(if view.expanded {
                        "Hide job"
                    } else {
                        "Review job"
                    }),
                    Control::Secondary,
                    surface(RAISED),
                ));
            }
            head.with_children(|p| {
                p.spawn(icon(&assets, view.icon, 22., AMBER));
                let title = view
                    .detail
                    .as_ref()
                    .filter(|_| view.expanded)
                    .map_or(&view.line, |job| &job.title);
                p.spawn(label(
                    &face,
                    title,
                    if view.expanded { 19. } else { 16. },
                    PAPER,
                ));
                if view.detail.is_some() {
                    p.spawn(Node {
                        margin: UiRect::left(Val::Auto),
                        ..default()
                    })
                    .with_child(icon(
                        &assets,
                        if view.expanded { "minus" } else { "down" },
                        19.,
                        BODY,
                    ));
                }
            });
            if let Some(job) = view.detail.as_ref().filter(|_| view.expanded) {
                p.spawn(Node {
                    padding: UiRect::all(px(12)),
                    ..column(13.)
                })
                .with_children(|panel| {
                    panel.spawn(label(&face, &job.detail, 17., BODY));
                    if job.can_skip || !job.action.is_empty() {
                        panel.spawn(spread()).with_children(|p| {
                            if job.can_skip {
                                action(
                                    p,
                                    &face,
                                    Control::Secondary,
                                    "Skip",
                                    "",
                                    (Answer::Skip(view.site), Name::new("Skip job")),
                                );
                            }
                            if !job.action.is_empty() {
                                action(
                                    p,
                                    &face,
                                    Control::Primary,
                                    job.action,
                                    "",
                                    (Answer::Accept(view.site), Name::new("Accept job")),
                                );
                            }
                        });
                    }
                });
            }
        });
}

fn service_icon(notice: &Notice) -> (&'static str, Color) {
    if matches!(notice.secondary, Choice::Hide(..)) {
        return ("wrench", MINT);
    }
    match notice.primary {
        Some(Choice::Open(_)) => ("wrench", if notice.urgent { CORAL } else { AMBER }),
        Some(Choice::Enable(_)) => ("zap", AMBER),
        Some(Choice::Watch(..)) => ("car", MINT),
        _ => ("check", MINT),
    }
}

/// Use the existing shift card, below the site name. No extra toolbar
/// or modal, and a driver stuck at the inlet always gets this space first.
fn service_row(
    p: &mut ChildSpawnerCommands,
    face: &Face,
    assets: &AssetServer,
    notice: &Notice,
    zoom: f32,
    narrow: bool,
) {
    let (glyph, accent) = service_icon(notice);
    let stack = narrow && notice.primary.is_some();
    p.spawn(Node {
        padding: UiRect::axes(px(7. * zoom), px(5. * zoom)),
        ..if stack {
            column(9. * zoom)
        } else {
            row(11. * zoom)
        }
    })
    .with_children(|card| {
        card.spawn(Node {
            margin: UiRect::right(Val::Auto),
            // The action cluster must clear the last glyph, including at
            // fractional HUD scales on small landscape screens.
            padding: UiRect::right(px(if stack { 0. } else { 14. * zoom })),
            ..row(10. * zoom)
        })
        .with_children(|r| {
            r.spawn(icon(assets, glyph, 22. * zoom, accent));
            r.spawn(column(3. * zoom)).with_children(|info| {
                info.spawn(label(
                    face,
                    format!("Bay {:02}   ·   {}", notice.bay, notice.title),
                    17. * zoom,
                    PAPER,
                ));
                info.spawn(label(face, &notice.detail, 14. * zoom, BODY));
            });
        });
        card.spawn(Node {
            flex_shrink: 0.,
            ..row(9. * zoom)
        })
        .with_children(|r| {
            for choice in notice.primary.into_iter().chain([notice.secondary]) {
                let next;
                let (text, name) = match choice {
                    Choice::Next(_, bay, task) => {
                        use kilowatt_tycoon::components::ServiceTask;
                        let label = match task {
                            ServiceTask::Cable => "Cable",
                            ServiceTask::Power => "Rack",
                            ServiceTask::Filter => "Filter",
                        };
                        next = format!("Bay {bay:02} · {label}");
                        (next.as_str(), "Review next service job")
                    }
                    Choice::Open(_) => ("Garage", "Open service job"),
                    Choice::Enable(_) => ("Enable bay", "Enable repaired bay"),
                    Choice::Release(_) => ("Release bay", "Release reserved bay"),
                    Choice::Later(_) => ("Later", "Service later"),
                    Choice::Watch(..) => ("Watch", "Watch first driver"),
                    Choice::Hide(..) => ("", "Hide technician progress"),
                    Choice::Dismiss(_) => ("", "Dismiss service update"),
                };
                let main = Some(choice) == notice.primary;
                let dismiss = text.is_empty();
                r.spawn((
                    Button,
                    choice,
                    Name::new(name),
                    if main {
                        Control::Primary
                    } else {
                        Control::Secondary
                    },
                    Node {
                        border_radius: BorderRadius::all(px(9. * zoom)),
                        height: px(if narrow { 44. } else { 40. } * zoom),
                        flex_grow: if stack && !dismiss { 1. } else { 0. },
                        padding: UiRect::horizontal(px(if dismiss { 11. } else { 14. } * zoom)),
                        border: UiRect::all(px(zoom)),
                        justify_content: JustifyContent::Center,
                        ..row(0.)
                    },
                    surface(if main { MINT } else { RAISED }),
                ))
                .with_children(|b| {
                    if dismiss {
                        b.spawn(icon(assets, "close", 17. * zoom, BODY));
                    } else {
                        b.spawn(label(
                            face,
                            text,
                            16. * zoom,
                            if main { INK } else { PAPER },
                        ));
                    }
                });
            }
        });
    });
}
