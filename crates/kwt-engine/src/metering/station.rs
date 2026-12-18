//! Reconcile a dispatched site with the utility once per interval.
//! Campaign policy supplies the hourly rates and consumes the accumulated costs.
use super::{EnergyInterval, SiteEnergyConfig, UtilityMeter, accumulate_tick};
use crate::{
    charger::{Charger, ChargerType},
    driver::{Driver, DriverState},
    site::{BelongsToSite, SiteId},
};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(SystemParam)]
pub struct StationBilling<'w, 's, O: Send + Sync + 'static> {
    chargers: Query<'w, 's, (&'static Charger<O>, &'static BelongsToSite)>,
    visits: Query<'w, 's, (&'static Driver, &'static BelongsToSite)>,
}

pub struct OperatingCosts<'a> {
    pub maintenance: &'a mut f32,
    pub amenity: &'a mut f32,
    pub warranty: &'a mut f32,
}

impl<O: Send + Sync + 'static> StationBilling<'_, '_, O> {
    pub fn cabinets(&self, id: SiteId) -> impl Iterator<Item = (ChargerType, f32)> + '_ {
        self.chargers
            .iter()
            .filter(move |(_, b)| b.site_id == id)
            .map(|(c, _)| (c.charger_type, c.rated_power_kw))
    }

    pub fn bill(
        &self,
        id: SiteId,
        meter: &mut UtilityMeter,
        tariff: &SiteEnergyConfig,
        demand_multiplier: f32,
        event_charges: impl FnMut(f32, f32),
    ) -> Option<EnergyInterval> {
        meter.bill_pending(
            tariff,
            demand_multiplier,
            || {
                self.visits
                    .iter()
                    .filter(|(d, owner)| {
                        owner.site_id == id
                            && !matches!(
                                d.state,
                                DriverState::Leaving
                                    | DriverState::LeftAngry
                                    | DriverState::Complete
                            )
                    })
                    .map(|(d, _)| f64::from(d.charge_received_kwh))
                    .sum()
            },
            event_charges,
        )
    }
}

impl OperatingCosts<'_> {
    /// Keep sub-cent rounding residuals with the meter across ticks.
    pub fn accrue(
        &mut self,
        meter: &mut UtilityMeter,
        sample: &EnergyInterval,
        maintenance: f32,
        amenity: f32,
        warranty: f32,
    ) {
        let hours = sample.seconds / 3600.;
        let carry = &mut meter.cost_carry;
        for (rate, counter, remainder) in [
            (maintenance, &mut *self.maintenance, &mut carry.maintenance),
            (amenity, &mut *self.amenity, &mut carry.amenity),
            (warranty, &mut *self.warranty, &mut carry.warranty),
        ] {
            let cost = rate * hours;
            if cost > 0. {
                accumulate_tick(counter, remainder, cost);
            }
        }
    }
}
