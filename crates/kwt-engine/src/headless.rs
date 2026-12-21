//! Windowless stations with a host-supplied clock. No renderer, window,
//! audio, asset server or wall-time plugin is installed.
mod demand;
pub use demand::{
    Car, CarRefusal, CarRequest, PASSENGERS, TrafficProfile, TrafficSettings, patience,
};
mod layout;
mod passenger;
pub use layout::*;
pub use passenger::*;

use crate::{
    clock::{GameClock, GameSpeed},
    lifecycle::{
        ChargerFaultEvent, ChargingCompleteEvent, DriverArrivedEvent, DriverLeftEvent,
        install_index,
    },
    technician::TechnicianState,
};
use bevy::prelude::*;
use bevy_northstar::prelude::{CardinalNeighborhood, NorthstarPlugin};

/// Shared foundation for the standalone simulation and campaign fixtures.
/// Add the host's resources and schedule before the first update.
pub fn app<O, L>(speed: GameSpeed) -> App
where
    O: Send + Sync + 'static,
    L: Send + Sync + Default + 'static,
{
    let mut app = App::new();
    install_index::<O>(&mut app);
    let mut clock = GameClock::<L>::default();
    clock.set_speed(speed);
    app.add_plugins(NorthstarPlugin::<CardinalNeighborhood>::default())
        .init_resource::<Time>()
        .insert_resource(clock)
        .init_resource::<TechnicianState>()
        .add_message::<DriverArrivedEvent>()
        .add_message::<ChargerFaultEvent>()
        .add_message::<ChargingCompleteEvent>()
        .add_message::<DriverLeftEvent>();
    app
}

mod station;
pub use station::{
    AgreedRate, ExternalRestarts, FaultRolls, LabourPercent, OperatingPolicy, RepairBill, Station,
    StationCheckpoint, StationPhase, StationRepairs, StationSite,
};
