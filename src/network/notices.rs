//! Turn company facts into the existing game cards and local bell history.
//! Resolve shortcuts by the physical cabinet and visit or fault, even after a refit.
use super::{
    NetworkId, SaveState, Session, Site, Snapshot, Transition,
    company::{Activity, Fact, HISTORY},
};
use crate::{
    events::DemandBurdenEvent,
    resources::*,
    ui::{
        AchievementModalState, NoticeHistory, NoticeKind, RecordsPage, ToastContainer,
        ToastNotification, demand_toasts, fault_text, fire_toasts,
        toast::{self, NoticeAction},
    },
};
use bevy::prelude::*;
use kwt_server::{AttemptId, ChargerId, operations::Status};

/// Local Bevy entities and outlet indices can both change on a refit.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) enum StationLink {
    Admission(AttemptId),
    Fault(ChargerId, u64),
}

impl StationLink {
    pub(crate) fn index(self, site: &Site) -> Option<usize> {
        site.outlets.iter().position(|o| match self {
            Self::Admission(attempt) => {
                o.awaiting_admission && o.contact.as_ref().is_some_and(|c| c.attempt == attempt)
            }
            Self::Fault(id, revision) => {
                o.charger_id == id
                    && o.fault_revision == revision
                    && o.fault_reported
                    && o.active_fault.is_some()
            }
        })
    }

    pub(crate) fn current(self, frame: &Snapshot) -> bool {
        frame.sites.iter().any(|s| self.index(s).is_some())
    }
}

pub(super) fn validate(frame: &Snapshot) -> Result<(), String> {
    let company = &frame.company;
    let mut last = (0, 0);
    if company.activity.len() > HISTORY {
        return Err("too much station history".into());
    }
    for item in &company.activity {
        let valid = match &item.event {
            Fact::Station(e) => e.charger().is_none_or(|c| Some(c.location.0) == item.site),
            Fact::RackReset(charger)
            | Fact::Service { charger, .. }
            | Fact::IdleFee { charger, .. } => Some(charger.location.0) == item.site,
            Fact::Achievement(_) => item.site.is_none(),
            _ => item.site.is_some(),
        };
        if !valid
            || item.seconds >= 86400
            || item.day == 0
            || item.day > company.day
            || item.sequence <= last.0
            || item.tick < last.1
            || item.tick > frame.tick
            || item
                .site
                .is_some_and(|id| !frame.sites.iter().any(|s| s.id == id))
        {
            return Err("invalid station history".into());
        }
        last = (item.sequence, item.tick);
    }
    Ok(())
}

fn station_label(id: ChargerId, site: &Site) -> String {
    let index = site.outlets.iter().position(|o| o.charger_id == id);
    index
        .and_then(|i| site.property.cabinets.get(i))
        .map(|c| c.name.clone())
        .unwrap_or_else(|| format!("Charger {}", id.serial))
}

fn cabinet(id: ChargerId, site: &Site) -> Option<&crate::components::Charger> {
    let index = site.outlets.iter().position(|o| o.charger_id == id)?;
    site.property.cabinets.get(index)
}

fn limit(kw: Option<f32>) -> String {
    kw.map_or_else(|| "Limit cleared".into(), |v| format!("{v:.0} kW ceiling"))
}

fn station_notice(event: &Transition, site: &Site) -> Option<(ToastNotification, bool)> {
    use Transition::*;
    let label = event
        .charger()
        .map_or_else(|| site.name.clone(), |id| station_label(id, site));
    let detail = match event {
        ChargerInstalled(_) => "Installed".into(),
        ChargerRemoved { .. } => "Removed".into(),
        VehicleConnected { .. } => "Vehicle plugged in".into(),
        VehicleDisconnected(_) => "Vehicle unplugged".into(),
        AuthorizationRequested { attempt, .. } => {
            let mut msg =
                ToastNotification::new(NoticeKind::Activity, label, "Waiting for admission");
            let link = StationLink::Admission(*attempt);
            if link.index(site).is_some() {
                msg = msg.with(NoticeAction::Station(link));
                return Some((msg, true));
            }
            // Admission was already handled between two observations.
            return Some((msg, false));
        }
        AuthorizationDecided { allow, .. } => if *allow {
            "Visit admitted"
        } else {
            "Visit declined"
        }
        .into(),
        ChargingStarted {
            session,
            attempt,
            opening_wh,
            ..
        } => format!(
            "Session {} started   ·   Attempt {}   ·   Meter {opening_wh:.1} Wh",
            session.serial, attempt.number
        ),
        ChargingSuspended { .. } => "Power suspended".into(),
        ChargingResumed { .. } => "Power resumed".into(),
        ChargingStopped {
            reading,
            interrupted,
            revenue,
            ..
        } => {
            let end = if *interrupted {
                "Interrupted"
            } else {
                "Charge complete"
            };
            let value = revenue.map_or_else(String::new, |amount| format!("   ·   ${amount:.2}"));
            format!(
                "{end}   ·   Session {}   ·   {:.1} Wh{value}   ·   Meter {:.1} Wh",
                reading.session.serial, reading.energy_wh, reading.meter_wh
            )
        }
        FaultDetected { charger, fault } => {
            // Name the fault, never "offline". The cabinet says what
            // happened to the car and whether a remote restart can arrive.
            let hero = site.property.hero.kind.call_sign();
            let detail = cabinet(*charger, site).map_or_else(
                || fault_text::next_step(*fault, false, hero),
                |c| fault_text::fault_detail(c, *fault, hero),
            );
            let mut msg = ToastNotification::new(
                NoticeKind::Fault,
                fault_text::fault_title(&label, *fault),
                detail,
            );
            if let Some(o) = site.outlets.iter().find(|o| {
                o.charger_id == *charger && o.fault_reported && o.active_fault == Some(*fault)
            }) {
                msg = msg.with(NoticeAction::Station(StationLink::Fault(
                    *charger,
                    o.fault_revision,
                )));
            }
            return Some((msg, true));
        }
        FaultCleared {
            automatic: true,
            fault,
            ..
        } => {
            format!("{} cleared automatically", fault.display_name())
        }
        FaultCleared {
            reported: true,
            fault,
            ..
        } => {
            return Some((
                ToastNotification::new(
                    NoticeKind::Fault,
                    format!("{label} fault cleared"),
                    fault.display_name(),
                ),
                true,
            ));
        }
        LimitChanged { kw, .. } => limit(*kw),
        ImportLimitChanged { source, kw, .. } => format!("{source:?} grid import · {}", limit(*kw)),
        AvailabilityChanged { enabled, .. } => if *enabled {
            "Available"
        } else {
            "Withdrawn from service"
        }
        .into(),
        BreakerChanged { charger, open } => {
            let device = if charger.is_some() {
                "Breaker"
            } else {
                "Main breaker"
            };
            format!("{device} {}", if *open { "opened" } else { "closed" })
        }
        ChargerPowerChanged { reset: None, .. } => return None,
        ChargerPowerChanged {
            powered, charger, ..
        } => {
            // Power came back after a restart and the fault is still there.
            let failed = site
                .outlets
                .iter()
                .find(|o| o.charger_id == *charger && o.fault_reported)
                .and_then(|o| Some((o.active_fault?, o.fault_revision)))
                .filter(|_| {
                    *powered
                        && cabinet(*charger, site).is_none_or(|unit| {
                            unit.automatic_restart().is_none() && !unit.is_restarting()
                        })
                });
            let Some((fault, revision)) = failed else {
                let detail = if *powered {
                    "Power restored"
                } else {
                    "Restarting"
                };
                return Some((
                    ToastNotification::new(NoticeKind::Activity, label, detail),
                    false,
                ));
            };
            let hero = site.property.hero.kind.call_sign();
            let msg = ToastNotification::new(
                NoticeKind::Fault,
                fault_text::fault_title(&label, fault),
                fault_text::restart_failed(hero),
            )
            .with(NoticeAction::Station(StationLink::Fault(
                *charger, revision,
            )));
            return Some((msg, true));
        }
        ChargerReset { .. } => "Rebooted".into(),
        ReservationCreated { .. } => "Reserved".into(),
        ReservationEnded { reason, .. } => match reason {
            kwt_server::ReservationEnd::Cancelled => "Reservation cancelled",
            kwt_server::ReservationEnd::Expired => "Reservation expired",
            kwt_server::ReservationEnd::Used => "Reservation used",
        }
        .into(),
        TariffChanged(p) => format!("Pricing updated   ·   {}", p.mode.display_name()),
        // These are telemetry or undetected faults, never operator alerts.
        MeterUpdated(_)
        | ChargerLinkChanged { .. }
        | FaultRaised { .. }
        | FaultSkipped { .. }
        | HardwareChanged { .. }
        | FaultCleared {
            reported: false, ..
        }
        | ChargerStatusChanged { .. } => return None,
    };
    Some((
        ToastNotification::new(NoticeKind::Activity, label, detail),
        false,
    ))
}

fn format_notice(item: &Activity, site: Option<&Site>) -> Option<(ToastNotification, bool)> {
    let activity = |name: &str, detail: &str| {
        (
            ToastNotification::new(NoticeKind::Activity, name, detail),
            false,
        )
    };
    Some(match &item.event {
        Fact::Station(event) => station_notice(event, site?)?,
        Fact::Achievement(kind) => (
            ToastNotification::new(NoticeKind::Badge(*kind), kind.name(), kind.earned()),
            true,
        ),
        Fact::Grid { event, active } => {
            let site = site?;
            let p = &site.property;
            if *active {
                let live = p.grid_events.active_event == Some(*event);
                (
                    toast::grid_notice(
                        *event,
                        site.weather.current_weather,
                        SiteId(site.id),
                        live && p.upgrades.has_power_management(),
                    ),
                    live,
                )
            } else {
                (
                    ToastNotification::new(
                        NoticeKind::Grid,
                        format!("{} ended", event.name()),
                        "Standard rates restored",
                    ),
                    false,
                )
            }
        }
        Fact::Overload { failed, .. } if !failed.is_empty() => {
            let s = site?;
            let live = item.installation == s.installation
                && s.property.transformers.iter().any(|bank| {
                    failed.contains(&bank.grid_pos) && (bank.on_fire || bank.destroyed)
                });
            (fire_toasts::fire_notice(failed.len()), live)
        }
        Fact::Overload { active, .. } => {
            let site = site?;
            let p = &site.property;
            if *active {
                (
                    fire_toasts::overload_notice(
                        SiteId(site.id),
                        false,
                        p.upgrades.has_power_management(),
                        p.strategy.target_power_density,
                    ),
                    p.transformers
                        .iter()
                        .any(|t| t.is_critical() && !t.on_fire && !t.destroyed),
                )
            } else {
                (
                    ToastNotification::new(
                        NoticeKind::Overload,
                        "Transformer cooling",
                        "Temperature below the critical threshold",
                    ),
                    false,
                )
            }
        }
        Fact::ContractEnded {
            company,
            breaches,
            fine,
        } => (
            toast::contract_ended_notice(company, *breaches, *fine),
            true,
        ),
        Fact::Demand { cost, peak } => {
            let s = site?;
            let p = &s.property;
            (
                demand_toasts::demand_notice(
                    &DemandBurdenEvent {
                        site_id: SiteId(s.id),
                        demand_charge: *cost,
                        peak_kw: *peak,
                    },
                    p.upgrades.has_power_management()
                        && p.strategy.target_power_density > demand_toasts::LIMIT,
                    p.tariff.demand_window_seconds,
                ),
                true,
            )
        }
        Fact::RackReset(charger) => (
            ToastNotification::new(
                NoticeKind::Confirmed,
                station_label(*charger, site?),
                "Cooled modules reset",
            ),
            false,
        ),
        Fact::Service { charger, status } => {
            let detail = match status {
                Status::Requested => "Service requested",
                Status::Approved => "Service booked",
                Status::Travelling => "Technician on the way",
                Status::OnSite => "Technician on site",
                Status::Resolved => "Repair complete",
                Status::NeedsRetry => {
                    "Technician could not finish. Send again? Nothing is charged until you approve."
                }
                Status::Cancelled => "Job cancelled",
                Status::Reschedule => "Choose another service time",
            };
            let site = site?;
            let alert = matches!(
                status,
                Status::NeedsRetry | Status::Cancelled | Status::Reschedule
            );
            let mut msg =
                ToastNotification::new(NoticeKind::Fault, station_label(*charger, site), detail);
            if alert
                && let Some(o) = site
                    .outlets
                    .iter()
                    .find(|o| o.charger_id == *charger && o.fault_reported)
            {
                msg = msg.with(NoticeAction::Station(StationLink::Fault(
                    *charger,
                    o.fault_revision,
                )));
            }
            (msg, alert)
        }
        Fact::PowerApplied { offer, .. } => (
            ToastNotification::new(NoticeKind::Confirmed, offer.confirmation(), ""),
            false,
        ),
        Fact::Setting(c) => activity(c.label(), "Setting updated"),
        Fact::Upgrade(id) => activity(id.display_name(), "Upgrade installed"),
        Fact::Traffic(level) => activity("Traffic", &format!("{level:?}")),
        Fact::IdleFee { charger, fee } => activity(
            &station_label(*charger, site?),
            &format!("Post-charge idle fee   ·   ${fee:.2}"),
        ),
    })
}

#[derive(Component, Clone, Copy, Eq, PartialEq)]
pub(super) enum Alert {
    Grid,
    Overload,
    Demand,
    Save,
}

impl Alert {
    fn for_event(event: &Fact) -> Option<Self> {
        match event {
            Fact::Grid { .. } => Some(Self::Grid),
            Fact::Overload { .. } => Some(Self::Overload),
            Fact::Demand { .. } => Some(Self::Demand),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Cursor {
    generation: u64,
    network: Option<NetworkId>,
    sequence: u64,
    save: Option<SaveState>,
}

pub(super) fn post_activity(
    mut commands: Commands,
    session: Res<Session>,
    mut cursor: Local<Cursor>,
    mut container: Single<(Entity, &mut NoticeHistory), With<ToastContainer>>,
    existing: Query<(Entity, &ToastNotification, Option<&Alert>)>,
    mut tips: Option<ResMut<crate::systems::gameplay_tips::GameplayTipsState>>,
    modal: Option<Res<AchievementModalState>>,
) {
    let Some(frame) = session.displayed_frame() else {
        return;
    };
    let (root, history) = &mut *container;
    let mut unread = std::collections::BTreeSet::new();
    let joining = cursor.generation != session.generation();
    let mut local = Vec::new();
    if joining {
        let same_network = cursor.network.as_ref() == Some(&frame.network_id);
        if same_network {
            unread.extend(
                history
                    .recent()
                    .iter()
                    .filter(|r| r.unread)
                    .filter_map(|r| r.sequence),
            );
        }
        for (e, msg, _) in &existing {
            if msg.recorded.is_some() {
                commands.entity(e).try_despawn();
            }
        }
        local = history.reset_shared(same_network, |id| {
            frame.sites.iter().any(|site| site.id == id.0)
        });
        *cursor = Cursor {
            generation: session.generation(),
            network: Some(frame.network_id.clone()),
            sequence: 0,
            save: if same_network { cursor.save } else { None },
        };
    }
    if !joining && session.is_changed() {
        // History remains readable after a visit ends. Its action does not.
        for (e, msg, _) in &existing {
            if let Some(NoticeAction::Station(link)) = msg.action()
                && !link.current(frame)
            {
                commands.entity(e).try_despawn();
            }
        }
    }
    let reading = modal.is_some_and(|m| m.is_open && m.page == RecordsPage::Notifications);
    let company = &frame.company;
    if !joining
        && session
            .save
            .as_ref()
            .is_none_or(|report| cursor.save == Some(report.state))
        && company
            .activity
            .last()
            .is_none_or(|e| e.sequence <= cursor.sequence)
    {
        return;
    }
    for item in &company.activity {
        if item.sequence <= cursor.sequence {
            continue;
        }
        cursor.sequence = item.sequence;
        let site = item
            .site
            .and_then(|id| frame.sites.iter().find(|s| s.id == id));
        let Some((mut msg, alert)) = format_notice(item, site) else {
            continue;
        };
        if let Some(s) = site {
            msg = msg.at(SiteId(s.id));
        }
        let mut at = GameClock::default();
        at.day = item.day;
        at.game_time = item.seconds as f32;
        let baseline = item.sequence <= session.joined_through;
        let current = item.site.is_none() || item.site == session.viewed;
        let family = Alert::for_event(&item.event);
        let replaced = family.is_some()
            && company.activity.iter().any(|later| {
                later.sequence > item.sequence
                    && later.site == item.site
                    && Alert::for_event(&later.event) == family
            });
        if !baseline
            && current
            && !replaced
            && let Some(kind) = family
        {
            for (e, _, tag) in &existing {
                if tag == Some(&kind) {
                    commands.entity(e).try_despawn();
                }
            }
        }
        if !baseline && let Some(state) = tips.as_deref_mut() {
            match item.event {
                // Connected play shows a reboot as the power cycle.
                Fact::Station(
                    Transition::ChargerReset { .. }
                    | Transition::ChargerPowerChanged {
                        powered: false,
                        reset: Some(_),
                        ..
                    },
                ) => state.manual_reboots = state.manual_reboots.saturating_add(1),
                Fact::Service {
                    status: Status::Approved,
                    ..
                } => state.manual_dispatches = state.manual_dispatches.saturating_add(1),
                _ => {}
            }
        }
        let read =
            reading || ((!alert || baseline || replaced) && !unread.contains(&item.sequence));
        let name = site.map(|s| format!("{} #{}", s.name, s.id));
        let id = history.record_shared(item.sequence, &msg, &at, name, read);
        if !baseline && alert && current && !replaced {
            msg.recorded = Some(id);
            let e = msg.post(&mut commands, *root);
            if let Some(kind) = family {
                commands.entity(e).insert(kind);
                if let Some(s) = site
                    && !s.property.upgrades.has_power_management()
                {
                    commands.entity(e).insert(toast::UpgradeHint {
                        site: SiteId(s.id),
                        upgrade: UpgradeId::AdvancedPowerManagement,
                    });
                }
            }
        }
    }
    history.restore_local(local);
    if let Some(report) = &session.save
        && cursor.save != Some(report.state)
    {
        let previous = cursor.save.replace(report.state);
        // Routine successful saves never compete with operational alerts.
        if previous.is_some() || report.state != SaveState::Stored {
            for (e, _, tag) in &existing {
                if tag == Some(&Alert::Save) {
                    commands.entity(e).try_despawn();
                }
            }
            let (kind, title, detail) = match report.state {
                SaveState::Failed => (
                    NoticeKind::Save,
                    "Host save failed",
                    "Recent changes may be lost if the host stops.",
                ),
                SaveState::Retrying => (
                    NoticeKind::Save,
                    "Host retrying save",
                    "Waiting for storage confirmation.",
                ),
                SaveState::Stored => (
                    NoticeKind::Confirmed,
                    "Host save restored",
                    "The host confirmed the company was saved.",
                ),
            };
            let mut msg = ToastNotification::new(kind, title, detail);
            let mut at = GameClock::default();
            at.day = frame.company.day;
            if let Some(site) = frame.sites.iter().find(|s| Some(s.id) == session.viewed) {
                at.game_time = site.local_seconds;
            }
            msg.recorded = Some(history.record(&msg, &at, None, reading));
            let entity = msg.post(&mut commands, *root);
            commands.entity(entity).insert(Alert::Save);
        }
    }
}
