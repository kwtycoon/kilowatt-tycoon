//! One queue for the host and core UIs. The short-lived card owns any live
//! action. The company's in-session history keeps only text and badge IDs.
use bevy::prelude::*;

use crate::components::{BelongsToSite, FaultType, HackerAttackType};
use crate::events::{
    AchievementUnlockedEvent, ChargerFaultEvent, HackerAttackEvent, RepairFailedEvent,
};
use crate::resources::fleet::FleetContractTerminatedEvent;
use crate::resources::{AchievementKind, GridEventType, SiteId, UpgradeId, WeatherType};
use crate::ui::SecondaryNav;
use crate::ui::fault_text;
use crate::ui::input::Interaction;

mod feed;
mod view;
pub(super) use feed::handle_toast_clicks;
pub use feed::{NoticeHistory, NoticeRecord, present_notices};
pub(super) use view::{hover_controls, mount_notices};

#[derive(Component)]
#[require(NoticeHistory, SiteLinks)]
pub struct ToastContainer;

/// Reset the last connection state and open card when the company changes.
#[derive(Component, Default)]
pub struct SiteLinks(std::collections::HashMap<SiteId, (bool, Option<Entity>)>);

/// Open the local controls without applying a recommendation or spending money.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewPanel {
    pub site: SiteId,
    pub tab: SecondaryNav,
}

impl ReviewPanel {
    /// Drain the batch so a stale request cannot reopen a panel on a site switch.
    pub fn requested_tab(
        reader: &mut MessageReader<Self>,
        viewed: Option<SiteId>,
    ) -> Option<SecondaryNav> {
        reader
            .read()
            .filter(|request| Some(request.site) == viewed)
            .map(|request| request.tab)
            .last()
    }
}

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
    Command,
    /// The site's internet, never a fault.
    Network,
    Activity,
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
            Self::Command => "Station control",
            Self::Network => "Network",
            Self::Activity => "Operations",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Badge(_) => "trophy",
            Self::Demand => "gauge",
            Self::Fault => "wrench",
            Self::Fire => "flame",
            Self::Attack => "shield",
            Self::Overload | Self::Save | Self::Command | Self::Network => "warning",
            Self::Protected => "protected",
            Self::Grid => "zap",
            Self::Tip => "help",
            Self::Scenario => "pin",
            Self::Contract => "bus",
            Self::Confirmed => "check",
            Self::Activity => "gauge",
        }
    }

    pub fn accent(self) -> Color {
        match self {
            Self::Fire | Self::Overload | Self::Attack | Self::Save | Self::Command => {
                Color::srgb_u8(255, 137, 116)
            }
            Self::Protected | Self::Confirmed => Color::srgb_u8(114, 235, 185),
            Self::Demand | Self::Fault | Self::Contract | Self::Network => {
                Color::srgb_u8(255, 191, 95)
            }
            Self::Badge(_) => Color::srgb_u8(255, 210, 100),
            Self::Grid | Self::Scenario | Self::Tip | Self::Activity => {
                Color::srgb_u8(134, 209, 255)
            }
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::Fire | Self::Overload => 0,
            Self::Attack | Self::Save | Self::Fault | Self::Command | Self::Network => 1,
            Self::Demand | Self::Confirmed | Self::Contract | Self::Grid => 2,
            Self::Badge(_) => 3,
            Self::Scenario | Self::Protected => 4,
            Self::Tip | Self::Activity => 5,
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
pub(crate) enum NoticeAction {
    Limit(f32),
    Sell(GridEventType),
    Inspect(Entity),
    /// Approve a second technician visit to this charger at this labour cost.
    Retry(Entity, f32),
    #[cfg(feature = "v2")]
    Station(crate::network::StationLink),
    Review(SecondaryNav),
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
    pub(crate) recorded: Option<u64>,
}

impl ToastNotification {
    #[cfg(test)]
    pub(super) fn headline(&self) -> &str {
        &self.title
    }
    #[cfg(any(test, feature = "v2"))]
    pub(crate) fn action(&self) -> Option<NoticeAction> {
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
            recorded: None,
        }
    }

    pub(crate) fn at(mut self, site: SiteId) -> Self {
        self.site = Some(site);
        self
    }

    pub(crate) fn with(mut self, action: NoticeAction) -> Self {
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
#[allow(clippy::too_many_arguments)]
pub fn spawn_fault_toasts(
    mut commands: Commands,
    mut events: MessageReader<ChargerFaultEvent>,
    mut incidents: MessageReader<HackerAttackEvent>,
    existing: Query<(Entity, &FaultToast, &ToastNotification)>,
    stations: Query<(&BelongsToSite, &crate::components::Charger)>,
    profile: Option<Res<crate::resources::PlayerProfile>>,
    clock: Res<crate::resources::GameClock>,
    sites: Res<crate::resources::MultiSiteManager>,
    mut container: Single<(Entity, &mut NoticeHistory), With<ToastContainer>>,
) {
    let cuts = incidents
        .read()
        .filter(|e| e.attack_type == HackerAttackType::CableCut)
        .filter_map(|e| e.charger)
        .collect::<Vec<_>>();
    let mut groups = Vec::<(Option<SiteId>, u32, &ChargerFaultEvent)>::new();
    for event in events.read() {
        let site = stations.get(event.charger_entity).ok().map(|s| s.0.site_id);
        if event.auto_remediated {
            let mut msg = ToastNotification::new(
                NoticeKind::Activity,
                format!("Charger {}", number(&event.charger_id)),
                format!("{} cleared automatically", event.fault_type.display_name()),
            );
            msg.site = site;
            let name = site
                .and_then(|id| sites.get_site(id))
                .map(|s| s.name.clone());
            container.1.record(&msg, &clock, name, true);
            continue;
        }
        if event.fault_type == FaultType::StuckConnector
            || (event.fault_type == FaultType::CableDamage && cuts.contains(&event.charger_entity))
        {
            continue;
        }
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
            let hero = profile
                .as_deref()
                .map_or("your hero", fault_text::hero_name);
            let detail = stations.get(last.charger_entity).map_or_else(
                |_| fault_text::next_step(last.fault_type, false, hero),
                |(_, c)| fault_text::fault_detail(c, last.fault_type, hero),
            );
            (
                fault_text::fault_title(&format!("Charger {bay}"), last.fault_type),
                detail,
            )
        } else {
            (
                format!("{n} charger faults"),
                format!("Latest at charger {bay}  ·  {fault}"),
            )
        };
        let mut notice = ToastNotification::new(NoticeKind::Fault, title, detail)
            .with(NoticeAction::Inspect(last.charger_entity));
        notice.site = site;
        let id = notice.post(&mut commands, container.0);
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
        // A second visit waits for the player. Nothing is charged until then.
        let mut msg = ToastNotification::new(
            NoticeKind::Fault,
            format!(
                "Charger {} · Technician could not finish",
                number(&event.charger_id)
            ),
            fault_text::retry_prompt(event.repair_cost),
        )
        .with(NoticeAction::Retry(event.charger_entity, event.repair_cost));
        msg.site = stations.get(event.charger_entity).ok().map(|s| s.site_id);
        msg.post(&mut commands, *container);
    }
}

/// Marks the button that approves a second technician visit.
#[derive(Component)]
pub struct RetryButton(pub Entity);

/// The player approves another visit from the notice. It is the same
/// approval as the charger's Dispatch control.
pub fn approve_retry_clicks(
    buttons: Query<(&Interaction, &RetryButton), Changed<Interaction>>,
    registry: Option<Res<crate::resources::RepairRequestRegistry>>,
    mut jobs: MessageWriter<crate::events::TechnicianDispatchEvent>,
    mut tips: ResMut<crate::systems::gameplay_tips::GameplayTipsState>,
) {
    let Some(registry) = registry else {
        return;
    };
    for (interaction, button) in &buttons {
        if *interaction == Interaction::Pressed
            && let Some(job) = registry
                .active_request_id_for_charger(button.0)
                .and_then(|id| registry.approve_retry(id))
        {
            tips.manual_dispatches += 1;
            jobs.write(job);
        }
    }
}

/// The whole site lost or regained its internet. One charger losing its
/// link is shown only on that charger.
pub fn spawn_site_link_toasts(
    mut commands: Commands,
    sites: Res<crate::resources::MultiSiteManager>,
    container: Single<(Entity, &mut SiteLinks), With<ToastContainer>>,
) {
    let (root, mut links) = container.into_inner();
    links.0.retain(|id, _| sites.owned_sites.contains_key(id));
    for (&id, site) in &sites.owned_sites {
        let down = site.rf_environment.internet_down;
        let (was, card) = links.0.entry(id).or_insert((down, None));
        if *was == down {
            continue;
        }
        *was = down;
        // An outage can end in seconds at high speed. Keep both events in
        // history, but never show an obsolete status above the current one.
        if let Some(old) = card.take() {
            commands.entity(old).try_despawn();
        }
        let backup = site.rf_environment.booster_count() > 0;
        let (title, detail) = if down {
            (
                "Site offline",
                "No new starts. Active charges finish. Internet reconnects automatically.",
            )
        } else if !backup && site.grid.has_booster_space() {
            (
                "Site back online",
                "New cars can start. Add an RF booster for backup internet.",
            )
        } else if !backup {
            (
                "Site back online",
                "New cars can start. Free one ground tile for a backup RF booster.",
            )
        } else {
            ("Site back online", "New cars can start again.")
        };
        let mut msg = ToastNotification::new(NoticeKind::Network, title, detail).at(id);
        if !backup {
            msg = msg.with(NoticeAction::Review(SecondaryNav::BuildSecurity));
        }
        *card = Some(msg.post(&mut commands, root));
    }
}

/// Tell the player when a remote restart did not clear the fault.
pub fn spawn_restart_toasts(
    mut commands: Commands,
    mut events: MessageReader<crate::events::RestartFinishedEvent>,
    stations: Query<&BelongsToSite>,
    profile: Option<Res<crate::resources::PlayerProfile>>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let hero = profile
        .as_deref()
        .map_or("your hero", fault_text::hero_name);
    for event in events.read() {
        let kwt_engine::faults::RestartOutcome::Failed(fault) = event.outcome else {
            continue;
        };
        let mut msg = ToastNotification::new(
            NoticeKind::Fault,
            fault_text::fault_title(&format!("Charger {}", number(&event.charger_id)), fault),
            fault_text::restart_failed(hero),
        )
        .with(NoticeAction::Inspect(event.charger_entity));
        msg.site = stations.get(event.charger_entity).ok().map(|s| s.site_id);
        msg.post(&mut commands, *container);
    }
}

pub(crate) fn contract_ended_notice(company: &str, breaches: u32, fine: f32) -> ToastNotification {
    ToastNotification::new(
        NoticeKind::Contract,
        format!("{company} ended the contract"),
        format!(
            "{breaches} breaches  ·  {} fine",
            super::whole_dollars(fine)
        ),
    )
}

pub fn spawn_fleet_terminated_toasts(
    mut commands: Commands,
    mut events: MessageReader<FleetContractTerminatedEvent>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        contract_ended_notice(
            &event.company_name,
            event.breaches_total,
            event.termination_fine,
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
    let entity = grid_notice(event, weather, site, has_power_management).post(commands, container);
    commands.entity(entity).insert(GridEventToast);
}

pub(crate) fn grid_notice(
    event: GridEventType,
    weather: WeatherType,
    site: SiteId,
    has_power_management: bool,
) -> ToastNotification {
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
    msg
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::TechnicianDispatchEvent;
    use crate::resources::{
        MultiSiteManager, RepairRequestRegistry, RepairRequestSource, RepairRequestStatus,
        SiteArchetype, SiteState,
    };
    use crate::systems::gameplay_tips::GameplayTipsState;

    #[test]
    fn a_second_visit_is_sent_only_when_the_player_approves() {
        let mut app = App::new();
        app.init_resource::<RepairRequestRegistry>()
            .init_resource::<GameplayTipsState>()
            .add_message::<TechnicianDispatchEvent>()
            .add_systems(Update, approve_retry_clicks);
        let charger = app.world_mut().spawn_empty().id();
        let id = app
            .world_mut()
            .resource_mut::<RepairRequestRegistry>()
            .create_or_update_for_fault(
                charger,
                "chg_1".into(),
                SiteId(1),
                FaultType::GroundFault,
                0.,
                RepairRequestSource::ManualDispatch,
            );
        let press = |app: &mut App| {
            app.world_mut()
                .spawn((Interaction::Pressed, RetryButton(charger)));
            app.update();
            app.world_mut()
                .resource_mut::<Messages<TechnicianDispatchEvent>>()
                .drain()
                .map(|job| job.request_id)
                .collect::<Vec<_>>()
        };
        // Nothing to approve until a visit has failed.
        assert!(press(&mut app).is_empty());
        app.world_mut()
            .resource_mut::<RepairRequestRegistry>()
            .set_status(id, RepairRequestStatus::NeedsRetry);
        assert_eq!(press(&mut app), [id]);
        assert_eq!(
            app.world()
                .resource::<GameplayTipsState>()
                .manual_dispatches,
            1
        );
    }

    #[test]
    fn only_the_whole_site_losing_its_internet_is_a_card() {
        let mut app = App::new();
        app.init_resource::<MultiSiteManager>()
            .add_systems(Update, spawn_site_link_toasts);
        app.world_mut().spawn(ToastContainer);
        let id = SiteId(1);
        let site = SiteState::new(
            id,
            SiteArchetype::GasStation,
            "Test".into(),
            500.,
            1.,
            1,
            (10, 10),
        );
        app.world_mut()
            .resource_mut::<MultiSiteManager>()
            .owned_sites
            .insert(id, site);
        let cards = |app: &mut App| {
            app.update();
            let mut notices = app.world_mut().query::<&ToastNotification>();
            notices
                .iter(app.world())
                .map(|n| n.headline().to_owned())
                .collect::<Vec<_>>()
        };
        let down = |app: &mut App, value: bool| {
            let mut sites = app.world_mut().resource_mut::<MultiSiteManager>();
            sites
                .owned_sites
                .get_mut(&id)
                .unwrap()
                .rf_environment
                .internet_down = value;
        };
        // Loading or joining is not a change.
        down(&mut app, true);
        assert!(cards(&mut app).is_empty());
        down(&mut app, false);
        assert_eq!(cards(&mut app), ["Site back online"]);
        down(&mut app, true);
        assert_eq!(cards(&mut app), ["Site offline"]);
        assert_eq!(cards(&mut app), ["Site offline"]);
        let notice = app
            .world_mut()
            .query::<&ToastNotification>()
            .single(app.world())
            .unwrap();
        assert!(notice.detail.contains("automatically"));
        assert_eq!(
            notice.action(),
            Some(NoticeAction::Review(SecondaryNav::BuildSecurity))
        );
        down(&mut app, false);
        assert_eq!(cards(&mut app), ["Site back online"]);
        let notice = app
            .world_mut()
            .query::<&ToastNotification>()
            .single(app.world())
            .unwrap();
        assert!(notice.detail.contains("RF booster"));
        assert_eq!(
            notice.action(),
            Some(NoticeAction::Review(SecondaryNav::BuildSecurity))
        );
    }
}
