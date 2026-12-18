//! Map installed cabinets onto the shared rack model.
use super::{Charger, ChargerType};
pub use crate::rack::*;

impl<O> Charger<O> {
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
    use crate::charger::ChargerTier;
    type Charger = super::Charger<()>;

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
                leads: (kw == 1000.).then(|| crate::grid::ChargerPadType::MCS1000.lead_set()),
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
        unit.rack.filter.zones = [0.78; 3];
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
