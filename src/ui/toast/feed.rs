use std::collections::VecDeque;

use super::{
    view::{Card, Control, Intent},
    *,
};
use crate::resources::{GameClock, MultiSiteManager, SolarExportPolicy, site_energy::BessMode};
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

    pub(super) fn record(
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
            card.elapsed += time.delta_secs().min(0.12);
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
    if !site.site_upgrades.has_power_management() {
        return None;
    }
    match action {
        NoticeAction::Limit(target) => {
            if site.hacker_overload_remaining_secs > 0.
                || site.service_strategy.target_power_density <= target
            {
                return None;
            }
            site.service_strategy.target_power_density = target;
            Some(format!("Charging power set to {:.0}%", 100. * target))
        }
        NoticeAction::Sell(event) if site.grid_events.active_event == Some(event) => {
            site.service_strategy.solar_export_policy = SolarExportPolicy::MaxExport;
            site.bess_state.mode = BessMode::GridExport;
            Some("Grid export enabled".into())
        }
        _ => None,
    }
}

pub(in crate::ui) fn handle_toast_clicks(
    mut commands: Commands,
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
        match control.intent {
            Intent::Dismiss => {}
            Intent::Collection(kind) => modal.show(RecordsPage::Badge(kind)),
            Intent::Do(NoticeAction::MuteTips) => tips.dismissed_all = true,
            Intent::Do(NoticeAction::Inspect(_)) => {} // Same checked FaultRow input as Operations.
            Intent::Do(action) if card.day == clock.day => {
                if let Some(title) = change_power(msg, action, &mut sites) {
                    ToastNotification::new(NoticeKind::Confirmed, title, "")
                        .post(&mut commands, root.0);
                }
            }
            _ => {}
        }
        root.1.read(card.id);
        commands.entity(control.owner).try_despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
