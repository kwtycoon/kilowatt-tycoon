//! Communication with the vehicle happens before the meter opens. The
//! passenger, including a pending unplug, is part of the station checkpoint.
use crate::{
    charger::{Charger, FaultType},
    driver::Driver,
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Handshake {
    #[default]
    Initial,
    Retry,
    Unplug {
        fails: bool,
    },
    Replug {
        fails: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionResult {
    Ready,
    Waiting,
    Rejected,
    Faulted,
}

impl<O> Charger<O> {
    /// About 2% of new visits. The lead in use can triple those odds.
    pub fn communication_chance(&self) -> f32 {
        0.06 * self.cable_fault_multiplier()
    }

    /// One pre-drawn value per visit keeps fault outcomes independent of
    /// frame count, authorization delay, and passenger iteration order.
    pub fn handshake(&mut self, driver: &mut Driver, now: f32) -> ConnectionResult {
        use ConnectionResult::*;
        match driver.handshake {
            Handshake::Initial => {
                let Some(roll) = self.next_connection_roll.take() else {
                    return Ready;
                };
                let fraction = roll / self.communication_chance();
                if fraction >= 1. {
                    return Ready;
                }
                // The first retry resolves four in five. Of the remainder
                // another four in five connect after reseating the plug.
                let retry = FaultType::CommunicationError.self_recovery();
                driver.handshake = if fraction < retry {
                    Handshake::Retry
                } else {
                    Handshake::Unplug {
                        fails: fraction >= retry + (1. - retry) * retry,
                    }
                };
                Waiting
            }
            Handshake::Unplug { .. } => Waiting,
            Handshake::Retry | Handshake::Replug { fails: false } => {
                driver.handshake = Handshake::Initial;
                Ready
            }
            Handshake::Replug { fails: true } => {
                driver.handshake = Handshake::Initial;
                driver.after_fault();
                let vehicle = if driver.evcc_id.is_empty() {
                    &driver.id
                } else {
                    &driver.evcc_id
                };
                if self
                    .failed_vehicle
                    .as_ref()
                    .is_some_and(|previous| previous != vehicle)
                {
                    self.inject_fault(FaultType::CommunicationError, now);
                    self.report_fault(now);
                    self.failed_vehicle = None;
                    Faulted
                } else {
                    self.failed_vehicle = Some(vehicle.clone());
                    Rejected
                }
            }
        }
    }
}
