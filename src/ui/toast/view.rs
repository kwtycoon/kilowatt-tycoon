//! One visual contract for all event producers. Extra links (for example
//! "View upgrades") can be attached to the same root by the host.
use super::*;
use crate::resources::{GameClock, ImageAssets, MultiSiteManager};
use crate::ui::input::{Button, Interaction};
use crate::ui::{AchievementModalState, CustomRecordsUi, FaultRow, RecordsPage};
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    ui::{FocusPolicy, RelativeCursorPosition},
};

const PANEL: Color = Color::srgb_u8(12, 24, 40);
const PAPER: Color = Color::srgb_u8(249, 250, 255);
const DIM: Color = Color::srgb_u8(195, 211, 228);

#[derive(Component)]
pub struct Card {
    pub(super) id: u64,
    pub(super) day: u32,
    pub(super) elapsed: f32,
    pub(super) duration: f32,
    pub(super) rail: Entity,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Intent {
    Dismiss,
    Collection(AchievementKind),
    Do(NoticeAction),
}

#[derive(Component)]
pub struct Control {
    pub(super) owner: Entity,
    pub(super) intent: Intent,
}

struct Face<'a> {
    owner: Entity,
    #[cfg(feature = "v2")]
    can_apply: bool,
    font: Handle<Font>,
    server: &'a AssetServer,
    classic: Option<&'a ImageAssets>,
    tone: Color,
}

impl Face<'_> {
    fn text(&self, text: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(text),
            TextFont {
                font: self.font.clone().into(),
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }

    fn glyph(&self, kind: NoticeKind) -> Handle<Image> {
        if let Some(images) = self.classic {
            return match kind {
                NoticeKind::Badge(_) => images.icon_star_filled.clone(),
                NoticeKind::Demand | NoticeKind::Grid => images.icon_bolt.clone(),
                NoticeKind::Fault => images.icon_fault.clone(),
                NoticeKind::Tip | NoticeKind::Scenario => images.icon_info.clone(),
                NoticeKind::Protected | NoticeKind::Confirmed => {
                    images.icon_shield_indicator.clone()
                }
                _ => images.icon_warning.clone(),
            };
        }
        if let Some(award) = kind.badge() {
            self.server
                .load(format!("kw://v2/art/awards/{}.png", award.badge()))
        } else {
            self.server
                .load(format!("kw://v2/art/icons/{}.png", kind.icon()))
        }
    }

    fn action(&self, p: &mut ChildSpawnerCommands, action: NoticeAction) {
        let quiet = matches!(action, NoticeAction::MuteTips);
        #[cfg(feature = "v2")]
        let action = if !self.can_apply
            && matches!(action, NoticeAction::Limit(_) | NoticeAction::Sell(_))
        {
            NoticeAction::Review(SecondaryNav::StrategyPower)
        } else {
            action
        };
        let label = match action {
            NoticeAction::Review(SecondaryNav::BuildSecurity) => "View RF booster".into(),
            NoticeAction::Review(SecondaryNav::StrategyPower) => "Review power controls".into(),
            NoticeAction::Review(tab) => tab.display_name().into(),
            #[cfg(feature = "v2")]
            NoticeAction::Station(link) => match link {
                crate::network::StationLink::Admission(_) => "Review visit".into(),
                crate::network::StationLink::Fault(..) => "View charger".into(),
            },
            NoticeAction::Limit(fraction) => {
                format!("Set charging power to {:.0}%", fraction * 100.)
            }
            NoticeAction::Sell(_) => "Sell to grid".into(),
            NoticeAction::Inspect(_) => "View charger".into(),
            NoticeAction::Retry(_, labour) => format!("Send again · ${labour:.0}"),
            NoticeAction::MuteTips => "Turn off tips".into(),
        };
        let mut button = p.spawn((
            Button,
            Name::new(label.clone()),
            Control {
                owner: self.owner,
                intent: Intent::Do(action),
            },
            Node {
                border_radius: BorderRadius::all(px(8)),
                min_height: px(33),
                align_self: AlignSelf::FlexStart,
                margin: UiRect::top(px(4)),
                padding: UiRect::horizontal(px(13)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(if quiet {
                DIM.with_alpha(0.12)
            } else {
                self.tone
            }),
        ));
        match action {
            NoticeAction::Inspect(charger) => {
                button.insert(FaultRow(charger));
            }
            NoticeAction::Retry(charger, _) => {
                button.insert(super::RetryButton(charger));
            }
            _ => {}
        }
        #[cfg(feature = "v2")]
        if let NoticeAction::Station(link) = action {
            button.insert(link);
        }
        button.with_child(self.text(label, 14., if quiet { DIM } else { PANEL }));
    }

    fn body(&self, p: &mut ChildSpawnerCommands, msg: &ToastNotification) {
        let badge = msg.kind.badge();
        let earned = badge.is_some();
        let side = if earned { 84. } else { 39. };
        let icon = if earned { side } else { 27. };
        let color = if earned || self.classic.is_some() {
            Color::WHITE
        } else {
            self.tone
        };
        p.spawn((
            Node {
                border_radius: BorderRadius::all(px(11)),
                width: px(side),
                height: px(side),
                flex_shrink: 0.,
                align_self: if earned {
                    AlignSelf::Center
                } else {
                    AlignSelf::FlexStart
                },
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(if earned {
                Color::NONE
            } else {
                self.tone.with_alpha(0.12)
            }),
            Pickable::IGNORE,
        ))
        .with_child((
            ImageNode::new(self.glyph(msg.kind)).with_color(color),
            Node {
                width: px(icon),
                height: px(icon),
                ..default()
            },
            Pickable::IGNORE,
        ));
        p.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.,
                flex_basis: px(0),
                min_width: px(0),
                row_gap: px(4),
                padding: UiRect::right(px(15)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|p| {
            let category = if let Some(kind) = badge {
                format!(
                    "{}   ·   UNLOCKED",
                    kind.tier().short_label().to_uppercase()
                )
            } else {
                msg.kind.label().to_uppercase()
            };
            p.spawn(self.text(category, 12., self.tone));
            if !msg.title.is_empty() {
                p.spawn(self.text(&msg.title, if earned { 22. } else { 20. }, PAPER));
            }
            if !msg.detail.is_empty() {
                p.spawn(self.text(&msg.detail, 14.5, DIM));
            }
            if let Some(action) = msg.action {
                self.action(p, action);
            }
        });
    }
}

pub(in crate::ui) fn hover_controls(
    cards: Query<&ToastNotification>,
    mut controls: Query<(&Control, &Interaction, &mut BackgroundColor), Changed<Interaction>>,
) {
    for (control, state, mut bg) in &mut controls {
        let Ok(card) = cards.get(control.owner) else {
            continue;
        };
        let base = match control.intent {
            Intent::Dismiss | Intent::Collection(_) => Color::NONE,
            Intent::Do(NoticeAction::MuteTips) => DIM.with_alpha(0.12),
            Intent::Do(_) => card.kind.accent(),
        };
        let hover = match state {
            Interaction::None => 0.,
            Interaction::Hovered => 0.12,
            Interaction::Pressed => 0.23,
        };
        bg.0 = base.mix(&Color::WHITE, hover);
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui) fn mount_notices(
    mut commands: Commands,
    #[cfg(feature = "v2")] session: Option<Res<crate::network::Session>>,
    clock: Res<GameClock>,
    sites: Res<MultiSiteManager>,
    server: Res<AssetServer>,
    images: Res<ImageAssets>,
    custom: Option<Res<CustomRecordsUi>>,
    modal: Res<AchievementModalState>,
    mut container: Single<(&mut NoticeHistory, &Children), With<ToastContainer>>,
    messages: Query<&ToastNotification, Added<ToastNotification>>,
) {
    if messages.is_empty() {
        return;
    }
    let (history, children) = &mut *container;
    let reading = modal.is_open && modal.page == RecordsPage::Notifications;
    // Children retain producer order, even if two unlocks share a frame.
    for entity in children.iter() {
        let Ok(msg) = messages.get(entity) else {
            continue;
        };
        let station = msg
            .site
            .and_then(|site| sites.get_site(site))
            .map(|s| s.name.clone());
        let id = msg
            .recorded
            .unwrap_or_else(|| history.record(msg, &clock, station, reading));
        let tone = msg.kind.accent();
        let badge = msg.kind.badge();
        let face = Face {
            owner: entity,
            #[cfg(feature = "v2")]
            can_apply: crate::ui::station_restriction(session.as_deref()).is_none(),
            server: &server,
            font: if custom.is_some() {
                server.load("kw://v2/art/Lato-Bold.ttf")
            } else {
                default()
            },
            classic: if custom.is_none() {
                Some(&images)
            } else {
                None
            },
            tone,
        };
        let duration = match msg.kind {
            NoticeKind::Badge(_) => 5.5,
            NoticeKind::Confirmed | NoticeKind::Protected => 4.,
            NoticeKind::Save | NoticeKind::Fire | NoticeKind::Demand | NoticeKind::Tip => 10.,
            _ => 8.,
        };
        let mut body = commands.spawn(Node {
            border_radius: BorderRadius::all(px(if badge.is_some() { 9 } else { 0 })),
            width: percent(100),
            align_items: AlignItems::Center,
            column_gap: px(if badge.is_some() { 8 } else { 12 }),
            ..default()
        });
        if let Some(kind) = badge {
            body.insert((
                Button,
                Name::new(format!("View {}", kind.name())),
                Control {
                    owner: entity,
                    intent: Intent::Collection(kind),
                },
            ));
        }
        let content = body.with_children(|p| face.body(p, msg)).id();
        let mut rail = Entity::PLACEHOLDER;
        commands
            .entity(entity)
            .insert((
                Node {
                    border_radius: BorderRadius::all(px(15)),
                    display: Display::None,
                    width: px(370),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(9),
                    flex_shrink: 0.,
                    border: UiRect::all(px(1)),
                    padding: UiRect::new(
                        px(if badge.is_some() { 8 } else { 15 }),
                        px(15),
                        px(14),
                        px(16),
                    ),
                    ..default()
                },
                Interaction::None,
                RelativeCursorPosition::default(),
                FocusPolicy::Block,
                BorderColor::all(tone.mix(&PANEL, if badge.is_some() { 0.44 } else { 0.65 })),
                BackgroundGradient::from(LinearGradient::to_right(vec![
                    ColorStop::new(
                        PANEL.mix(&tone, if badge.is_some() { 0.17 } else { 0.065 }),
                        percent(0.),
                    ),
                    ColorStop::new(PANEL, percent(58.)),
                ])),
                BoxShadow::new(Color::BLACK.with_alpha(0.32), px(0), px(7), px(0), px(18)),
            ))
            .insert_children(0, &[content])
            .with_children(|p| {
                p.spawn((
                    Button,
                    Name::new("Dismiss notification"),
                    Control {
                        owner: entity,
                        intent: Intent::Dismiss,
                    },
                    Node {
                        border_radius: BorderRadius::MAX,
                        position_type: PositionType::Absolute,
                        right: px(4),
                        top: px(3),
                        width: px(32),
                        height: px(32),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                ))
                .with_child(face.text("×", 20., DIM));
                p.spawn((
                    Node {
                        border_radius: BorderRadius::MAX,
                        position_type: PositionType::Absolute,
                        left: px(15),
                        right: px(15),
                        height: px(2),
                        bottom: px(4),
                        ..default()
                    },
                    BackgroundColor(DIM.with_alpha(0.11)),
                    Pickable::IGNORE,
                ))
                .with_children(|p| {
                    rail = p
                        .spawn((
                            Node {
                                border_radius: BorderRadius::MAX,
                                width: percent(100),
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(tone.with_alpha(0.8)),
                            Pickable::IGNORE,
                        ))
                        .id();
                });
            })
            .insert(Card {
                id,
                day: clock.day,
                elapsed: 0.,
                duration,
                rail,
            });
    }
}
