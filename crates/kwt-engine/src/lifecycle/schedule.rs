use crate::{
    charger::FaultType,
    driver::{PatienceLevel, VehiclePort, VehicleType},
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
/// Driver schedule loaded from JSON
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct DriverSchedule {
    #[serde(default)]
    pub scenario_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub duration_game_seconds: f32,
    #[serde(default)]
    pub revenue_target: f32,
    #[serde(default)]
    pub drivers: Vec<DriverData>,
    #[serde(default)]
    pub scripted_events: Vec<ScriptedEvent>,
    /// Index of next driver to spawn
    #[serde(skip)]
    pub next_driver_index: usize,
    /// Index of next scripted event to process
    #[serde(skip)]
    pub next_event_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inlet: Option<crate::charger::ConnectorStandard>,
    pub id: String,
    /// Optional vehicle EVCC MAC; auto-generated if absent.
    #[serde(default)]
    pub evcc_id: Option<String>,
    #[serde(default)]
    pub vehicle: VehicleType,
    #[serde(default)]
    pub vehicle_name: String,
    pub arrival_time: f32,
    pub target_charger: Option<String>,
    #[serde(default)]
    pub patience: PatienceLevel,
    #[serde(default = "default_charge_needed")]
    pub charge_needed_kwh: f32,
    #[serde(default)]
    pub notes: String,
}

fn default_charge_needed() -> f32 {
    45.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptedEvent {
    pub time: f32,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(default)]
    pub charger_id: Option<String>,
    #[serde(default)]
    pub fault_type: Option<FaultType>,
    #[serde(default)]
    pub temp_threshold: Option<f32>,
    #[serde(default)]
    pub phase: Option<String>,
    /// Severity level for events like `monsoon_flood` (1=mild, 2=moderate, 3=severe).
    #[serde(default)]
    pub severity: Option<u8>,
    #[serde(default)]
    pub notes: String,
}

impl DriverData {
    pub fn port(&self) -> VehiclePort {
        VehiclePort::new(self.vehicle, self.inlet)
    }
}
