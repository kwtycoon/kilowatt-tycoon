mod station;
use crate::{
    connector::{ChargerType, LeadSet},
    control::OutletControl,
    driver::VehicleBattery,
};
pub use station::*;

/// A controller limits customer energy only. Service pulses and the installed
/// profile never see this limit. Apply the car's taper before the last step.
pub fn customer_demand(
    mode: ChargerType,
    leads: LeadSet,
    rated_kw: f32,
    offer_kw: f32,
    control: Option<&OutletControl>,
    visit: Option<(f32, VehicleBattery)>,
    seconds: f32,
) -> f32 {
    let offer = control.map_or(offer_kw, |c| c.offer(offer_kw));
    let Some((remaining, battery)) = visit else {
        return offer;
    };
    if leads.matching(battery.inlet, mode).is_none() {
        return 0.;
    }
    let accepted = battery.average_kw(mode, offer.min(rated_kw), seconds);
    session_demand(accepted, Some(remaining), seconds)
}

/// Average demand for this simulation step, including the fraction of
/// a final step actually needed to finish a customer's session.
pub fn session_demand(kw: f32, remaining_kwh: Option<f32>, seconds: f32) -> f32 {
    if seconds > 0.
        && let Some(remaining) = remaining_kwh
    {
        return kw.min(remaining.max(0.) * 3600. / seconds);
    }
    kw
}

/// Share of its peak a pack gives up between the knee and full.
pub(crate) const TAPER: f32 = 0.95;

/// Linear taper above the knee. State of charge and knee are fractions.
#[derive(Clone, Copy, Debug)]
pub struct AcceptanceCurve {
    pub peak_kw: f32,
    pub knee: f32,
    pub capacity_kwh: f32,
    pub soc: f32,
}

impl AcceptanceCurve {
    pub fn acceptance_kw(self) -> f32 {
        let (knee, slope) = (self.knee, TAPER / (1. - self.knee));
        self.peak_kw * (1. - slope * (self.soc - knee).max(0.)).max(0.)
    }

    /// Integrate the constant-power plateau and linear SoC taper, including
    /// a step that crosses the knee. A slower cabinet delays the crossover.
    pub fn average_kw(self, offer: f32, seconds: f32) -> f32 {
        let peak = self.peak_kw;
        let supply = offer.min(peak);
        if supply <= 0. || seconds <= 0. {
            return 0.;
        }
        let (knee, slope) = (self.knee, TAPER / (1. - self.knee));
        let cross = knee + (1. - supply / peak) / slope;
        let hours = seconds / 3600.;
        let flat = ((cross - self.soc).max(0.) * self.capacity_kwh / supply).min(hours);
        if flat >= hours {
            return supply;
        }
        let rate = peak * slope / self.capacity_kwh;
        let start = self.acceptance_kw().min(supply);
        let tail = -(-rate * (hours - flat)).exp_m1() * start / rate;
        ((supply * flat + tail) / hours).min(supply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integration_preserves_energy_through_taper() {
        let mut pack = AcceptanceCurve {
            peak_kw: 200.,
            knee: 0.55,
            capacity_kwh: 100.,
            soc: 0.52,
        };
        let expected = pack.average_kw(175., 300.) / 12.;
        let mut total = 0.;
        for _ in 0..300 {
            let energy = pack.average_kw(175., 1.) / 3600.;
            total += energy;
            pack.soc += energy / pack.capacity_kwh;
        }
        assert!((total - expected).abs() < 0.0001);
        assert!(pack.acceptance_kw() < 175.);
    }

    #[test]
    fn final_interval_draws_only_the_energy_the_car_can_take() {
        assert_eq!(session_demand(150., Some(0.5), 60.), 30.);
        assert_eq!(session_demand(150., Some(0.), 60.), 0.);
        assert_eq!(session_demand(150., Some(10.), 60.), 150.);
        assert_eq!(session_demand(150., None, 60.), 150.);
        assert_eq!(session_demand(150., Some(0.5), 0.), 150.);
        for seconds in [6.5, 6., 24., 60., 144., 288.] {
            let kwh = session_demand(350., Some(0.4), seconds) * seconds / 3600.;
            assert!((kwh - 0.4).abs() < 0.00001);
        }
    }
}
