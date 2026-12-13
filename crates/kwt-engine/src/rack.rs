//! DC drawers share one dispenser's conversion budget, regardless of the
//! number of plugs. The AC cabinet has a through path and no DC drawers.
//! All ratings, wear rates and service prices are game balance parameters.
use serde::{Deserialize, Serialize};

pub const MODULES: usize = 3;

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerModule {
    pub isolated: bool,
    pub tripped: bool,
    /// Permanent wear and recoverable thermal load are independent.
    // One frame of real-time service can add less than a single f32
    // step to an older module. Preserve that wear across frames and saves.
    pub wear: f64,
    /// Normalized thermal load, 0 (cold) through 1 (maximum).
    pub heat: f32,
    pub limited: bool,
    pub revision: u32,
}

impl PowerModule {
    pub const WORN: f64 = 0.75;

    const LIMIT_HEAT: f32 = 0.85;
    // Clean modules reach 50% heat under continuous full load. The
    // controller must be able to recover without a break in demand.
    const RELEASE_HEAT: f32 = 0.55;
    const TRIP_HEAT: f32 = 0.93;
    const RESET_HEAT: f32 = 0.8;

    pub fn cool_enough(self) -> bool {
        self.heat <= Self::RESET_HEAT
    }

    pub fn can_reset(self) -> bool {
        !self.online() && (!self.tripped || self.cool_enough())
    }

    pub fn reset(&mut self) -> Result<(), &'static str> {
        if self.tripped && !self.cool_enough() {
            return Err("Still hot. Allow it to cool or replace the module.");
        }
        self.tripped = false;
        self.isolated = false;
        Ok(())
    }

    pub fn online(self) -> bool {
        !self.isolated && !self.tripped
    }

    pub fn worn(self) -> bool {
        self.wear >= Self::WORN
    }

    pub fn condition(self) -> &'static str {
        if self.tripped {
            "Tripped"
        } else if self.isolated {
            "Standby"
        } else if self.limited {
            "Hot"
        } else if self.worn() {
            "Worn"
        } else {
            "Ready"
        }
    }

    pub fn factor(self) -> f32 {
        if !self.online() {
            0.
        } else if self.limited || self.worn() {
            0.5
        } else {
            1.
        }
    }

    fn efficiency(self) -> f32 {
        if self.worn() { 0.84 } else { 1. }
    }

    fn run(&mut self, fraction: f32, seconds: f32, can_trip: bool, airflow: f32) -> bool {
        // An exact thermal response at constant load avoids making cooling
        // or overload depend on frame rate. A separate lower reset threshold
        // keeps the controller from cycling every frame.
        let stress = fraction * fraction;
        let target = 0.50 * stress * if self.worn() { 1.7 } else { 1. } / airflow;
        let time_constant = if target > self.heat {
            300.
        } else {
            180. / airflow
        };
        let blend = 1. - bevy::math::ops::exp(-seconds / time_constant);
        self.heat = (self.heat + (target - self.heat) * blend).clamp(0., 1.);
        if self.heat >= Self::LIMIT_HEAT {
            self.limited = true;
        } else if self.heat <= Self::RELEASE_HEAT {
            self.limited = false;
        }
        if fraction > 0. {
            let age = seconds / (3600. * 220.) * stress * (1. + self.heat * self.heat);
            self.wear = (self.wear + f64::from(age)).min(1.);
            // Only a stressed, worn drawer latches off. The last healthy
            // path folds back instead of stranding a connected customer.
            if can_trip && self.worn() && self.heat >= Self::TRIP_HEAT && !self.tripped {
                self.tripped = true;
                return true;
            }
        }
        false
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerRack {
    /// Changes on a new trip and every accepted intervention. Two views of
    /// the same cabinet cannot apply an old reset to a subsequent trip.
    pub revision: u64,
    pub modules: [PowerModule; MODULES],
    /// Shared inlet loading, integrated from actual drawer use. This belongs
    /// to the enclosure and survives swaps of individual conversion cores.
    #[serde(default)]
    pub filter: AirFilter,
}

/// Each third can be tapped independently. Embedded material stays in the
/// fibres through repeated cleaning and is removed by a new element.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct AirFilter {
    /// Total fraction obstructed per section, including the embedded layer.
    pub zones: [f64; 3],
    pub embedded: f64,
    pub revision: u32,
}

impl AirFilter {
    pub fn loading(self) -> f64 {
        self.zones.iter().sum::<f64>() / 3.
    }
    pub fn loose(self, index: usize) -> f64 {
        self.zones
            .get(index)
            .map_or(0., |dust| dust - self.embedded)
    }
    pub fn dirtiest(self) -> Option<usize> {
        (0..3)
            .filter(|&i| self.loose(i) > 0.)
            .max_by(|&a, &b| self.zones[a].total_cmp(&self.zones[b]))
    }
    fn valid(self) -> bool {
        (0.0..=1.).contains(&self.embedded)
            && self.zones.iter().all(|v| (self.embedded..=1.).contains(v))
    }
    fn collect(&mut self, amount: f64) {
        self.embedded = (self.embedded + 0.14 * amount).min(1.);
        for section in &mut self.zones {
            *section = (*section + amount).min(1.);
        }
    }
    pub fn sweep(&mut self) {
        self.zones = [self.embedded; 3];
    }
    pub fn knock(&mut self, index: usize) -> bool {
        let old = self.loose(index);
        if old <= 0. {
            return false;
        }
        // Two good knocks clear a typical section. A badly clogged
        // section needs an extra hit. Never charge for tapping clean mesh.
        self.zones[index] = self.embedded + (old * 0.39 - 0.085).max(0.);
        true
    }
}

/// Captured from the installed hardware, also used for the Garage bench
/// forecast. The published pad rating is never rewritten to simulate a fault.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct RackSpec {
    pub count: usize,
    pub rated_kw: f32,
    pub efficiency: f32,
    pub health: f32,
}

impl RackSpec {
    pub fn module_price(self) -> f32 {
        if self.count == 0 {
            return 0.;
        }
        match self.rated_kw {
            kw if kw <= 50. => 220.,
            kw if kw <= 100. => 310.,
            kw if kw <= 150. => 440.,
            _ => 890.,
        }
    }

    pub fn filter_price(self) -> f32 {
        if self.count == 0 {
            0.
        } else if self.rated_kw > 150. {
            38.
        } else if self.count == 3 {
            26.
        } else {
            18.
        }
    }

    pub fn slot_kw(self, module: PowerModule) -> f32 {
        if self.count == 0 {
            return 0.;
        }
        self.rated_kw / self.count as f32
            * self.health
            * self.efficiency
            * module.factor()
            * module.efficiency()
    }

    pub fn nominal_kw(self) -> f32 {
        self.rated_kw * self.health * self.efficiency
    }

    pub fn convert(self, rack: PowerRack) -> Conversion {
        if self.count == 0 {
            return Conversion {
                capacity_kw: self.nominal_kw(),
                efficiency: self.efficiency,
                ..Default::default()
            };
        }
        let mut circuit = Conversion::default();
        let mut input_fraction = 0.;
        let mut output_fraction = 0.;
        for (i, m) in rack.modules.iter().take(self.count).enumerate() {
            input_fraction += m.factor();
            let weight = m.factor() * m.efficiency();
            output_fraction += weight;
            circuit.share[i] = weight;
        }
        circuit.efficiency = self.efficiency;
        if output_fraction > 0. {
            for share in &mut circuit.share {
                *share /= output_fraction;
            }
            circuit.efficiency *= output_fraction / input_fraction;
            circuit.capacity_kw = self.nominal_kw() * (output_fraction / self.count as f32);
        }
        circuit
    }
}

/// One linear operating point for a dispatch tick. Share is the portion
/// of actual DC output delivered by a specific drawer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Conversion {
    pub capacity_kw: f32,
    pub efficiency: f32,
    pub share: [f32; MODULES],
}

impl Conversion {
    pub fn input_kw(self, kw: f32) -> f32 {
        if self.efficiency > 0. {
            kw / self.efficiency
        } else {
            kw
        }
    }
}

impl PowerRack {
    /// Balancing parameters for the fictional inlet and its thermal model.
    pub const FILTER_SERVICE: f64 = 0.65;
    pub const FILTER_HOURS: f64 = 94.;

    pub fn filter_due(self) -> bool {
        self.filter.loading() >= Self::FILTER_SERVICE
    }

    pub fn filter_needs_replacement(self) -> bool {
        self.filter.embedded >= Self::FILTER_SERVICE
    }

    /// Quote the same free result the installed element would give.
    pub fn airflow_after_sweep(mut self) -> f32 {
        self.filter.sweep();
        self.airflow()
    }

    pub fn airflow(self) -> f32 {
        // A fresh element has enough headroom for some dirt. Pressure loss
        // becomes significant near the end of its service interval.
        let blocked = ((self.filter.loading() - 0.20) / 0.80).clamp(0., 1.) as f32;
        1. - 0.64 * blocked * blocked
    }

    pub fn valid(self, count: usize) -> bool {
        count <= MODULES
            && self.filter.valid()
            && (count > 0 || self.filter == AirFilter::default())
            && self.modules.iter().enumerate().all(|(i, m)| {
                if i >= count {
                    return *m == PowerModule::default();
                }
                (0.0..=1.).contains(&m.heat) && (0.0..=1.).contains(&m.wear)
            })
    }

    pub fn online(self, count: usize) -> usize {
        self.modules
            .iter()
            .take(count)
            .filter(|m| m.online())
            .count()
    }

    pub fn degraded(self, count: usize) -> bool {
        self.modules.iter().take(count).any(|m| m.factor() < 1.)
    }

    /// Power density may overdrive the installed drawers. Heat and wear
    /// follow the allocated output after all upstream limits, never demand.
    pub fn run(&mut self, spec: RackSpec, flow: &PowerFlow, seconds: f32) {
        if spec.count == 0 || seconds <= 0. {
            return;
        }
        let mut online = self.online(spec.count);
        let airflow = self.airflow();
        let mut load = 0.;
        for (i, m) in self.modules.iter_mut().take(spec.count).enumerate() {
            let full = spec.slot_kw(*m);
            let fraction = if full > 0. {
                flow.slot_kw[i] / full
            } else {
                0.
            };
            load += fraction.clamp(0., 1.);
            if m.run(fraction, seconds, online > 1, airflow) {
                self.revision = self.revision.wrapping_add(1);
                online -= 1;
            }
        }
        let duty = f64::from(load) / spec.count as f64;
        self.filter
            .collect(duty * f64::from(seconds) / (3600. * Self::FILTER_HOURS));
    }
}

/// The meter reading for one dispatch interval. A completed transaction
/// can clear is_charging before the transformer consumes this reading.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerFlow {
    pub settled: bool,
    pub request_kw: f32,
    pub output_kw: f32,
    pub input_kw: f32,
    pub input_kva: f32,
    pub slot_kw: [f32; MODULES],
    pub service: bool,
}

/// A temporary load on the repaired path, never a paid vehicle session.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct LoadPulse {
    pub seconds_left: f32,
    pub target_kw: f32,
    /// Measured output during the active part of the last interval.
    pub output_kw: f32,
    pub peak_kw: f32,
    pub input_kwh: f32,
    pub delivered_kwh: f32,
    pub slot_kw: [f32; MODULES],
}

impl LoadPulse {
    pub fn advance(&mut self, flow: PowerFlow, dt: f32) {
        if dt <= 0. || self.seconds_left <= 0. {
            return;
        }
        let fraction = (self.seconds_left / dt).min(1.);
        let kw = flow.output_kw / fraction;
        self.output_kw = kw;
        if kw > self.peak_kw {
            self.peak_kw = kw;
            self.slot_kw = flow.slot_kw.map(|v| v / fraction);
        }
        self.input_kwh += flow.input_kw * dt / 3600.;
        self.delivered_kwh += flow.output_kw * dt / 3600.;
        self.seconds_left = (self.seconds_left - dt).max(0.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aged_modules_still_accumulate_wear_at_real_time_frame_rates() {
        let simulate = |fps: u32| {
            let mut m = PowerModule {
                wear: 0.83,
                ..Default::default()
            };
            for _ in 0..fps * 60 {
                m.run(0.5, 1. / fps as f32, false, 1.);
            }
            m.wear
        };
        assert!(simulate(120) > 0.83);
        assert!((simulate(12) - simulate(120)).abs() < 1e-8);
    }
}
