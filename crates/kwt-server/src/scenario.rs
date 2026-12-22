//! Exogenous inputs for reproducible experiments. The host owns decisions.
//! Ticks name the completed interval that should first show the input.
use super::*;
use kwt_engine::driver::{Model, VehiclePort};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrival {
    pub tick: u64,
    pub location: LocationId,
    pub visit: String,
    /// Omit for a realistic request for the car and the kind of charger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy_kwh: Option<f32>,
    /// Omit to draw it as for passing traffic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patience: Option<PatienceLevel>,
    /// Omit to let KWT choose a class, passenger cars first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<VehicleType>,
    /// A model, such as "Tesla Model Y", from the vehicle catalog. Its
    /// battery limits the energy. Omit to let KWT choose one that takes the
    /// connector, or a charger at the site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Omit to let KWT choose. A named model asked for by connector keeps
    /// the inlet it is sold with. Otherwise the class default stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlet: Option<ConnectorStandard>,
    /// A lead the car must take, adapters included. It also sets the kind
    /// of charger the energy is drawn for. The site need not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<ConnectorStandard>,
}

/// The driver KWT sends for a runtime arrival, with every choice made.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchedArrival {
    /// Vehicle, model, inlet, energy and patience are all present.
    pub arrival: Arrival,
    /// A charger at the site takes the car. Otherwise it drives in, finds
    /// nothing to plug into and leaves unserved.
    pub site_compatible: bool,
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
    /// The named model, through its inlet, cannot take the connector even
    /// with an adapter.
    IncompatibleConnector,
    /// No model of the requested class takes the connector.
    UnsupportedConnector,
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
            Self::IncompatibleConnector => "incompatible_connector",
            Self::UnsupportedConnector => "unsupported_connector",
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledFault {
    pub tick: u64,
    pub charger: ChargerId,
    pub fault: FaultType,
}

/// Why a trusted host's runtime fault was refused. The command outcome
/// carries the snake_case name as its reason.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultRefusal {
    /// The company is draining.
    Draining,
    /// The tick has already passed. Use a later tick.
    PastTick,
    /// No charger with this id is installed now.
    UnknownCharger,
    /// Another fault is already queued for this charger at this tick.
    Duplicate,
}

impl FaultRefusal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draining => "draining",
            Self::PastTick => "past_tick",
            Self::UnknownCharger => "unknown_charger",
            Self::Duplicate => "duplicate",
        }
    }
}

/// Why a queued fault did not happen when it fell due.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultSkip {
    /// The charger already had a fault or a jammed plug.
    AlreadyFaulted,
    /// The charger was removed. A replacement at the same pad is never hit.
    ChargerRemoved,
    /// A stuck connector needs a charge in progress to jam.
    NotCharging,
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
    /// The model of a resolved arrival.
    fn car(&self) -> &'static Model {
        let kind = self.vehicle.unwrap_or_default();
        self.model
            .as_deref()
            .map_or(Model::typical(kind), |name| Model::named(kind, name))
    }

    /// Fill every open field, as KWT would draw it at this site. Explicit
    /// fields are kept. The same request at the same site gives the same car.
    fn resolve(&self, site: &Station) -> Result<Self, ArrivalRefusal> {
        use kwt_engine::headless::{CarRefusal, CarRequest};
        // A class without a model keeps its typical car, as before.
        let model = match (&self.model, self.vehicle, self.connector) {
            (None, Some(kind), None) => Some(Model::typical(kind).name),
            _ => self.model.as_deref(),
        };
        let request = CarRequest {
            vehicle: self.vehicle,
            model,
            inlet: self.inlet,
            connector: self.connector,
        };
        let car = site
            .site()
            .choose_car(site.config.seed, &self.visit, request)
            .map_err(|refusal| match refusal {
                CarRefusal::UnknownModel => ArrivalRefusal::UnknownModel,
                CarRefusal::IncompatibleConnector => ArrivalRefusal::IncompatibleConnector,
                CarRefusal::UnsupportedConnector => ArrivalRefusal::UnsupportedConnector,
            })?;
        Ok(Self {
            energy_kwh: Some(self.energy_kwh.unwrap_or(car.need.kwh)),
            patience: Some(self.patience.unwrap_or(car.patience)),
            vehicle: Some(car.port.kind),
            model: Some(car.port.model.name.into()),
            inlet: Some(car.port.inlet),
            ..self.clone()
        })
    }

    /// Every field this request names matches the resolved arrival.
    fn requested(&self, resolved: &Self) -> bool {
        fn open<T: PartialEq>(asked: &Option<T>, got: &Option<T>) -> bool {
            asked.is_none() || asked == got
        }
        self.tick == resolved.tick
            && self.location == resolved.location
            && self.visit == resolved.visit
            && open(&self.energy_kwh, &resolved.energy_kwh)
            && open(&self.patience, &resolved.patience)
            && open(&self.vehicle, &resolved.vehicle)
            && open(&self.model, &resolved.model)
            && open(&self.inlet, &resolved.inlet)
            && open(&self.connector, &resolved.connector)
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
        if self
            .energy_kwh
            .is_some_and(|kwh| !(0.01..=1000.).contains(&kwh))
        {
            return Err(ArrivalRefusal::InvalidEnergy);
        }
        Ok(())
    }

    /// A resolved car must hold the requested energy.
    fn fits(&self) -> Result<&'static Model, ArrivalRefusal> {
        let car = self.car();
        if self.energy_kwh.is_some_and(|kwh| kwh > car.battery_kwh) {
            return Err(ArrivalRefusal::AboveBattery);
        }
        Ok(car)
    }
}

impl ScheduledFault {
    /// Checks that scenarios and runtime faults share.
    fn check(&self, sites: &BTreeMap<u32, Station>, tick: u64) -> Result<(), FaultRefusal> {
        if self.tick <= tick {
            return Err(FaultRefusal::PastTick);
        }
        let id = self.charger;
        if id.serial == 0
            || sites
                .get(&id.location.0)
                .is_none_or(|s| id.serial >= s.next_charger)
        {
            return Err(FaultRefusal::UnknownCharger);
        }
        Ok(())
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
            if f.check(sites, tick).is_err()
                || f.tick < previous
                || !seen.insert((f.tick, f.charger))
            {
                return Err(format!(
                    "invalid fault target {:?} at tick {}",
                    f.charger, f.tick
                ));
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
        for a in &mut plan.arrivals {
            let resolved = a
                .resolve(&self.sites[&a.location.0])
                .map_err(|refusal| format!("arrival {} refused: {}", a.visit, refusal.as_str()))?;
            let car = resolved.car();
            if resolved.fits().is_err() {
                return Err(format!(
                    "arrival {} asks for {} kWh, but a {} holds {}",
                    a.visit,
                    resolved.energy_kwh.unwrap_or_default(),
                    car.name,
                    car.battery_kwh
                ));
            }
            *a = resolved;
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
    /// configured scenario. KWT fills the fields left open, and
    /// `dispatched_arrival` reports the result.
    /// Random traffic and faults keep running. Repeating the same request
    /// is applied once.
    pub fn arrive(&mut self, arrival: &Arrival) -> Result<CommandStatus, ArrivalRefusal> {
        if self.draining {
            return Err(ArrivalRefusal::Draining);
        }
        if let Some(a) = self.pending_arrival(arrival.location, &arrival.visit) {
            return if arrival.requested(a) {
                Ok(CommandStatus::Applied)
            } else {
                Err(ArrivalRefusal::DuplicateVisit)
            };
        }
        arrival.check(&self.sites, self.tick)?;
        let site = &self.sites[&arrival.location.0];
        let resolved = arrival.resolve(site)?;
        resolved.fits()?;
        if site.has_visit(&arrival.visit) {
            return Err(ArrivalRefusal::DuplicateVisit);
        }
        let plan = self.scenario.get_or_insert_default();
        let at = plan.arrivals.partition_point(|a| a.tick <= arrival.tick);
        plan.arrivals.insert(at, resolved);
        Ok(CommandStatus::Applied)
    }

    /// Queue a fault on a running company, in the same queue as a
    /// configured scenario. When due it is the same incident as a random
    /// fault of that type, without the charger's self-test: it stands until
    /// a restart or a repair clears it. Repeating the same request is
    /// applied once.
    pub fn inject_fault(&mut self, fault: &ScheduledFault) -> Result<CommandStatus, FaultRefusal> {
        if self.draining {
            return Err(FaultRefusal::Draining);
        }
        let queued = self
            .scenario
            .iter()
            .flat_map(|s| &s.faults)
            .find(|f| (f.tick, f.charger) == (fault.tick, fault.charger));
        if let Some(queued) = queued {
            return if queued == fault {
                Ok(CommandStatus::Applied)
            } else {
                Err(FaultRefusal::Duplicate)
            };
        }
        fault.check(&self.sites, self.tick)?;
        if self.sites[&fault.charger.location.0]
            .outlet_index(fault.charger)
            .is_err()
        {
            return Err(FaultRefusal::UnknownCharger);
        }
        let plan = self.scenario.get_or_insert_default();
        let at = plan.faults.partition_point(|f| f.tick <= fault.tick);
        plan.faults.insert(at, *fault);
        Ok(CommandStatus::Applied)
    }

    fn pending_arrival(&self, location: LocationId, visit: &str) -> Option<&Arrival> {
        self.scenario
            .iter()
            .flat_map(|s| &s.arrivals)
            .find(|a| a.location == location && a.visit == visit)
    }

    /// The resolved driver for a visit still waiting to drive in.
    pub fn dispatched_arrival(
        &self,
        location: LocationId,
        visit: &str,
    ) -> Option<DispatchedArrival> {
        let arrival = self.pending_arrival(location, visit)?;
        let port = VehiclePort::of(arrival.car(), arrival.inlet);
        Some(DispatchedArrival {
            site_compatible: self.sites[&location.0].site().serves(port),
            arrival: arrival.clone(),
        })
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
            let car = a.car();
            s.engine.site_mut().arrivals.drivers.push(DriverData {
                max_charge_kw: None,
                arrival_soc: None,
                evcc_id: Some(format!(
                    "{:04X}{:08X}",
                    a.location.0 as u16,
                    crc32fast::hash(a.visit.as_bytes())
                )),
                id: a.visit,
                vehicle: car.kind,
                inlet: a.inlet,
                vehicle_name: car.name.into(),
                arrival_time: 0.,
                target_charger: None,
                patience: a.patience.unwrap_or_default(),
                charge_needed_kwh: a.energy_kwh.unwrap_or_default(),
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
// A fault that cannot happen is reported, never silently dropped.
pub(super) fn inject(
    mut due: ResMut<DueFaults>,
    obs: Res<Observations>,
    mut units: Query<&mut Charger>,
    mut pending: ResMut<PendingEvents>,
) {
    for f in due.0.drain(..) {
        let unit = obs
            .outlets
            .iter()
            .find(|o| o.charger_id == f.charger)
            .and_then(|o| units.iter_mut().find(|c| c.grid_position == Some(o.pad)));
        let skip = match unit {
            None => Some(FaultSkip::ChargerRemoved),
            Some(c) if c.current_fault.is_some() || c.connectors.jammed => {
                Some(FaultSkip::AlreadyFaulted)
            }
            Some(mut c) if f.fault.is_rescue() => {
                // The latch jams now. The fault is raised when the driver
                // tries to unplug, as for a random jam.
                if c.is_charging {
                    c.connectors.jammed = true;
                }
                (!c.is_charging).then_some(FaultSkip::NotCharging)
            }
            Some(mut c) => {
                c.inject_fault(f.fault, f.tick as f32 / HZ as f32);
                None
            }
        };
        if let Some(reason) = skip {
            pending.0.push(Transition::FaultSkipped {
                charger: f.charger,
                fault: f.fault,
                reason,
            });
        }
    }
}
