//! Feed the same campaign sites to engine delivery, dispatch and visit rules.
use super::{MultiSiteManager, SiteArchetype, SiteId, SiteState};
use bevy::prelude::Query;
use kwt_engine::{
    charging::DeliverySite,
    dispatch::{DispatchSite, Service, ServiceKind},
    lifecycle::{Parking, VisitSite, VisitSites},
};
impl DeliverySite for SiteState {
    fn parking(&self) -> Parking<'_> {
        self.parking()
    }
    fn retail_rate(&self, end: f32, seconds: f32) -> f32 {
        self.utility_meter
            .pending()
            .map_or_else(|| self.interval_price(end, seconds), |s| s.retail_price)
    }
}

impl SiteState {
    pub fn parking(&self) -> Parking<'_> {
        Parking {
            id: self.id,
            grid: &self.grid,
        }
    }
}
impl VisitSites for MultiSiteManager {
    fn visit_site(&mut self, id: SiteId) -> Option<VisitSite<'_>> {
        let site = self.get_site_mut(id)?;
        Some(VisitSite {
            parking: Parking {
                id,
                grid: &site.grid,
            },
            queue: &mut site.charger_queue,
            maintenance: site.service_strategy.maintenance_investment,
        })
    }
}

impl SiteState {
    pub fn live_supply(
        &self,
        banks: &Query<&crate::components::Transformer>,
    ) -> crate::resources::SiteSupply {
        Service::from(self).supply(self.id, banks.iter())
    }

    pub fn dispatch_site(&mut self) -> DispatchSite<'_> {
        DispatchSite {
            id: self.id,
            service: Service {
                grid: &self.grid,
                kind: self.archetype.into(),
                grid_capacity_kva: self.grid_capacity_kva,
            },
            solar: &mut self.solar_state,
            battery: &mut self.bess_state,
            meter: &mut self.utility_meter,
            tariff: &self.site_energy_config,
            pricing: &self.service_strategy.pricing,
        }
    }
}

impl From<SiteArchetype> for ServiceKind {
    fn from(kind: SiteArchetype) -> Self {
        match kind {
            SiteArchetype::Marina => Self::Marina,
            SiteArchetype::ScooterHub => Self::ScooterHub,
            _ => Self::Standard,
        }
    }
}
impl<'a> From<&'a SiteState> for Service<'a> {
    fn from(site: &'a SiteState) -> Self {
        Self {
            grid: &site.grid,
            kind: site.archetype.into(),
            grid_capacity_kva: site.grid_capacity_kva,
        }
    }
}
