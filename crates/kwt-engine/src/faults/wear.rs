//! Maintenance, exposure and wear. Random incidents use a host-supplied
//! stream, so scripted stations can advance wear without rolling a fault.
use super::FaultPace;
use crate::{
    charger::{Charger, FaultType},
    grid::{PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER, SiteGrid},
};
use rand::Rng;

/// Game seconds a charger spends retrying or testing a new fault before
/// the result stands. It comes before the quickest monitoring alert.
pub const SELF_TEST_SECS: f32 = 5.;

pub struct FaultConditions<'a> {
    pub maintenance_investment: f32,
    pub pace: FaultPace,
    pub grid: &'a SiteGrid,
}

/// The default budget of $10 an hour is the baseline.
pub fn failure_rate_multiplier(investment: f32) -> f32 {
    if investment < 10. {
        1.5 - 0.05 * investment.max(0.)
    } else {
        (1.2 - 0.02 * investment).max(0.6)
    }
}

pub fn charger_canopy_fault_multiplier<O>(charger: &Charger<O>, grid: &SiteGrid) -> f32 {
    charger
        .grid_position
        .filter(|&(x, y)| grid.canopy_at_charger_pad(x, y).is_some())
        .map(|_| PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER)
        .unwrap_or(1.)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WearEvent {
    Fault(FaultType),
    Recovered(FaultType),
    ModuleTripped(usize),
}

impl<O> Charger<O> {
    pub fn advance_wear(
        &mut self,
        hours: f32,
        now: f32,
        site: Option<FaultConditions>,
        rng: Option<&mut dyn rand::RngCore>,
    ) -> Option<WearEvent> {
        // Passive maintenance continues while an outlet is out of service.
        if let Some(s) = &site {
            let investment = s.maintenance_investment;
            self.operating_hours = (self.operating_hours
                - f64::from((investment / 30.).clamp(0., 1.) * hours))
            .max(0.);
            self.recover_reliability_maintenance((investment / 50.).clamp(0., 1.), hours);
        }
        if self.connectors.jammed
            || self.is_disabled
            || self.isolated
            || self.reserved_for_service()
            || self.is_restarting()
        {
            return None;
        }
        if let Some(fault) = self.current_fault {
            // Even an immediate recovery cannot start a second incident on this tick.
            return self.run_self_test(fault, hours * 3600., rng?);
        }
        self.operating_hours += f64::from(hours);
        self.hours_since_last_fault += f64::from(hours);
        let rng = rng?;
        let (pace, exposure) = site.map_or((FaultPace::Solo, 1.), |s| {
            (
                s.pace,
                failure_rate_multiplier(s.maintenance_investment)
                    * charger_canopy_fault_multiplier(self, s.grid),
            )
        });
        // The connected per-tick probability is smaller than an f32 draw's
        // resolution. A rounded zero would otherwise count far too often.
        let probability = self.fault_probability_at(pace, hours) * f64::from(exposure);
        if probability <= 0. || rng.random::<f64>() >= probability.min(0.25) {
            return None;
        }
        let incident = match self.fault_rates().pick(pace, rng.random()) {
            Some(fault) => {
                self.inject_fault(fault, now);
                self.self_test = (fault.self_recovery() > 0.).then_some(SELF_TEST_SECS);
                WearEvent::Fault(fault)
            }
            None => {
                let count = self.rack_spec().count;
                let modules = &mut self.rack.modules[..count];
                // Pick the most stressed remaining path. Losing the last one
                // interrupts the meter through the normal power interlock.
                let (index, module) = modules
                    .iter_mut()
                    .enumerate()
                    .filter(|(_, m)| m.online())
                    .max_by(|(_, a), (_, b)| {
                        a.heat.total_cmp(&b.heat).then(a.wear.total_cmp(&b.wear))
                    })?;
                module.tripped = true;
                self.rack.revision = self.rack.revision.wrapping_add(1);
                WearEvent::ModuleTripped(index)
            }
        };
        self.hours_since_last_fault = 0.;
        Some(incident)
    }

    /// One local attempt. A ground test starts only after the lead has
    /// actually come out. Scripted faults bypass this random recovery.
    fn run_self_test(
        &mut self,
        fault: FaultType,
        seconds: f32,
        rng: &mut dyn rand::RngCore,
    ) -> Option<WearEvent> {
        let remaining = self.self_test.as_mut()?;
        if self.fault_is_detected || self.fault_discovered {
            self.self_test = None;
            return None;
        }
        if fault.spec().self_test_unplugged && self.connectors.engaged.is_some() {
            return None;
        }
        *remaining -= seconds;
        if *remaining > 0. {
            return None;
        }
        self.self_test = None;
        if rng.random::<f32>() >= fault.self_recovery() {
            return None;
        }
        self.clear_software_fault();
        self.automatic_fix = true;
        self.fault_occurred_at = None;
        self.fault_detected_at = None;
        self.fault_is_detected = true;
        Some(WearEvent::Recovered(fault))
    }
}
