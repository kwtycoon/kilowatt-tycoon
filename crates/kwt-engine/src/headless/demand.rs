//! Repeatable passenger demand independent of dispatch, incidents and bay
//! selection. A scenario or a fleet booking can supply its own drivers.
use super::{Layout, StationSite};
use crate::{
    connector::ChargerType,
    driver::{ChargePlan, Model, Need, PatienceLevel, VehiclePort, VehicleType},
    lifecycle::{DriverData, TrafficLevel},
    period::{HZ, local_ticks},
};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha12Rng;
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrafficProfile {
    #[default]
    Realistic,
    /// Fixed, short waves for protocol, motion and load regressions.
    Accelerated,
    Custom(TrafficSettings),
}

/// Expected arrivals per local day, relative weights from midnight to
/// 23:00, and inclusive bounds on requested energy and charging time. In the
/// realistic profile the energy follows from each car's battery instead.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrafficSettings {
    pub arrivals_per_day: Option<f32>,
    pub hourly_weights: [f32; 24],
    pub dc_kwh: [f32; 2],
    pub dc_minutes: [f32; 2],
    pub ac_kwh: [f32; 2],
    pub ac_minutes: [f32; 2],
}

impl Default for TrafficSettings {
    fn default() -> Self {
        Self {
            arrivals_per_day: None,
            hourly_weights: [
                2., 1., 1., 1., 2., 5., 14., 22., 24., 15., 12., 13., 16., 14., 12., 14., 19., 25.,
                22., 16., 12., 8., 5., 3.,
            ],
            dc_kwh: [20., 60.],
            dc_minutes: [10., 45.],
            ac_kwh: [10., 50.],
            ac_minutes: [60., 480.],
        }
    }
}

impl TrafficProfile {
    pub fn validate(&self, layout: Layout) -> Result<(), String> {
        let Self::Custom(settings) = self else {
            return Ok(());
        };
        for (name, [min, max], bound) in [
            ("dc_kwh", settings.dc_kwh, 1000.),
            ("ac_kwh", settings.ac_kwh, 1000.),
            ("dc_minutes", settings.dc_minutes, 1440.),
            ("ac_minutes", settings.ac_minutes, 1440.),
        ] {
            if !(0.01..=bound).contains(&min) || !(min..=bound).contains(&max) {
                return Err(format!(
                    "traffic {name} must be ordered within 0.01..={bound}"
                ));
            }
        }
        if !settings
            .hourly_weights
            .iter()
            .all(|w| w.is_finite() && *w >= 0.)
            || !settings.hourly_weights.iter().any(|w| *w > 0.)
        {
            return Err("traffic hourly_weights must be nonnegative with a positive total".into());
        }
        if !(0..24).all(|h| (0.0..=1.0).contains(&settings.probability(layout, h))) {
            return Err("traffic arrivals_per_day must produce 0 to 3600 arrivals per hour".into());
        }
        Ok(())
    }

    pub(super) fn generate(
        &self,
        site: &mut StationSite,
        layout: Layout,
        seed: u64,
        start: u32,
        tick: u64,
        level: TrafficLevel,
    ) {
        let settings = match self {
            Self::Accelerated => return layout.script(site.id, &mut site.arrivals, tick),
            _ if !tick.is_multiple_of(HZ) || level == TrafficLevel::Off => return,
            Self::Realistic => &TrafficSettings::default(),
            Self::Custom(settings) => settings,
        };
        let custom = matches!(self, Self::Custom(_));
        let hour = (local_ticks(tick, start) / (3600 * HZ)) as usize;
        let probability = settings.probability(layout, hour)
            * f64::from(level.factor())
            * f64::from(site.policy.traffic_multiplier)
            * f64::from(site.weather.current_weather.demand_multiplier());
        let second = tick / HZ;
        // Address one ChaCha block per site and elapsed second. There is
        // no mutable RNG cursor to lose on restore. An offset change repeats
        // the local rate, never the visits, tokens or random draws.
        let mut rng = ChaCha12Rng::seed_from_u64(seed);
        rng.set_stream((1 << 32) | u64::from(site.id.0));
        rng.set_word_pos(u128::from(second) * 16);
        if rng.random::<f64>() >= probability {
            return;
        }
        if let Some((mut visit, minutes)) = settings.visit(site, second, custom, &mut rng) {
            // A custom profile fixes how long each charge takes. Otherwise the
            // car charges as fast as it can within the driver's time.
            if custom {
                visit.max_charge_kw = Some(60. * visit.charge_needed_kwh / minutes);
            } else {
                let plan = ChargePlan::new(minutes);
                site.arrivals.plans.insert(visit.id.clone(), plan);
            }
            site.arrivals.drivers.push(visit);
        }
    }
}

impl TrafficSettings {
    fn probability(&self, layout: Layout, hour: usize) -> f64 {
        // Illustrative utilization targets per property, not per connector.
        let count = self.arrivals_per_day.unwrap_or(match layout {
            Layout::Express | Layout::Edison => 40.,
            Layout::FirstStreet => 12.,
            Layout::EightBay => 96.,
        });
        let total: f64 = self.hourly_weights.iter().copied().map(f64::from).sum();
        f64::from(count) * f64::from(self.hourly_weights[hour]) / (3600. * total)
    }

    /// A visit at the car's own pace, and its minutes on the connector.
    fn visit(
        &self,
        site: &StationSite,
        second: u64,
        custom: bool,
        rng: &mut ChaCha12Rng,
    ) -> Option<(DriverData, f32)> {
        let vehicle = match rng.random_range(0..3) {
            0 => VehicleType::Sedan,
            1 => VehicleType::Crossover,
            _ => VehicleType::Suv,
        };
        // Every driver here chose a station their car can use, so draw the car
        // among the models with a connector for it. Sample the installed mix,
        // including refits. Busy, limited or broken cabinets do not reduce
        // demand. Admission chooses the bay.
        let pads = || {
            site.pads
                .iter()
                .filter_map(|&(x, y)| site.grid.get_tile(x, y)?.charger_type)
        };
        let ports: Vec<_> = Model::all(vehicle)
            .map(|m| VehiclePort::of(m, Some(m.inlet)))
            .filter(|&port| pads().any(|p| p.accepts_port(port)))
            .collect();
        if ports.is_empty() {
            return None;
        }
        let port = ports[rng.random_range(0..ports.len())];
        let models: Vec<_> = pads().filter(|p| p.accepts_port(port)).collect();
        let pad = models[rng.random_range(0..models.len())];
        let ([low, high], [short, long], nominal) = if pad.is_dcfc() {
            (
                self.dc_kwh,
                self.dc_minutes,
                pad.power_kw() * pad.tier().efficiency(),
            )
        } else {
            (self.ac_kwh, self.ac_minutes, pad.power_kw())
        };
        let mode = if pad.is_dcfc() {
            ChargerType::DcFast
        } else {
            ChargerType::AcLevel2
        };
        let Need { arrival_soc, kwh } = if custom {
            // A 50 kW cabinet cannot deliver 60 kWh in 45 minutes. Sample
            // feasible requests when possible. Explicit higher minima survive
            // as demand. Arrive with room for the energy, low enough to hold
            // the pace, and the session takes as long as physics needs.
            let upper = high.min(nominal * long / 60.).max(low);
            Need {
                arrival_soc: 0.1,
                kwh: (low + rng.random::<f32>() * (upper - low)).min(0.9 * port.model.battery_kwh),
            }
        } else {
            port.model.need(mode, rng)
        };
        let pace = if custom {
            nominal
        } else {
            nominal.min(port.max_kw(mode))
        };
        // A driver stays at least as long as their car needs at full speed,
        // when they have that much time at all.
        let mut earliest = short.max(60. * kwh / pace);
        if !custom {
            earliest = earliest.min(long);
        }
        let minutes = earliest + rng.random::<f32>() * (long - earliest).max(0.);
        let visit = DriverData {
            id: format!("visit-{second:05}"),
            evcc_id: Some(format!("{:04X}{:08X}", site.id.0, second + 1)),
            vehicle,
            inlet: Some(port.inlet),
            vehicle_name: port.model.name.into(),
            arrival_time: 0.,
            target_charger: None,
            patience: if rng.random() {
                PatienceLevel::High
            } else {
                PatienceLevel::Medium
            },
            arrival_soc: Some(arrival_soc),
            charge_needed_kwh: kwh,
            max_charge_kw: None,
            notes: String::new(),
        };
        Some((visit, minutes))
    }
}
