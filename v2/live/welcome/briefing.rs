//! A single, collapsible line during a shift. An outstanding offer opens by
//! itself in build mode. The underlying lot stays usable while it is open.
use super::*;
use crate::live::{deck, management::EnergyView};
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
    flat: bool,
    site: SiteId,
    line: String,
    icon: &'static str,
    detail: Option<VisitCard>,
    expanded: bool,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Disclosure>()
        .add_systems(
            OnEnter(AppState::Loading),
            |mut panel: ResMut<Disclosure>| {
                *panel = Disclosure::default();
            },
        )
        .add_systems(Update, respond.run_if(in_state(AppState::Playing)))
        .add_systems(PostUpdate, draw.after(deck::layout).before(super::refresh));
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
    visits: Res<ReturnVisits>,
    calls: assistance::Calls,
    weekly: Res<Weekly>,
    mut panel: ResMut<Disclosure>,
    (face, assets): (Res<Face>, Res<AssetServer>),
    existing: Query<Entity, With<Briefing>>,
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
        if let Some(call) = calls.current(site, &mode, clock.day_ending) {
            return Some(View {
                call: Some(call),
                flat: mode.flat,
                site,
                line: String::new(),
                icon: "wrench",
                detail: None,
                expanded: false,
            });
        }
        if tutorial.is_active() || mode.follow.enabled || (!mode.flat && !mode.compact) {
            return None;
        }
        if weekly.active() {
            return Some(View {
                call: None,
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
            .or_else(|| detail.as_ref().map(|c| c.title.clone()))?;
        if panel.at != Some((site, clock.day)) {
            panel.at = Some((site, clock.day));
            panel.expanded = !build.is_open && detail.as_ref().is_some_and(|v| v.pending);
        }
        let repair = detail
            .as_ref()
            .is_some_and(|job| job.recovery_pad.is_some());
        Some(View {
            call: None,
            flat: mode.flat,
            site,
            line,
            icon: if repair { "wrench" } else { "car" },
            expanded: panel.expanded && detail.is_some(),
            detail,
        })
    });
    if *last == next {
        return;
    }
    *last = next;
    for entity in &existing {
        commands.entity(entity).try_despawn();
    }
    let Some(view) = last.as_ref() else { return };
    if !view.flat
        && !mode.follow.enabled
        && let Some(call) = &view.call
    {
        call.pin(&mut commands, &assets, Briefing);
    }
    commands
        .spawn((
            Briefing,
            Interaction::None,
            FocusPolicy::Block,
            GlobalZIndex(25),
            Node {
                position_type: PositionType::Absolute,
                top: px(if view.flat { 151 } else { 84 }),
                left: px(if view.flat { 364 } else { 16 }),
                width: if view.expanded { px(402) } else { Val::Auto },
                padding: UiRect::all(px(6)),
                border: UiRect::all(px(1)),
                ..column(0.)
            },
            surface(NAVY.with_alpha(0.97), 14.),
        ))
        .with_children(|p| {
            if let Some(call) = &view.call {
                call.draw(p, &face, &assets);
                return;
            }
            let mut head = p.spawn(Node {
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
                    surface(RAISED, 9.),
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
