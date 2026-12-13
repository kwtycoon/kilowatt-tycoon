//! Repeatable passenger demand independent of dispatch, incidents and bay
//! selection. A scenario or a fleet booking can supply its own drivers.
use super::{Layout, StationSite};
use crate::{
    connector::{ChargerType, ConnectorStandard},
    driver::{ChargePlan, Model, Need, PatienceLevel, VehiclePort, VehicleType},
    lifecycle::{DriverData, Parking, TrafficLevel},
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
        let vehicle = PASSENGERS[rng.random_range(0..PASSENGERS.len())];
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
            patience: patience(rng),
            arrival_soc: Some(arrival_soc),
            charge_needed_kwh: kwh,
            max_charge_kw: None,
            notes: String::new(),
        };
        Some((visit, minutes))
    }
}

/// The classes of passing traffic, equally common.
pub const PASSENGERS: [VehicleType; 3] =
    [VehicleType::Sedan, VehicleType::Crossover, VehicleType::Suv];

/// Half of passing drivers are in no hurry.
pub fn patience(rng: &mut impl Rng) -> PatienceLevel {
    if rng.random() {
        PatienceLevel::High
    } else {
        PatienceLevel::Medium
    }
}

/// The car a host asked for. Whatever is left out is drawn the way passing
/// traffic draws it.
#[derive(Debug, Clone, Copy, Default)]
pub struct CarRequest<'a> {
    pub vehicle: Option<VehicleType>,
    pub model: Option<&'a str>,
    pub inlet: Option<ConnectorStandard>,
    /// A lead the car must take, adapters included.
    pub connector: Option<ConnectorStandard>,
}

/// Why a requested car cannot be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarRefusal {
    UnknownModel,
    /// The named model, through its inlet, cannot take the connector.
    IncompatibleConnector,
    /// No model of the requested class takes the connector.
    UnsupportedConnector,
}

/// A car ready to drive in, with its stop drawn.
#[derive(Debug, Clone, Copy)]
pub struct Car {
    pub port: VehiclePort,
    pub need: Need,
    pub patience: PatienceLevel,
    /// One of the site's chargers can take it.
    pub site_compatible: bool,
}

impl StationSite {
    /// A charger at this site would admit the car.
    pub fn serves(&self, port: VehiclePort) -> bool {
        let parking = Parking {
            id: self.id,
            grid: &self.grid,
        };
        !parking
            .compatible(&self.grid.get_charger_bays(), port)
            .is_empty()
    }

    /// Choose the car for a host's driver. An explicit field always wins.
    /// An open model is drawn like traffic, class first and then a model of
    /// it, preferring cars a charger here takes. Without a class, only
    /// passenger cars come unless none fits. The kind of charger is the one
    /// the requested lead serves, or a random charger here that takes the
    /// car, which sets a realistic energy need.
    ///
    /// The draws come from ChaCha12 keyed by BLAKE3 of the site seed, the
    /// site id and the visit, so the same request gives the same car.
    pub fn choose_car(
        &self,
        seed: u64,
        visit: &str,
        request: CarRequest,
    ) -> Result<Car, CarRefusal> {
        let key = blake3::Hasher::new()
            .update(&seed.to_le_bytes())
            .update(&self.id.0.to_le_bytes())
            .update(visit.as_bytes())
            .finalize();
        let mut rng = ChaCha12Rng::from_seed(*key.as_bytes());
        let takes_lead = |port: VehiclePort| {
            request
                .connector
                .is_none_or(|lead| port.charges_from(lead).is_some())
        };
        let classes: Vec<Vec<VehiclePort>> = if let Some(name) = request.model {
            let model = match request.vehicle {
                Some(kind) => Model::find(kind, name),
                None => Model::every().find(|m| m.name == name),
            }
            .ok_or(CarRefusal::UnknownModel)?;
            // Without a lead to match, keep the engine's default inlet.
            let inlet = match request.connector {
                Some(_) => request.inlet.or(Some(model.inlet)),
                None => request.inlet,
            };
            let port = VehiclePort::of(model, inlet);
            if !takes_lead(port) {
                return Err(CarRefusal::IncompatibleConnector);
            }
            vec![vec![port]]
        } else {
            let class = |kind| {
                Model::all(kind)
                    .map(|m| VehiclePort::of(m, Some(request.inlet.unwrap_or(m.inlet))))
                    .filter(|&port| takes_lead(port))
                    .collect::<Vec<_>>()
            };
            let mut kinds: Vec<_> = match request.vehicle {
                Some(kind) => vec![kind],
                None => PASSENGERS.to_vec(),
            };
            let mut classes: Vec<_> = kinds.iter().map(|&k| class(k)).collect();
            classes.retain(|c| !c.is_empty());
            if classes.is_empty() && request.vehicle.is_none() {
                kinds = Model::every().map(|m| m.kind).collect();
                kinds.dedup();
                classes = kinds.iter().map(|&k| class(k)).collect();
                classes.retain(|c| !c.is_empty());
            }
            if classes.is_empty() {
                return Err(CarRefusal::UnsupportedConnector);
            }
            classes
        };
        let mut served: Vec<Vec<VehiclePort>> = classes
            .iter()
            .map(|c| c.iter().copied().filter(|&p| self.serves(p)).collect())
            .collect();
        served.retain(|c: &Vec<_>| !c.is_empty());
        let pool = if served.is_empty() { classes } else { served };
        let class = &pool[rng.random_range(0..pool.len())];
        let port = class[rng.random_range(0..class.len())];
        let mode = match request.connector {
            Some(lead) => port.charges_from(lead).expect("filtered by lead"),
            None => {
                let modes: Vec<_> = self
                    .grid
                    .get_charger_bays()
                    .into_iter()
                    .filter(|&(x, y, pad)| self.grid.accepts_visit((x, y), pad, port))
                    .map(|(_, _, pad)| pad.to_charger_type())
                    .collect();
                if modes.is_empty() {
                    port.kind.preferred_charger_type()
                } else {
                    modes[rng.random_range(0..modes.len())]
                }
            }
        };
        Ok(Car {
            port,
            need: port.model.need(mode, &mut rng),
            patience: patience(&mut rng),
            site_compatible: self.serves(port),
        })
    }
}
