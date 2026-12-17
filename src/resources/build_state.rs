//! Build mode state and resources

use super::site_grid::{
    AmenityType, BATTERY_UNIT_KWH, ChargerPadType, GROUND_SOLAR_ARRAY_KW_PEAK,
    PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER, StructureSize, TileContent,
};
use bevy::prelude::*;

/// Tool types available in build mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BuildTool {
    #[default]
    Select,
    Road,
    ParkingBay,
    ChargerL2,
    ChargerDCFC50,      // 50kW budget DCFC
    ChargerDCFC100,     // 100kW DCFC with built-in video ads
    ChargerDCFC150,     // 150kW standard DCFC
    ChargerDCFC350,     // 350kW premium DCFC
    ChargerMCS1000,     // 1 MW heavy-duty dispenser
    Transformer100kVA,  // 100 kVA transformer (small sites)
    Transformer500kVA,  // 500 kVA transformer
    Transformer1000kVA, // 1000 kVA transformer
    Transformer2500kVA, // 2500 kVA transformer
    SolarCanopy,
    PhotovoltaicCanopy,
    BatteryStorage,
    SecuritySystem,          // Lot-wide security system (2x2)
    RfBooster,               // RF signal booster (1x1)
    AmenityWifiRestrooms,    // Level 1 amenity
    AmenityLoungeSnacks,     // Level 2 amenity
    AmenityRestaurant,       // Level 3 amenity
    AmenityDriverRestLounge, // Driver Rest Lounge (gig-worker dormitory)
    Sell,
}

/// Hardware shared by the catalog, the placement rules and both sale paths.
/// Keep this derived from the selected tool or installed hardware, out of saves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Equipment {
    Charger(ChargerPadType),
    Transformer(f32),
    Solar,
    Canopy,
    Battery,
    Security,
    Booster,
    Amenity(AmenityType),
}

impl Equipment {
    /// Reverse lookup is only needed when valuing installed hardware. Custom
    /// scenario equipment without a catalog entry has no purchase to refund.
    pub(crate) fn catalog_cost(self) -> i32 {
        let base = match self {
            Self::Charger(model) => Self::Charger(model.cabinet()),
            other => other,
        };
        BuildTool::all_placeables()
            .iter()
            .find(|tool| tool.equipment() == Some(base))
            .map_or(0, BuildTool::cost)
    }

    pub(crate) fn anchor(self) -> Option<TileContent> {
        match self {
            Self::Transformer(_) => Some(TileContent::TransformerPad),
            Self::Solar => Some(TileContent::SolarPad),
            Self::Battery => Some(TileContent::BatteryPad),
            Self::Security => Some(TileContent::SecurityPad),
            Self::Amenity(kind) => Some(kind.tile_content()),
            Self::Booster => Some(TileContent::BoosterPad),
            Self::Charger(_) | Self::Canopy => None,
        }
    }
}

impl BuildTool {
    pub fn display_name(&self) -> &'static str {
        match self {
            BuildTool::Select => "Select",
            BuildTool::Road => "Road",
            BuildTool::ParkingBay => "Parking Bay",
            BuildTool::ChargerL2 => "L2 (11.5kW)",
            BuildTool::ChargerDCFC50 => "DC 50kW",
            BuildTool::ChargerDCFC100 => "DC 100kW +Ads",
            BuildTool::ChargerDCFC150 => "DC 150kW",
            BuildTool::ChargerDCFC350 => "DC 350kW",
            BuildTool::ChargerMCS1000 => "MCS 1 MW",
            BuildTool::Transformer100kVA => "Transformer 100kVA",
            BuildTool::Transformer500kVA => "Transformer 500kVA",
            BuildTool::Transformer1000kVA => "Transformer 1000kVA",
            BuildTool::Transformer2500kVA => "Transformer 2500kVA",
            BuildTool::SolarCanopy => "Solar 25kW",
            BuildTool::PhotovoltaicCanopy => "PV Canopy 6kW",
            BuildTool::BatteryStorage => "Battery 200kWh",
            BuildTool::SecuritySystem => "Security System",
            BuildTool::RfBooster => "RF Booster",
            BuildTool::AmenityWifiRestrooms => "WiFi+Restrooms",
            BuildTool::AmenityLoungeSnacks => "Lounge+Snacks",
            BuildTool::AmenityRestaurant => "Restaurant",
            BuildTool::AmenityDriverRestLounge => "Driver Rest",
            BuildTool::Sell => "Sell",
        }
    }

    // Every real tool has one model and one base price. The two legacy
    // construction tools still have costs, but cannot be placed by players.
    fn catalog_entry(&self) -> (Option<Equipment>, i32) {
        use Equipment::*;
        match self {
            Self::Select | Self::Sell => (None, 0),
            Self::Road => (None, 50),
            Self::ParkingBay => (None, 100),
            Self::ChargerL2 => (Some(Charger(ChargerPadType::L2)), 3_000),
            Self::ChargerDCFC50 => (Some(Charger(ChargerPadType::DCFC50)), 40_000),
            Self::ChargerDCFC100 => (Some(Charger(ChargerPadType::DCFC100)), 60_000),
            Self::ChargerDCFC150 => (Some(Charger(ChargerPadType::DCFC150)), 80_000),
            Self::ChargerDCFC350 => (Some(Charger(ChargerPadType::DCFC350)), 150_000),
            Self::ChargerMCS1000 => (Some(Charger(ChargerPadType::MCS1000)), 300_000),
            Self::Transformer100kVA => (Some(Transformer(100.)), 25_000),
            Self::Transformer500kVA => (Some(Transformer(500.)), 50_000),
            Self::Transformer1000kVA => (Some(Transformer(1000.)), 80_000),
            Self::Transformer2500kVA => (Some(Transformer(2500.)), 175_000),
            Self::SolarCanopy => (Some(Solar), 24_000),
            Self::PhotovoltaicCanopy => (Some(Canopy), 18_000),
            Self::BatteryStorage => (Some(Battery), 50_000),
            Self::SecuritySystem => (Some(Security), 80_000),
            Self::RfBooster => (Some(Booster), 25_000),
            Self::AmenityWifiRestrooms => (Some(Amenity(AmenityType::WifiRestrooms)), 15_000),
            Self::AmenityLoungeSnacks => (Some(Amenity(AmenityType::LoungeSnacks)), 50_000),
            Self::AmenityRestaurant => (Some(Amenity(AmenityType::Restaurant)), 150_000),
            Self::AmenityDriverRestLounge => (Some(Amenity(AmenityType::DriverRestLounge)), 25_000),
        }
    }

    pub(crate) fn equipment(&self) -> Option<Equipment> {
        self.catalog_entry().0
    }

    pub fn cost(&self) -> i32 {
        self.catalog_entry().1
    }

    pub fn charger_model(&self) -> Option<ChargerPadType> {
        match self.equipment()? {
            Equipment::Charger(model) => Some(model),
            _ => None,
        }
    }

    /// Capacity provided by this equipment
    pub fn capacity_info(&self) -> Option<(f32, &'static str)> {
        match self.equipment()? {
            Equipment::Charger(model) if model.is_dcfc() => Some((model.power_kw(), "kW")),
            Equipment::Transformer(kva) => Some((kva, "kVA")),
            Equipment::Solar => Some((GROUND_SOLAR_ARRAY_KW_PEAK, "kW")),
            Equipment::Canopy => Some((PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER, "kW")),
            Equipment::Battery => Some((BATTERY_UNIT_KWH, "kWh")),
            _ => None,
        }
    }

    /// Context beyond the price and per-building effects on an amenity card.
    pub fn description(&self) -> Option<&'static str> {
        Some(match self.amenity_type()? {
            AmenityType::WifiRestrooms => {
                "Drivers get a restroom break and free Wi-Fi. Each hotspot adds a little radio noise."
            }
            AmenityType::LoungeSnacks => {
                "Coffee, snacks and seating keep drivers comfortable. The lounge adds radio noise that RF boosters can offset."
            }
            AmenityType::Restaurant => {
                "Staff help prevent and report faults. Dining equipment adds radio noise, so check the station signal."
            }
            AmenityType::DriverRestLounge => {
                "A quiet place to sleep between trips. It slows patience loss without adding radio noise."
            }
        })
    }

    pub fn is_transformer(&self) -> bool {
        self.transformer_kva().is_some()
    }

    pub fn transformer_kva(&self) -> Option<f32> {
        match self.equipment()? {
            Equipment::Transformer(kva) => Some(kva),
            _ => None,
        }
    }

    /// Player-purchasable equipment, excluding selection, sale and terrain.
    pub fn all_placeables() -> &'static [BuildTool] {
        &[
            BuildTool::ChargerL2,
            BuildTool::ChargerDCFC50,
            BuildTool::ChargerDCFC100,
            BuildTool::ChargerDCFC150,
            BuildTool::ChargerDCFC350,
            BuildTool::ChargerMCS1000,
            BuildTool::Transformer100kVA,
            BuildTool::Transformer500kVA,
            BuildTool::Transformer1000kVA,
            BuildTool::Transformer2500kVA,
            BuildTool::SolarCanopy,
            BuildTool::PhotovoltaicCanopy,
            BuildTool::BatteryStorage,
            BuildTool::SecuritySystem,
            BuildTool::RfBooster,
            BuildTool::AmenityWifiRestrooms,
            BuildTool::AmenityLoungeSnacks,
            BuildTool::AmenityRestaurant,
            BuildTool::AmenityDriverRestLounge,
        ]
    }

    pub fn is_dcfc(&self) -> bool {
        self.charger_model().is_some_and(|model| model.is_dcfc())
    }

    pub fn amenity_type(&self) -> Option<AmenityType> {
        match self.equipment()? {
            Equipment::Amenity(amenity) => Some(amenity),
            _ => None,
        }
    }

    pub fn is_amenity(&self) -> bool {
        self.amenity_type().is_some()
    }

    pub fn structure_size(&self) -> Option<StructureSize> {
        self.equipment()?.anchor()?.structure_size()
    }

    /// Get the structure size for all tools (including single-tile items)
    pub fn footprint_size(&self) -> StructureSize {
        self.structure_size().unwrap_or(StructureSize::Single)
    }

    pub fn is_charger(&self) -> bool {
        self.charger_model().is_some()
    }

    /// Cost for a photovoltaic canopy spanning the given number of chargers.
    pub fn canopy_cost_for_span(span_chargers: usize) -> i32 {
        Self::PhotovoltaicCanopy.cost() * span_chargers.max(1) as i32
    }

    /// Peak capacity for a photovoltaic canopy spanning the given number of chargers.
    pub fn canopy_capacity_for_span(span_chargers: usize) -> f32 {
        span_chargers.max(1) as f32 * PHOTOVOLTAIC_CANOPY_KW_PER_CHARGER
    }
}

/// Current build mode state
#[derive(Resource, Debug, Clone)]
pub struct BuildState {
    /// Whether the day has started (simulation/time is running).
    /// Building is allowed regardless of this flag.
    pub is_open: bool,
    /// Currently selected build tool
    pub selected_tool: BuildTool,
    /// Whether we're in drag-placement mode
    pub is_dragging: bool,
    /// Last placed tile (to avoid double-placing while dragging)
    pub last_placed_tile: Option<(i32, i32)>,
}

impl Default for BuildState {
    fn default() -> Self {
        Self {
            is_open: false,
            selected_tool: BuildTool::ChargerL2,
            is_dragging: false,
            last_placed_tile: None,
        }
    }
}

impl BuildState {
    /// Leaving the current tool also ends a drag that started on the lot.
    pub fn cancel_placement(&mut self) {
        self.selected_tool = BuildTool::Select;
        self.is_dragging = false;
        self.last_placed_tile = None;
    }

    /// Check if we can place items.
    /// Building is now allowed both before and during the day.
    pub fn can_build(&self) -> bool {
        true
    }

    /// Start the day (begin simulation/time progression)
    pub fn start_day(&mut self) {
        self.is_open = true;
    }

    /// Legacy alias for start_day (deprecated, use start_day instead)
    #[allow(dead_code)]
    pub fn open_station(&mut self) {
        self.start_day();
    }

    /// Check if a tool is currently selected
    pub fn is_tool_selected(&self, tool: BuildTool) -> bool {
        self.selected_tool == tool
    }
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
