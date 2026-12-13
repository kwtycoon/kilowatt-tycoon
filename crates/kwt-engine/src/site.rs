//! Shared site identity and local grid coordinates.
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

macro_rules! campaign_locations {
    ($($id:ident => ($label:literal, $file:literal)),+ $(,)?) => {
        /// A campaign property. A host assigns a separate SiteId to each
        /// instance of a supported Layout, including repeated locations.
        #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum CampaignLocation { $($id),+ }

        impl CampaignLocation {
            pub const ALL: &'static [Self] = &[$(Self::$id),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$id => $label),+ }
            }

            #[cfg(feature = "northstar")]
            pub(crate) const fn map_file(self) -> &'static str {
                match self { $(Self::$id => $file),+ }
            }

            pub const fn map_path(self) -> &'static str {
                match self { $(Self::$id => concat!("maps/", $file)),+ }
            }
        }
    }
}

campaign_locations! {
    FirstStreetStation => ("First Street Station", "01_first_street.tmx"),
    QuickChargeExpress => ("QuickCharge Express", "02_quick_charge_express.tmx"),
    CentralFleetPlaza => ("Central Fleet Plaza", "03_central_fleet_plaza.tmx"),
    ScooterAlley => ("Scooter Alley", "04_scooter_alley.tmx"),
    BreakwaterMarina => ("Breakwater Marina", "05_breakwater_marina.tmx"),
    DirtworksDepot => ("Dirtworks Depot", "06_dirtworks_depot.tmx"),
    FrostpeakResort => ("Frostpeak Resort", "07_frostpeak_resort.tmx"),
    CanalStreet => ("Canal Street", "08_canal_street.tmx"),
}

/// Unique identifier for a site instance
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SiteId(pub u32);

/// Component that tags an entity as belonging to a specific site
///
/// This enables concurrent operation of multiple sites - all entities exist
/// in the ECS simultaneously, and systems filter by site ID to process each
/// site independently.
///
/// Note: Entities are also children of their site's SiteRoot entity for
/// automatic transform propagation.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BelongsToSite {
    pub site_id: SiteId,
}

impl BelongsToSite {
    /// Create a new site tag
    pub fn new(site_id: SiteId) -> Self {
        Self { site_id }
    }
}

/// Size of each tile in world pixels
pub const TILE_SIZE: f32 = 64.0;

/// Grid offset from world origin (to center the grid in the view)
pub const GRID_OFFSET_X: f32 = 50.0;
pub const GRID_OFFSET_Y: f32 = 50.0;

pub fn grid_to_world(grid_x: i32, grid_y: i32) -> Vec2 {
    Vec2::new(
        GRID_OFFSET_X + (grid_x as f32 + 0.5) * TILE_SIZE,
        GRID_OFFSET_Y + (grid_y as f32 + 0.5) * TILE_SIZE,
    )
}
pub fn world_to_grid(world_pos: Vec2) -> (i32, i32) {
    let x = ((world_pos.x - GRID_OFFSET_X) / TILE_SIZE).floor() as i32;
    let y = ((world_pos.y - GRID_OFFSET_Y) / TILE_SIZE).floor() as i32;
    (x, y)
}

/// Component marking an entity as a site root
///
/// The site root entity acts as a parent for all entities belonging to that site.
/// Its Transform is positioned at the site's world_offset, and all child entities
/// use coordinates relative to the site root (eliminating the need for manual
/// world_offset calculations throughout the codebase).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteRoot {
    pub site_id: SiteId,
}

impl SiteRoot {
    /// Create a new site root marker
    pub fn new(site_id: SiteId) -> Self {
        Self { site_id }
    }
}
