//! Map campaign archetypes to the shared electrical service.
#[cfg(test)]
use super::Board;
#[cfg(test)]
use crate::components::{ChargerType, Phase};
pub use kwt_engine::dispatch::{Branch, Breaker, Electrical, Feeder, Poles, STANDARD_AMPS, Zone};
#[cfg(feature = "graphics")]
pub(crate) use kwt_engine::dispatch::{CabinetSupply, Position, position};
#[cfg(test)]
mod tests;
