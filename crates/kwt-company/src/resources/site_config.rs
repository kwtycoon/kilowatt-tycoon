//! Site configuration resource (loaded from JSON)

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::components::charger::{ChargerType, FaultType, Phase};
pub use kwt_engine::lifecycle::{DriverData, DriverSchedule, ScriptedEvent};

/// Site configuration loaded from JSON
#[derive(Resource, Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteConfig {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub site_type: String,
    pub contracted_capacity_kva: f32,
    pub grid_voltage: f32,
    #[serde(default)]
    pub phases: Vec<String>,
    #[serde(default)]
    pub chargers: Vec<String>,
    #[serde(default)]
    pub technician: TechnicianConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TechnicianConfig {
    pub skill_level: i32,
    pub on_site: bool,
    pub hourly_rate: f32,
}

/// Charger data loaded from JSON
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChargerData {
    pub id: String,
    #[serde(rename = "type")]
    pub charger_type: ChargerType,
    pub rated_power_kw: f32,
    pub phase: Phase,
    pub health: f32,
    pub position: Position2D,
    #[serde(default)]
    pub scripted_fault: Option<ScriptedFault>,
    #[serde(default)]
    pub connector_jam_chance: f32,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Position2D {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptedFault {
    #[serde(rename = "type")]
    pub fault_type: FaultType,
    pub trigger_time: f32,
}
