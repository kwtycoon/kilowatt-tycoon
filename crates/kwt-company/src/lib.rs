//! Portable company rules, game commands, observations and checkpoints.
//! A host supplies the clock, connection permissions and persistence. The
//! simulation does not open a window, read game assets or choose a transport.
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

pub mod components;
pub mod helpers;
pub mod resources;
pub mod systems;

#[cfg(feature = "host")]
pub use kwt_server as server;
#[cfg(feature = "host")]
pub mod company;
#[cfg(feature = "host")]
pub mod observation;
#[cfg(feature = "host")]
pub mod player;
#[cfg(feature = "host")]
pub use company::{
    Action, Company, CompanyFrame, GameCommand, Hero, Order, Property, RackOffer, RackWork,
    RepairRefusal, ReturnVisit,
};
#[cfg(feature = "host")]
pub use observation::Snapshot;
