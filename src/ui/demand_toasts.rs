//! Explain what has already been metered and what a lower power setting can do.
use super::toast::NoticeAction;
use super::{NoticeKind, ToastContainer, ToastNotification, format_with_commas, whole_dollars};
use crate::events::DemandBurdenEvent;
use crate::resources::{MultiSiteManager, UpgradeId};
use bevy::prelude::*;

const LIMIT: f32 = 0.8;

fn demand_notice(event: &DemandBurdenEvent, can_reduce: bool) -> ToastNotification {
    let cost = whole_dollars(event.demand_charge.round());
    let peak = format_with_commas(event.peak_kw.round() as i64);
    let title = format!("{cost}/day at {peak} kW");
    let detail = if can_reduce {
        "Slower charging can prevent a higher peak. Today’s peak stays on the bill."
    } else {
        "Today’s highest 15-minute average sets the charge. A higher peak will raise it."
    };
    let notice = ToastNotification::new(NoticeKind::Demand, title, detail).at(event.site_id);
    if can_reduce {
        notice.with(NoticeAction::Limit(LIMIT))
    } else {
        notice
    }
}

pub fn spawn_demand_burden_toast(
    mut commands: Commands,
    mut events: MessageReader<DemandBurdenEvent>,
    sites: Res<MultiSiteManager>,
    container: Single<Entity, With<ToastContainer>>,
) {
    for event in events.read() {
        let Some(site) = sites.get_site(event.site_id) else {
            continue;
        };
        let unlocked = site.site_upgrades.has_power_management();
        let can_reduce = unlocked
            && site.service_strategy.target_power_density > LIMIT
            && site.hacker_overload_remaining_secs <= 0.;
        let id = demand_notice(event, can_reduce).post(&mut commands, *container);
        if !unlocked {
            commands.entity(id).insert(super::UpgradeHint {
                site: event.site_id,
                upgrade: UpgradeId::AdvancedPowerManagement,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_peak_has_a_real_cost_and_no_revenue_ratio() {
        let event = DemandBurdenEvent {
            site_id: crate::resources::SiteId(3),
            demand_charge: 500.,
            peak_kw: 1000.,
        };
        let notice = demand_notice(&event, true);
        assert_eq!(notice.headline(), "$500/day at 1,000 kW");
        assert_eq!(notice.action(), Some(NoticeAction::Limit(0.8)));
        assert_eq!(demand_notice(&event, false).action(), None);
    }
}
