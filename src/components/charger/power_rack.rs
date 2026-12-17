//! DC drawers share one dispenser's conversion budget, regardless of the
//! number of plugs. The AC cabinet has a through path and no DC drawers.
//! All ratings, wear rates and service prices are game balance parameters.
use super::{Charger, ChargerType};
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
    pub heat: f32,
    pub limited: bool,
    pub revision: u32,
}

impl PowerModule {
    pub const WORN: f64 = 0.75;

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
        if self.heat >= 0.85 {
            self.limited = true;
        } else if self.heat <= 0.48 {
            self.limited = false;
        }
        if fraction > 0. {
            let age = seconds / (3600. * 220.) * stress * (1. + self.heat * self.heat);
            self.wear = (self.wear + f64::from(age)).min(1.);
            // Only a stressed, worn drawer latches off. The last healthy
            // path folds back instead of stranding a connected customer.
            if can_trip && self.worn() && self.heat >= 0.93 && !self.tripped {
                self.tripped = true;
                return true;
            }
        }
        false
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerRack {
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
    pub(crate) fn sweep(&mut self) {
        self.zones = [self.embedded; 3];
    }
    pub(crate) fn knock(&mut self, index: usize) -> bool {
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
    const FILTER_HOURS: f64 = 94.;

    pub fn filter_due(self) -> bool {
        self.filter.loading() >= Self::FILTER_SERVICE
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
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

impl Charger {
    pub fn rack_spec(&self) -> RackSpec {
        let count = match self.charger_type {
            ChargerType::AcLevel2 => 0,
            ChargerType::DcFast if self.lead_count() == 2 && self.rated_power_kw <= 50. => 2,
            ChargerType::DcFast => 3,
        };
        RackSpec {
            count,
            rated_kw: self.rated_power_kw,
            // The AC pedestal has no conversion stage. Vehicle-side losses
            // are outside both the sale meter and the site energy balance.
            efficiency: if count == 0 {
                1.
            } else {
                self.tier.efficiency()
            },
            health: self.health,
        }
    }

    pub fn conversion(&self) -> Conversion {
        self.rack_spec().convert(self.rack)
    }

    pub fn rack_degraded(&self) -> bool {
        self.rack.degraded(self.rack_spec().count)
    }

    pub fn rack_offline(&self) -> bool {
        let count = self.rack_spec().count;
        count > 0 && self.rack.online(count) == 0
    }

    pub fn reset_readings(&mut self) {
        self.flow = PowerFlow::default();
        self.pulse = LoadPulse::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ChargerTier;

    fn close(actual: f32, expected: f32) {
        assert!((actual - expected).abs() < 0.0001, "{actual} vs {expected}");
    }

    #[test]
    fn live_reading_follows_dispatch_even_below_peak_and_across_a_partial_interval() {
        let mut load = LoadPulse {
            seconds_left: 2.25,
            target_kw: 44.,
            ..Default::default()
        };
        let interval = |kw| PowerFlow {
            output_kw: kw,
            input_kw: kw / 0.9,
            service: true,
            ..Default::default()
        };
        load.advance(interval(30.), 1.);
        load.advance(interval(0.), 1.);
        close(load.output_kw, 0.);
        close(load.peak_kw, 30.);
        // The final quarter-second at 20 kW was billed as 5 kW over one second.
        load.advance(interval(5.), 1.);
        close(load.output_kw, 20.);
        close(load.peak_kw, 30.);
        close(load.delivered_kwh * 3600., 35.);
        close(load.input_kwh * 3600., 35. / 0.9);
    }

    #[test]
    fn every_model_keeps_its_original_rating_and_ac_has_no_drawers() {
        use ChargerType::*;
        for (kind, kw, drawers) in [
            (AcLevel2, 7.2, 0),
            (AcLevel2, 11.5, 0),
            (DcFast, 50., 2),
            (DcFast, 100., 3),
            (DcFast, 150., 3),
            (DcFast, 350., 3),
            (DcFast, 1000., 3),
        ] {
            let mut unit = Charger {
                charger_type: kind,
                leads: (kw == 1000.).then(|| crate::resources::ChargerPadType::MCS1000.lead_set()),
                rated_power_kw: kw,
                tier: ChargerTier::Premium,
                health: 0.8,
                ..Default::default()
            };
            let spec = unit.rack_spec();
            assert_eq!(spec.count, drawers);
            let efficiency = if kind == AcLevel2 { 1. } else { 0.96 };
            close(unit.get_derated_power(), kw * 0.8 * efficiency);
            close(
                unit.conversion().input_kw(unit.get_derated_power()),
                kw * 0.8,
            );
            for i in 0..drawers {
                unit.rack.modules[i].isolated = true;
                let conversion = unit.conversion();
                close(conversion.share[i], 0.);
                close(
                    conversion.capacity_kw,
                    spec.nominal_kw() * (drawers - i - 1) as f32 / drawers as f32,
                );
            }
            assert_eq!(unit.rack_offline(), drawers > 0);
            assert_eq!(unit.can_book(), drawers == 0);
            assert_eq!(unit.can_deliver_power(), drawers == 0);
            assert_eq!(unit.conversion().share, [0.; MODULES]);
        }
    }

    #[test]
    fn opening_shift_reset_and_replacement_change_capacity_losses_and_sharing() {
        let mut unit = Charger {
            tier: ChargerTier::Value,
            ..Default::default()
        };
        unit.rack.modules[1].wear = 0.83;
        unit.rack.modules[1].tripped = true;
        let outage = unit.conversion();
        close(outage.capacity_kw, 22.);
        close(outage.input_kw(22.), 25.);
        assert_eq!(outage.share, [1., 0., 0.]);
        unit.rack.modules[1].tripped = false;
        let reset = unit.conversion();
        close(reset.capacity_kw, 31.24);
        close(reset.share[0] * reset.capacity_kw, 22.);
        close(reset.share[1] * reset.capacity_kw, 9.24);
        close(reset.input_kw(reset.capacity_kw), 37.5);
        unit.rack.modules[1] = PowerModule::default();
        let new = unit.conversion();
        close(new.capacity_kw, 44.);
        close(new.input_kw(new.capacity_kw), 50.);
        assert_eq!(new.share, [0.5, 0.5, 0.]);
        assert!(new.input_kw(20.) < reset.input_kw(20.));
    }

    #[test]
    fn a_trip_survives_cooling_but_never_takes_the_last_path_with_it() {
        let mut unit = Charger::default();
        let spec = unit.rack_spec();
        for m in &mut unit.rack.modules[..spec.count] {
            m.wear = 0.8;
        }
        let overload = PowerFlow {
            slot_kw: [20., 20., 0.],
            ..Default::default()
        };
        unit.rack.run(spec, &overload, 1800.);
        assert_eq!(unit.rack.online(spec.count), 1);
        assert!(unit.can_deliver_power());
        assert!(unit.rack.modules[..spec.count].iter().all(|m| m.limited));
        let hot = unit.rack;
        unit.rack.run(spec, &PowerFlow::default(), 900.);
        for (m, old) in unit.rack.modules.iter().zip(hot.modules) {
            assert!(!m.limited);
            assert_eq!((m.wear, m.tripped), (old.wear, old.tripped));
        }
    }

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

    #[test]
    fn filter_tracks_delivered_load_and_never_grows_on_ac_or_idle() {
        let spec = Charger::default().rack_spec();
        let mut rack = PowerRack::default();
        let full = spec.slot_kw(rack.modules[0]);
        let mut flow = PowerFlow {
            slot_kw: [full; MODULES],
            ..Default::default()
        };
        rack.run(RackSpec { count: 0, ..spec }, &flow, 3600.);
        rack.run(spec, &PowerFlow::default(), 3600.);
        assert_eq!(rack, PowerRack::default());
        rack.run(spec, &flow, 3600.);
        assert!((rack.filter.loading() - 1. / PowerRack::FILTER_HOURS).abs() < 1e-7);
        flow.slot_kw = [full * 0.5; MODULES];
        let before = rack.filter.loading();
        for _ in 0..3600 {
            rack.run(spec, &flow, 1.);
        }
        assert!((rack.filter.loading() - 1.5 * before).abs() < 1e-8);
        assert!(!rack.filter_due());
        assert!(!rack.valid(0));
        assert!(rack.valid(spec.count));
        for invalid in [-0.01, 1.01, f64::NAN] {
            assert!(
                !PowerRack {
                    filter: AirFilter {
                        zones: [invalid; 3],
                        ..Default::default()
                    },
                    ..rack
                }
                .valid(spec.count)
            );
        }
    }

    #[test]
    fn restricted_air_heats_real_slots_and_foldback_survives_until_cool() {
        let spec = Charger::default().rack_spec();
        let mut clean = PowerRack::default();
        let mut dirty = PowerRack {
            filter: AirFilter {
                zones: [1.; 3],
                ..Default::default()
            },
            ..clean
        };
        let flow = PowerFlow {
            slot_kw: [spec.slot_kw(clean.modules[0]); MODULES],
            ..Default::default()
        };
        for r in [&mut clean, &mut dirty] {
            r.run(spec, &flow, 600.);
        }
        assert!(dirty.filter_due() && dirty.filter.loading() == 1.);
        assert!(dirty.modules[0].limited && !clean.modules[0].limited);
        assert!(dirty.modules[0].wear > clean.modules[0].wear);
        assert!(spec.convert(dirty).capacity_kw < spec.convert(clean).capacity_kw);
        let mut swept = dirty;
        swept.filter = AirFilter::default();
        assert_eq!(
            spec.convert(swept).capacity_kw,
            spec.convert(dirty).capacity_kw
        );
        for r in [&mut dirty, &mut swept] {
            r.run(spec, &PowerFlow::default(), 200.);
        }
        assert!(dirty.modules[0].limited && !swept.modules[0].limited);
        assert_eq!(dirty.modules[0].wear, swept.modules[0].wear);
        close(spec.convert(swept).capacity_kw, spec.nominal_kw());
    }

    #[test]
    fn old_saves_get_healthy_drawers_and_live_readings_never_resume() {
        let mut unit = Charger::default();
        unit.rack.modules[1].isolated = true;
        unit.rack.filter.collect(0.78);
        unit.flow.output_kw = 11.;
        unit.pulse.seconds_left = 1.;
        let mut doc = serde_json::to_value(&unit).unwrap();
        let loaded: Charger = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(loaded.rack, unit.rack);
        assert_eq!(loaded.flow, PowerFlow::default());
        assert_eq!(loaded.pulse, LoadPulse::default());
        doc["rack"]
            .as_object_mut()
            .unwrap()
            .remove("filter")
            .unwrap();
        let previous: Charger = serde_json::from_value(doc.clone()).unwrap();
        assert_eq!(previous.rack.filter.loading(), 0.);
        assert!(previous.rack.modules[1].isolated);
        doc.as_object_mut().unwrap().remove("rack").unwrap();
        let old: Charger = serde_json::from_value(doc).unwrap();
        assert_eq!(old.rack, PowerRack::default());
        assert!(!old.rack_degraded());
        assert!(old.can_book());
    }
}
