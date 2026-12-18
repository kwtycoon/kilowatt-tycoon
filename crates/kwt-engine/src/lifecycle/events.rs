use crate::charger::FaultType;
use bevy::prelude::*;
#[derive(Event, Message, Debug, Clone)]
pub struct ChargerFaultEvent {
    pub charger_entity: Entity,
    pub charger_id: String,
    pub fault_type: FaultType,
    /// When true the fault was instantly cleared by O&M auto-remediation;
    /// UI systems should suppress the notification.
    pub auto_remediated: bool,
}

// ============ Driver Events ============

#[derive(Event, Message, Debug, Clone)]
pub struct DriverArrivedEvent {
    pub driver_entity: Entity,
    pub driver_id: String,
    pub target_charger_id: Option<String>,
}

#[derive(Event, Message, Debug, Clone)]
pub struct DriverLeftEvent {
    pub driver_entity: Entity,
    pub driver_id: String,
    pub angry: bool,
    pub revenue: f32,
}

#[derive(Event, Message, Debug, Clone)]
pub struct ChargingCompleteEvent {
    pub driver_entity: Entity,
    pub charger_entity: Entity,
    pub energy_delivered: f32,
    pub revenue: f32,
}
