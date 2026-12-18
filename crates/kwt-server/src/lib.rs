//! Native network coordinator. Every property uses an independent engine station.
use bevy::prelude::*;
pub use control::Input;
use kwt_engine::{
    charger::{Charger, ConnectorStandard, FaultType},
    driver::{Driver, DriverState, PatienceLevel, VehicleType},
    handling::{ConnectorOperation, Handoff, PlugPhase},
    headless::{Binding, Station as EngineStation, StationSite},
    lifecycle::{ChargerIndex, DriverData},
    period::DAY,
    schedule::GameSystemSet,
    site::SiteId,
    technician::{
        BASE_TRAVEL_TIME, RepairRequestId, RepairRequestRegistry, RepairRequestStatus,
        TechnicianState,
    },
};
pub use kwt_engine::{headless::Layout, period::HZ};
pub use network::{Command, Network};
pub use observe::*;
use serde::{Deserialize, Serialize};
mod checkpoint;
mod contracts;
mod control;
mod network;
mod observe;
pub mod operations;
mod service;
#[cfg(test)]
mod tests;

pub type FleetContractDef = kwt_engine::fleet::FleetContractDef<String>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub site: u32,
    pub layout: Layout,
    /// Seconds since local midnight at tick zero.
    pub start: u32,
    #[serde(default)]
    pub utc_start: u32,
    pub seed: u64,
    /// Scripted runs only receive explicit faults by default. Enable this
    /// to sample wear and connector incidents on a separate seeded stream.
    #[serde(default)]
    pub random_faults: bool,
    pub supervised: bool,
    /// Stop the script after this many ticks. Open visits still run.
    pub arrivals_until: u64,
}

impl Config {
    pub fn new(site: u32, layout: Layout) -> Self {
        Self {
            site,
            layout,
            start: 0,
            utc_start: 0,
            seed: 42,
            random_faults: false,
            supervised: false,
            arrivals_until: if layout == Layout::EightBay {
                20 * HZ
            } else {
                4 * HZ
            },
        }
    }
}

pub struct Station {
    engine: EngineStation,
    pub config: Config,
}

fn maps() -> std::path::PathBuf {
    std::env::var_os("KWT_MAPS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/maps")
        })
}

impl Station {
    pub fn new(config: Config) -> Self {
        let mut engine = EngineStation::new(
            maps(),
            SiteId(config.site),
            config.layout,
            config.start,
            config.seed,
        )
        .expect("invalid station layout");
        // Match the original station fixtures' weather and base equipment.
        let offset_f = if config.layout.parking_lot() {
            5.
        } else {
            -35.
        };
        {
            let mut site = engine.site_mut();
            site.temperature_f = 75. + offset_f;
            site.ambient_c = 25. + offset_f * 5. / 9.;
            site.shed_load = false;
        }
        if config.random_faults {
            engine
                .app_mut()
                .insert_resource(kwt_engine::headless::FaultRolls::seeded(config.seed));
        }
        Self::attach(engine, config)
    }

    fn attach(mut engine: EngineStation, config: Config) -> Self {
        let pads = engine.site().pads.clone();
        let app = engine.app_mut();
        app.insert_resource(control::Mode(config.supervised))
            .add_systems(PreUpdate, (control::configure, control::refresh).chain());

        service::install(app);
        observe::install(app, pads);
        Self { engine, config }
    }

    pub fn tick(&self) -> u64 {
        self.engine.tick
    }
    pub fn site(&self) -> &StationSite {
        self.engine.site()
    }
    pub fn observations(&self) -> &Observations {
        self.engine.world().resource::<Observations>()
    }
    pub fn set_price(&mut self, price: f32) {
        self.engine.site_mut().pricing.flat.price_kwh = price;
    }
    pub fn step(&mut self) {
        if self.tick() < self.config.arrivals_until {
            self.engine.script();
        }
        self.engine.step();
    }
}
