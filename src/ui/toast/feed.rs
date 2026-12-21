use crate::ui::input::Interaction;
use std::collections::VecDeque;

use super::{
    view::{Card, Control, Intent},
    *,
};
use crate::resources::{GameClock, MultiSiteManager, PowerOffer};
use crate::states::AppState;
use crate::ui::{AchievementModalState, RecordsPage};
use bevy::ui::{RelativeCursorPosition, Val2};

const HISTORY_LIMIT: usize = 48;

#[derive(Debug)]
pub struct NoticeRecord {
    pub id: u64,
    pub day: u32,
    pub when: String,
    pub station: Option<String>,
    pub kind: NoticeKind,
    pub title: String,
    pub detail: String,
    pub unread: bool,
    #[cfg(feature = "v2")]
    pub(crate) sequence: Option<u64>,
    #[cfg(feature = "v2")]
    site: Option<SiteId>,
}

/// Attached to the company HUD. Company changes tear it down, but switching
/// cameras or opening a menu cannot lose an unlock or replay an old command.
#[derive(Component, Default)]
pub struct NoticeHistory {
    revision: u64,
    entries: VecDeque<NoticeRecord>,
    pub hide_tips: bool,
    pub hide_cards: bool,
}

impl NoticeHistory {
    pub fn recent(&self) -> &VecDeque<NoticeRecord> {
        &self.entries
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn unread(&self) -> usize {
        self.entries.iter().filter(|e| e.unread).count()
    }

    #[cfg(feature = "v2")]
    pub(crate) fn record_shared(
        &mut self,
        sequence: u64,
        msg: &ToastNotification,
        clock: &GameClock,
        station: Option<String>,
        read: bool,
    ) -> u64 {
        let id = self.record(msg, clock, station, read);
        self.entries.front_mut().unwrap().sequence = Some(sequence);
        id
    }

    #[cfg(feature = "v2")]
    pub(crate) fn reset_shared(
        &mut self,
        same_network: bool,
        visible: impl Fn(SiteId) -> bool,
    ) -> Vec<(u64, NoticeRecord)> {
        // A host resync replaces shared history. Anchor each private message
        // to the last activity it followed, including several at one tick.
        let mut local = Vec::new();
        let mut through = 0;
        for entry in self.entries.drain(..).rev() {
            if let Some(sequence) = entry.sequence {
                through = sequence;
            } else if same_network && entry.site.is_none_or(&visible) {
                local.push((through, entry));
            }
        }
        self.revision += 1;
        local
    }

    #[cfg(feature = "v2")]
    pub(crate) fn restore_local(&mut self, local: Vec<(u64, NoticeRecord)>) {
        for (through, entry) in local {
            let at = self
                .entries
                .partition_point(|r| r.sequence.is_some_and(|s| s > through));
            self.entries.insert(at, entry);
        }
        self.entries.truncate(HISTORY_LIMIT);
    }

    pub fn read_all(&mut self) {
        for entry in &mut self.entries {
            entry.unread = false;
        }
    }

    fn read(&mut self, id: u64) {
        if let Some(item) = self.entries.iter_mut().find(|e| e.id == id) {
            item.unread = false;
        }
    }

    pub(crate) fn record(
        &mut self,
        msg: &ToastNotification,
        clock: &GameClock,
        station: Option<String>,
        reading: bool,
    ) -> u64 {
        self.revision += 1;
        self.entries.push_front(NoticeRecord {
            id: self.revision,
            day: clock.day,
            when: clock.time_of_day_12h(),
            station,
            kind: msg.kind,
            title: msg.title.clone(),
            detail: msg.detail.clone(),
            unread: !reading,
            #[cfg(feature = "v2")]
            sequence: None,
            #[cfg(feature = "v2")]
            site: msg.site,
        });
        self.entries.truncate(HISTORY_LIMIT);
        self.revision
    }
}

#[derive(Default)]
struct Slots {
    operational: Option<(u8, u64)>,
    celebration: Option<(u8, u64)>,
}

impl Slots {
    fn offer(&mut self, kind: NoticeKind, id: u64) {
        let key = (kind.priority(), id);
        let slot = if kind.badge().is_some() {
            &mut self.celebration
        } else {
            &mut self.operational
        };
        if slot.is_none_or(|old| key < old) {
            *slot = Some(key);
        }
    }

    fn visible(&self, id: u64, single: bool) -> bool {
        let has = |item: Option<(u8, u64)>| item.is_some_and(|(_, n)| n == id);
        match (self.operational, self.celebration) {
            (Some(ops), Some(badge)) if single => id == ops.min(badge).1,
            _ => has(self.operational) || has(self.celebration),
        }
    }
}

/// Only the time spent on screen counts. A high-priority event can preempt
/// a tip without losing it. A hovered action won't disappear under the cursor.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn present_notices(
    time: Res<Time<Real>>,
    clock: Res<GameClock>,
    state: Res<State<AppState>>,
    sites: Res<MultiSiteManager>,
    history: Single<&NoticeHistory>,
    modals: Query<(), crate::systems::BlockingModal>,
    setup: Option<Res<crate::states::SetupStep>>,
    window: Single<&Window>,
    scale: Res<UiScale>,
    mut cards: Query<(
        Entity,
        &ToastNotification,
        &mut Card,
        &RelativeCursorPosition,
        &mut Node,
        &mut UiTransform,
    )>,
    mut bars: Query<&mut Node, Without<Card>>,
    mut commands: Commands,
) {
    if cards.is_empty() {
        return;
    }
    let hidden = history.hide_cards
        || !modals.is_empty()
        || setup.is_some()
        || *state.get() != AppState::Playing;
    let mut slots = Slots::default();
    for (entity, msg, card, ..) in &cards {
        if msg.kind.badge().is_none()
            && (card.day != clock.day
                || msg.site.is_some_and(|id| Some(id) != sites.viewed_site_id))
        {
            commands.entity(entity).try_despawn();
        } else if !(hidden || history.hide_tips && msg.kind == NoticeKind::Tip) {
            slots.offer(msg.kind, card.id);
        }
    }
    let one = window.height() / scale.0 < 610. || window.width() < 600.;
    for (entity, _, mut card, mouse, mut node, mut motion) in &mut cards {
        if !slots.visible(card.id, one) {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        }
        if node.display == Display::None {
            node.display = Display::Flex;
        } else if !mouse.cursor_over() || card.elapsed < 0.28 {
            card.elapsed += crate::ui::message_delta(time.delta_secs());
        }
        let remaining = card.duration - card.elapsed;
        if remaining <= 0. {
            commands.entity(entity).try_despawn();
            continue;
        }
        let enter = (1. - card.elapsed / 0.28).max(0.);
        let leave = (1. - remaining / 0.2).max(0.);
        let dx = 18. * enter.powi(3) + 12. * leave.powi(2);
        let offset = Val2::px(dx, 0.);
        if motion.translation != offset {
            motion.translation = offset;
        }
        if let Ok(mut bar) = bars.get_mut(card.rail) {
            let width = percent((100. * remaining / card.duration).ceil());
            if bar.width != width {
                bar.width = width;
            }
        }
    }
}

fn change_power(
    msg: &ToastNotification,
    action: NoticeAction,
    sites: &mut MultiSiteManager,
) -> Option<String> {
    if msg.site != sites.viewed_site_id {
        return None;
    }
    let site = sites.active_site_mut()?;
    let recommendation = match action {
        NoticeAction::Limit(target) => PowerOffer::Reduce(target),
        NoticeAction::Sell(event) => PowerOffer::Export(event),
        _ => return None,
    };
    recommendation.apply(site).ok()?;
    Some(recommendation.confirmation())
}

pub(in crate::ui) fn handle_toast_clicks(
    mut commands: Commands,
    #[cfg(feature = "v2")] mut station: crate::ui::StationInput,
    mut review: MessageWriter<ReviewPanel>,
    mut sites: ResMut<MultiSiteManager>,
    mut tips: ResMut<crate::systems::gameplay_tips::GameplayTipsState>,
    mut modal: ResMut<AchievementModalState>,
    clock: Res<GameClock>,
    hit: Query<(&Interaction, &Control), Changed<Interaction>>,
    cards: Query<(&Card, &ToastNotification, &Node)>,
    mut root: Single<(Entity, &mut NoticeHistory)>,
) {
    for (state, control) in &hit {
        if *state != Interaction::Pressed {
            continue;
        }
        let Ok((card, msg, node)) = cards.get(control.owner) else {
            continue;
        };
        if node.display == Display::None {
            continue;
        }
        root.1.read(card.id);
        commands.entity(control.owner).try_despawn();
        match control.intent {
            Intent::Dismiss => {}
            Intent::Collection(kind) => modal.show(RecordsPage::Badge(kind)),
            Intent::Do(NoticeAction::MuteTips) => tips.dismissed_all = true,
            Intent::Do(NoticeAction::Inspect(_)) => {} // Same checked FaultRow input as Operations.
            Intent::Do(NoticeAction::Retry(..)) => {}  // Approved by approve_retry_clicks.
            #[cfg(feature = "v2")]
            Intent::Do(NoticeAction::Station(_)) => {} // Resolved with the current projection.
            Intent::Do(action) if card.day == clock.day && msg.site == sites.viewed_site_id => {
                // A recommendation stays local even if access changed after
                // the card appeared. Never turn a review into an order.
                if let NoticeAction::Review(tab) = action {
                    if let Some(site) = msg.site {
                        review.write(ReviewPanel { site, tab });
                    }
                    continue;
                }
                #[cfg(feature = "v2")]
                if station.shared() {
                    if let Some(site) = msg.site {
                        if crate::ui::station_restriction(station.session()).is_some() {
                            review.write(ReviewPanel {
                                site,
                                tab: SecondaryNav::StrategyPower,
                            });
                        } else if let Some(sequence) = root
                            .1
                            .recent()
                            .iter()
                            .find(|entry| entry.id == card.id)
                            .and_then(|entry| entry.sequence)
                        {
                            let _ =
                                station.act(site, crate::network::Action::PowerOffer { sequence });
                        }
                    }
                    continue;
                }
                if let Some(title) = change_power(msg, action, &mut sites) {
                    ToastNotification::new(NoticeKind::Confirmed, title, "")
                        .post(&mut commands, root.0);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "v2")]
    #[test]
    fn power_shortcuts_can_only_edit_a_solo_site() {
        use crate::resources::{BessMode, SiteArchetype, SiteState, SolarExportPolicy};
        use crate::systems::gameplay_tips::GameplayTipsState;
        let mut app = App::new();
        app.init_resource::<crate::network::Session>()
            .init_resource::<MultiSiteManager>()
            .init_resource::<GameplayTipsState>()
            .init_resource::<AchievementModalState>()
            .init_resource::<GameClock>()
            .add_message::<ReviewPanel>()
            .add_systems(Update, handle_toast_clicks);
        app.world_mut().spawn(NoticeHistory::default());
        let id = SiteId(1);
        let mut site = SiteState::new(
            id,
            SiteArchetype::GasStation,
            "Test".into(),
            500.,
            1.,
            1,
            (10, 10),
        );
        let event = GridEventType::RecordDemand;
        site.site_upgrades.has_advanced_power_management = true;
        site.service_strategy.target_power_density = 1.;
        site.grid_events.active_event = Some(event);
        let initial_mode = site.bess_state.mode;
        let initial_export = site.service_strategy.solar_export_policy;
        let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
        sites.viewed_site_id = Some(id);
        sites.owned_sites.insert(id, site);

        let today = app.world().resource::<GameClock>().day;
        let click = |app: &mut App, station, day, action| {
            let owner = app
                .world_mut()
                .spawn((
                    ToastNotification::new(NoticeKind::Demand, "Power", "")
                        .at(station)
                        .with(action),
                    Card {
                        id: 1,
                        day,
                        elapsed: 0.,
                        duration: 8.,
                        rail: Entity::PLACEHOLDER,
                    },
                    Node::default(),
                ))
                .id();
            app.world_mut().spawn((
                Interaction::Pressed,
                Control {
                    owner,
                    intent: Intent::Do(action),
                },
                ChildOf(owner),
            ));
            app.update();
            app.world_mut()
                .resource_mut::<Messages<ReviewPanel>>()
                .drain()
                .collect::<Vec<_>>()
        };
        assert!(click(&mut app, id, today, NoticeAction::MuteTips).is_empty());
        assert!(app.world().resource::<GameplayTipsState>().dismissed_all);
        let limit = NoticeAction::Limit(0.5);
        let sell = NoticeAction::Sell(event);
        let power = ReviewPanel {
            site: id,
            tab: SecondaryNav::StrategyPower,
        };
        assert_eq!(click(&mut app, id, today, limit), [power]);
        assert_eq!(click(&mut app, id, today, sell), [power]);
        let radio = ReviewPanel {
            site: id,
            tab: SecondaryNav::BuildSecurity,
        };
        let booster = NoticeAction::Review(radio.tab);
        assert_eq!(click(&mut app, id, today, booster), [radio]);
        assert!(click(&mut app, SiteId(2), today, booster).is_empty());
        assert!(click(&mut app, id, today + 1, booster).is_empty());
        assert!(click(&mut app, SiteId(2), today, limit).is_empty());
        assert!(click(&mut app, id, today + 1, sell).is_empty());
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap();
        assert_eq!(site.service_strategy.target_power_density, 1.);
        assert_eq!(site.bess_state.mode, initial_mode);
        assert_eq!(site.service_strategy.solar_export_policy, initial_export);
        assert_eq!(
            app.world_mut()
                .query::<&ToastNotification>()
                .iter(app.world())
                .count(),
            0
        );

        app.world_mut().remove_resource::<crate::network::Session>();
        assert_eq!(click(&mut app, id, today, booster), [radio]);
        assert!(click(&mut app, id, today, limit).is_empty());
        assert!(click(&mut app, id, today, sell).is_empty());
        let site = app
            .world()
            .resource::<MultiSiteManager>()
            .active_site()
            .unwrap();
        assert_eq!(site.service_strategy.target_power_density, 0.5);
        assert_eq!(site.bess_state.mode, BessMode::GridExport);
        assert_eq!(
            site.service_strategy.solar_export_policy,
            SolarExportPolicy::MaxExport
        );
    }

    #[test]
    fn hidden_and_hovered_cards_keep_their_remaining_display_time() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<GameClock>()
            .init_resource::<MultiSiteManager>()
            .init_resource::<UiScale>()
            .insert_resource(State::new(AppState::Playing))
            .add_systems(Update, present_notices);
        app.world_mut().spawn(Window::default());
        let history = app.world_mut().spawn(NoticeHistory::default()).id();
        let day = app.world().resource::<GameClock>().day;
        let card = app
            .world_mut()
            .spawn((
                ToastNotification::new(NoticeKind::Tip, "Maintenance", ""),
                Card {
                    id: 1,
                    day,
                    elapsed: 9.8,
                    duration: 10.,
                    rail: Entity::PLACEHOLDER,
                },
                Node::default(),
                RelativeCursorPosition::default(),
            ))
            .id();
        let step = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_secs(1));
            app.update();
        };
        app.world_mut()
            .get_mut::<NoticeHistory>(history)
            .unwrap()
            .hide_cards = true;
        step(&mut app);
        assert_eq!(
            app.world().get::<Node>(card).unwrap().display,
            Display::None
        );
        app.world_mut()
            .get_mut::<NoticeHistory>(history)
            .unwrap()
            .hide_cards = false;
        step(&mut app);
        assert_eq!(
            app.world().get::<Node>(card).unwrap().display,
            Display::Flex
        );
        app.world_mut()
            .get_mut::<RelativeCursorPosition>(card)
            .unwrap()
            .cursor_over = true;
        step(&mut app);
        assert_eq!(app.world().get::<Card>(card).unwrap().elapsed, 9.8);
        app.world_mut()
            .get_mut::<RelativeCursorPosition>(card)
            .unwrap()
            .cursor_over = false;
        step(&mut app);
        assert!(app.world().get::<Card>(card).unwrap().elapsed > 9.8);
        step(&mut app);
        assert!(app.world().get_entity(card).is_err());
    }

    #[test]
    fn two_unlocks_never_collide_or_evict_an_urgent_action() {
        let mut slots = Slots::default();
        for (index, kind) in [
            NoticeKind::Tip,
            NoticeKind::Badge(AchievementKind::PlugAndPlay),
            NoticeKind::Badge(AchievementKind::LemonadeStand),
            NoticeKind::Demand,
            NoticeKind::Fire,
        ]
        .into_iter()
        .enumerate()
        {
            slots.offer(kind, index as u64);
        }
        assert!(slots.visible(4, false) && slots.visible(1, false));
        assert!(!slots.visible(0, false) && !slots.visible(3, false) && !slots.visible(2, false));
        assert!(slots.visible(4, true) && !slots.visible(1, true));
    }

    #[cfg(feature = "v2")]
    #[test]
    fn replay_keeps_local_diagnostics_between_the_same_observations() {
        let mut log = NoticeHistory::default();
        let clock = GameClock::default();
        let shared = ToastNotification::new(NoticeKind::Activity, "Shared", "");
        let note = |name: &'static str| ToastNotification::new(NoticeKind::Command, name, "");
        log.record_shared(1, &shared, &clock, None, true);
        log.record(&note("Private").at(SiteId(2)), &clock, None, true);
        log.record(&note("One").at(SiteId(1)), &clock, None, false);
        log.record(&note("Two"), &clock, None, true);
        log.record_shared(2, &shared, &clock, None, true);
        log.record(&note("Three"), &clock, None, true);
        let local = log.reset_shared(true, |id| id == SiteId(1));
        for i in 1..=3 {
            log.record_shared(i, &shared, &clock, None, true);
        }
        log.restore_local(local);
        assert_eq!(log.unread(), 1);
        assert_eq!(
            log.recent()
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            ["Shared", "Three", "Shared", "Two", "One", "Shared"]
        );
        assert!(log.reset_shared(false, |_| true).is_empty());
        assert!(log.recent().is_empty());
    }

    #[test]
    fn history_is_bounded_and_dismissals_are_local() {
        let mut log = NoticeHistory::default();
        let clock = GameClock::default();
        let msg = ToastNotification::new(NoticeKind::Fault, "One", "Two");
        for _ in 0..HISTORY_LIMIT + 3 {
            log.record(&msg, &clock, None, false);
        }
        assert_eq!(log.recent().len(), HISTORY_LIMIT);
        assert_eq!(log.recent().back().unwrap().id, 4);
        log.read(4);
        assert_eq!(log.unread(), HISTORY_LIMIT - 1);
        log.read_all();
        assert_eq!(log.unread(), 0);
        assert_eq!(log.recent().len(), HISTORY_LIMIT);
    }
}
