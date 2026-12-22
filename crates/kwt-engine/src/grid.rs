//! Site grid for tile-based placement

use crate::driver::VehicleType;
use bevy::prelude::*;
use std::collections::HashMap;

mod sale;
pub use sale::{Equipment, SaleTarget};
pub mod geometry;
pub mod layout;
pub mod map;

/// World footprint used for both placement clearance and the canopy overlay.
pub const CANOPY_SIZE: Vec2 = Vec2::splat(TILE_SIZE * 2.);

// Keep unaffected sites compatible with the original save format.
fn is_default<T: PartialEq + Default>(value: &T) -> bool {
    *value == T::default()
}

/// Placement info for a transformer on the grid
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TransformerPlacement {
    /// Anchor position (bottom-left of 2x2)
    pub pos: (i32, i32),
    /// Transformer rating in kVA
    pub kva: f32,
    /// A burning unit and its extinguished wreck represent one failure.
    #[serde(default, skip_serializing_if = "is_default")]
    failed: bool,
    /// Entity reference (set when logic entity is spawned)
    #[serde(skip)]
    pub entity: Option<Entity>,
}

pub use crate::site::{GRID_OFFSET_X, GRID_OFFSET_Y, TILE_SIZE};

/// Default grid dimensions (used when no TMX map specifies a size)
pub const GRID_WIDTH: i32 = 16;
pub const GRID_HEIGHT: i32 = 12;

/// Peak solar capacity added per covered charger bay for photovoltaic canopies.
pub const PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER: f32 = 6.0;
/// Fault probability multiplier for chargers protected by a photovoltaic canopy.
pub const PHOTOVOLTAIC_CANOPY_FAULT_MULTIPLIER: f32 = 0.85;

/// Per-installation ratings used by previews, grid totals and site displays.
pub const GROUND_SOLAR_ARRAY_KW_PEAK: f32 = 25.;
pub const BATTERY_UNIT_KWH: f32 = 200.;
pub const BATTERY_UNIT_KW: f32 = 100.;

/// Structure sizes (width x height in tiles)
/// All structures use bottom-left as anchor point
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StructureSize {
    /// 1x1 tile (default for single-tile items)
    Single,
    /// 2x2 tiles (transformer, battery)
    TwoByTwo,
    /// 3x2 tiles wide (solar array)
    ThreeByTwo,
    /// 3x3 tiles (WiFi+Restrooms amenity)
    ThreeByThree,
    /// 4x4 tiles (Lounge+Snacks amenity)
    FourByFour,
    /// 5x4 tiles wide (Premium Restaurant amenity)
    FiveByFour,
}

impl StructureSize {
    /// Get (width, height) in tiles
    pub fn dimensions(&self) -> (i32, i32) {
        match self {
            StructureSize::Single => (1, 1),
            StructureSize::TwoByTwo => (2, 2),
            StructureSize::ThreeByTwo => (3, 2),
            StructureSize::ThreeByThree => (3, 3),
            StructureSize::FourByFour => (4, 4),
            StructureSize::FiveByFour => (5, 4),
        }
    }

    /// Get total tile count
    pub fn tile_count(&self) -> i32 {
        let (w, h) = self.dimensions();
        w * h
    }
}

/// Amenity type for placeable amenity buildings
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum AmenityType {
    /// WiFi + Restrooms (Level 1) - 3x3 tiles
    WifiRestrooms,
    /// Lounge + Snacks (Level 2) - 4x4 tiles
    LoungeSnacks,
    /// Premium Restaurant (Level 3) - 5x4 tiles
    Restaurant,
    /// Driver Rest Lounge - 3x3 tiles (dormitory-style rest for gig workers)
    DriverRestLounge,
}

impl AmenityType {
    /// Get the structure size for this amenity
    pub fn size(&self) -> StructureSize {
        self.tile_content()
            .structure_size()
            .expect("amenity footprint")
    }

    /// Get the amenity level (for strategy integration)
    pub fn level(&self) -> u32 {
        match self {
            AmenityType::WifiRestrooms => 1,
            AmenityType::LoungeSnacks => 2,
            AmenityType::Restaurant => 3,
            AmenityType::DriverRestLounge => 4,
        }
    }

    /// Slot in ServiceStrategy's amenity counts, independent of shop order.
    pub fn index(self) -> usize {
        (self.level() - 1) as usize
    }

    /// Get the TileContent for this amenity's anchor tile
    pub fn tile_content(&self) -> TileContent {
        match self {
            AmenityType::WifiRestrooms => TileContent::AmenityWifiRestrooms,
            AmenityType::LoungeSnacks => TileContent::AmenityLoungeSnacks,
            AmenityType::Restaurant => TileContent::AmenityRestaurant,
            AmenityType::DriverRestLounge => TileContent::AmenityDriverRestLounge,
        }
    }
}

/// What type of content a tile contains
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum TileContent {
    #[default]
    Empty,
    Grass,
    Road,            // Public road (edge of site)
    Lot,             // Lot surface (asphalt parking area, driveway)
    ParkingBayNorth, // Parking stall facing up (car enters from south, charger at y-1)
    ParkingBaySouth, // Parking stall facing down (car enters from north, charger at y+1)
    Fairway,         // Navigable water, separated from the road by a quay
    OpenWater,       // Water outside the marked channel
    Dock,
    BoatSlip,
    CamperBay,
    ChargerPad,
    TransformerPad,          // Transformer anchor (2x2)
    TransformerOccupied,     // Other tiles occupied by transformer
    SolarPad,                // Solar array anchor (3x2)
    SolarOccupied,           // Other tiles occupied by solar
    BatteryPad,              // Battery anchor (2x2)
    BatteryOccupied,         // Other tiles occupied by battery
    SecurityPad,             // Security system anchor (2x2)
    SecurityOccupied,        // Other tiles occupied by security system
    AmenityWifiRestrooms,    // WiFi+Restrooms anchor (3x3)
    AmenityLoungeSnacks,     // Lounge+Snacks anchor (4x4)
    AmenityRestaurant,       // Restaurant anchor (5x4)
    AmenityDriverRestLounge, // Driver Rest Lounge anchor (3x3)
    AmenityOccupied,         // Other tiles occupied by amenity
    BoosterPad,              // RF booster (1x1) improves nearby radio links
    Entry,                   // Road tile that's the entry point
    Exit,                    // Road tile that's the exit point
    // Gas station specific tiles
    StoreWall,        // Convenience store wall (not walkable)
    StoreEntrance,    // Convenience store entrance
    Storefront,       // Convenience store front window area
    PumpIsland,       // Gas pump island (disabled pumps)
    Canopy,           // Canopy covered area (driveable)
    FuelCap,          // Covered fuel cap in ground
    DumpsterPad,      // Dumpster area anchor (2x2)
    DumpsterOccupied, // Other tiles occupied by dumpster
    CanopyShadow,     // Shadow cast by canopy edge
    CanopyColumn,     // Structural column for canopy
    GasStationSign,   // Large price sign
    Bollard,          // Protective metal bollard
    WheelStop,        // Parking bay wheel stop
    StreetTree,       // Decorative perimeter tree
    LightPole,        // Area lighting pole
    // Worn asphalt variations
    AsphaltWorn, // Worn asphalt with tire marks
    AsphaltSkid, // Asphalt with skid/braking marks
    // Mall/Garage tiles
    GarageFloor,  // Garage floor surface (driveable)
    GaragePillar, // Structural pillar (not driveable)
    MallFacade,   // Mall building facade (not driveable)
    // Workplace tiles
    ReservedSpot,   // Reserved parking spot marking (driveable)
    OfficeBackdrop, // Office building backdrop (not driveable)
    // Transit tiles
    LoadingZone, // Bus/truck loading zone (driveable)
    // Concrete variation
    Concrete,  // Basic concrete surface (driveable)
    Planter,   // Decorative planter (not driveable)
    QuarryBay, // Wide through lane with a DC service island on the left
    SnowTrail, // Packed snow leading from the forest circuit to the charging lanes
    SledBay,
    Sidewalk, // Pedestrian paving beside a curbside charging lane
}

impl TileContent {
    /// Check if vehicles can drive on this tile
    pub fn is_driveable(&self) -> bool {
        matches!(
            self,
            TileContent::Road
                | TileContent::Fairway
                | TileContent::SnowTrail
                | TileContent::Lot
                | TileContent::Entry
                | TileContent::Exit
                | TileContent::Canopy
                | TileContent::CanopyShadow
                | TileContent::AsphaltWorn
                | TileContent::AsphaltSkid
                | TileContent::GarageFloor
                | TileContent::ReservedSpot
                | TileContent::LoadingZone
                | TileContent::Concrete
        )
    }

    /// Check if this is public road (not lot surface)
    pub fn is_public_road(&self) -> bool {
        matches!(
            self,
            TileContent::Road | TileContent::Entry | TileContent::Exit
        )
    }

    /// Check if this is a valid parking destination
    pub fn is_parking(&self) -> bool {
        matches!(
            self,
            TileContent::ParkingBayNorth
                | TileContent::ParkingBaySouth
                | TileContent::BoatSlip
                | TileContent::CamperBay
                | TileContent::QuarryBay
                | TileContent::SledBay
        )
    }

    /// A lane with the island alongside, an unobstructed exit and no wheel stop.
    pub fn pulls_through(self) -> bool {
        matches!(self, Self::CamperBay | Self::QuarryBay | Self::SledBay)
    }

    /// Charger compatibility alone cannot distinguish a berth from a road bay.
    pub fn accepts_vehicle(self, vehicle: VehicleType) -> bool {
        match vehicle {
            VehicleType::Speedboat => self == Self::BoatSlip,
            VehicleType::Snowmobile => self == Self::SledBay,
            VehicleType::CamperVan => self == Self::CamperBay,
            machine if machine.is_quarry() => self == Self::QuarryBay,
            _ => matches!(self, Self::ParkingBayNorth | Self::ParkingBaySouth),
        }
    }

    /// Check if a charger can be placed adjacent to this tile
    pub fn can_have_charger(&self) -> bool {
        self.is_parking()
    }

    /// Get the charger pad offset for this parking bay orientation
    /// Returns (dx, dy) where the charger pad should be placed relative to the bay
    pub fn charger_offset(&self) -> Option<(i32, i32)> {
        match self {
            TileContent::CamperBay | TileContent::QuarryBay | TileContent::SledBay => Some((-1, 0)),
            TileContent::BoatSlip | TileContent::ParkingBayNorth => Some((0, -1)), // Charger below
            TileContent::ParkingBaySouth => Some((0, 1)),                          // Charger above
            _ => None,
        }
    }

    /// Check if this is electrical infrastructure
    pub fn is_electrical(&self) -> bool {
        matches!(
            self,
            TileContent::TransformerPad
                | TileContent::TransformerOccupied
                | TileContent::SolarPad
                | TileContent::SolarOccupied
                | TileContent::BatteryPad
                | TileContent::BatteryOccupied
        )
    }

    /// Check if this is an amenity building
    pub fn is_amenity(&self) -> bool {
        matches!(
            self,
            TileContent::AmenityWifiRestrooms
                | TileContent::AmenityLoungeSnacks
                | TileContent::AmenityRestaurant
                | TileContent::AmenityDriverRestLounge
                | TileContent::AmenityOccupied
        )
    }

    /// Check if this is an anchor tile (primary tile of a multi-tile structure)
    pub fn is_anchor(&self) -> bool {
        matches!(
            self,
            TileContent::TransformerPad
                | TileContent::SolarPad
                | TileContent::BatteryPad
                | TileContent::SecurityPad
                | TileContent::DumpsterPad
                | TileContent::AmenityWifiRestrooms
                | TileContent::AmenityLoungeSnacks
                | TileContent::AmenityRestaurant
                | TileContent::AmenityDriverRestLounge
        )
    }

    /// Check if this is an occupied tile (non-anchor tile of a multi-tile structure)
    pub fn is_occupied(&self) -> bool {
        matches!(
            self,
            TileContent::TransformerOccupied
                | TileContent::SolarOccupied
                | TileContent::BatteryOccupied
                | TileContent::SecurityOccupied
                | TileContent::DumpsterOccupied
                | TileContent::AmenityOccupied
        )
    }

    /// Get the structure size for anchor tiles
    pub fn structure_size(&self) -> Option<StructureSize> {
        match self {
            TileContent::TransformerPad => Some(StructureSize::TwoByTwo),
            TileContent::SolarPad => Some(StructureSize::ThreeByTwo),
            TileContent::BatteryPad => Some(StructureSize::TwoByTwo),
            TileContent::SecurityPad => Some(StructureSize::TwoByTwo),
            TileContent::DumpsterPad => Some(StructureSize::TwoByTwo),
            TileContent::AmenityWifiRestrooms => Some(StructureSize::ThreeByThree),
            TileContent::AmenityLoungeSnacks => Some(StructureSize::FourByFour),
            TileContent::AmenityRestaurant => Some(StructureSize::FiveByFour),
            TileContent::AmenityDriverRestLounge => Some(StructureSize::ThreeByThree),
            _ => None,
        }
    }

    /// Get the corresponding occupied tile type for an anchor
    pub fn occupied_variant(&self) -> Option<TileContent> {
        match self {
            TileContent::TransformerPad => Some(TileContent::TransformerOccupied),
            TileContent::SolarPad => Some(TileContent::SolarOccupied),
            TileContent::BatteryPad => Some(TileContent::BatteryOccupied),
            TileContent::SecurityPad => Some(TileContent::SecurityOccupied),
            TileContent::DumpsterPad => Some(TileContent::DumpsterOccupied),
            TileContent::AmenityWifiRestrooms
            | TileContent::AmenityLoungeSnacks
            | TileContent::AmenityRestaurant
            | TileContent::AmenityDriverRestLounge => Some(TileContent::AmenityOccupied),
            _ => None,
        }
    }
}

/// A single tile in the grid
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Tile {
    /// What's on this tile
    pub content: TileContent,
    /// Entity spawned for this tile's visual (if any)
    #[serde(skip)]
    pub visual_entity: Option<Entity>,
    /// Entity of the charger placed here (if ChargerPad)
    #[serde(skip)]
    pub charger_entity: Option<Entity>,
    /// Charger type if this is a charger pad
    pub charger_type: Option<ChargerPadType>,
    /// Surface under a charger or RF booster. Selling the equipment
    /// restores the original ground and preserves the tile's lock.
    // Saves keep the original name. Some recent ones used the new one.
    #[serde(rename = "charger_surface", alias = "covered_surface")]
    pub covered_surface: Option<TileContent>,
    /// Whether this tile is locked (cannot be sold)
    pub is_locked: bool,
    /// For occupied tiles, points to the anchor tile position
    pub anchor_pos: Option<(i32, i32)>,
    /// On ParkingBay: points to linked ChargerPad position
    pub linked_charger_pad: Option<(i32, i32)>,
    /// On ChargerPad: points to linked ParkingBay position
    pub linked_parking_bay: Option<(i32, i32)>,
}

impl Default for Tile {
    fn default() -> Self {
        Self {
            content: TileContent::Empty,
            visual_entity: None,
            charger_entity: None,
            charger_type: None,
            covered_surface: None,
            is_locked: false,
            anchor_pos: None,
            linked_charger_pad: None,
            linked_parking_bay: None,
        }
    }
}

/// Result of a sell operation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SellResult {
    /// Sold a photovoltaic canopy overlay.
    SoldPhotovoltaicCanopy(usize),
    /// Sold a charger from a parking bay (bay remains)
    SoldCharger(ChargerPadType),
    /// Sold equipment entirely
    SoldEquipment(TileContent),
}

/// Type of charger on a pad
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ChargerPadType {
    L2,
    DCFC50,  // 50kW budget DCFC
    DCFC100, // 100kW DCFC with built-in video ads
    DCFC150, // 150kW standard DCFC
    DCFC350, // 350kW premium DCFC
    MCS1000, // 1 MW, one suspended lead
    L2Nacs,
    DCFC100Nacs,
    DCFC150Nacs,
    DCFC150Mixed,
    DCFC350Nacs,
    DCFC350Mixed,
}

impl ChargerPadType {
    /// A pad stores its purchased wiring so routing also works while the
    /// corresponding entity is being rebuilt after loading a company.
    pub fn cabinet(self) -> Self {
        use ChargerPadType::*;
        match self {
            L2Nacs => L2,
            DCFC100Nacs => DCFC100,
            DCFC150Nacs | DCFC150Mixed => DCFC150,
            DCFC350Nacs | DCFC350Mixed => DCFC350,
            base => base,
        }
    }

    pub fn accepts_port(self, port: crate::driver::VehiclePort) -> bool {
        self.lead_set()
            .matching(port, self.to_charger_type())
            .is_some()
    }

    /// Get the rated power in kW for this charger type
    pub fn power_kw(&self) -> f32 {
        match self {
            Self::L2 | Self::L2Nacs => 11.5,
            ChargerPadType::DCFC50 => 50.0,
            Self::DCFC100 | Self::DCFC100Nacs => 100.0,
            Self::DCFC150 | Self::DCFC150Nacs | Self::DCFC150Mixed => 150.0,
            Self::DCFC350 | Self::DCFC350Nacs | Self::DCFC350Mixed => 350.0,
            ChargerPadType::MCS1000 => 1000.0,
        }
    }

    /// Check if this is a DCFC (DC Fast Charger) type
    pub fn is_dcfc(&self) -> bool {
        !matches!(self, Self::L2 | Self::L2Nacs)
    }

    pub fn lead_set(self) -> crate::charger::LeadSet {
        use crate::charger::{ConnectorStandard::*, LeadSet};
        match self {
            Self::L2 => LeadSet::single(J1772),
            Self::DCFC100 => LeadSet::single(Ccs1),
            Self::DCFC50 | Self::DCFC150 | Self::DCFC350 => LeadSet::dual(Ccs1, Ccs1),
            Self::MCS1000 => LeadSet::single(Mcs),
            Self::L2Nacs | Self::DCFC100Nacs => LeadSet::single(Nacs),
            Self::DCFC150Nacs | Self::DCFC350Nacs => LeadSet::dual(Nacs, Nacs),
            Self::DCFC150Mixed | Self::DCFC350Mixed => LeadSet::dual(Ccs1, Nacs),
        }
    }

    pub fn accepts_vehicle(self, vehicle: VehicleType) -> bool {
        self.lead_set().accepts(vehicle, self.to_charger_type())
    }

    /// Check if this charger type has built-in video ads
    pub fn has_built_in_video_ads(&self) -> bool {
        matches!(self.cabinet(), ChargerPadType::DCFC100)
    }

    pub fn tier(self) -> crate::charger::ChargerTier {
        use crate::charger::ChargerTier;
        match self.cabinet() {
            Self::DCFC50 => ChargerTier::Value,
            Self::DCFC350 | Self::MCS1000 => ChargerTier::Premium,
            _ => ChargerTier::Standard,
        }
    }

    /// Convert to the runtime ChargerType enum
    pub fn to_charger_type(&self) -> crate::charger::ChargerType {
        if self.is_dcfc() {
            crate::charger::ChargerType::DcFast
        } else {
            crate::charger::ChargerType::AcLevel2
        }
    }
}

/// Orientation of a charger row covered by a photovoltaic canopy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum CanopyOrientation {
    /// Charger pads are above the parking bays (`ParkingBaySouth`).
    ChargersNorthOfBay,
    /// Charger pads are below the parking bays (`ParkingBayNorth`).
    ChargersSouthOfBay,
}

impl CanopyOrientation {
    pub fn from_bay_content(content: TileContent) -> Option<Self> {
        match content {
            TileContent::ParkingBaySouth => Some(Self::ChargersNorthOfBay),
            TileContent::ParkingBayNorth => Some(Self::ChargersSouthOfBay),
            _ => None,
        }
    }
}

/// Overlay placement for a charger-mounted photovoltaic canopy.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PhotovoltaicCanopyPlacement {
    /// Parking bay covered by the canopy.
    pub anchor_bay_pos: (i32, i32),
    /// Parking bays under the canopy.
    pub covered_bay_positions: Vec<(i32, i32)>,
    /// Charger pads paired with the covered bays.
    pub covered_charger_positions: Vec<(i32, i32)>,
    /// Charger row orientation used for placement and rendering.
    pub orientation: CanopyOrientation,
    /// Number of covered chargers/bays.
    pub span_chargers: usize,
    /// Installed peak capacity contributed to the site's solar total.
    pub installed_kw_peak: f32,
}

impl PhotovoltaicCanopyPlacement {
    pub fn matches_interaction_tile(&self, pos: (i32, i32)) -> bool {
        self.covered_bay_positions.contains(&pos)
            || self.covered_charger_positions.contains(&pos)
            || self.covers_tile(pos)
    }

    pub fn covers_tile(&self, pos: (i32, i32)) -> bool {
        let tile_center = SiteGrid::grid_to_world(pos.0, pos.1);
        let tile_half_extent = Vec2::splat(TILE_SIZE * 0.5);
        let tile_bounds = Rect {
            min: tile_center - tile_half_extent,
            max: tile_center + tile_half_extent,
        };
        rects_overlap(self.sprite_world_bounds(), tile_bounds)
    }

    pub fn footprint_anchor(&self) -> (i32, i32) {
        match self.orientation {
            CanopyOrientation::ChargersNorthOfBay => self.anchor_bay_pos,
            CanopyOrientation::ChargersSouthOfBay => {
                (self.anchor_bay_pos.0, self.anchor_bay_pos.1 - 1)
            }
        }
    }

    pub fn footprint_dimensions(&self) -> (i32, i32) {
        (self.span_chargers as i32, 2)
    }

    pub fn sprite_bottom_center_world(&self) -> Vec2 {
        self.covered_charger_positions
            .first()
            .map(|&(x, y)| SiteGrid::grid_to_world(x, y))
            .unwrap_or_else(|| {
                let (anchor_x, anchor_y) = self.footprint_anchor();
                let (width_tiles, height_tiles) = self.footprint_dimensions();
                SiteGrid::footprint_center(anchor_x, anchor_y, width_tiles, height_tiles)
            })
            + Vec2::new(0.0, canopy_vertical_offset(self.orientation))
    }

    pub fn sprite_world_size(&self) -> Vec2 {
        CANOPY_SIZE
    }

    pub fn sprite_scale_sign(&self) -> Vec2 {
        Vec2::new(1.0, canopy_y_scale_sign(self.orientation))
    }

    pub fn sprite_world_bounds(&self) -> Rect {
        let size = self.sprite_world_size();
        let bottom_center = self.sprite_bottom_center_world();
        if self.sprite_scale_sign().y >= 0.0 {
            Rect {
                min: Vec2::new(bottom_center.x - size.x * 0.5, bottom_center.y),
                max: Vec2::new(bottom_center.x + size.x * 0.5, bottom_center.y + size.y),
            }
        } else {
            Rect {
                min: Vec2::new(bottom_center.x - size.x * 0.5, bottom_center.y - size.y),
                max: Vec2::new(bottom_center.x + size.x * 0.5, bottom_center.y),
            }
        }
    }

    pub fn overlaps_canopy(&self, other: &PhotovoltaicCanopyPlacement) -> bool {
        rects_overlap(self.sprite_world_bounds(), other.sprite_world_bounds())
    }
}

fn canopy_y_scale_sign(orientation: CanopyOrientation) -> f32 {
    match orientation {
        CanopyOrientation::ChargersNorthOfBay => 1.0,
        CanopyOrientation::ChargersSouthOfBay => -1.0,
    }
}

fn canopy_vertical_offset(orientation: CanopyOrientation) -> f32 {
    match orientation {
        CanopyOrientation::ChargersNorthOfBay => -TILE_SIZE * 0.5,
        CanopyOrientation::ChargersSouthOfBay => TILE_SIZE * 0.5,
    }
}

fn rects_overlap(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

/// Validation result for opening the station
#[derive(Debug, Clone)]
pub struct OpenValidation {
    pub can_open: bool,
    pub issues: Vec<String>,
}

impl OpenValidation {
    pub fn valid() -> Self {
        Self {
            can_open: true,
            issues: Vec::new(),
        }
    }

    pub fn invalid(issues: Vec<String>) -> Self {
        Self {
            can_open: false,
            issues,
        }
    }
}

/// The site grid resource
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SiteGrid {
    /// Grid width in tiles (set from TMX map or default 16)
    pub width: i32,
    /// Grid height in tiles (set from TMX map or default 12)
    pub height: i32,
    /// Tiles indexed by (x, y) grid coordinates
    #[serde(with = "tile_rows")]
    tiles: HashMap<(i32, i32), Tile>,
    /// All placed transformers (supports multiple)
    pub transformers: Vec<TransformerPlacement>,
    /// Survives scrapping a failed unit, changing days and reloading the lot.
    #[serde(default, skip_serializing_if = "is_default")]
    transformer_replacements_due: usize,
    /// Entry tile position
    pub entry_pos: (i32, i32),
    /// Exit tile position
    pub exit_pos: (i32, i32),
    /// Marked pull-offs for customers waiting for a charger. Older and
    /// generated maps without markings use the nearest available lot tile.
    pub waiting_spaces: Vec<(i32, i32)>,
    /// Monotonic revision counter - increments on any grid mutation.
    /// Systems track their last processed revision to detect changes.
    pub revision: u64,
    /// Solar array positions (anchor tiles, bottom-left of 3x2)
    pub solar_positions: Vec<(i32, i32)>,
    /// Battery storage positions (anchor tiles, bottom-left of 2x2)
    pub battery_positions: Vec<(i32, i32)>,
    /// Security system positions (anchor tiles, bottom-left of 2x2)
    pub security_system_positions: Vec<(i32, i32)>,
    /// Amenity building positions and types (unlimited per site, effects stack)
    pub amenities: Vec<(i32, i32, AmenityType)>,
    /// Charger-mounted photovoltaic canopy overlays.
    pub photovoltaic_canopies: Vec<PhotovoltaicCanopyPlacement>,
    /// Total installed solar capacity (kW)
    pub total_solar_kw: f32,
    /// Total installed battery capacity (kWh)
    pub total_battery_kwh: f32,
    /// Total installed battery power (kW)
    pub total_battery_kw: f32,
}

// JSON objects cannot have coordinate pairs as keys. Keep the wire order
// stable across processes so identical lots compress and compare well.
mod tile_rows {
    use super::{HashMap, Tile};
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    type Tiles = HashMap<(i32, i32), Tile>;
    pub(super) fn serialize<S: Serializer>(tiles: &Tiles, s: S) -> Result<S::Ok, S::Error> {
        let mut ordered: Vec<_> = tiles.iter().collect();
        ordered.sort_unstable_by_key(|&(&(x, y), _)| (y, x));
        s.collect_seq(ordered)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Tiles, D::Error> {
        let rows = Vec::<((i32, i32), Tile)>::deserialize(d)?;
        let count = rows.len();
        let tiles: Tiles = rows.into_iter().collect();
        if tiles.len() != count {
            return Err(D::Error::custom("duplicate grid square"));
        }
        Ok(tiles)
    }
}

impl Default for SiteGrid {
    fn default() -> Self {
        Self::new(GRID_WIDTH, GRID_HEIGHT)
    }
}

impl SiteGrid {
    /// Create a new grid with the given dimensions, pre-filled with grass and a road along the top.
    pub fn new(width: i32, height: i32) -> Self {
        let road_y = height - 1;

        let drive_lane = if road_y > 0 { road_y - 1 } else { road_y };

        let mut grid = Self {
            width,
            height,
            tiles: HashMap::new(),
            transformers: Vec::new(),
            transformer_replacements_due: 0,
            entry_pos: (0, drive_lane),
            exit_pos: (width - 1, drive_lane),
            waiting_spaces: Vec::new(),
            revision: 1,
            solar_positions: Vec::new(),
            battery_positions: Vec::new(),
            security_system_positions: Vec::new(),
            amenities: Vec::new(),
            photovoltaic_canopies: Vec::new(),
            total_solar_kw: 0.0,
            total_battery_kwh: 0.0,
            total_battery_kw: 0.0,
        };

        for x in 0..width {
            for y in 0..height {
                grid.tiles.insert(
                    (x, y),
                    Tile {
                        content: TileContent::Grass,
                        ..default()
                    },
                );
            }
        }

        // Upper road row (center-line side)
        for x in 0..width {
            grid.set_tile_content(x, road_y, TileContent::Road);
        }

        // Lower road row (driving lane) with entry/exit on the right side
        if road_y > 0 {
            for x in 0..width {
                grid.set_tile_content(x, drive_lane, TileContent::Road);
            }
        }

        grid.set_tile_content(grid.entry_pos.0, grid.entry_pos.1, TileContent::Entry);
        grid.set_tile_content(grid.exit_pos.0, grid.exit_pos.1, TileContent::Exit);

        grid
    }

    /// Convert grid coordinates to world position (center of tile)
    pub fn grid_to_world(grid_x: i32, grid_y: i32) -> Vec2 {
        crate::site::grid_to_world(grid_x, grid_y)
    }

    /// Convert anchor grid coordinates to world position (center of multi-tile structure)
    pub fn multi_tile_center(anchor_x: i32, anchor_y: i32, size: StructureSize) -> Vec2 {
        let (width, height) = size.dimensions();
        Self::footprint_center(anchor_x, anchor_y, width, height)
    }

    /// Convert an arbitrary rectangular footprint to its world-space center.
    pub fn footprint_center(anchor_x: i32, anchor_y: i32, width: i32, height: i32) -> Vec2 {
        Vec2::new(
            GRID_OFFSET_X + (anchor_x as f32 + width as f32 / 2.0) * TILE_SIZE,
            GRID_OFFSET_Y + (anchor_y as f32 + height as f32 / 2.0) * TILE_SIZE,
        )
    }

    /// Convert world position to grid coordinates
    pub fn world_to_grid(world_pos: Vec2) -> (i32, i32) {
        crate::site::world_to_grid(world_pos)
    }

    /// Check if grid coordinates are valid for this grid's dimensions
    pub fn is_valid(&self, x: i32, y: i32) -> bool {
        (0..self.width).contains(&x) && (0..self.height).contains(&y)
    }

    /// Mark the grid as changed by incrementing the revision counter.
    /// Systems that derive state from the grid track their last processed revision
    /// and only run when revision changes, eliminating race conditions.
    pub fn mark_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Register each failure once, even when a fire burns for many ticks.
    pub fn record_transformer_failure(&mut self, (x, y): (i32, i32)) {
        if let Some(pad) = self.get_transformer_at_mut(x, y)
            && !pad.failed
        {
            pad.failed = true;
            self.transformer_replacements_due += 1;
        }
    }

    /// Every failed unit must be removed and replaced. A new installation
    /// can precede scrapping, and need not use the same footprint or rating.
    pub fn transformer_outage(&self) -> bool {
        self.transformer_replacements_due > 0 || self.transformers.iter().any(|pad| pad.failed)
    }

    /// Check if any transformer is placed on the grid
    pub fn has_transformer(&self) -> bool {
        !self.transformers.is_empty()
    }

    /// Get total transformer capacity (sum of all kVA ratings)
    pub fn total_transformer_capacity(&self) -> f32 {
        // An empty f32 sum is -0.0, which leaks into capacity readouts.
        self.transformers.iter().fold(0., |total, t| total + t.kva)
    }

    /// Get transformer count
    pub fn transformer_count(&self) -> usize {
        self.transformers.len()
    }

    /// Find transformer by position
    pub fn get_transformer_at(&self, x: i32, y: i32) -> Option<&TransformerPlacement> {
        self.transformers.iter().find(|t| t.pos == (x, y))
    }

    /// Find transformer by position (mutable)
    pub fn get_transformer_at_mut(&mut self, x: i32, y: i32) -> Option<&mut TransformerPlacement> {
        self.transformers.iter_mut().find(|t| t.pos == (x, y))
    }

    /// Check if a multi-tile footprint fits entirely within the grid
    pub fn is_valid_footprint(&self, anchor_x: i32, anchor_y: i32, size: StructureSize) -> bool {
        let (width, height) = size.dimensions();
        self.is_valid(anchor_x, anchor_y)
            && self.is_valid(anchor_x + width - 1, anchor_y + height - 1)
    }

    /// Get all tile positions for a multi-tile structure
    pub fn get_footprint_tiles(
        anchor_x: i32,
        anchor_y: i32,
        size: StructureSize,
    ) -> impl Iterator<Item = (i32, i32)> {
        let (width, height) = size.dimensions();
        (0..width).flat_map(move |dx| (0..height).map(move |dy| (anchor_x + dx, anchor_y + dy)))
    }

    /// Check if all tiles in a footprint can be placed on (are grass/empty and not locked)
    pub fn can_place_footprint(
        &self,
        anchor_x: i32,
        anchor_y: i32,
        size: StructureSize,
    ) -> Result<(), String> {
        if !self.is_valid_footprint(anchor_x, anchor_y, size) {
            return Err("Structure doesn't fit within grid bounds".to_string());
        }

        for (x, y) in Self::get_footprint_tiles(anchor_x, anchor_y, size) {
            let content = self.get_content(x, y);

            // Check for locked tiles
            if let Some(tile) = self.get_tile(x, y)
                && tile.is_locked
            {
                return Err(format!("Tile at ({x}, {y}) is locked"));
            }

            // Check for valid placement surface
            if !matches!(content, TileContent::Grass | TileContent::Empty) {
                return Err(format!(
                    "Tile at ({x}, {y}) is not empty (contains {content:?})"
                ));
            }
        }

        Ok(())
    }

    /// Size and occupied tiles come from the same anchor as the preview.
    fn place_multi_tile(
        &mut self,
        anchor_x: i32,
        anchor_y: i32,
        anchor_content: TileContent,
    ) -> Result<(), String> {
        let size = anchor_content
            .structure_size()
            .ok_or("Missing structure size")?;
        let occupied_content = anchor_content
            .occupied_variant()
            .ok_or("Missing structure footprint")?;
        self.can_place_footprint(anchor_x, anchor_y, size)?;
        for (i, (x, y)) in Self::get_footprint_tiles(anchor_x, anchor_y, size).enumerate() {
            if i == 0 {
                // First tile is the anchor
                self.set_tile_content(x, y, anchor_content);
            } else {
                // Other tiles are occupied and point back to anchor
                self.set_tile_content(x, y, occupied_content);
                if let Some(tile) = self.get_tile_mut(x, y) {
                    tile.anchor_pos = Some((anchor_x, anchor_y));
                }
            }
        }
        Ok(())
    }

    /// Remove a multi-tile structure by its anchor position
    fn remove_multi_tile(&mut self, anchor_x: i32, anchor_y: i32, size: StructureSize) {
        for (x, y) in Self::get_footprint_tiles(anchor_x, anchor_y, size) {
            if let Some(tile) = self.get_tile_mut(x, y) {
                tile.content = TileContent::Grass;
                tile.anchor_pos = None;
            }
        }
        self.mark_changed();
    }

    /// Find the anchor position for a tile (returns self if anchor, or stored anchor_pos)
    pub fn find_anchor(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let tile = self.get_tile(x, y)?;
        if tile.content.is_anchor() {
            Some((x, y))
        } else if tile.content.is_occupied() {
            tile.anchor_pos
        } else {
            None
        }
    }

    /// Get tile at coordinates
    pub fn get_tile(&self, x: i32, y: i32) -> Option<&Tile> {
        self.tiles.get(&(x, y))
    }

    /// Get mutable tile at coordinates
    pub fn get_tile_mut(&mut self, x: i32, y: i32) -> Option<&mut Tile> {
        self.tiles.get_mut(&(x, y))
    }

    /// Get tile content at coordinates
    pub fn get_content(&self, x: i32, y: i32) -> TileContent {
        self.tiles
            .get(&(x, y))
            .map(|t| t.content)
            .unwrap_or(TileContent::Empty)
    }

    /// Their staff keep an eye on the chargers.
    pub fn restaurants(&self) -> usize {
        self.amenities
            .iter()
            .filter(|a| a.2 == AmenityType::Restaurant)
            .count()
    }

    /// Count how many tiles have the given content type.
    pub fn count_content(&self, target: TileContent) -> u32 {
        self.tiles.values().filter(|t| t.content == target).count() as u32
    }

    /// Set tile content (low-level, doesn't check rules)
    /// Creates the tile if it doesn't exist.
    pub fn set_tile_content(&mut self, x: i32, y: i32, content: TileContent) {
        self.tiles
            .entry((x, y))
            .and_modify(|tile| tile.content = content)
            .or_insert_with(|| Tile {
                content,
                ..Default::default()
            });
        self.mark_changed();
    }

    /// Check if a tile can be placed at this location (single-tile items only)
    pub fn can_place(&self, x: i32, y: i32, content: TileContent) -> Result<(), String> {
        if !self.is_valid(x, y) {
            return Err("Outside grid bounds".to_string());
        }

        // Check if tile is locked
        if let Some(tile) = self.get_tile(x, y)
            && tile.is_locked
        {
            return Err("This tile is locked".to_string());
        }

        let current = self.get_content(x, y);

        // Can't place on entry/exit
        if matches!(current, TileContent::Entry | TileContent::Exit) {
            return Err("Can't build on entry/exit".to_string());
        }

        match content {
            TileContent::Road => {
                // Roads can replace grass or empty
                if !matches!(current, TileContent::Grass | TileContent::Empty) {
                    return Err("Can only place road on grass".to_string());
                }
            }
            TileContent::Lot => {
                // Lot surface can replace grass or empty
                if !matches!(current, TileContent::Grass | TileContent::Empty) {
                    return Err("Can only place lot surface on grass".to_string());
                }
            }
            TileContent::ParkingBayNorth | TileContent::ParkingBaySouth => {
                // Parking bays need adjacent driveable tile (road or lot)
                if !matches!(
                    current,
                    TileContent::Grass | TileContent::Empty | TileContent::Lot
                ) {
                    return Err("Can only place parking bay on grass or lot".to_string());
                }
                if !self.has_adjacent_road(x, y) {
                    return Err("Parking bay needs adjacent road or lot".to_string());
                }
            }
            TileContent::ChargerPad => {
                // Chargers go on parking bays (we'll handle this specially)
                // Actually chargers are placed as entities near bays, not on tiles
                return Err("Use place_charger() for chargers".to_string());
            }
            // Multi-tile structures - use place_* methods instead
            TileContent::TransformerPad => {
                return Err("Use place_transformer() for transformers".to_string());
            }
            TileContent::SolarPad => {
                return Err("Use place_solar() for solar arrays".to_string());
            }
            TileContent::BatteryPad => {
                return Err("Use place_battery() for batteries".to_string());
            }
            TileContent::SecurityPad => {
                return Err("Use place_security_system() for security systems".to_string());
            }
            TileContent::AmenityWifiRestrooms
            | TileContent::AmenityLoungeSnacks
            | TileContent::AmenityRestaurant
            | TileContent::AmenityDriverRestLounge => {
                return Err("Use place_amenity() for amenity buildings".to_string());
            }
            _ => {}
        }

        Ok(())
    }

    /// Check if there's an adjacent road tile
    pub fn has_adjacent_road(&self, x: i32, y: i32) -> bool {
        let neighbors = [(0, 1), (0, -1), (1, 0), (-1, 0)];
        for (dx, dy) in neighbors {
            let content = self.get_content(x + dx, y + dy);
            if content.is_driveable() {
                return true;
            }
        }
        false
    }

    /// Place a road tile
    pub fn place_road(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.can_place(x, y, TileContent::Road)?;
        self.set_tile_content(x, y, TileContent::Road);
        Ok(())
    }

    /// Place a lot surface tile (internal driveway / parking area)
    pub fn place_lot(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.can_place(x, y, TileContent::Lot)?;
        self.set_tile_content(x, y, TileContent::Lot);
        Ok(())
    }

    /// Fill a rectangular area with lot surface (ignoring errors for already-placed tiles)
    pub fn fill_lot_area(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);

        for x in min_x..=max_x {
            for y in min_y..=max_y {
                let content = self.get_content(x, y);
                // Only fill grass/empty tiles
                if matches!(content, TileContent::Grass | TileContent::Empty) {
                    self.set_tile_content(x, y, TileContent::Lot);
                }
            }
        }
    }

    /// Place a parking bay (defaults to south-facing, car enters from north)
    pub fn place_parking_bay(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.can_place(x, y, TileContent::ParkingBaySouth)?;
        self.set_tile_content(x, y, TileContent::ParkingBaySouth);
        Ok(())
    }

    /// Place a transformer (2x2 tiles, anchor at bottom-left)
    /// Multiple transformers are allowed - their capacity is summed
    pub fn place_transformer(&mut self, x: i32, y: i32, kva: f32) -> Result<(), String> {
        if !kva.is_finite() || kva <= 0. {
            return Err("Transformer rating must be positive".into());
        }
        self.place_multi_tile(x, y, TileContent::TransformerPad)?;
        self.transformers.push(TransformerPlacement {
            pos: (x, y),
            kva,
            failed: false,
            entity: None,
        });
        self.transformer_replacements_due = self.transformer_replacements_due.saturating_sub(1);
        Ok(())
    }

    /// Place a solar array (3x2 tiles, 25 kW per array)
    pub fn place_solar(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.place_multi_tile(x, y, TileContent::SolarPad)?;
        self.solar_positions.push((x, y));
        self.total_solar_kw += GROUND_SOLAR_ARRAY_KW_PEAK;
        Ok(())
    }

    /// Place a battery storage unit (2x2 tiles, 200 kWh / 100 kW per unit)
    pub fn place_battery(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.place_multi_tile(x, y, TileContent::BatteryPad)?;
        self.battery_positions.push((x, y));
        self.total_battery_kwh += BATTERY_UNIT_KWH;
        self.total_battery_kw += BATTERY_UNIT_KW;
        Ok(())
    }

    /// Place a security system (2x2 tiles)
    pub fn place_security_system(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.place_multi_tile(x, y, TileContent::SecurityPad)?;
        self.security_system_positions.push((x, y));
        Ok(())
    }

    /// Check if this site has at least one security system installed
    pub fn has_security_system(&self) -> bool {
        !self.security_system_positions.is_empty()
    }

    /// Number of security systems installed on this site
    pub fn security_system_count(&self) -> usize {
        self.security_system_positions.len()
    }

    /// Place an amenity building (size depends on type, unlimited per site)
    pub fn place_amenity(
        &mut self,
        x: i32,
        y: i32,
        amenity_type: AmenityType,
    ) -> Result<(), String> {
        self.place_multi_tile(x, y, amenity_type.tile_content())?;
        self.amenities.push((x, y, amenity_type));
        Ok(())
    }

    /// Resolve a free bay from the pad clicked by the player. Preview and
    /// construction both use the same checks, including occupancy at both ends.
    pub fn charger_bay_for_pad(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if !self.is_valid(x, y) {
            return None;
        }
        [(x, y - 1), (x, y + 1), (x + 1, y)]
            .into_iter()
            .find(|&(bx, by)| self.free_charger_pad(bx, by) == Ok((x, y)))
    }

    pub fn free_charger_pad(&self, bay_x: i32, bay_y: i32) -> Result<(i32, i32), &'static str> {
        if !self.is_valid(bay_x, bay_y) {
            return Err("Parking bay is out of bounds");
        }
        let bay = self
            .get_tile(bay_x, bay_y)
            .ok_or("Parking bay is out of bounds")?;
        let (dx, dy) = bay
            .content
            .charger_offset()
            .ok_or("Charger must be placed on a parking bay")?;
        if bay.linked_charger_pad.is_some() {
            return Err("This bay already has a charger");
        }
        let pos = (bay_x + dx, bay_y + dy);
        if !self.is_valid(pos.0, pos.1) {
            return Err("Charger position is out of bounds");
        }
        let pad = self
            .tiles
            .get(&pos)
            .ok_or("Charger position is out of bounds")?;
        // Two facing bays can point at the same pad. Only one may claim it.
        if pad.charger_type.is_some() || pad.linked_parking_bay.is_some() {
            return Err("This pad already has a charger");
        }
        if !matches!(
            pad.content,
            TileContent::ChargerPad
                | TileContent::Lot
                | TileContent::Grass
                | TileContent::Empty
                | TileContent::WheelStop
        ) {
            return Err("Cannot place a charger on this surface");
        }
        Ok(pos)
    }

    pub fn accepts_charger(&self, bay: (i32, i32), model: ChargerPadType) -> bool {
        match self.get_content(bay.0, bay.1) {
            TileContent::SledBay => model.accepts_vehicle(VehicleType::Snowmobile),
            TileContent::QuarryBay => model.accepts_vehicle(VehicleType::HaulTruck),
            TileContent::BoatSlip | TileContent::CamperBay => {
                model.accepts_vehicle(VehicleType::CamperVan)
            }
            _ => true,
        }
    }

    /// Install a charger on the pad indicated by the parking bay's orientation.
    pub fn place_charger(
        &mut self,
        bay_x: i32,
        bay_y: i32,
        charger_type: ChargerPadType,
    ) -> Result<(), String> {
        let pos = self.free_charger_pad(bay_x, bay_y)?;
        if !self.accepts_charger((bay_x, bay_y), charger_type) {
            return Err(if charger_type == ChargerPadType::MCS1000 {
                "MCS needs a road or quarry bay"
            } else {
                "This bay needs a compatible connector"
            }
            .to_string());
        }
        let pad = self.tiles.get_mut(&pos).expect("validated pad");
        pad.covered_surface = Some(pad.content);
        pad.content = TileContent::ChargerPad;
        pad.charger_type = Some(charger_type);
        pad.linked_parking_bay = Some((bay_x, bay_y));

        let bay = self
            .get_tile_mut(bay_x, bay_y)
            .expect("validated parking bay");
        bay.linked_charger_pad = Some(pos);
        self.mark_changed();
        Ok(())
    }

    /// Resolve the installed equipment selected via its pad or bay. Empty
    /// service islands have no hardware to sell, even if they are unlocked.
    pub(crate) fn installed_charger(&self, x: i32, y: i32) -> Option<((i32, i32), ChargerPadType)> {
        let tile = self.get_tile(x, y)?;
        if tile.content == TileContent::ChargerPad {
            return Some(((x, y), tile.charger_type?));
        }
        if !tile.content.is_parking() {
            return None;
        }
        let pos = tile.linked_charger_pad?;
        let pad = self.tiles.get(&pos)?;
        if pad.content != TileContent::ChargerPad || pad.linked_parking_bay != Some((x, y)) {
            return None;
        }
        Some((pos, pad.charger_type?))
    }

    /// Check whether a parking bay is already covered by a photovoltaic canopy.
    pub fn canopy_at_bay(&self, bay_x: i32, bay_y: i32) -> Option<&PhotovoltaicCanopyPlacement> {
        self.photovoltaic_canopies
            .iter()
            .find(|canopy| canopy.covered_bay_positions.contains(&(bay_x, bay_y)))
    }

    /// Check whether any photovoltaic canopy covers the given tile.
    pub fn canopy_covering_tile(&self, x: i32, y: i32) -> Option<&PhotovoltaicCanopyPlacement> {
        self.photovoltaic_canopies
            .iter()
            .find(|canopy| canopy.matches_interaction_tile((x, y)))
    }

    /// Check whether a charger pad is protected by a photovoltaic canopy.
    pub fn canopy_at_charger_pad(
        &self,
        pad_x: i32,
        pad_y: i32,
    ) -> Option<&PhotovoltaicCanopyPlacement> {
        self.photovoltaic_canopies
            .iter()
            .find(|canopy| canopy.covered_charger_positions.contains(&(pad_x, pad_y)))
    }

    /// Check whether the given bay or charger pad has photovoltaic canopy protection.
    pub fn is_charger_or_bay_protected_by_canopy(&self, x: i32, y: i32) -> bool {
        match self.get_tile(x, y) {
            Some(tile) if tile.content == TileContent::ChargerPad => {
                self.canopy_at_charger_pad(x, y).is_some()
            }
            Some(tile) if tile.content.is_parking() => tile
                .linked_charger_pad
                .is_some_and(|(pad_x, pad_y)| self.canopy_at_charger_pad(pad_x, pad_y).is_some()),
            _ => false,
        }
    }

    /// Count how many installed chargers are protected by photovoltaic canopies.
    pub fn protected_charger_count(&self) -> usize {
        self.photovoltaic_canopies
            .iter()
            .map(|canopy| canopy.covered_charger_positions.len())
            .sum()
    }

    /// Compute a single-charger photovoltaic canopy placement for the clicked charger or bay.
    pub fn preview_photovoltaic_canopy_at(
        &self,
        x: i32,
        y: i32,
    ) -> Result<PhotovoltaicCanopyPlacement, String> {
        let (bay_x, bay_y) = match self.get_content(x, y) {
            TileContent::ParkingBayNorth | TileContent::ParkingBaySouth => {
                let tile = self
                    .get_tile(x, y)
                    .ok_or_else(|| "Parking bay is missing tile data".to_string())?;
                if tile.linked_charger_pad.is_none() {
                    return Err("Photovoltaic canopy must cover an installed charger".to_string());
                }
                (x, y)
            }
            TileContent::ChargerPad => {
                let tile = self
                    .get_tile(x, y)
                    .ok_or_else(|| "Charger pad is missing tile data".to_string())?;
                tile.linked_parking_bay.ok_or_else(|| {
                    "Photovoltaic canopy must cover an installed charger".to_string()
                })?
            }
            _ => return Err("Photovoltaic canopy must be placed on a charger row".to_string()),
        };

        let bay_tile = self
            .get_tile(bay_x, bay_y)
            .ok_or_else(|| "Parking bay is missing tile data".to_string())?;
        let orientation =
            CanopyOrientation::from_bay_content(bay_tile.content).ok_or_else(|| {
                "Photovoltaic canopy must cover a parking bay with a charger".to_string()
            })?;

        let charger_pos = bay_tile
            .linked_charger_pad
            .ok_or_else(|| "Photovoltaic canopy must cover installed chargers".to_string())?;

        let candidate = PhotovoltaicCanopyPlacement {
            anchor_bay_pos: (bay_x, bay_y),
            covered_bay_positions: vec![(bay_x, bay_y)],
            covered_charger_positions: vec![charger_pos],
            orientation,
            span_chargers: 1,
            installed_kw_peak: PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER,
        };

        if self.canopy_at_bay(bay_x, bay_y).is_some() {
            return Err("This charger is already covered by a photovoltaic canopy".to_string());
        }

        if self
            .photovoltaic_canopies
            .iter()
            .any(|existing| candidate.overlaps_canopy(existing))
        {
            return Err("This canopy would overlap an existing photovoltaic canopy".to_string());
        }

        Ok(candidate)
    }

    /// Place a photovoltaic canopy above the clicked charger/bay pair.
    pub fn place_photovoltaic_canopy(
        &mut self,
        x: i32,
        y: i32,
    ) -> Result<PhotovoltaicCanopyPlacement, String> {
        let canopy = self.preview_photovoltaic_canopy_at(x, y)?;
        self.total_solar_kw += canopy.installed_kw_peak;
        self.photovoltaic_canopies.push(canopy.clone());
        self.mark_changed();
        Ok(canopy)
    }

    fn remove_photovoltaic_canopy_at(
        &mut self,
        x: i32,
        y: i32,
    ) -> Option<PhotovoltaicCanopyPlacement> {
        let idx = self
            .photovoltaic_canopies
            .iter()
            .position(|canopy| canopy.matches_interaction_tile((x, y)))?;
        let canopy = self.photovoltaic_canopies.remove(idx);
        self.total_solar_kw = (self.total_solar_kw - canopy.installed_kw_peak).max(0.0);
        self.mark_changed();
        Some(canopy)
    }

    /// Locking a tile invalidates build and sell previews just like construction.
    fn set_locked(&mut self, x: i32, y: i32, locked: bool) {
        if let Some(tile) = self.get_tile_mut(x, y)
            && tile.is_locked != locked
        {
            tile.is_locked = locked;
            self.mark_changed();
        }
    }

    pub fn lock_tile(&mut self, x: i32, y: i32) {
        self.set_locked(x, y, true);
    }

    pub fn unlock_tile(&mut self, x: i32, y: i32) {
        self.set_locked(x, y, false);
    }

    /// Check if a tile is locked
    pub fn is_tile_locked(&self, x: i32, y: i32) -> bool {
        self.get_tile(x, y).map(|t| t.is_locked).unwrap_or(false)
    }

    /// Get all parking bays with chargers
    pub fn get_charger_bays(&self) -> Vec<(i32, i32, ChargerPadType)> {
        self.tiles
            .iter()
            .filter_map(|(&(x, y), tile)| {
                if !tile.content.is_parking() {
                    return None;
                }
                let (_, model) = self.installed_charger(x, y)?;
                Some((x, y, model))
            })
            .collect()
    }

    // Only the authored spine meeting each edge is a gate. A sled can
    // enter on the lower trail and leave on the upper return trail.
    fn access_point(&self, kind: VehicleType, road: (i32, i32)) -> (i32, i32) {
        let surface = match kind {
            VehicleType::Speedboat => TileContent::Fairway,
            VehicleType::Snowmobile => TileContent::SnowTrail,
            _ => return road,
        };
        (0..self.height)
            .find(|&y| self.get_content(road.0, y) == surface)
            .map_or(road, |y| (road.0, y))
    }

    pub fn vehicle_entry(&self, kind: VehicleType) -> (i32, i32) {
        self.access_point(kind, self.entry_pos)
    }

    pub fn vehicle_exit(&self, kind: VehicleType) -> (i32, i32) {
        self.access_point(kind, self.exit_pos)
    }

    /// Get all road tiles (for pathfinding)
    pub fn get_road_tiles(&self) -> Vec<(i32, i32)> {
        let mut roads = Vec::new();
        for ((x, y), tile) in &self.tiles {
            if tile.content.is_driveable() {
                roads.push((*x, *y));
            }
        }
        roads
    }

    /// Get all parking bays
    pub fn get_parking_bays(&self) -> Vec<(i32, i32)> {
        let mut bays = Vec::new();
        for ((x, y), tile) in &self.tiles {
            if tile.content.is_parking() {
                bays.push((*x, *y));
            }
        }
        bays
    }

    /// Find a driveable tile near the charging area for a vehicle to wait on.
    ///
    /// Use dedicated waiting spaces on authored sites. Once they're all
    /// taken, the next driver continues along the road, keeping the exit
    /// and the short aisle between opposing charger rows clear.
    ///
    /// Otherwise BFS outward from `charger_bay_positions` (only bays with
    /// linked chargers). Returns the best candidate by priority:
    /// `Lot` > other driveable > `Road`.
    /// Tiles in `occupied_waiting` or `occupied_bays` are excluded.
    pub fn find_waiting_tile(
        &self,
        occupied_waiting: &[(i32, i32)],
        occupied_bays: &[(i32, i32)],
        charger_bay_positions: &[(i32, i32)],
    ) -> Option<(i32, i32)> {
        use std::collections::{HashSet, VecDeque};

        if charger_bay_positions.is_empty() {
            return None;
        }
        if !self.waiting_spaces.is_empty() {
            let (bx, by) = charger_bay_positions[0];
            let bay = self.get_content(bx, by);
            return self.waiting_spaces.iter().copied().find(|&(x, y)| {
                let tile = self.get_content(x, y);
                tile.is_driveable()
                    && (tile == TileContent::Fairway) == (bay == TileContent::BoatSlip)
                    && (tile == TileContent::SnowTrail) == (bay == TileContent::SledBay)
                    && !occupied_waiting.contains(&(x, y))
                    && !occupied_bays.contains(&(x, y))
            });
        }

        const MAX_DEPTH: u32 = 5;
        const CARDINAL: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

        let occupied_set: HashSet<(i32, i32)> = occupied_waiting
            .iter()
            .chain(occupied_bays.iter())
            .copied()
            .collect();

        let mut visited: HashSet<(i32, i32)> = HashSet::new();
        let mut queue: VecDeque<((i32, i32), u32)> = VecDeque::new();

        // Seed BFS only from parking bays that have linked chargers
        for &(x, y) in charger_bay_positions {
            visited.insert((x, y));
            queue.push_back(((x, y), 0));
        }

        // Sort seeds for deterministic BFS order across runs
        let mut seeds: Vec<_> = queue.drain(..).collect();
        seeds.sort_by_key(|&((x, y), _)| (x, y));
        queue.extend(seeds);

        let mut lot_candidate: Option<(i32, i32)> = None;
        let mut other_candidate: Option<(i32, i32)> = None;
        let mut road_candidate: Option<(i32, i32)> = None;

        while let Some(((x, y), depth)) = queue.pop_front() {
            if depth >= MAX_DEPTH {
                continue;
            }

            for (dx, dy) in CARDINAL {
                let nx = x + dx;
                let ny = y + dy;

                if !self.is_valid(nx, ny) || !visited.insert((nx, ny)) {
                    continue;
                }

                if occupied_set.contains(&(nx, ny)) {
                    queue.push_back(((nx, ny), depth + 1));
                    continue;
                }

                let content = self.get_content(nx, ny);

                if content == TileContent::Lot && lot_candidate.is_none() {
                    lot_candidate = Some((nx, ny));
                } else if content.is_driveable()
                    && !content.is_parking()
                    && !content.is_public_road()
                    && other_candidate.is_none()
                {
                    other_candidate = Some((nx, ny));
                } else if content == TileContent::Road && road_candidate.is_none() {
                    road_candidate = Some((nx, ny));
                }

                if lot_candidate.is_some() {
                    return lot_candidate;
                }

                queue.push_back(((nx, ny), depth + 1));
            }
        }

        lot_candidate.or(other_candidate).or(road_candidate)
    }

    /// Validate if station can open
    pub fn validate_for_open(&self) -> OpenValidation {
        let mut issues = Vec::new();

        // Must have at least 1 charger
        let charger_bays = self.get_charger_bays();
        if charger_bays.is_empty() {
            issues.push("Need at least 1 charger".to_string());
        }

        // Transformer only required for DCFC chargers
        // L2 chargers use split-phase 240V which is ubiquitous in North America
        let has_dcfc = charger_bays.iter().any(|(_, _, ct)| ct.is_dcfc());
        if self.transformer_outage() {
            issues.push("Replace failed transformers to restore power".into());
        } else if has_dcfc && !self.has_transformer() {
            issues.push("Need a transformer for DCFC chargers".to_string());
        }

        // Each charger bay must be reachable from entry
        // (simplified: just check there's a road path exists)
        if !self.has_road_from_entry() {
            issues.push("Need road connected to entry".to_string());
        }

        if issues.is_empty() {
            OpenValidation::valid()
        } else {
            OpenValidation::invalid(issues)
        }
    }

    /// Check if there's a road path from entry
    fn has_road_from_entry(&self) -> bool {
        // Simple check: is entry adjacent to at least one road?
        let (ex, ey) = self.entry_pos;
        self.has_adjacent_road(ex, ey) || self.get_content(ex + 1, ey).is_driveable()
    }

    /// Iterator over all tiles
    pub fn iter_tiles(&self) -> impl Iterator<Item = ((i32, i32), &Tile)> {
        self.tiles.iter().map(|((x, y), tile)| ((*x, *y), tile))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Create a test grid with a south-facing parking bay at (5, 5) for charger placement tests.
    fn create_test_grid_with_parking_bay() -> SiteGrid {
        let mut grid = SiteGrid::default();
        // Set up a south-facing parking bay at (5, 5) and a Lot tile above it at (5, 6)
        // South-facing means car enters from north, charger goes at y+1
        grid.set_tile_content(5, 5, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 6, TileContent::Lot);
        // Reset revision to known value for testing
        grid.revision = 1;
        grid
    }

    fn create_test_grid_with_charger_row() -> SiteGrid {
        let mut grid = SiteGrid::default();
        for x in 4..=6 {
            grid.set_tile_content(x, 5, TileContent::ParkingBaySouth);
            grid.set_tile_content(x, 6, TileContent::Lot);
            grid.place_charger(x, 5, ChargerPadType::DCFC150)
                .expect("row charger should place");
        }
        grid.revision = 1;
        grid
    }

    #[test]
    fn restoring_an_ac_lot_requires_replacing_each_failed_transformer() {
        let mut grid = create_test_grid_with_parking_bay();
        grid.place_charger(5, 5, ChargerPadType::L2).unwrap();
        assert!(grid.validate_for_open().can_open);
        grid.place_transformer(1, 1, 500.).unwrap();
        grid.place_transformer(4, 1, 500.).unwrap();
        grid.place_transformer(7, 1, 500.).unwrap();
        grid.record_transformer_failure((1, 1));
        grid.record_transformer_failure((1, 1));
        grid.record_transformer_failure((4, 1));
        grid.sell(1, 1).unwrap();
        grid.sell(4, 1).unwrap();
        let mut grid: SiteGrid =
            serde_json::from_str(&serde_json::to_string(&grid).unwrap()).unwrap();
        assert!(grid.transformer_outage());
        assert!(!grid.validate_for_open().can_open);
        assert!(grid.place_transformer(7, 1, 500.).is_err());
        grid.place_transformer(1, 1, 500.).unwrap();
        assert!(grid.transformer_outage());
        grid.place_transformer(10, 1, 1000.).unwrap();
        assert!(!grid.transformer_outage());
        assert!(grid.validate_for_open().can_open);
        grid.sell(10, 1).unwrap();
        assert!(!grid.transformer_outage());
    }

    #[test]
    fn place_charger_creates_charger_pad() {
        let mut grid = create_test_grid_with_parking_bay();

        // Place charger on the parking bay at (5, 5)
        let result = grid.place_charger(5, 5, ChargerPadType::DCFC150);
        assert!(result.is_ok(), "place_charger should succeed");

        // Verify ChargerPad was created at (5, 6) - one tile above the bay
        let pad_tile = grid.get_tile(5, 6).expect("Pad tile should exist");
        assert_eq!(pad_tile.content, TileContent::ChargerPad);
        assert_eq!(pad_tile.charger_type, Some(ChargerPadType::DCFC150));
    }

    #[test]
    fn place_charger_links_bay_and_pad() {
        let mut grid = create_test_grid_with_parking_bay();

        grid.place_charger(5, 5, ChargerPadType::L2).unwrap();

        // Verify bidirectional linking
        let bay_tile = grid.get_tile(5, 5).expect("Bay tile should exist");
        assert_eq!(bay_tile.linked_charger_pad, Some((5, 6)));

        let pad_tile = grid.get_tile(5, 6).expect("Pad tile should exist");
        assert_eq!(pad_tile.linked_parking_bay, Some((5, 5)));
    }

    #[test]
    fn place_charger_increments_revision() {
        let mut grid = create_test_grid_with_parking_bay();
        let initial_revision = grid.revision;

        grid.place_charger(5, 5, ChargerPadType::DCFC50).unwrap();

        assert!(
            grid.revision > initial_revision,
            "Revision should increment after place_charger"
        );
    }

    #[test]
    fn place_charger_fails_on_non_parking_bay() {
        let mut grid = SiteGrid::default();
        grid.set_tile_content(5, 5, TileContent::Grass);
        grid.set_tile_content(5, 6, TileContent::Lot);

        let result = grid.place_charger(5, 5, ChargerPadType::L2);
        assert!(result.is_err(), "Should fail when not on parking bay");
    }

    #[test]
    fn place_charger_fails_if_bay_already_has_charger() {
        let mut grid = create_test_grid_with_parking_bay();

        // Place first charger
        grid.place_charger(5, 5, ChargerPadType::L2).unwrap();

        // Try to place another charger on same bay
        let result = grid.place_charger(5, 5, ChargerPadType::DCFC150);
        assert!(result.is_err(), "Should fail if bay already has charger");
    }

    #[test]
    fn sell_charger_increments_revision() {
        let mut grid = create_test_grid_with_parking_bay();
        grid.place_charger(5, 5, ChargerPadType::L2).unwrap();

        let revision_before_sell = grid.revision;
        let result = grid.sell(5, 6); // Sell the ChargerPad at (5, 6)

        assert!(result.is_ok(), "Selling charger should succeed");
        assert!(
            grid.revision > revision_before_sell,
            "Revision should increment after sell"
        );
    }

    #[test]
    fn an_empty_service_pad_is_unsellable_and_remains_buildable() {
        for locked in [false, true] {
            let mut grid = create_test_grid_with_parking_bay();
            grid.set_tile_content(5, 6, TileContent::ChargerPad);
            if locked {
                grid.lock_tile(5, 6);
            }
            let before = grid.revision;
            assert!(grid.sell(5, 6).is_err());
            assert!(grid.sell(5, 5).is_err());
            assert_eq!(grid.revision, before);
            assert_eq!(grid.get_content(5, 6), TileContent::ChargerPad);
            assert_eq!(grid.is_tile_locked(5, 6), locked);
            assert_eq!(grid.charger_bay_for_pad(5, 6), Some((5, 5)));
        }
    }

    #[test]
    fn booster_sale_restores_buildable_ground_and_locked_pavement() {
        for (surface, locked) in [
            (TileContent::Lot, true),
            (TileContent::Lot, false),
            (TileContent::Grass, false),
            (TileContent::Empty, false),
        ] {
            let mut grid = SiteGrid::new(16, 12);
            grid.set_tile_content(2, 3, surface);
            if locked {
                grid.lock_tile(2, 3);
            }
            let revision = grid.revision;
            assert!(grid.can_place_booster(2, 3));
            grid.install(2, 3, Equipment::Booster).unwrap();
            assert_eq!(grid.get_content(2, 3), TileContent::BoosterPad);
            assert!(!grid.can_place_booster(2, 3));
            assert!(grid.install(2, 3, Equipment::Booster).is_err());
            assert_eq!(
                grid.remove_equipment(2, 3).unwrap().equipment,
                Equipment::Booster
            );
            assert_eq!(grid.get_content(2, 3), surface);
            assert_eq!(grid.is_tile_locked(2, 3), locked);
            assert_eq!(grid.get_tile(2, 3).unwrap().covered_surface, None);
            assert_eq!(grid.revision, revision + 2);
        }
    }

    #[test]
    fn a_covered_surface_loads_under_both_saved_names() {
        let mut saved = serde_json::to_value(Tile {
            covered_surface: Some(TileContent::Grass),
            ..Tile::default()
        })
        .unwrap();
        let surface = saved["charger_surface"].take();
        saved.as_object_mut().unwrap().remove("charger_surface");
        for name in ["charger_surface", "covered_surface"] {
            let mut tile = saved.clone();
            tile[name] = surface.clone();
            let tile: Tile = serde_json::from_value(tile).unwrap();
            assert_eq!(tile.covered_surface, Some(TileContent::Grass), "{name}");
        }
    }

    #[test]
    fn boosters_leave_bays_charger_pads_and_reserved_ground_free() {
        let mut grid = create_test_grid_with_parking_bay();
        grid.set_tile_content(5, 6, TileContent::Grass);
        grid.set_tile_content(2, 3, TileContent::Grass);
        grid.lock_tile(2, 3);
        grid.set_tile_content(3, 3, TileContent::Road);
        grid.set_tile_content(4, 3, TileContent::OpenWater);
        grid.set_tile_content(5, 3, TileContent::Lot);
        grid.waiting_spaces.push((5, 3));
        let revision = grid.revision;
        for (x, y) in [
            (-1, 0),
            (5, 5),
            (5, 6),
            (2, 3),
            (3, 3),
            (4, 3),
            (5, 3),
            grid.entry_pos,
            grid.exit_pos,
        ] {
            assert!(!grid.can_place_booster(x, y), "{x}, {y}");
            assert!(grid.install(x, y, Equipment::Booster).is_err());
        }
        assert_eq!(grid.revision, revision);
        grid.place_charger(5, 5, ChargerPadType::L2).unwrap();
    }

    #[test]
    fn selling_by_bay_or_pad_restores_the_original_ground_and_lock() {
        for surface in [
            TileContent::ChargerPad,
            TileContent::WheelStop,
            TileContent::Lot,
            TileContent::Grass,
            TileContent::Empty,
        ] {
            for locked in [false, true] {
                let mut grid = create_test_grid_with_parking_bay();
                grid.set_tile_content(5, 6, surface);
                grid.lock_tile(5, 5);
                if locked {
                    grid.lock_tile(5, 6);
                }
                let can_build = grid.can_place_footprint(5, 6, StructureSize::Single);
                let visual = Entity::from_bits(42);
                grid.get_tile_mut(5, 6).unwrap().visual_entity = Some(visual);

                for y in [5, 6] {
                    let kind = ChargerPadType::DCFC150;
                    grid.place_charger(5, 5, kind).unwrap();
                    grid.get_tile_mut(5, 6).unwrap().charger_entity = Some(Entity::from_bits(7));
                    assert_eq!(grid.charger_bay_for_pad(5, 6), None);
                    let revision = grid.revision;
                    assert_eq!(grid.sell(5, y), Ok(SellResult::SoldCharger(kind)));
                    assert_eq!(grid.revision, revision + 1);
                    let bay = grid.get_tile(5, 5).unwrap();
                    assert_eq!(bay.content, TileContent::ParkingBaySouth);
                    assert!(bay.is_locked);
                    assert_eq!(bay.linked_charger_pad, None);
                    let pad = grid.get_tile(5, 6).unwrap();
                    assert_eq!(pad.content, surface);
                    assert_eq!(pad.is_locked, locked);
                    assert_eq!(pad.visual_entity, Some(visual));
                    assert_eq!(pad.charger_type, None);
                    assert_eq!(pad.charger_entity, None);
                    assert_eq!(pad.linked_parking_bay, None);
                    assert_eq!(pad.covered_surface, None);
                    assert_eq!(
                        grid.can_place_footprint(5, 6, StructureSize::Single),
                        can_build
                    );
                    assert_eq!(grid.charger_bay_for_pad(5, 6), Some((5, 5)));
                }
            }
        }
    }

    #[test]
    fn facing_bays_cannot_overwrite_each_others_charger() {
        let mut grid = create_test_grid_with_parking_bay();
        grid.set_tile_content(5, 7, TileContent::ParkingBayNorth);
        grid.place_charger(5, 7, ChargerPadType::L2).unwrap();
        let revision = grid.revision;
        assert!(grid.place_charger(5, 5, ChargerPadType::DCFC50).is_err());
        assert_eq!(grid.revision, revision);
        assert_eq!(grid.charger_bay_for_pad(5, 6), None);
        assert_eq!(grid.get_charger_bays(), [(5, 7, ChargerPadType::L2)]);
        assert_eq!(
            grid.sell(5, 7),
            Ok(SellResult::SoldCharger(ChargerPadType::L2))
        );
        grid.place_charger(5, 5, ChargerPadType::DCFC50).unwrap();
    }

    #[test]
    fn set_tile_content_increments_revision() {
        let mut grid = SiteGrid::default();
        let initial_revision = grid.revision;

        grid.set_tile_content(3, 3, TileContent::Road);

        assert!(
            grid.revision > initial_revision,
            "Revision should increment after set_tile_content"
        );
    }

    #[test]
    fn find_waiting_tile_prefers_lot() {
        let mut grid = SiteGrid::default();
        // Road row at y=4
        for x in 0..6 {
            grid.set_tile_content(x, 4, TileContent::Road);
        }
        // Lot tiles adjacent to bays
        grid.set_tile_content(2, 3, TileContent::Lot);
        grid.set_tile_content(3, 3, TileContent::Lot);
        grid.set_tile_content(4, 3, TileContent::Lot);
        // Parking bay with charger
        grid.set_tile_content(3, 2, TileContent::ParkingBaySouth);
        if let Some(tile) = grid.get_tile_mut(3, 2) {
            tile.linked_charger_pad = Some((3, 3));
        }

        let bays = vec![(3, 2)];
        let result = grid.find_waiting_tile(&[], &[], &bays);
        assert!(result.is_some(), "Should find a waiting tile");
        let (rx, ry) = result.unwrap();
        let content = grid.get_content(rx, ry);
        assert_eq!(content, TileContent::Lot, "Should prefer Lot tiles");
    }

    #[test]
    fn find_waiting_tile_skips_occupied() {
        let mut grid = SiteGrid::default();
        grid.set_tile_content(3, 3, TileContent::Lot);
        grid.set_tile_content(4, 3, TileContent::Lot);
        grid.set_tile_content(3, 2, TileContent::ParkingBaySouth);

        let bays = vec![(3, 2)];
        // Occupy the closest lot tile
        let occupied_waiting = vec![(3, 3)];
        let result = grid.find_waiting_tile(&occupied_waiting, &[], &bays);
        // Should return the other lot tile
        assert_eq!(result, Some((4, 3)));
    }

    #[test]
    fn find_waiting_tile_returns_none_on_empty_grid() {
        let grid = SiteGrid::default();
        assert_eq!(grid.find_waiting_tile(&[], &[], &[]), None);
    }

    #[test]
    fn find_waiting_tile_ignores_bays_without_chargers() {
        let mut grid = SiteGrid::default();

        // Upper row: parking bay at (4,8) with a charger (equipped)
        grid.set_tile_content(3, 8, TileContent::Lot);
        grid.set_tile_content(4, 8, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 8, TileContent::Lot);

        // Lower row: parking bay at (4,4) with NO charger linked
        grid.set_tile_content(3, 4, TileContent::Lot);
        grid.set_tile_content(4, 4, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 4, TileContent::Lot);

        // Lot filler between rows so BFS could reach both if seeded from all bays
        for y in 5..8 {
            grid.set_tile_content(4, y, TileContent::Lot);
        }

        // Only the upper bay has a charger
        let equipped_bays = vec![(4, 8)];
        let result = grid.find_waiting_tile(&[], &[], &equipped_bays);

        assert!(result.is_some(), "Should find a waiting tile");
        let (_, ry) = result.unwrap();
        assert!(
            ry >= 7,
            "Waiting tile should be near the equipped upper row (y >= 7), got y={ry}"
        );
    }

    #[test]
    fn preview_photovoltaic_canopy_targets_single_charger() {
        let grid = create_test_grid_with_charger_row();

        let preview = grid
            .preview_photovoltaic_canopy_at(5, 6)
            .expect("canopy preview should succeed");

        assert_eq!(preview.anchor_bay_pos, (5, 5));
        assert_eq!(preview.span_chargers, 1);
        assert_eq!(preview.covered_bay_positions, vec![(5, 5)]);
        assert_eq!(preview.covered_charger_positions, vec![(5, 6)]);
        assert_eq!(
            preview.installed_kw_peak,
            PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER
        );
    }

    #[test]
    fn preview_photovoltaic_canopy_rejects_tiles_without_chargers() {
        let mut grid = SiteGrid::default();
        grid.set_tile_content(5, 5, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 6, TileContent::Lot);

        let result = grid.preview_photovoltaic_canopy_at(5, 5);
        assert!(
            result.is_err(),
            "Preview should fail without an installed charger"
        );
    }

    #[test]
    fn preview_photovoltaic_canopy_rejects_overlap() {
        let mut grid = create_test_grid_with_charger_row();
        grid.place_photovoltaic_canopy(5, 6)
            .expect("first canopy placement should succeed");

        let result = grid.preview_photovoltaic_canopy_at(5, 6);
        assert!(
            result.is_err(),
            "Preview should fail on an already covered charger"
        );
    }

    #[test]
    fn preview_photovoltaic_canopy_rejects_overlapping_opposite_orientation_canopies() {
        let mut grid = SiteGrid::default();
        grid.set_tile_content(5, 5, TileContent::ParkingBaySouth);
        grid.set_tile_content(5, 6, TileContent::Lot);
        grid.place_charger(5, 5, ChargerPadType::DCFC150)
            .expect("south-facing charger should place");

        grid.set_tile_content(5, 8, TileContent::ParkingBayNorth);
        grid.set_tile_content(5, 7, TileContent::Lot);
        grid.place_charger(5, 8, ChargerPadType::DCFC150)
            .expect("north-facing charger should place");

        grid.place_photovoltaic_canopy(5, 6)
            .expect("first canopy placement should succeed");

        let result = grid.preview_photovoltaic_canopy_at(5, 7);
        assert!(
            result.is_err(),
            "Canopy preview should fail when the visual canopy areas overlap"
        );
    }

    #[test]
    fn photovoltaic_canopy_updates_solar_capacity_on_place_and_sell() {
        let mut grid = create_test_grid_with_charger_row();

        let canopy = grid
            .place_photovoltaic_canopy(5, 6)
            .expect("canopy placement should succeed");
        assert_eq!(grid.total_solar_kw, canopy.installed_kw_peak);

        let sold = grid.sell(5, 5).expect("selling canopy should succeed");
        assert_eq!(sold, SellResult::SoldPhotovoltaicCanopy(1));
        assert_eq!(grid.total_solar_kw, 0.0);
    }

    #[test]
    fn photovoltaic_canopy_marks_linked_bay_and_pad_as_protected() {
        let mut grid = create_test_grid_with_charger_row();
        grid.place_photovoltaic_canopy(5, 6)
            .expect("canopy placement should succeed");

        assert!(grid.is_charger_or_bay_protected_by_canopy(5, 5));
        assert!(grid.is_charger_or_bay_protected_by_canopy(5, 6));
        assert!(!grid.is_charger_or_bay_protected_by_canopy(4, 5));
        assert!(!grid.is_charger_or_bay_protected_by_canopy(4, 6));
    }

    #[test]
    fn protected_charger_count_matches_placed_canopies() {
        let mut grid = create_test_grid_with_charger_row();
        assert_eq!(grid.protected_charger_count(), 0);

        grid.place_photovoltaic_canopy(4, 6)
            .expect("first canopy placement should succeed");
        grid.place_photovoltaic_canopy(6, 6)
            .expect("second canopy placement should succeed");

        assert_eq!(grid.protected_charger_count(), 2);
    }

    #[test]
    fn apac_surface_driveability_matches_intended_semantics() {
        assert!(!TileContent::Grass.is_driveable());
        assert!(!TileContent::Planter.is_driveable());
        assert!(TileContent::Concrete.is_driveable());
    }
}
