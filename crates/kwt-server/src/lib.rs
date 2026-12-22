//! Network coordinator. Every property uses an independent engine station.
use bevy::prelude::*;
pub use command::*;
pub use control::Input;
pub use events::*;
pub use identity::*;
pub use kwt_engine::equipment::ChargerSetup;
pub mod adapter;
mod business;
mod command;
pub use business::{BusinessReport, ChargerReport, LocationReport, TechnicianTime};
mod equipment;
mod events;
mod identity;
mod transitions;
use kwt_engine::{
    charger::Charger,
    driver::{Driver, DriverState},
    handling::{ConnectorOperation, Handoff, PlugPhase},
    headless::{Binding, Station as EngineStation, StationRepairs, StationSite},
    lifecycle::{ChargerIndex, DriverData},
    period::DAY,
    schedule::GameSystemSet,
    site::SiteId,
    technician::{BASE_TRAVEL_TIME, RepairRequestId, RepairRequestStatus, TechnicianState},
};
pub use kwt_engine::{
    charger::{ChargerType, ConnectorStandard, FaultType, HardwareReason},
    control::{ImportLimit, ImportSource, PowerConstraint},
    driver::{
        Architecture, ChargeTarget, InletSpec, PatienceLevel, VehicleSpec, VehicleType,
        catalog as vehicle_catalog,
    },
    faults::{Cover as FaultCover, FaultSpec, Fix as FaultFix, Part as FaultPart},
    headless::{Layout, TrafficProfile, TrafficSettings},
    lifecycle::TrafficLevel,
    metering::posted_amount,
    period::HZ,
    pricing::{DynamicPricingConfig, PricingMode},
    site::CampaignLocation,
};
pub use network::{Command, Network};
pub use observe::{Event as VisitEvent, Observations, Outlet, Visit};
use serde::{Deserialize, Serialize};
mod checkpoint;
mod clock;
pub use clock::NetworkClock;
mod contracts;
mod control;
mod installation;
mod supply;
pub use supply::{RESTART_TICKS, ResetMode, Restart};
#[cfg(test)]
mod interface_tests;
mod network;
mod observe;
pub mod operations;
mod scenario;
mod service;
pub use scenario::{
    Arrival, ArrivalRefusal, DispatchedArrival, FaultRefusal, FaultSkip, Scenario, ScheduledFault,
    TechnicianPlan,
};
#[cfg(test)]
mod tests;

pub type FleetContractDef = kwt_engine::fleet::FleetContractDef<String>;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "SiteConfig"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub site: u32,
    pub layout: Layout,
    /// Seconds since local midnight at tick zero.
    #[serde(default)]
    pub start: u32,
    #[serde(default)]
    pub utc_start: u32,
    /// Signed seconds east of UTC. When supplied, local start can be omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_seconds: Option<i32>,
    #[serde(default = "default_seed")]
    pub seed: u64,
    /// Scripted runs only receive explicit faults by default. Enable this
    /// to sample wear, connector incidents and radio and internet outages
    /// on separate seeded streams.
    #[serde(default)]
    pub random_faults: bool,
    #[serde(default)]
    pub supervised: bool,
    /// For supervised sites, refuse a still-unanswered contact after this many
    /// simulation ticks. Omit when a host owns its own deadline policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admission_timeout_ticks: Option<u32>,
    #[serde(default)]
    pub traffic_profile: TrafficProfile,
    #[serde(default)]
    pub traffic_level: TrafficLevel,
    /// Exclusive tick cutoff for generated demand. Omit for continuous traffic.
    /// Open visits still run.
    #[serde(default = "continuous")]
    pub arrivals_until: u64,
}

fn default_seed() -> u64 {
    42
}
fn continuous() -> u64 {
    u64::MAX
}

impl Config {
    pub fn new(site: u32, layout: Layout) -> Self {
        Self {
            site,
            layout,
            start: 0,
            utc_start: 0,
            utc_offset_seconds: None,
            seed: default_seed(),
            random_faults: false,
            supervised: false,
            admission_timeout_ticks: None,
            traffic_profile: TrafficProfile::Realistic,
            traffic_level: TrafficLevel::High,
            arrivals_until: continuous(),
        }
    }

    fn validate_policy(&self) -> Result<(), String> {
        if self
            .admission_timeout_ticks
            .is_some_and(|ticks| !self.supervised || ticks == 0)
        {
            return Err(
                "admission_timeout_ticks requires a supervised site and a positive duration".into(),
            );
        }
        self.traffic_profile.validate(self.layout)
    }

    /// One accelerated wave by default. Set arrivals_until for longer runs.
    pub fn accelerated(site: u32, layout: Layout) -> Self {
        Self {
            traffic_profile: TrafficProfile::Accelerated,
            arrivals_until: if layout == Layout::EightBay {
                20 * HZ
            } else {
                4 * HZ
            },
            ..Self::new(site, layout)
        }
    }
}

pub struct Station {
    engine: EngineStation,
    pub config: Config,
    next_charger: u64,
    restarts_cleared: u32,
}

fn maps() -> kwt_engine::headless::Maps {
    use kwt_engine::headless::Maps;
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(path) = std::env::var_os("KWT_MAPS") {
        return Maps::Directory(path.into());
    }
    Maps::Bundled
}

impl Station {
    pub fn new(mut config: Config) -> Result<Self, String> {
        config.initialize_clock()?;
        config.validate_policy()?;
        let mut engine = EngineStation::new(
            maps(),
            SiteId(config.site),
            config.layout,
            config.start,
            config.seed,
        )?;
        engine.site_mut().shed_load = false;
        if config.random_faults {
            engine
                .app_mut()
                .insert_resource(kwt_engine::headless::FaultRolls::seeded(config.seed));
        }
        // The public directory and protocol adapters are live at tick
        // zero. Install and configure exactly that equipment before an
        // operator can address it, without stepping the world or clock.
        use bevy::ecs::system::RunSystemOnce;
        engine.install_equipment()?;
        let mut station = Self::attach(engine, config);
        station
            .world_mut()
            .run_system_once(control::configure)
            .map_err(|e| e.to_string())?;
        Ok(station)
    }

    fn attach(mut engine: EngineStation, config: Config) -> Self {
        let pads = engine.site().pads.clone();
        let app = engine.app_mut();
        app.insert_resource(control::Mode(config.supervised))
            .insert_resource(kwt_engine::headless::ExternalRestarts)
            .init_resource::<kwt_engine::control::VisitHolds>()
            .init_resource::<scenario::DueFaults>()
            .add_systems(
                PreUpdate,
                (
                    control::configure,
                    scenario::inject,
                    control::refresh,
                    control::reservations,
                )
                    .chain(),
            );

        service::install(app);
        let next_charger = pads.len() as u64 + 1;
        observe::install(app, pads);
        transitions::install(app);
        Self {
            engine,
            config,
            next_charger,
            restarts_cleared: 0,
        }
    }

    /// Faults a remote or automatic restart has cleared since the last call.
    /// A failed restart does not count.
    pub fn take_cleared_restarts(&mut self) -> u32 {
        std::mem::take(&mut self.restarts_cleared)
    }

    pub fn tick(&self) -> u64 {
        self.engine.tick
    }
    /// Extension point for game rules acting on this live station.
    pub fn world(&self) -> &World {
        self.engine.world()
    }
    pub fn world_mut(&mut self) -> &mut World {
        self.engine.world_mut()
    }
    pub fn site(&self) -> &StationSite {
        self.engine.site()
    }
    pub fn closed_periods(&self) -> &[kwt_engine::metering::UtilityMeter] {
        &self.engine.periods
    }
    pub fn observations(&self) -> &Observations {
        self.engine.world().resource::<Observations>()
    }
    /// Standalone fixture helper. Network hosts use the validated tariff command.
    pub fn set_price(&mut self, price: f32) {
        self.engine.site_mut().pricing.flat.price_kwh = price;
    }

    pub fn step(&mut self) {
        self.world_mut().resource_mut::<PendingEvents>().0.clear();
        for source in self.import_limits().expiring(self.tick()) {
            self.emit(Transition::ImportLimitChanged {
                source,
                kw: None,
                until: None,
            });
        }
        if self.tick() < self.config.arrivals_until {
            self.engine.generate_traffic(
                &self.config.traffic_profile,
                self.config.seed,
                self.config.traffic_level,
            );
        }
        self.engine.step();
        self.finish_restarts();
        if let Some(ticks) = self.config.admission_timeout_ticks {
            self.expire_admissions(ticks);
        }
    }
}
