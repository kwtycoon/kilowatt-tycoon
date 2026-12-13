//! The battery of the car on this visit. It comes from the car's model, so a
//! different bay, connector or reroute never changes the pack or the target.
use super::{ChargerType, Driver, TARGET_SOC};
use crate::charging::{AcceptanceCurve, TAPER};

#[derive(Clone, Copy, Debug)]
pub struct VehicleBattery {
    pub capacity_kwh: f32,
    pub arrival_soc: f32,
    pub target_soc: f32,
    pub soc: f32,
    knee: f32,
    pub inlet: super::VehiclePort,
}

/// A meter may include energy spent on heating. Anchor state of charge at
/// the reading, then advance it with energy delivered by the simulation.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug)]
pub struct BatteryReading {
    capacity_kwh: f32,
    soc: f32,
    target_soc: f32,
    delivered_kwh: f32,
    pub(super) limit_kw: Option<f32>,
}

impl Driver {
    /// Resume an in-progress visit. SOC inputs are fractions. The observed
    /// power is a request, subject to the usual vehicle, taper and grid limits.
    pub fn resume_charge(
        &mut self,
        delivered_kwh: f32,
        soc: Option<f32>,
        target_soc: Option<f32>,
        capacity_kwh: Option<f32>,
        limit_kw: Option<f32>,
    ) {
        let delivered_kwh = delivered_kwh.max(0.);
        // A meter past what this model holds means the car is a larger one.
        let capacity_kwh = capacity_kwh
            .filter(|&c| c > 0.)
            .unwrap_or_else(|| self.model().battery_kwh.max(delivered_kwh / 0.85));
        let soc = soc
            .unwrap_or_else(|| (0.1 + delivered_kwh / capacity_kwh).min(0.95))
            .clamp(0., 1.);
        let target_soc = target_soc
            .unwrap_or(if soc < 0.9 { 0.9 } else { 1. })
            .clamp(soc, 1.);
        self.opening_reading = Some(BatteryReading {
            capacity_kwh,
            soc,
            target_soc,
            delivered_kwh,
            limit_kw,
        });
        self.charge_received_kwh = delivered_kwh;
        self.charge_needed_kwh = delivered_kwh + capacity_kwh * (target_soc - soc);
        self.charge_carry_kwh = 0.;
    }

    /// No car takes more than its battery has room for. A visit resumed from
    /// a reading already knows its own pack.
    #[cfg(any(feature = "northstar", test))]
    pub(crate) fn fit_battery(&mut self) {
        if self.opening_reading.is_none() {
            let room = self.model().battery_kwh * (1. - self.arrival_soc.unwrap_or(0.));
            self.charge_needed_kwh = self
                .charge_needed_kwh
                .min(room)
                .max(self.charge_received_kwh);
        }
    }

    pub fn battery(&self) -> VehicleBattery {
        self.battery_after(self.charge_received_kwh)
    }

    /// The battery once this visit had delivered `received_kwh`.
    pub fn battery_after(&self, received_kwh: f32) -> VehicleBattery {
        let model = self.model();
        let knee = model.knee;
        if let Some(reading) = self.opening_reading {
            let BatteryReading {
                capacity_kwh,
                soc,
                target_soc,
                delivered_kwh,
                ..
            } = reading;
            let added = (received_kwh - delivered_kwh) / capacity_kwh;
            return VehicleBattery {
                capacity_kwh,
                arrival_soc: (soc - delivered_kwh / capacity_kwh).max(0.),
                target_soc,
                soc: (soc + added).clamp(0., target_soc),
                knee,
                inlet: self.port(),
            };
        }
        let capacity_kwh = model.battery_kwh;
        let span = (self.charge_needed_kwh / capacity_kwh).clamp(0., 1.);
        // A visit that only states its energy ends at the usual target. One
        // asking for more than that arrived nearly empty.
        let arrival_soc = self
            .arrival_soc
            .unwrap_or_else(|| (TARGET_SOC - span).max((1. - span).min(0.1)));
        let target_soc = (arrival_soc + span).min(1.);
        let soc = (arrival_soc + received_kwh / capacity_kwh).clamp(arrival_soc, target_soc);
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
    /// What the car tells the charger, in whole percent as in ISO 15118.
    pub fn percent(self) -> u8 {
        (self.soc * 100.).round() as u8
    }

    /// What the cells accept. An onboard charger or a smaller cable only
    /// cuts the top off this. A pack that never fast charges takes its
    /// onboard charger's full rating to the end.
    fn curve(self) -> AcceptanceCurve {
        let model = self.inlet.model;
        AcceptanceCurve {
            peak_kw: if model.dc_kw > 0. {
                model.dc_kw
            } else {
                model.ac_kw / (1. - TAPER)
            },
            knee: self.knee,
            capacity_kwh: self.capacity_kwh,
            soc: self.soc,
        }
    }

    pub fn acceptance_kw(self, mode: ChargerType) -> f32 {
        self.curve().acceptance_kw().min(self.inlet.max_kw(mode))
    }

    pub fn average_kw(self, mode: ChargerType, offer: f32, seconds: f32) -> f32 {
        self.curve()
            .average_kw(offer.min(self.inlet.max_kw(mode)), seconds)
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
        // 20 of 40 kWh into a 74 kWh pack, on the way to 80%.
        assert_eq!(a.capacity_kwh, 74.);
        assert!((a.target_soc - 0.8).abs() < 1e-5);
        assert!((a.soc - (0.8 - 20. / 74.)).abs() < 1e-5);
        assert_eq!(d.charge_progress(), 0.5);
        d.assigned_bay = Some((7, 9));
        d.charge_received_kwh = 40.;
        let b = d.battery();
        assert_eq!(b.soc, a.target_soc);
        assert_eq!(b.capacity_kwh, a.capacity_kwh);
        assert!(b.soc < 1.);
    }
    #[test]
    fn a_pack_never_grows_to_fit_the_request() {
        for (kwh, arrival, target) in [(40., 0.8 - 40. / 74., 0.8), (66.6, 0.1, 1.), (500., 0., 1.)]
        {
            let b = Driver {
                charge_needed_kwh: kwh,
                ..Default::default()
            }
            .battery();
            assert_eq!(b.capacity_kwh, 74.);
            assert!((b.arrival_soc - arrival).abs() < 1e-5, "{b:?}");
            assert!((b.target_soc - target).abs() < 1e-5, "{b:?}");
        }
        let d = Driver {
            arrival_soc: Some(0.35),
            charge_needed_kwh: 37.,
            ..Default::default()
        };
        assert_eq!(
            (d.battery().arrival_soc, d.battery().target_soc),
            (0.35, 0.85)
        );
    }

    /// An onboard charger stays within reach of even a full pack, so a slow
    /// one is never mistaken for a charger that stopped.
    #[test]
    fn small_chargers_finish_and_a_cable_only_clips_the_peak() {
        use crate::{connector::ConnectorStandard, driver::VehicleType};
        for (kind, name, kw) in [
            (VehicleType::Scooter, "Ather 450X", 0.65),
            (VehicleType::Motorcycle, "Harley LiveWire", 1.4),
        ] {
            let mut d = Driver {
                vehicle_type: kind,
                vehicle_name: name.into(),
                charge_needed_kwh: 100.,
                ..Default::default()
            };
            d.fit_battery();
            assert_eq!(d.charge_needed_kwh, d.model().battery_kwh);
            d.charge_received_kwh = d.charge_needed_kwh;
            assert!((d.battery().acceptance_kw(ChargerType::AcLevel2) - kw).abs() < 0.001);
        }
        let at = |soc, inlet| {
            let d = Driver {
                vehicle_name: "Tesla Model 3".into(),
                inlet: Some(inlet),
                arrival_soc: Some(soc),
                ..Default::default()
            };
            d.battery().acceptance_kw(ChargerType::DcFast)
        };
        assert_eq!(at(0., ConnectorStandard::Ccs1), 230.);
        assert_eq!(at(0., ConnectorStandard::Nacs), 250.);
        assert_eq!(
            at(0.5, ConnectorStandard::Ccs1),
            at(0.5, ConnectorStandard::Nacs)
        );
    }

    #[test]
    fn resuming_a_visit_keeps_the_reading_and_advances_only_new_energy() {
        let mut d = Driver::default();
        d.resume_charge(12.5, Some(0.50), Some(0.75), Some(80.), Some(90.));
        assert_eq!(d.charge_needed_kwh, 32.5);
        assert_eq!(d.battery().soc, 0.50);
        assert_eq!(d.battery().target_soc, 0.75);
        d.receive_energy(10.);
        assert_eq!(d.battery().soc, 0.625);
        assert_eq!(d.battery().percent(), 63);
        d.receive_energy(20.);
        assert_eq!(d.battery().soc, 0.75);
        assert!(d.is_charging_complete());
    }

    #[test]
    fn taper_crosses_the_knee_independently_of_tick_size() {
        let mut d = Driver {
            vehicle_name: "Lucid Air".into(),
            arrival_soc: Some(0.1),
            charge_needed_kwh: 60.,
            charge_received_kwh: 15.,
            ..Default::default()
        };
        let kw = |d: &Driver, dt| d.battery().average_kw(ChargerType::DcFast, 350., dt);
        let one = kw(&d, 300.) / 12.;
        for _ in 0..300 {
            d.receive_energy(kw(&d, 1.) / 3600.);
        }
        assert!((d.charge_received_kwh - 15. - one).abs() < 0.0001);
        assert!(kw(&d, 1.) < 200.);
        assert_eq!(d.battery().average_kw(ChargerType::DcFast, 50., 1.), 50.);
    }
}
