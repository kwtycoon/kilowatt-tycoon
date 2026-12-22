//! Per-cabinet OCPP JSON adapter. The host owns the socket, wall-clock
//! anchor, authorization of commands and any device or file operations.
pub use kwt_server::adapter::{CommandRequest, CommandSource};
pub use rust_ocpp::{v1_6, v2_0_1};
pub mod faults;
pub mod v16;
pub mod v201;
mod wire;
pub use wire::{Direction, Frame, Version, message_type};

mod checkpoint;
mod configuration;
mod management;
mod metering;
mod profiles;
mod station;
mod transaction;

use configuration::Configuration;
use faults::Cause;
pub use metering::measurand;
use metering::{register, sample};
use profiles::Profiles;
pub use profiles::{MAX_PROFILES, MAX_SCHEDULE_PERIODS, MAX_STACK_LEVEL};
pub use station::{Admission, OfflineReason, Registration, Station};
use station::{Call, Effect, Origin};
use transaction::{Plug, Transaction};

use chrono::{DateTime, SecondsFormat, Utc};
use kwt_server::{
    AttemptId, ChargerId, ChargerStatus, ChargerType, CommandOutcome, CommandStatus, EventBatch,
    FaultType, HZ, HardwareReason, InstalledCharger, Network, NetworkEvent, Operation, Outlet,
    PowerConstraint, RESTART_TICKS, Reservation, ReservationEnd, ResetMode, SessionId, Transition,
    adapter::{Commands, Timeline},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
