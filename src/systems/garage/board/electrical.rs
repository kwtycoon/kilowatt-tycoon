//! Map campaign archetypes to the shared electrical service.
use crate::resources::{SiteArchetype, SiteState};
pub use kwt_engine::dispatch::{Branch, Breaker, Electrical, Feeder, Poles, STANDARD_AMPS, Zone};
#[cfg(feature = "graphics")]
pub(crate) use kwt_engine::dispatch::{CabinetSupply, Position, position};
use kwt_engine::dispatch::{Service, ServiceKind};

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
#[cfg(test)]
use super::Board;
#[cfg(test)]
use crate::components::{ChargerType, Phase};
#[cfg(test)]
mod tests;
