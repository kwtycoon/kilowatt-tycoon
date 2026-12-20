//! Maintenance, exposure and wear. Random incidents use a host-supplied
//! stream, so scripted stations can advance wear without rolling a fault.
use crate::{
    charger::{Charger, FaultType},
    grid::{PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, SiteGrid},
};
use rand::Rng;

pub struct FaultConditions<'a> {
    pub maintenance_investment: f32,
    pub grid: &'a SiteGrid,
}

pub fn failure_rate_multiplier(investment: f32) -> f32 {
    let normalized = (investment / 10.).clamp(0., 3.);
    (2. - normalized * 0.57).max(0.3)
}

pub fn charger_canopy_fault_multiplier<O>(charger: &Charger<O>, grid: &SiteGrid) -> f32 {
    charger
        .grid_position
        .filter(|&(x, y)| grid.canopy_at_charger_pad(x, y).is_some())
        .map(|_| PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER)
        .unwrap_or(1.)
}

pub fn staff_fault_multiplier(grid: &SiteGrid) -> f32 {
    0.85_f32.powi(grid.restaurants() as i32)
}

/// `cable` weighs the communication share. Those faults strike between the
/// charger and the car, so the site's radio has no say in them.
pub fn stochastic_fault_probabilities(
    base: f32,
    cable: f32,
    staff: f32,
    failure: f32,
    canopy: f32,
) -> (f32, f32) {
    (
        0.4 * base * cable * staff * failure * canopy,
        0.6 * base * staff * failure * canopy,
    )
}

impl<O> Charger<O> {
    pub fn advance_wear(
        &mut self,
        hours: f32,
        now: f32,
        site: Option<FaultConditions>,
        rng: Option<&mut dyn rand::RngCore>,
    ) -> Option<FaultType> {
        // Passive maintenance continues while an outlet is out of service.
        if let Some(s) = &site {
            let investment = s.maintenance_investment;
            self.operating_hours =
                (self.operating_hours - (investment / 30.).min(1.) * hours).max(0.);
            self.recover_reliability_maintenance((investment / 50.).clamp(0., 1.), hours);
        }
        if self.current_fault.is_some()
            || self.is_disabled
            || self.connectors.service
            || self.connectors.callout.is_some()
        {
            return None;
        }
        self.operating_hours += hours;
        self.hours_since_last_fault += hours;
        let rng = rng?;
        let (staff, failure, canopy) = site.map_or((1., 1., 1.), |s| {
            (
                staff_fault_multiplier(s.grid),
                failure_rate_multiplier(s.maintenance_investment),
                charger_canopy_fault_multiplier(self, s.grid),
            )
        });
        let (link, hardware) = stochastic_fault_probabilities(
            self.fault_probability(hours),
            self.cable_fault_multiplier(),
            staff,
            failure,
            canopy,
        );
        // Keep the two independent draws in order. A failed link wins
        // without consuming another draw from the incident stream.
        let fault = if link > 0. && rng.random::<f32>() < link {
            FaultType::CommunicationError
        } else if hardware > 0. && rng.random::<f32>() < hardware {
            match rng.random_range(0..100) {
                0..=34 => FaultType::PaymentError,
                35..=64 => FaultType::FirmwareFault,
                65..=84 => FaultType::GroundFault,
                _ => FaultType::CableDamage,
            }
        } else {
            return None;
        };
        self.inject_fault(fault, now);
        self.hours_since_last_fault = 0.;
        Some(fault)
    }
}
