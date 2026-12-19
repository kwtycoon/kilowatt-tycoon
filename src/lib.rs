//! Kilowatt Tycoon game client and compatibility exports.
//!
//! Core game logic, components, systems, and resources.
//!
//! # Architecture
//!
//! The game is organized into several modules:
//! - [`states`]: Game state machine (MainMenu, Loading, Playing, Paused, GameOver)
//! - [`components`]: ECS components for game entities
//! - [`systems`]: Game logic systems
//! - [`resources`]: Shared game resources
//! - [`events`]: Game events and messages
//! - [`errors`]: Error types and result handling utilities
//! - [`observers`]: Entity-targeted observer handlers
//! - [`helpers`]: Reusable utility modules (camera, debug, UI builders)
//! - [`ui`]: User interface systems
//! - [`data`]: Data loading and configuration
//!
//! ## Level Rendering Architecture
//!
//! Levels are designed in Tiled and rendered using a hybrid approach:
//!
//! - **bevy_ecs_tiled** - Renders all base tiles (terrain, walls, parking, decorations) from TMX files
//! - **Entity overlays** - Infrastructure with dynamic state (transformers, solar, batteries, chargers)
//! - **SiteGrid** - Maintains gameplay state (pathfinding, placement validation) initialized from TMX
//!
//! TMX files are the single source of truth containing:
//! - Tile layer for visuals + layout
//! - Object layer for gameplay zones
//! - Map properties for configuration (capacity, popularity, rent cost, etc.)
//!
//! # Error Handling
//!
//! The game uses a consistent error handling pattern:
//! - Fallible systems return `Result<(), bevy::ecs::error::BevyError>`
//! - The global error handler logs warnings instead of panicking
//! - Custom [`ChargeOpsError`](errors::ChargeOpsError) provides domain-specific errors
//! - Extension traits like [`ResultExt`](errors::ResultExt) simplify error logging

// Bevy systems commonly have complex query types and many system parameters.
// These are structural patterns, not code smells in this context.
#![allow(clippy::type_complexity)]
#![allow(clippy::too_many_arguments)]

#[cfg(not(feature = "graphics"))]
pub use kwt_company::{components, helpers, resources, systems};

#[cfg(feature = "graphics")]
pub mod api;
#[cfg(feature = "graphics")]
pub mod audio;
#[cfg(feature = "graphics")]
pub mod components;
#[cfg(feature = "graphics")]
pub mod data;
#[cfg(feature = "graphics")]
pub mod errors;
#[cfg(feature = "graphics")]
pub mod events;
#[cfg(feature = "graphics")]
pub mod helpers;
#[cfg(feature = "graphics")]
pub mod hooks;
#[cfg(feature = "v2")]
pub mod network;
#[cfg(all(feature = "company", not(feature = "v2")))]
pub mod network {
    pub use kwt_company::company::*;
    pub use kwt_company::observation::*;
}
#[cfg(feature = "graphics")]
pub mod observers;
#[cfg(feature = "ocpi")]
pub mod ocpi;
#[cfg(feature = "ocpp")]
pub mod ocpp;
#[cfg(feature = "openadr")]
pub mod openadr;
#[cfg(all(
    target_arch = "wasm32",
    any(feature = "ocpp", feature = "ocpi", feature = "openadr")
))]
mod protocol_feed;
#[cfg(any(feature = "ocpp", feature = "ocpi"))]
mod protocol_session;
#[cfg(feature = "graphics")]
pub mod resources;
#[cfg(feature = "graphics")]
pub mod returns;
#[cfg(feature = "graphics")]
pub mod save;
#[cfg(feature = "graphics")]
pub mod states;
#[cfg(feature = "graphics")]
pub mod systems;
#[cfg(feature = "graphics")]
pub mod ui;
#[cfg(feature = "graphics")]
pub mod weekly;

#[cfg(feature = "graphics")]
pub use application::ChargeOpsPlugin;

#[cfg(feature = "graphics")]
mod application {
    use super::*;
    use bevy::prelude::*;
    use bevy_ecs_tiled::prelude::TiledPlugin;
    use bevy_northstar::prelude::*;

    use api::ApiPlugin;
    use audio::AudioPlugin;
    use components::ComponentsPlugin;
    use data::DataPlugin;
    use errors::ErrorsPlugin;
    use events::EventsPlugin;
    use helpers::HelpersPlugin;
    use hooks::HooksPlugin;
    use observers::ObserversPlugin;
    #[cfg(feature = "ocpi")]
    use ocpi::OcpiPlugin;
    #[cfg(feature = "ocpp")]
    use ocpp::OcppPlugin;
    #[cfg(feature = "openadr")]
    use openadr::OpenAdrPlugin;
    use resources::ResourcesPlugin;
    use states::StatesPlugin;
    use systems::SystemsPlugin;
    use ui::UiPlugin;

    /// Main game plugin that bundles all subsystems
    pub struct ChargeOpsPlugin;

    impl Plugin for ChargeOpsPlugin {
        fn build(&self, app: &mut App) {
            // Choose the authority before registering systems. A connected game
            // receives world state and can never step or save a local campaign.
            #[cfg(feature = "v2")]
            if app.world().contains_resource::<network::Session>() {
                app.add_plugins((
                    ErrorsPlugin,
                    AudioPlugin,
                    ResourcesPlugin,
                    ComponentsPlugin,
                    EventsPlugin,
                    UiPlugin,
                    DataPlugin,
                    helpers::PointerPlugin,
                    TiledPlugin::default(),
                ));
                states::install_loading(app);
                network::install(app);
                return;
            }
            // Split into two add_plugins calls to stay within Bevy's tuple limit (15)
            app.add_plugins((
                // Error handling should be configured first
                ErrorsPlugin,
                StatesPlugin,
                AudioPlugin,
                ResourcesPlugin,
                ComponentsPlugin,
                EventsPlugin,
                ObserversPlugin,
                HooksPlugin,
                HelpersPlugin,
                DataPlugin,
                SystemsPlugin,
                UiPlugin,
            ));
            app.add_plugins((
                ApiPlugin,
                weekly::WeeklyPlugin,
                returns::ReturnsPlugin,
                save::SavePlugin,
                #[cfg(feature = "ocpi")]
                OcpiPlugin,
                #[cfg(feature = "ocpp")]
                OcppPlugin,
                #[cfg(feature = "openadr")]
                OpenAdrPlugin,
                NorthstarPlugin::<CardinalNeighborhood>::default(),
                TiledPlugin::default(),
            ));
        }
    }
}
