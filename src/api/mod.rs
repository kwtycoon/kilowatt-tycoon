//! API integration module for external services

pub mod leaderboard;
pub mod service;

use bevy::prelude::*;

pub use leaderboard::*;
pub use service::*;

/// Plugin that sets up API integrations
pub struct ApiPlugin;

impl Plugin for ApiPlugin {
    fn build(&self, app: &mut App) {
        if let Some(service) = LeaderboardService::discover() {
            info!("Leaderboard at {}", service.url);
            app.insert_resource(service);
        } else {
            info!("No leaderboard for this copy of the game");
        }
    }
}
