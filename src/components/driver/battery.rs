//! Illustrative vehicle classes. The energy requested by a visit is fixed.
//! A different bay, connector or reroute does not roll a new pack or target.
use super::{ChargerType, Driver, VehicleType};

#[derive(Clone, Copy, Debug)]
pub struct VehicleBattery {
    pub capacity_kwh: f32,
    pub arrival_soc: f32,
    pub target_soc: f32,
    pub soc: f32,
    knee: f32,
    pub(crate) inlet: super::VehiclePort,
}

impl Driver {
    pub fn battery(&self) -> VehicleBattery {
        use VehicleType::*;
        // Class capacity and start of DC taper. Long authored contracts
        // get a pack large enough for the full request with a 10% reserve.
        let (nominal, knee): (f32, f32) = match self.vehicle_type {
            Scooter => (8., 0.80),
            Motorcycle => (24., 0.80),
            Compact => (64., 0.48),
            Sedan => (100., 0.55),
            Crossover => (120., 0.55),
            Suv => (180., 0.60),
            Pickup => (300., 0.60),
            CamperVan => (115., 0.62),
            Speedboat => (180., 0.70),
            Bus => (600., 0.72),
            Tractor => (360., 0.67),
            Firetruck => (400., 0.72),
            Semi => (1100., 0.65),
            HaulTruck => (880., 0.68),
            Excavator => (330., 0.70),
            WheelLoader => (280., 0.68),
            Bulldozer => (310., 0.69),
        };
        let requested = self.charge_needed_kwh.max(0.);
        let capacity_kwh = nominal.max(requested / 0.85);
        let span = requested / capacity_kwh;
        // Use the vehicle identity, independent of arrival sequence or frame rate.
        let key = self
            .evcc_id
            .bytes()
            .chain(self.id.bytes())
            .fold(0u32, |h, b| h.wrapping_mul(16777619) ^ u32::from(b));
        let arrival_soc = (0.10 + 0.46 * (key % 1009) as f32 / 1008.).min(0.95 - span);
        let target_soc = (arrival_soc + span).min(1.);
        let soc =
            (arrival_soc + self.charge_received_kwh / capacity_kwh).clamp(arrival_soc, target_soc);
        VehicleBattery {
            capacity_kwh,
            arrival_soc,
            target_soc,
            soc,
            knee,
            inlet: self.port(),
        }
    }
}

impl VehicleBattery {
    fn curve(self, mode: ChargerType) -> (f32, f32) {
        let knee = if mode == ChargerType::AcLevel2 {
            0.90
        } else {
            self.knee
        };
        (knee, 0.85 / (1. - knee))
    }

    pub fn acceptance_kw(self, mode: ChargerType) -> f32 {
        let (knee, slope) = self.curve(mode);
        self.inlet.max_kw(mode) * (1. - slope * (self.soc - knee).max(0.)).max(0.)
    }

    /// Integrate the constant-power plateau and linear SoC taper, including
    /// a step that crosses the knee. A slower cabinet delays the crossover.
    pub(crate) fn average_kw(self, mode: ChargerType, offer: f32, seconds: f32) -> f32 {
        let peak = self.inlet.max_kw(mode);
        let supply = offer.min(peak);
        if supply <= 0. || seconds <= 0. {
            return 0.;
        }
        let (knee, slope) = self.curve(mode);
        let cross = knee + (1. - supply / peak) / slope;
        let hours = seconds / 3600.;
        let flat = ((cross - self.soc).max(0.) * self.capacity_kwh / supply).min(hours);
        if flat >= hours {
            return supply;
        }
        let rate = peak * slope / self.capacity_kwh;
        let start = self.acceptance_kw(mode).min(supply);
        let tail = -(-rate * (hours - flat)).exp_m1() * start / rate;
        ((supply * flat + tail) / hours).min(supply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn battery_is_stable_across_routing_and_distinct_from_visit_progress() {
        let mut d = Driver {
            charge_needed_kwh: 40.,
            charge_received_kwh: 20.,
            ..Default::default()
        };
        let a = d.battery();
        assert!((a.soc - 0.30).abs() < 1e-5);
        assert_eq!(d.charge_progress(), 0.5);
        d.assigned_bay = Some((7, 9));
        d.charge_received_kwh = 40.;
        let b = d.battery();
        assert_eq!(b.soc, a.target_soc);
        assert_eq!(b.capacity_kwh, a.capacity_kwh);
        assert!(b.soc < 1.);
    }
    #[test]
    fn taper_crosses_the_knee_independently_of_tick_size() {
        let mut d = Driver {
            charge_needed_kwh: 80.,
            charge_received_kwh: 42.,
            ..Default::default()
        };
        let kw = |d: &Driver, dt| d.battery().average_kw(ChargerType::DcFast, 350., dt);
        let one = kw(&d, 300.) / 12.;
        for _ in 0..300 {
            d.receive_energy(kw(&d, 1.) / 3600.);
        }
        assert!((d.charge_received_kwh - 42. - one).abs() < 0.0001);
        assert!(kw(&d, 1.) < 200.);
        assert_eq!(d.battery().average_kw(ChargerType::DcFast, 50., 1.), 50.);
    }
}
