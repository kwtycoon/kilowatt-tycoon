//! Brief, non-blocking feedback for station actions. A request is never a
//! change to the displayed company. Only the company can report acceptance.
use super::{NoticeHistory, NoticeKind, ToastNotification};
use crate::resources::{GameClock, MultiSiteManager, SiteId};
use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    #[cfg(feature = "v2")]
    Waiting,
    #[cfg(feature = "v2")]
    Pending,
    Applied,
    Rejected,
}

#[derive(Debug, Clone)]
pub(crate) struct Response {
    pub site: Option<SiteId>,
    pub phase: Phase,
    pub title: &'static str,
    pub detail: String,
}

impl Response {
    pub fn new(site: Option<SiteId>, phase: Phase, title: &'static str, detail: &str) -> Self {
        Self {
            site,
            phase,
            title,
            detail: detail
                .chars()
                .filter(|c| !c.is_control())
                .take(128)
                .collect(),
        }
    }

    fn line(&self) -> String {
        let status = match self.phase {
            #[cfg(feature = "v2")]
            Phase::Waiting => "Sending",
            #[cfg(feature = "v2")]
            Phase::Pending => "Pending",
            Phase::Applied => "Applied",
            Phase::Rejected => "Unavailable",
        };
        if self.detail.is_empty() {
            format!("{}   ·   {status}", self.title)
        } else {
            format!("{}   ·   {}", self.title, self.detail)
        }
    }
}

#[derive(Resource, Default)]
pub struct ControlFeedback {
    current: Option<Response>,
    seconds: f32,
    history: Vec<Response>,
}

impl ControlFeedback {
    pub fn report(&mut self, site: SiteId, label: &'static str, result: Result<(), &'static str>) {
        let reply = match result {
            Ok(()) => Response::new(Some(site), Phase::Applied, label, ""),
            Err(reason) => Response::new(Some(site), Phase::Rejected, label, reason),
        };
        self.show(reply);
    }

    pub(crate) fn show(&mut self, response: Response) {
        if response.phase == Phase::Rejected {
            self.history.push(response.clone());
        }
        self.seconds = match response.phase {
            #[cfg(feature = "v2")]
            Phase::Pending | Phase::Waiting => 5.,
            Phase::Rejected => 4.,
            Phase::Applied => 2.,
        };
        self.current = Some(response);
    }

    pub fn text(&self) -> Option<String> {
        self.current.as_ref().map(Response::line)
    }

    fn advance(&mut self, seconds: f32) {
        if self.current.is_some() {
            self.seconds -= super::message_delta(seconds);
            if self.seconds <= 0. {
                self.current = None;
            }
        }
    }
}

#[derive(Component)]
struct FeedbackLine;

pub(super) fn install(app: &mut App) {
    app.init_resource::<ControlFeedback>()
        .add_systems(OnEnter(crate::states::AppState::Playing), setup)
        .add_systems(OnEnter(crate::states::AppState::MainMenu), clear)
        .add_systems(
            PostUpdate,
            display
                .before(bevy::ui::UiSystems::Prepare)
                .run_if(crate::states::is_game_visible),
        );
}

fn clear(mut feedback: ResMut<ControlFeedback>, mut line: Query<&mut Node, With<FeedbackLine>>) {
    *feedback = ControlFeedback::default();
    for mut node in &mut line {
        node.display = Display::None;
    }
}

fn setup(mut commands: Commands, existing: Query<(), With<FeedbackLine>>) {
    if !existing.is_empty() {
        return;
    }
    commands
        .spawn((
            Name::new("Station feedback"),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(72),
                width: percent(100),
                justify_content: JustifyContent::Center,
                ..default()
            },
            GlobalZIndex(880),
            Pickable::IGNORE,
        ))
        .with_child((
            FeedbackLine,
            Text::new(""),
            TextFont {
                font_size: FontSize::Px(16.),
                ..default()
            },
            TextLayout::default().with_justify(Justify::Center),
            BackgroundColor(Color::srgba(0.04, 0.08, 0.14, 0.96)),
            Node {
                border_radius: BorderRadius::all(px(8)),
                display: Display::None,
                max_width: percent(50.),
                padding: UiRect::axes(px(16), px(8)),
                ..default()
            },
            Pickable::IGNORE,
        ));
}

#[allow(clippy::too_many_arguments)]
fn display(
    #[cfg(feature = "v2")] session: Option<ResMut<crate::network::Session>>,
    time: Res<Time<Real>>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    mut feedback: ResMut<ControlFeedback>,
    mut history: Query<&mut NoticeHistory>,
    modal: Query<(), crate::systems::BlockingModal>,
    mut line: Single<(&mut Text, &mut TextColor, &mut Node), With<FeedbackLine>>,
) {
    #[cfg(feature = "v2")]
    if let Some(mut session) = session {
        if std::mem::take(&mut session.feedback.reset) {
            feedback.current = None;
        }
        while let Some(response) = session.feedback.pop() {
            feedback.show(response);
        }
    }
    if let Ok(mut log) = history.single_mut() {
        for item in feedback.history.drain(..) {
            let name = item
                .site
                .and_then(|id| sites.get_site(id))
                .map(|s| s.name.clone());
            let mut msg = ToastNotification::new(NoticeKind::Command, item.title, item.detail);
            if let Some(id) = item.site {
                msg = msg.at(id);
            }
            log.record(&msg, &clock, name, true);
        }
    }
    feedback.advance(time.delta_secs());
    let (text, color, node) = &mut *line;
    let Some(message) = feedback
        .current
        .as_ref()
        .filter(|r| modal.is_empty() && (r.site.is_none() || r.site == sites.viewed_site_id))
    else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    text.set_if_neq(Text::new(message.line()));
    color.set_if_neq(TextColor(match message.phase {
        #[cfg(feature = "v2")]
        Phase::Waiting | Phase::Pending => Color::srgb_u8(255, 213, 129),
        Phase::Applied => Color::srgb_u8(137, 240, 193),
        Phase::Rejected => Color::srgb_u8(255, 160, 138),
    }));
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }
}

#[test]
fn command_feedback_survives_slow_frames_and_still_expires() {
    let mut feedback = ControlFeedback::default();
    for result in [Ok(()), Err("View only")] {
        feedback.report(SiteId(1), "Price per kWh", result);
        for _ in 0..3 {
            feedback.advance(5.);
            assert!(
                feedback
                    .text()
                    .unwrap()
                    .contains(result.err().unwrap_or("Applied"))
            );
        }
        for _ in 0..50 {
            feedback.advance(0.1);
        }
        assert_eq!(feedback.text(), None);
    }
}
