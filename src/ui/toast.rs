//! One queue for the host and core UIs. The short-lived card owns any live
//! action. The company's in-session history keeps only text and badge IDs.
use bevy::prelude::*;

use crate::components::{BelongsToSite, FaultType, HackerAttackType};
use crate::events::{
    AchievementUnlockedEvent, ChargerFaultEvent, HackerAttackEvent, RepairFailedEvent,
};
use crate::resources::fleet::FleetContractTerminatedEvent;
use crate::resources::{AchievementKind, GridEventType, SiteId, UpgradeId, WeatherType};

mod feed;
mod view;
pub(super) use feed::handle_toast_clicks;
pub use feed::{NoticeHistory, NoticeRecord, present_notices};
pub(super) use view::{hover_controls, mount_notices};

#[derive(Component)]
#[require(NoticeHistory)]
pub struct ToastContainer;

/// A suggestion on a shared site opens the regular controls for inspection.
/// Only an explicit choice there can request a change from the company.
#[derive(Message)]
pub struct ReviewPower(pub SiteId);

/// A direct link into the station's upgrades, never an automatic purchase.
#[derive(Component)]
pub struct UpgradeHint {
    pub site: SiteId,
    pub upgrade: UpgradeId,
}

#[derive(Component)]
pub struct TipToast;

#[derive(Component)]
pub struct GridEventToast;

#[derive(Component)]
pub struct FaultToast(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Badge(AchievementKind),
    Demand,
    Fault,
    Overload,
    Fire,
    Attack,
    Protected,
    Grid,
    Tip,
    Scenario,
    Contract,
    Save,
    Confirmed,
}

impl NoticeKind {
    /// The same visual language is used in the corner and in the activity log.
    pub fn label(self) -> &'static str {
        match self {
            Self::Badge(_) => "Achievement",
            Self::Demand => "Demand charge",
            Self::Fault => "Service",
            Self::Overload | Self::Fire => "Transformer",
            Self::Attack | Self::Protected => "Security",
            Self::Grid => "Grid event",
            Self::Tip => "Station tip",
            Self::Scenario => "Local news",
            Self::Contract => "Fleet",
            Self::Save => "Company save",
            Self::Confirmed => "Power settings",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Badge(_) => "trophy",
            Self::Demand => "gauge",
            Self::Fault => "wrench",
            Self::Fire => "flame",
            Self::Attack => "shield",
            Self::Overload | Self::Save => "warning",
            Self::Protected => "protected",
            Self::Grid => "zap",
            Self::Tip => "help",
            Self::Scenario => "pin",
            Self::Contract => "bus",
            Self::Confirmed => "check",
        }
    }

    pub fn accent(self) -> Color {
        match self {
            Self::Fire | Self::Overload | Self::Attack | Self::Save => {
                Color::srgb_u8(255, 137, 116)
            }
            Self::Protected | Self::Confirmed => Color::srgb_u8(114, 235, 185),
            Self::Demand | Self::Fault | Self::Contract => Color::srgb_u8(255, 191, 95),
            Self::Badge(_) => Color::srgb_u8(255, 210, 100),
            Self::Grid | Self::Scenario | Self::Tip => Color::srgb_u8(134, 209, 255),
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::Fire | Self::Overload => 0,
            Self::Attack | Self::Save | Self::Fault => 1,
            Self::Demand | Self::Confirmed | Self::Contract | Self::Grid => 2,
            Self::Badge(_) => 3,
            Self::Scenario | Self::Protected => 4,
            Self::Tip => 5,
        }
    }

    pub fn badge(self) -> Option<AchievementKind> {
        if let Self::Badge(kind) = self {
            Some(kind)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum NoticeAction {
    Limit(f32),
    Sell(GridEventType),
    Inspect(Entity),
    MuteTips,
}

/// Data first. 'mount_notices' renders each card once, after producers finish.
#[derive(Component)]
pub struct ToastNotification {
    kind: NoticeKind,
    title: String,
    detail: String,
    site: Option<SiteId>,
    action: Option<NoticeAction>,
}

impl ToastNotification {
    #[cfg(test)]
    pub(super) fn headline(&self) -> &str {
        &self.title
    }
    #[cfg(test)]
    pub(super) fn action(&self) -> Option<NoticeAction> {
        self.action
    }

    pub(crate) fn new(
        kind: NoticeKind,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            title: title.into(),
            detail: detail.into(),
            site: None,
            action: None,
        }
    }

    pub(crate) fn at(mut self, site: SiteId) -> Self {
        self.site = Some(site);
        self
    }

    pub(super) fn with(mut self, action: NoticeAction) -> Self {
        self.action = Some(action);
        self
    }

    pub(crate) fn post(self, commands: &mut Commands, container: Entity) -> Entity {
        commands
            .spawn((
                Name::new(self.title.clone()),
                self,
                ChildOf(container),
                // Never flash the entire backlog for a frame while assembling it.
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id()
    }
}

pub fn setup_toast_container(
    mut commands: Commands,
    existing: Query<Entity, With<ToastContainer>>,
) {
    if !existing.is_empty() {
        return;
    }
    commands.spawn((
        ToastContainer,
        Name::new("Station notifications"),
        Node {
            position_type: PositionType::Absolute,
            top: px(142),
            right: px(20),
            flex_direction: FlexDirection::Column,
            row_gap: px(10),
            align_items: AlignItems::FlexEnd,
            ..default()
        },
        // Below modal dialogs, above the lot and map labels.
        GlobalZIndex(900),
    ));
}

fn number(id: &str) -> &str {
    id.strip_prefix("chg_").unwrap_or(id)
}

/// Aggregate the whole frame before issuing commands. Deferred spawns aren't
/// queryable during this loop and used to create a pile of identical cards.
pub fn spawn_fault_toasts(
    mut commands: Commands,
    mut events: MessageReader<ChargerFaultEvent>,
    mut incidents: MessageReader<HackerAttackEvent>,
    existing: Query<(Entity, &FaultToast, &ToastNotification)>,
    stations: Query<&BelongsToSite>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let cuts = incidents
        .read()
        .filter(|e| e.attack_type == HackerAttackType::CableCut)
        .filter_map(|e| e.charger)
        .collect::<Vec<_>>();
    let mut groups = Vec::<(Option<SiteId>, u32, &ChargerFaultEvent)>::new();
    for event in events.read() {
        if event.auto_remediated
            || event.fault_type == FaultType::StuckConnector
            || (event.fault_type == FaultType::CableDamage && cuts.contains(&event.charger_entity))
        {
            continue;
        }
        let site = stations.get(event.charger_entity).ok().map(|s| s.site_id);
        if let Some((_, n, last)) = groups.iter_mut().find(|g| g.0 == site) {
            *n += 1;
            *last = event;
        } else {
            groups.push((site, 1, event));
        }
    }
    for (site, mut n, last) in groups {
        for (entity, previous, notice) in &existing {
            if notice.site == site {
                n += previous.0;
                commands.entity(entity).try_despawn();
            }
        }
        let bay = number(&last.charger_id);
        let fault = last.fault_type.display_name();
        let (title, detail) = if n == 1 {
            (format!("Charger {bay} offline"), fault.to_string())
        } else {
            (
                format!("{n} charger faults"),
                format!("Latest at charger {bay}  ·  {fault}"),
            )
        };
        let mut notice = ToastNotification::new(NoticeKind::Fault, title, detail)
            .with(NoticeAction::Inspect(last.charger_entity));
        notice.site = site;
        let id = notice.post(&mut commands, *container);
        commands.entity(id).insert(FaultToast(n));
    }
}

pub fn spawn_repair_failed_toasts(
    mut commands: Commands,
    mut events: MessageReader<RepairFailedEvent>,
    stations: Query<&BelongsToSite>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        let mut msg = ToastNotification::new(
            NoticeKind::Fault,
            format!("Charger {} repair failed", number(&event.charger_id)),
            &event.failure_reason,
        )
        .with(NoticeAction::Inspect(event.charger_entity));
        msg.site = stations.get(event.charger_entity).ok().map(|s| s.site_id);
        msg.post(&mut commands, *container);
    }
}

pub fn spawn_fleet_terminated_toasts(
    mut commands: Commands,
    mut events: MessageReader<FleetContractTerminatedEvent>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        ToastNotification::new(
            NoticeKind::Contract,
            format!("{} ended the contract", event.company_name),
            format!(
                "{} breaches  ·  {} fine",
                event.breaches_total,
                super::whole_dollars(event.termination_fine)
            ),
        )
        .post(&mut commands, *container);
    }
}

pub fn spawn_achievement_toasts(
    mut commands: Commands,
    mut events: MessageReader<AchievementUnlockedEvent>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        let kind = event.kind;
        ToastNotification::new(NoticeKind::Badge(kind), kind.name(), kind.earned())
            .post(&mut commands, *container);
    }
}

pub fn dismiss_grid_event_toasts(
    commands: &mut Commands,
    existing: &Query<Entity, With<GridEventToast>>,
) {
    for entity in existing.iter() {
        commands.entity(entity).try_despawn();
    }
}

pub fn spawn_grid_event_toast(
    commands: &mut Commands,
    container: Entity,
    existing: &Query<Entity, With<GridEventToast>>,
    event: GridEventType,
    weather: WeatherType,
    site: SiteId,
    has_power_management: bool,
) {
    dismiss_grid_event_toasts(commands, existing);
    let mut msg = ToastNotification::new(
        NoticeKind::Grid,
        event.name(),
        format!(
            "{}\nExport {:.1}×  ·  Import {:.1}×",
            event.headline(weather),
            event.export_multiplier(),
            event.import_multiplier()
        ),
    )
    .at(site);
    if has_power_management {
        msg = msg.with(NoticeAction::Sell(event));
    }
    let entity = msg.post(commands, container);
    commands.entity(entity).insert(GridEventToast);
}

pub fn spawn_tip_toast(
    commands: &mut Commands,
    container: Entity,
    message: &str,
    site: SiteId,
    existing: &Query<Entity, With<TipToast>>,
) -> Entity {
    for entity in existing.iter() {
        commands.entity(entity).try_despawn();
    }
    let entity = ToastNotification::new(NoticeKind::Tip, "", message)
        .at(site)
        .with(NoticeAction::MuteTips)
        .post(commands, container);
    commands.entity(entity).insert(TipToast);
    entity
}
