//! Charger display markers and the shared campaign charger.
use bevy::prelude::*;
pub use kwt_company::components::charger::*;

#[cfg(test)]
mod connector;

/// Marker component for the currently selected charger
#[derive(Component, Debug, Clone, Copy)]
pub struct SelectedCharger;

/// Marker for charger visual sprite.
/// Always spawned as a child of the Charger entity.
#[derive(Component, Debug)]
pub struct ChargerSprite {
    /// Reference to the parent Charger entity
    pub charger_entity: Entity,
}

/// Marker for the small shield sprite shown on a charger when anti-theft cable is installed.
/// Spawned as a child of the Charger entity.
#[derive(Component, Debug, Clone, Copy)]
pub struct AntiTheftShieldIndicator;
