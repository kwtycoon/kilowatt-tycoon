//! Operational incidents use the same actions, spacing and lifetime as other
//! notices. A fire supersedes a warning. Accepting a repair retires that bay.
use super::toast::{NoticeAction, NoticeKind, ToastContainer, ToastNotification, UpgradeHint};
use crate::components::{Charger, HackerAttackType, SeveredCable};
use crate::events::{
    HackerAttackEvent, HackerDetectedEvent, OverloadSeverity, TransformerFireEvent,
    TransformerOverloadWarningEvent,
};
use crate::resources::{HeroAssignment, MultiSiteManager, TechnicianState, UpgradeId};
use bevy::prelude::*;

#[derive(Component)]
pub struct OverloadWarningToast;

#[derive(Component)]
pub struct FireStartedToast;

#[derive(Component)]
pub struct CableCutNotice(pub Entity);

pub(crate) fn overload_notice(
    site: crate::resources::SiteId,
    imminent: bool,
    unlocked: bool,
    density: f32,
) -> ToastNotification {
    use crate::resources::PowerOffer;
    let title = if imminent {
        "Fire imminent"
    } else {
        "Transformer overheating"
    };
    let detail = if unlocked {
        "Reduce charger power now to cool the transformer."
    } else {
        "Add capacity or install power management to reduce the load."
    };
    let mut msg = ToastNotification::new(NoticeKind::Overload, title, detail).at(site);
    if unlocked && density > PowerOffer::OVERLOAD {
        msg = msg.with(NoticeAction::Limit(PowerOffer::OVERLOAD));
    }
    msg
}

pub fn spawn_overload_warning_toast(
    mut commands: Commands,
    mut events: MessageReader<TransformerOverloadWarningEvent>,
    sites: Res<MultiSiteManager>,
    existing: Query<Entity, With<OverloadWarningToast>>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let Some(event) = events
        .read()
        .max_by_key(|e| e.severity == OverloadSeverity::Critical)
    else {
        return;
    };
    for old in &existing {
        commands.entity(old).try_despawn();
    }
    let msg = overload_notice(
        event.site_id,
        event.severity == OverloadSeverity::Critical,
        event.has_power_management,
        sites
            .get_site(event.site_id)
            .map_or(0., |s| s.service_strategy.target_power_density),
    );
    let id = msg.post(&mut commands, *container);
    commands.entity(id).insert(OverloadWarningToast);
    if !event.has_power_management {
        commands.entity(id).insert(UpgradeHint {
            site: event.site_id,
            upgrade: UpgradeId::AdvancedPowerManagement,
        });
    }
}

pub fn spawn_fire_started_toast(
    mut commands: Commands,
    mut events: MessageReader<TransformerFireEvent>,
    sites: Res<MultiSiteManager>,
    old: Query<Entity, Or<(With<OverloadWarningToast>, With<FireStartedToast>)>>,
    container: Single<Entity, With<ToastContainer>>,
) {
    let count = events.read().count();
    if count == 0 {
        return;
    }
    for entity in &old {
        commands.entity(entity).try_despawn();
    }
    let mut msg = fire_notice(count);
    if let Some(site) = sites.viewed_site_id {
        msg = msg.at(site);
    }
    let id = msg.post(&mut commands, *container);
    commands.entity(id).insert(FireStartedToast);
}

pub(crate) fn fire_notice(count: usize) -> ToastNotification {
    let fine = super::whole_dollars(crate::resources::FIRE_INCIDENT_FINE * count as f32);
    ToastNotification::new(
        NoticeKind::Fire,
        "Transformer fire",
        format!(
            "Fire crew dispatched. {fine} fine and a reputation hit. Replace all damaged transformers to restore power."
        ),
    )
}

pub fn spawn_hacker_attack_toast(
    mut commands: Commands,
    mut events: MessageReader<HackerAttackEvent>,
    container: Single<Entity, With<ToastContainer>>,
    notices: Query<(Entity, &CableCutNotice)>,
    damage: Query<&Charger, With<SeveredCable>>,
    tech: Res<TechnicianState>,
    hero: Res<HeroAssignment>,
) {
    for (toast, &CableCutNotice(unit)) in &notices {
        if !damage.contains(unit)
            || tech.is_charger_queued(unit)
            || (hero.requested && hero.target().is_some_and(|(_, id)| id == unit))
        {
            commands.entity(toast).try_despawn();
        }
    }
    for event in events.read() {
        let (title, detail) = match event.attack_type {
            HackerAttackType::CableCut => {
                let title = event
                    .charger
                    .and_then(|id| damage.get(id).ok())
                    .map(|c| format!("Charger {} cable cut", c.id.trim_start_matches("chg_")))
                    .unwrap_or_else(|| "Charging cable cut".into());
                (
                    title,
                    "The bay is out of service. Send your hero or a technician.",
                )
            }
            HackerAttackType::TransformerOverload => (
                "Power controls hacked".into(),
                "Chargers are drawing maximum power. Watch the transformer.",
            ),
            HackerAttackType::PriceSlash => (
                "Price override detected".into(),
                "The attacker cut your price to $0.01/kWh.",
            ),
        };
        let mut msg = ToastNotification::new(NoticeKind::Attack, title, detail).at(event.site_id);
        if event.attack_type == HackerAttackType::CableCut {
            if let Some(charger) = event.charger {
                msg = msg.with(NoticeAction::Inspect(charger));
                let id = msg.post(&mut commands, *container);
                commands.entity(id).insert(CableCutNotice(charger));
            } else {
                msg.post(&mut commands, *container);
            }
        } else {
            let id = msg.post(&mut commands, *container);
            commands.entity(id).insert(UpgradeHint {
                site: event.site_id,
                upgrade: UpgradeId::CyberFirewall,
            });
        }
    }
}

pub fn spawn_hacker_detected_toast(
    mut commands: Commands,
    mut events: MessageReader<HackerDetectedEvent>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        let title = if event.auto_blocked {
            "Attack blocked automatically"
        } else {
            "Attack stopped"
        };
        let detail = match event.attack_type {
            HackerAttackType::TransformerOverload => "The transformer overload was stopped.",
            HackerAttackType::PriceSlash => "The price override was stopped.",
            HackerAttackType::CableCut => "Cable saved. The charger is still online.",
        };
        ToastNotification::new(NoticeKind::Protected, title, detail)
            .at(event.site_id)
            .post(&mut commands, *container);
    }
}
