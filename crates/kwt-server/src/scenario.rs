//! Exogenous inputs for reproducible experiments. The host owns decisions.
//! Ticks name the completed interval that should first show the input.
use super::*;
use kwt_engine::driver::Model;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrival {
    pub tick: u64,
    pub location: LocationId,
    pub visit: String,
    pub energy_kwh: f32,
    pub patience: PatienceLevel,
    #[serde(default)]
    pub vehicle: VehicleType,
    /// A model of that class, such as "Tesla Model Y". Its battery limits
    /// the energy. Without one, the class's most typical vehicle comes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub inlet: Option<ConnectorStandard>,
}

/// Why a trusted host's runtime arrival was refused. The command outcome
/// carries the snake_case name as its reason.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrivalRefusal {
    /// The company is draining and admits no new drivers.
    Draining,
    /// The tick has already passed. Use a later tick.
    PastTick,
    UnknownLocation,
    /// Empty, longer than 64 bytes, with control characters, or `fleet-`.
    InvalidVisit,
    /// Another arrival, or a car already on site, uses this visit.
    DuplicateVisit,
    /// Outside 0.01 to 1000 kWh.
    InvalidEnergy,
    UnknownModel,
    /// More energy than the car's battery holds.
    AboveBattery,
}

impl ArrivalRefusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draining => "draining",
            Self::PastTick => "past_tick",
            Self::UnknownLocation => "unknown_location",
            Self::InvalidVisit => "invalid_visit",
            Self::DuplicateVisit => "duplicate_visit",
            Self::InvalidEnergy => "invalid_energy",
            Self::UnknownModel => "unknown_model",
            Self::AboveBattery => "above_battery",
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledFault {
    pub tick: u64,
    pub charger: ChargerId,
    pub fault: FaultType,
}

/// One shared worker. Travel is charged once from the depot or between
/// properties. The actual walk to the cabinet and back remains simulated.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechnicianPlan {
    pub available_from: u64,
    pub available_until: u64,
    pub travel_ticks: u64,
    pub repair_ticks: u32,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Scenario {
    pub arrivals: VecDeque<Arrival>,
    pub faults: VecDeque<ScheduledFault>,
    pub technician: Option<TechnicianPlan>,
}

impl Arrival {
    fn car(&self) -> Option<&'static Model> {
        match &self.model {
            Some(name) => Model::find(self.vehicle, name),
            None => Some(Model::typical(self.vehicle)),
        }
    }

    /// Checks that do not need the car model. Scenarios and runtime
    /// arrivals share them.
    fn check(&self, sites: &BTreeMap<u32, Station>, tick: u64) -> Result<(), ArrivalRefusal> {
        if self.tick <= tick {
            return Err(ArrivalRefusal::PastTick);
        }
        if !sites.contains_key(&self.location.0) {
            return Err(ArrivalRefusal::UnknownLocation);
        }
        if self.visit.trim().is_empty()
            || self.visit.len() > 64
            || self.visit.chars().any(char::is_control)
            || self.visit.starts_with("fleet-")
        {
            return Err(ArrivalRefusal::InvalidVisit);
        }
        if !(0.01..=1000.).contains(&self.energy_kwh) {
            return Err(ArrivalRefusal::InvalidEnergy);
        }
        Ok(())
    }

    /// The named car must exist and hold the requested energy.
    fn fits(&self) -> Result<&'static Model, ArrivalRefusal> {
        let car = self.car().ok_or(ArrivalRefusal::UnknownModel)?;
        if self.energy_kwh > car.battery_kwh {
            return Err(ArrivalRefusal::AboveBattery);
        }
        Ok(car)
    }
}

impl Scenario {
    pub(super) fn validate(&self, sites: &BTreeMap<u32, Station>, tick: u64) -> Result<(), String> {
        if let Some(t) = self.technician
            && (t.available_from >= t.available_until
                || t.travel_ticks > DAY
                || !(1..=DAY).contains(&u64::from(t.repair_ticks)))
        {
            return Err("invalid technician availability, travel or work duration".into());
        }
        let mut seen = BTreeSet::new();
        let mut previous = tick;
        for a in &self.arrivals {
            if a.check(sites, tick).is_err()
                || a.tick < previous
                || !seen.insert((a.location, &a.visit))
            {
                return Err(format!(
                    "invalid or duplicate arrival {} at tick {}",
                    a.visit, a.tick
                ));
            }
            previous = a.tick;
        }
        let mut previous = tick;
        let mut seen = BTreeSet::new();
        for f in &self.faults {
            let id = f.charger;
            if f.tick <= tick
                || f.tick < previous
                || !seen.insert((f.tick, id))
                || id.serial == 0
                || sites
                    .get(&id.location.0)
                    .is_none_or(|s| id.serial >= s.next_charger)
            {
                return Err(format!("invalid fault target {:?} at tick {}", id, f.tick));
            }
            previous = f.tick;
        }
        Ok(())
    }
}

impl Network {
    /// Replace fixture arrivals before tick one. Validation is atomic.
    pub fn configure_scenario(&mut self, mut plan: Scenario) -> Result<(), String> {
        if self.tick != 0
            || self.scenario.is_some()
            || self.draining
            || self.sites.values().any(|s| s.config.random_faults)
        {
            return Err("configure once before stepping, with random faults off".into());
        }
        plan.arrivals.make_contiguous().sort_by_key(|a| a.tick);
        plan.faults.make_contiguous().sort_by_key(|f| f.tick);
        plan.validate(&self.sites, 0)?;
        for a in &plan.arrivals {
            match a.fits() {
                Ok(_) => {}
                Err(ArrivalRefusal::AboveBattery) => {
                    let car = a.car().unwrap();
                    return Err(format!(
                        "arrival {} asks for {} kWh, but a {} holds {}",
                        a.visit, a.energy_kwh, car.name, car.battery_kwh
                    ));
                }
                Err(_) => {
                    return Err(format!(
                        "unknown {:?} model for arrival {}",
                        a.vehicle, a.visit
                    ));
                }
            }
        }
        for s in self.sites.values_mut() {
            s.config.arrivals_until = 0;
            s.engine.site_mut().fixed_repair_ticks = plan.technician.map(|t| t.repair_ticks);
        }
        self.scenario = Some(plan);
        Ok(())
    }

    /// Add one driver to a running company. The car drives in during the
    /// step that ends at `arrival.tick`, through the same queue as a
    /// configured scenario.
    /// Random traffic and faults keep running. Repeating the same arrival
    /// is applied once.
    pub fn arrive(&mut self, arrival: &Arrival) -> Result<CommandStatus, ArrivalRefusal> {
        if self.draining {
            return Err(ArrivalRefusal::Draining);
        }
        let pending = self
            .scenario
            .iter()
            .flat_map(|s| &s.arrivals)
            .find(|a| a.location == arrival.location && a.visit == arrival.visit);
        if let Some(a) = pending {
            return if a == arrival {
                Ok(CommandStatus::Applied)
            } else {
                Err(ArrivalRefusal::DuplicateVisit)
            };
        }
        arrival.check(&self.sites, self.tick)?;
        arrival.fits()?;
        if self.sites[&arrival.location.0].has_visit(&arrival.visit) {
            return Err(ArrivalRefusal::DuplicateVisit);
        }
        let plan = self.scenario.get_or_insert_default();
        let at = plan.arrivals.partition_point(|a| a.tick <= arrival.tick);
        plan.arrivals.insert(at, arrival.clone());
        Ok(CommandStatus::Applied)
    }

    pub(super) fn schedule_inputs(&mut self) {
        let Some(plan) = &mut self.scenario else {
            return;
        };
        let end = self.tick + 1;
        while let Some(a) = plan.arrivals.pop_front_if(|a| a.tick == end) {
            if self.draining {
                continue;
            }
            let s = self
                .sites
                .get_mut(&a.location.0)
                .expect("validated location");
            let car = a.car().unwrap_or(Model::typical(a.vehicle));
            s.engine.site_mut().arrivals.drivers.push(DriverData {
                max_charge_kw: None,
                arrival_soc: None,
                evcc_id: Some(format!(
                    "{:04X}{:08X}",
                    a.location.0 as u16,
                    crc32fast::hash(a.visit.as_bytes())
                )),
                id: a.visit,
                vehicle: a.vehicle,
                inlet: a.inlet,
                vehicle_name: car.name.into(),
                arrival_time: 0.,
                target_charger: None,
                patience: a.patience,
                charge_needed_kwh: a.energy_kwh,
                notes: String::new(),
            });
        }
        while let Some(f) = plan.faults.pop_front_if(|f| f.tick == end) {
            let s = self
                .sites
                .get_mut(&f.charger.location.0)
                .expect("validated location");
            s.world_mut().resource_mut::<DueFaults>().0.push(f);
        }
    }
}

impl Station {
    /// A car with this visit is on site or waiting to drive in.
    fn has_visit(&self, visit: &str) -> bool {
        let queue = &self.site().arrivals;
        self.observations().active.contains_key(visit)
            || queue.drivers[queue.next_driver_index..]
                .iter()
                .any(|d| d.id == visit)
    }
}

#[derive(Resource, Default)]
pub(super) struct DueFaults(pub Vec<ScheduledFault>);

// Run after startup has installed all hardware, including on tick one.
// An old schedule must never fault a replacement at the same pad.
pub(super) fn inject(
    mut due: ResMut<DueFaults>,
    obs: Res<Observations>,
    mut units: Query<&mut Charger>,
) {
    for f in due.0.drain(..) {
        let Some(o) = obs.outlets.iter().find(|o| o.charger_id == f.charger) else {
            continue;
        };
        let Some(mut c) = units.iter_mut().find(|c| c.grid_position == Some(o.pad)) else {
            continue;
        };
        if c.current_fault.is_some() {
            continue;
        }
        if f.fault == FaultType::StuckConnector {
            if c.is_charging {
                c.connectors.jammed = true;
            }
        } else {
            c.inject_fault(f.fault, f.tick as f32 / HZ as f32);
        }
    }
}
