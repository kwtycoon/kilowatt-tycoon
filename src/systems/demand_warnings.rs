//! Demand charges come from the site's highest metered interval. A sale
//! changes the revenue denominator, but it does not set another peak.
use std::collections::HashMap;

use bevy::prelude::*;

use crate::events::DemandBurdenEvent;
use crate::resources::{GameClock, GameState, MultiSiteManager, SiteId};

const MIN_DAILY_COST: f32 = 500.;
const MIN_SHARE: f32 = 0.15;
const COOLDOWN_SECONDS: f64 = 60.;
const MIN_INCREASE: f32 = 0.10;

#[derive(Default, Resource)]
pub struct DemandWarnings {
    day: u32,
    last: HashMap<SiteId, (f32, f64)>,
}

impl DemandWarnings {
    fn due(&mut self, day: u32, site: SiteId, cost: f32, revenue: f32, now: f64) -> bool {
        if day != self.day {
            self.day = day;
            self.last.clear();
        }
        // No denominator or fabricated revenue before the first sale.
        if cost < MIN_DAILY_COST || cost < revenue * MIN_SHARE || !cost.is_finite() {
            return false;
        }
        if let Some(&(previous, when)) = self.last.get(&site)
            && (now - when < COOLDOWN_SECONDS || cost < previous * (1. + MIN_INCREASE))
        {
            return false;
        }
        self.last.insert(site, (cost, now));
        true
    }
}

pub fn monitor_demand_warnings(
    sites: Res<MultiSiteManager>,
    game: Res<GameState>,
    clock: Res<GameClock>,
    time: Res<Time<Real>>,
    mut events: MessageWriter<DemandBurdenEvent>,
    mut warnings: ResMut<DemandWarnings>,
) {
    if clock.is_paused() || clock.day_ending {
        return;
    }
    let Some(site) = sites.active_site() else {
        return;
    };
    let demand_charge = site.utility_meter.demand_charge;
    if warnings.due(
        clock.day,
        site.id,
        demand_charge,
        game.daily_history.current_day.total_revenue(),
        time.elapsed_secs_f64(),
    ) {
        events.write(DemandBurdenEvent {
            site_id: site.id,
            demand_charge,
            peak_kw: site.utility_meter.peak_demand_kw,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demand_is_quiet_until_a_material_new_peak_even_before_first_sale() {
        let mut warnings = DemandWarnings::default();
        let site = SiteId(1);
        assert!(!warnings.due(1, site, 499., 0., 0.));
        assert!(warnings.due(1, site, 500., 0., 0.));
        assert!(!warnings.due(1, site, 800., 1., 1.));
        assert!(!warnings.due(1, site, 500., 100., 70.));
        assert!(!warnings.due(1, site, 549., 300., 80.));
        assert!(!warnings.due(1, site, 600., 5000., 90.));
        assert!(warnings.due(1, site, 800., 5000., 100.));
        assert!(warnings.due(1, SiteId(2), 500., 0., 101.));
        assert!(warnings.due(2, site, 500., 0., 102.));
    }
}
