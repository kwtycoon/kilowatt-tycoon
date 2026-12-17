//! Multi-site management - enables renting and operating multiple charging locations

use bevy::{math::Vec2, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub use super::rf::RfEnvironment;
use super::site_grid::SiteGrid;
use super::{
    BessState, ChargerQueue, DemandState, DriverSchedule, GridEventState, GridImport,
    ServiceStrategy, SiteEnergyConfig, SiteUpgrades, SolarState, UtilityMeter,
};
use crate::components::power::{PhaseLoads, VoltageState};

/// Unique identifier for a site instance
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SiteId(pub u32);

/// Spacing between sites in world coordinates (pixels)
pub const SITE_SPACING: f32 = 2000.0;

/// Per-site geographic metadata for OCPI location fields.
pub struct SiteGeo {
    pub address: &'static str,
    pub city: &'static str,
    pub postal_code: &'static str,
    /// ISO 3166-1 alpha-3 (e.g. "USA", "VNM")
    pub country: &'static str,
    /// ISO 3166-1 alpha-2 (e.g. "US", "VN") used in EVSE ID prefixes
    pub country_code: &'static str,
    pub latitude: &'static str,
    pub longitude: &'static str,
}

/// Site archetype definition
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiteArchetype {
    ParkingLot,
    GasStation,
    FleetDepot,
    ScooterHub,
    Marina,
    Dirtworks,
}

impl SiteArchetype {
    /// Get display name for this archetype
    pub fn display_name(&self) -> &'static str {
        match self {
            SiteArchetype::ParkingLot => "Parking Lot",
            SiteArchetype::GasStation => "Gas Station",
            SiteArchetype::FleetDepot => "Fleet Depot",
            SiteArchetype::ScooterHub => "Scooter Alley",
            SiteArchetype::Marina => "Breakwater Marina",
            SiteArchetype::Dirtworks => "Dirtworks Depot",
        }
    }

    /// Get description for this archetype
    pub fn description(&self) -> &'static str {
        match self {
            SiteArchetype::ParkingLot => {
                "Retail parking lot with high visibility. Mild climate, ideal for beginners."
            }
            SiteArchetype::GasStation => {
                "Converted fuel station in the Northeast. Cold winters may slow charging during cold snaps."
            }
            SiteArchetype::FleetDepot => {
                "Commercial fleet depot with 24 bays for buses and trucks and a 3,000 kVA connection."
            }
            SiteArchetype::Dirtworks => {
                "An electric aggregate quarry with six pull-through DC lanes and a 2,500 kVA grid connection."
            }
            SiteArchetype::Marina => {
                "Lake Ontario waterfront with six charging slips and six pull-through camper bays on a shared grid."
            }
            SiteArchetype::ScooterHub => {
                "Ho Chi Minh City-inspired scooter charging alley. Dense L2 traffic and rapid turnover."
            }
        }
    }

    /// Get all archetype variants for iteration
    pub fn all_variants() -> &'static [SiteArchetype] {
        &[
            SiteArchetype::ParkingLot,
            SiteArchetype::GasStation,
            SiteArchetype::FleetDepot,
            SiteArchetype::ScooterHub,
            SiteArchetype::Marina,
            SiteArchetype::Dirtworks,
        ]
    }

    /// Get the base ambient temperature offset in Fahrenheit for this site's climate.
    /// Sites have varying climates - some may trigger cold weather penalties.
    /// Positive = hotter climate, negative = colder climate.
    pub fn temperature_offset_f(&self) -> f32 {
        match self {
            SiteArchetype::ParkingLot => 5.0, // Mild climate, beginner-friendly
            SiteArchetype::GasStation => -35.0, // NJ winter: can dip below 0F during cold snaps
            SiteArchetype::FleetDepot => 15.0, // Industrial area, hot
            SiteArchetype::Dirtworks => 11.0, // Exposed quarry benches
            SiteArchetype::Marina => -5.0,    // Kingston boating season
            SiteArchetype::ScooterHub => 15.0, // Ho Chi Minh City tropical climate
        }
    }

    /// Get the base ambient temperature in Celsius for transformer calculations.
    /// Based on the site's climate characteristics.
    pub fn ambient_temp_c(&self) -> f32 {
        // Convert offset from Fahrenheit to Celsius and add to base 25°C
        let offset_c = self.temperature_offset_f() * 5.0 / 9.0;
        25.0 + offset_c
    }

    /// Get charging speed multiplier based on site temperature.
    /// Cold temperatures slow battery charging due to lithium-ion chemistry.
    /// Returns 1.0 for temps >= 32F (0C), scales down to 0.5 at -4F (-20C).
    pub fn cold_charging_multiplier(&self, base_temp_f: f32) -> f32 {
        let effective_temp = base_temp_f + self.temperature_offset_f();
        if effective_temp >= 32.0 {
            1.0 // No penalty at or above freezing (32F / 0C)
        } else if effective_temp <= -4.0 {
            0.5 // Max 50% penalty at -4F (-20C) or colder
        } else {
            // Linear interpolation: 32F -> 1.0, -4F -> 0.5
            // Range is 36 degrees (from 32 to -4)
            let ratio = (effective_temp + 4.0) / 36.0; // 0.0 at -4F, 1.0 at 32F
            0.5 + ratio * 0.5
        }
    }

    /// Whether this archetype is a fleet/commercial depot
    pub fn is_fleet(&self) -> bool {
        matches!(self, SiteArchetype::FleetDepot)
    }

    /// Get a climate warning if this site has extreme temperatures.
    /// Returns a warning message for cold sites that affect charging speed.
    pub fn climate_warning(&self) -> Option<String> {
        let offset = self.temperature_offset_f();
        if offset <= -40.0 {
            Some("Extreme Cold - Charging speeds reduced up to 50%".to_string())
        } else if offset <= -25.0 {
            Some("Cold Winters - Charging reduced during cold snaps".to_string())
        } else if offset <= -10.0 {
            Some("Cool Climate - Mild charging impact in cold weather".to_string())
        } else if offset >= 15.0 {
            Some("Hot & Humid Climate - Elevated thermal stress on equipment".to_string())
        } else {
            None
        }
    }

    /// Geographic metadata for OCPI location, CDR, and EVSE ID fields.
    pub fn geo(&self) -> SiteGeo {
        match self {
            SiteArchetype::ParkingLot => SiteGeo {
                address: "100 First Street",
                city: "Santa Clarita",
                postal_code: "91350",
                country: "USA",
                country_code: "US",
                latitude: "34.3917",
                longitude: "-118.5426",
            },
            SiteArchetype::GasStation => SiteGeo {
                address: "47 Route 1 South",
                city: "Edison",
                postal_code: "08817",
                country: "USA",
                country_code: "US",
                latitude: "40.5187",
                longitude: "-74.4121",
            },
            SiteArchetype::FleetDepot => SiteGeo {
                address: "8500 Industrial Blvd",
                city: "Phoenix",
                postal_code: "85043",
                country: "USA",
                country_code: "US",
                latitude: "33.4152",
                longitude: "-112.0071",
            },
            SiteArchetype::Dirtworks => SiteGeo {
                address: "6 Quarry Loop",
                city: "Lancaster",
                postal_code: "17601",
                country: "USA",
                country_code: "US",
                latitude: "40.0418",
                longitude: "-76.3055",
            },
            SiteArchetype::Marina => SiteGeo {
                address: "8 Breakwater Quay",
                city: "Kingston",
                postal_code: "K7L 2Z1",
                country: "CAN",
                country_code: "CA",
                latitude: "44.2258",
                longitude: "-76.4828",
            },
            SiteArchetype::ScooterHub => SiteGeo {
                address: "267 Dien Bien Phu",
                city: "Ho Chi Minh City",
                postal_code: "700000",
                country: "VNM",
                country_code: "VN",
                latitude: "10.7899",
                longitude: "106.6822",
            },
        }
    }
}

/// Temporary effects triggered by scenario scripted events (monsoon floods,
/// battery-swap competitor, residential-ban demand surges).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ScenarioEffects {
    /// Remaining seconds of monsoon-flood capacity penalty.
    pub monsoon_flood_remaining_secs: f32,
    /// Grid capacity reduction while flood is active (0.0–1.0; 0 = no penalty).
    pub monsoon_flood_capacity_penalty: f32,

    /// Remaining seconds of battery-swap competitor demand penalty.
    pub battery_swap_remaining_secs: f32,
    /// Demand multiplier while swap competitor is active (1.0 = normal).
    pub battery_swap_demand_multiplier: f32,

    /// Remaining seconds of residential-ban demand surge.
    pub demand_surge_remaining_secs: f32,
    /// Demand multiplier while surge is active (1.0 = normal).
    pub demand_surge_multiplier: f32,
}

impl ScenarioEffects {
    /// Combined demand multiplier from all active scenario effects.
    pub fn demand_multiplier(&self) -> f32 {
        let swap = if self.battery_swap_remaining_secs > 0.0 {
            self.battery_swap_demand_multiplier
        } else {
            1.0
        };
        let surge = if self.demand_surge_remaining_secs > 0.0 {
            self.demand_surge_multiplier
        } else {
            1.0
        };
        swap * surge
    }

    /// Capacity penalty from monsoon flooding (0.0 = none, 0.3 = 30% reduction).
    pub fn capacity_penalty(&self) -> f32 {
        if self.monsoon_flood_remaining_secs > 0.0 {
            self.monsoon_flood_capacity_penalty
        } else {
            0.0
        }
    }
}

/// The most consequential constraint seen in the last dispatch interval.
/// Recomputed each tick, including for the Garage load bank.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum SupplyLimit {
    #[default]
    None,
    Cabinet,
    Row,
    Main,
    Phase,
    Grid,
    Transformer,
    Thermal,
    NoTransformer,
    Shutdown,
}

impl SupplyLimit {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Cabinet => "Cabinet limit",
            Self::Row => "Row limit",
            Self::Main => "Main limit",
            Self::Phase => "Phase limit",
            Self::Grid => "Grid limit",
            Self::Transformer => "Transformer limit",
            Self::Thermal => "Heat limit",
            Self::NoTransformer => "No transformer",
            Self::Shutdown => "Supply off",
        }
    }
}

/// Complete state for a single site
///
/// Contains all per-site simulation state to enable concurrent operation.
/// With concurrent architecture, entities persist and are just hidden/shown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteState {
    pub id: SiteId,
    pub archetype: SiteArchetype,
    pub name: String,
    pub grid: SiteGrid,
    pub grid_capacity_kva: f32, // Hard limit from utility connection
    pub popularity: f32,
    pub challenge_level: u8,

    // Per-site statistics (cumulative)
    pub total_revenue: f32,
    pub total_sessions: i32,

    // Entity tracking (for stats/debugging - entities persist in ECS)
    pub charger_count: usize,
    pub driver_count: usize,

    // Site root entity - all site entities are children of this for transform hierarchy
    #[serde(skip)]
    pub root_entity: Option<Entity>,

    /// Tiled map entity for visual rendering (from bevy_ecs_tiled)
    #[serde(skip)]
    pub tiled_map_entity: Option<Entity>,

    // === Per-Site Simulation State (Phase 1) ===
    // Power system state
    pub phase_loads: PhaseLoads,
    pub voltage_state: VoltageState,

    // Driver/Queue management
    #[serde(skip)]
    pub charger_queue: ChargerQueue,
    pub driver_schedule: DriverSchedule,
    pub demand_state: DemandState,

    // Energy infrastructure
    pub solar_state: SolarState,
    pub bess_state: BessState,
    pub grid_import: GridImport,
    pub utility_meter: UtilityMeter,
    pub site_energy_config: SiteEnergyConfig,
    pub grid_events: GridEventState,

    // Site configuration
    pub service_strategy: ServiceStrategy,
    pub site_upgrades: SiteUpgrades,

    /// Fraction of enabled chargers currently charging (0.0 - 1.0), updated by power dispatch.
    pub charger_utilization: f32,

    /// Maximum vehicles allowed in the lot at once (prevents entrance gridlock)
    pub max_vehicles: usize,

    /// Energy delivered to EVs today (kWh) - reset at end of day for carbon credits
    pub energy_delivered_kwh_today: f32,

    /// Charging sessions completed today (reset at end of day)
    pub sessions_today: i32,

    /// Accumulated maintenance cost this day, flushed to ledger at day-end
    pub pending_maintenance: f32,
    /// Accumulated amenity cost this day, flushed to ledger at day-end
    pub pending_amenity: f32,
    /// Accumulated warranty cost this day, flushed to ledger at day-end
    pub pending_warranty: f32,

    /// Pending video ad charger positions - positions where newly placed chargers should have video ads enabled
    pub pending_video_ad_chargers: std::collections::HashSet<(i32, i32)>,

    /// Already paid for but not spawned yet. The installed charger owns
    /// its finish and guides after the next scene sync.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pending_charger_kits: Vec<crate::systems::garage::Purchase>,

    /// Thermal throttle factor applied to available kVA in dispatch (1.0 = no throttle, 0.25 = severe)
    /// Written by power_system based on hottest transformer temperature, read by power_dispatch_system.
    pub thermal_throttle_factor: f32,
    #[serde(skip)]
    pub supply_limit: SupplyLimit,

    /// Remaining game-seconds of hacker overload attack (0 = inactive).
    /// While active, load shedding is bypassed and chargers draw max power.
    pub hacker_overload_remaining_secs: f32,

    /// Active scenario-driven effects (monsoon flood, battery-swap competitor, demand surge).
    pub scenario_effects: ScenarioEffects,

    /// Radio sources and per-bay readings, rebuilt after the grid syncs.
    #[serde(skip)]
    pub rf_environment: RfEnvironment,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DayEndSiteSummary {
    pub carbon_credit_revenue: f32,
    pub zero_grid_day_achieved: bool,
}

impl SiteState {
    /// Create a new site from template info
    pub fn new(
        id: SiteId,
        archetype: SiteArchetype,
        name: String,
        grid_capacity_kva: f32,
        popularity: f32,
        challenge_level: u8,
        _grid_size: (i32, i32),
    ) -> Self {
        // Create a default grid with the specified size
        // TODO: Load actual grid layout from template
        let grid = SiteGrid::default();

        Self {
            id,
            archetype,
            name,
            grid,
            grid_capacity_kva,
            popularity,
            challenge_level,
            total_revenue: 0.0,
            total_sessions: 0,
            charger_count: 0,
            driver_count: 0,
            root_entity: None,
            tiled_map_entity: None,
            // Initialize per-site simulation state
            phase_loads: PhaseLoads::default(),
            voltage_state: VoltageState::default(),
            charger_queue: ChargerQueue::default(),
            driver_schedule: DriverSchedule::default(),
            demand_state: DemandState {
                base_customers_per_hour: crate::resources::demand::base_demand_for_archetype(
                    archetype,
                ),
                time_until_next_spawn: crate::resources::demand::initial_spawn_delay_for_archetype(
                    archetype,
                ),
                ..DemandState::default()
            },
            solar_state: SolarState::default(),
            bess_state: BessState::default(),
            grid_import: GridImport::default(),
            utility_meter: UtilityMeter::default(),
            site_energy_config: match archetype {
                SiteArchetype::ScooterHub => SiteEnergyConfig::scooter_hub(),
                _ => SiteEnergyConfig::default(),
            },
            grid_events: GridEventState::default(),
            service_strategy: ServiceStrategy::default(),
            site_upgrades: SiteUpgrades::default(),
            charger_utilization: 0.0,
            max_vehicles: match archetype {
                SiteArchetype::ScooterHub => 50,
                SiteArchetype::Dirtworks => 10, // Six lanes, two pull-offs and the gates
                _ => 20,
            },
            energy_delivered_kwh_today: 0.0,
            sessions_today: 0,
            pending_maintenance: 0.0,
            pending_amenity: 0.0,
            pending_warranty: 0.0,
            pending_video_ad_chargers: std::collections::HashSet::new(),
            pending_charger_kits: Vec::new(),
            thermal_throttle_factor: 1.0,
            supply_limit: SupplyLimit::None,
            hacker_overload_remaining_secs: 0.0,
            scenario_effects: ScenarioEffects::default(),
            rf_environment: RfEnvironment::default(),
        }
    }

    /// Single price for retail settlement, advertisements and live estimates.
    pub fn customer_price(&self, time: f32) -> f32 {
        self.period_price(self.site_energy_config.current_tou_period(time))
    }

    fn period_price(&self, period: super::TouPeriod) -> f32 {
        let utility_rate = match period {
            super::TouPeriod::OnPeak => self.site_energy_config.on_peak_rate,
            super::TouPeriod::OffPeak => self.site_energy_config.off_peak_rate,
        } * self.grid_events.current_import_multiplier();
        self.service_strategy.pricing.price_for_period(
            period,
            utility_rate,
            self.charger_utilization,
        )
    }

    /// Average price of one dispatch interval, weighted by time in each tariff.
    pub(crate) fn interval_price(&self, end: f32, seconds: f32) -> f32 {
        if seconds <= 0. {
            return self.customer_price(end);
        }
        let [(_, off), (_, on)] = self.site_energy_config.tariff_parts(end, seconds);
        if off <= 0. {
            return self.period_price(super::TouPeriod::OnPeak);
        }
        if on <= 0. {
            return self.period_price(super::TouPeriod::OffPeak);
        }
        (off * self.period_price(super::TouPeriod::OffPeak)
            + on * self.period_price(super::TouPeriod::OnPeak))
            / seconds
    }

    /// Combined supply for planning. Direct AC uses its own secondary and
    /// never consumes DC transformer capacity. Dispatch checks each path.
    pub fn effective_capacity_kva(&self) -> f32 {
        let bays = self.grid.get_charger_bays();
        let ac = bays.iter().filter(|(_, _, c)| !c.is_dcfc()).count();
        if ac == bays.len() && (ac > 0 || !self.grid.has_transformer()) {
            return self.grid_capacity_kva;
        }
        let ac_kva = if self.archetype == SiteArchetype::ScooterHub {
            10.56
        } else {
            11.5
        };
        (self.grid.total_transformer_capacity() + ac as f32 * ac_kva).min(self.grid_capacity_kva)
    }

    /// Utility import limit. Onsite supply may offset a temporary penalty,
    /// but the charging lineup always has its own gross contract ceiling.
    pub fn dispatch_limit_kva(&self) -> f32 {
        let base = self.grid_capacity_kva;
        // Apply capacity penalties from active scenario effects and grid events.
        let grid_event_penalty = self
            .grid_events
            .active_event
            .map_or(0.0, |e| e.capacity_reduction());
        let scenario_penalty = self.scenario_effects.capacity_penalty();
        let total_penalty = (grid_event_penalty + scenario_penalty).min(0.9);
        base * (1.0 - total_penalty)
    }

    /// Get the world offset for this site (for positioning entities)
    /// Each site is positioned at a different location in world space
    /// First site (ID 1) is at (2000, 0), second site (ID 2) at (4000, 0), etc.
    pub fn world_offset(&self) -> Vec2 {
        Vec2::new(self.id.0 as f32 * SITE_SPACING, 0.0)
    }

    pub fn day_end_summary(&self, carbon_credit_rate_per_kwh: f32) -> DayEndSiteSummary {
        DayEndSiteSummary {
            carbon_credit_revenue: self.energy_delivered_kwh_today * carbon_credit_rate_per_kwh,
            zero_grid_day_achieved: self.energy_delivered_kwh_today > 0.0
                && self.utility_meter.total_imported_kwh() == 0.0,
        }
    }

    pub fn reset_for_new_day(&mut self) {
        self.supply_limit = SupplyLimit::None;
        self.charger_queue.clear();
        self.driver_count = 0;
        self.utility_meter.reset();
        self.grid_events.reset_daily();
        self.driver_schedule.next_driver_index = 0;
        self.driver_schedule.next_event_index = 0;
        self.energy_delivered_kwh_today = 0.0;
        self.sessions_today = 0;
    }
}

/// Site listing for rental carousel
#[derive(Debug, Clone, PartialEq)]
pub struct SiteListingInfo {
    pub archetype: SiteArchetype,
    pub name: String,
    pub description: String,
    pub rent_cost: f32,         // One-time setup cost
    pub grid_capacity_kva: f32, // HARD LIMIT from utility connection
    pub popularity: f32,        // 0-100, affects demand
    pub challenge_level: u8,    // 1-5 stars (legacy, kept for compatibility)
    pub grid_size: (i32, i32),
}

impl SiteListingInfo {
    /// Check if this is a power-constrained site
    pub fn is_power_constrained(&self) -> bool {
        self.grid_capacity_kva < 100.0
    }

    /// Get a warning message if power is constrained
    pub fn power_warning(&self) -> Option<String> {
        if self.is_power_constrained() {
            Some(format!(
                "Limited Power ({} kVA) - Requires solar/battery for DCFC",
                self.grid_capacity_kva
            ))
        } else {
            None
        }
    }
}

/// Resource managing all sites
#[derive(Resource, Debug, Clone, Serialize, Deserialize)]
pub struct MultiSiteManager {
    /// The site currently being viewed/displayed (all sites run concurrently)
    pub viewed_site_id: Option<SiteId>,
    pub owned_sites: HashMap<SiteId, SiteState>,
    #[serde(skip)]
    pub available_sites: Vec<SiteListingInfo>,
    next_site_id: u32,
}

impl Default for MultiSiteManager {
    fn default() -> Self {
        Self {
            viewed_site_id: None,
            owned_sites: HashMap::new(),
            // Start empty - populated from SiteTemplateCache after assets load
            available_sites: Vec::new(),
            next_site_id: 1,
        }
    }
}

impl MultiSiteManager {
    pub(crate) fn valid_site_ids(&self) -> bool {
        self.next_site_id > 0
            && self.next_site_id < u32::MAX
            && self
                .owned_sites
                .iter()
                .all(|(id, site)| *id == site.id && id.0 > 0 && id.0 < self.next_site_id)
    }

    /// Populate available sites from the loaded template cache
    ///
    /// This should be called after SiteTemplateCache is fully loaded.
    pub fn populate_from_cache(&mut self, cache: &super::SiteTemplateCache) {
        if !cache.loaded {
            warn!("populate_from_cache called before cache is fully loaded");
            return;
        }

        self.available_sites = SiteArchetype::all_variants()
            .iter()
            .filter_map(|&archetype| {
                cache.get(archetype).map(|template| SiteListingInfo {
                    archetype,
                    name: template.name.clone(),
                    description: template.description.clone(),
                    rent_cost: template.rent_cost,
                    grid_capacity_kva: template.grid_capacity_kva,
                    popularity: template.popularity,
                    challenge_level: template.challenge_level,
                    grid_size: (template.grid_size[0], template.grid_size[1]),
                })
            })
            .collect();

        info!(
            "Populated {} available sites from template cache",
            self.available_sites.len()
        );
    }

    /// Check if available sites have been populated
    pub fn is_populated(&self) -> bool {
        !self.available_sites.is_empty()
    }

    /// Rent a site and add it to owned sites
    ///
    /// The `tiled_assets` provides direct TMX data for building the grid (preferred).
    /// The `template_cache` provides fallback layout data if TMX is not available.
    /// The `game_data` provides handles to Tiled maps.
    pub fn rent_site(
        &mut self,
        listing: &SiteListingInfo,
        _template_cache: &super::SiteTemplateCache,
        tiled_assets: &bevy::asset::Assets<bevy_ecs_tiled::prelude::TiledMapAsset>,
        game_data: &super::GameDataAssets,
    ) -> Result<SiteId, String> {
        let site_id = SiteId(self.next_site_id);
        self.next_site_id += 1;

        let mut site_state = SiteState::new(
            site_id,
            listing.archetype,
            listing.name.clone(),
            listing.grid_capacity_kva,
            listing.popularity,
            listing.challenge_level,
            listing.grid_size,
        );

        // Load grid directly from TMX (single source of truth)
        if let Some(tiled_handle) = game_data.tiled_maps.get(&listing.archetype) {
            if let Some(tiled_asset) = tiled_assets.get(tiled_handle) {
                // Extract initial layout to get zone-based entry/exit positions
                let template =
                    crate::data::tiled_loader::extract_template_from_map(&tiled_asset.map);
                if let Some(ref template) = template
                    && let Some(ref layout) = template.initial_layout
                    && let Some(entry_pos) = layout.entry_pos
                    && let Some(exit_pos) = layout.exit_pos
                {
                    site_state.grid = crate::data::tiled_loader::build_site_grid_from_map(
                        &tiled_asset.map,
                        entry_pos,
                        exit_pos,
                    );
                    info!("Loaded grid from TMX for {}", listing.name);
                } else {
                    error!(
                        "TMX for {} missing entry/exit zones - map will not work properly",
                        listing.name
                    );
                }
            } else {
                error!("TMX asset not loaded for {:?}", listing.archetype);
            }
        } else {
            error!("No TMX handle for {:?}", listing.archetype);
        }

        self.owned_sites.insert(site_id, site_state);

        // Set as viewed site if first site
        if self.viewed_site_id.is_none() {
            self.viewed_site_id = Some(site_id);
        }

        Ok(site_id)
    }

    /// Switch to a different owned site
    pub fn switch_to_site(&mut self, site_id: SiteId) -> Result<(), String> {
        if !self.owned_sites.contains_key(&site_id) {
            return Err("Site not owned".to_string());
        }

        self.viewed_site_id = Some(site_id);
        Ok(())
    }

    /// Get the currently viewed site (the one being displayed)
    pub fn active_site(&self) -> Option<&SiteState> {
        self.viewed_site_id.and_then(|id| self.owned_sites.get(&id))
    }

    /// Get mutable reference to viewed site
    pub fn active_site_mut(&mut self) -> Option<&mut SiteState> {
        self.viewed_site_id
            .and_then(|id| self.owned_sites.get_mut(&id))
    }

    /// Get a specific site by ID
    pub fn get_site(&self, site_id: SiteId) -> Option<&SiteState> {
        self.owned_sites.get(&site_id)
    }

    /// Get mutable reference to a specific site
    pub fn get_site_mut(&mut self, site_id: SiteId) -> Option<&mut SiteState> {
        self.owned_sites.get_mut(&site_id)
    }

    /// Get all owned sites, sorted by ID (order of purchase)
    pub fn owned_sites_list(&self) -> Vec<(SiteId, &SiteState)> {
        let mut sites: Vec<(SiteId, &SiteState)> = self
            .owned_sites
            .iter()
            .map(|(id, site)| (*id, site))
            .collect();
        sites.sort_by_key(|(id, _)| *id);
        sites
    }

    /// Get available sites (not yet rented)
    pub fn available_sites_list(&self) -> &[SiteListingInfo] {
        &self.available_sites
    }

    /// Check if a site archetype is already owned
    pub fn owns_archetype(&self, archetype: SiteArchetype) -> bool {
        self.owned_sites
            .values()
            .any(|site| site.archetype == archetype)
    }

    /// Get total revenue across all sites (cumulative)
    pub fn total_revenue_all_sites(&self) -> f32 {
        self.owned_sites
            .values()
            .map(|site| site.total_revenue)
            .sum()
    }

    /// Get total sessions across all sites (cumulative)
    pub fn total_sessions_all_sites(&self) -> i32 {
        self.owned_sites
            .values()
            .map(|site| site.total_sessions)
            .sum()
    }

    pub fn collect_day_end_summary(&self, carbon_credit_rate_per_kwh: f32) -> DayEndSiteSummary {
        self.owned_sites
            .values()
            .fold(DayEndSiteSummary::default(), |mut summary, site| {
                let site_summary = site.day_end_summary(carbon_credit_rate_per_kwh);
                summary.carbon_credit_revenue += site_summary.carbon_credit_revenue;
                summary.zero_grid_day_achieved |= site_summary.zero_grid_day_achieved;
                summary
            })
    }

    pub fn reset_all_sites_for_new_day(&mut self) {
        for site in self.owned_sites.values_mut() {
            site.reset_for_new_day();
        }
    }

    /// Value detached sites at catalog rates. In the running game use
    /// the linked transformer entities to exclude destroyed hardware.
    pub fn calculate_site_value(&self, site_id: SiteId) -> Result<f32, String> {
        self.site_value(site_id, |_| false)
    }

    fn site_value(
        &self,
        site_id: SiteId,
        destroyed: impl Fn(Entity) -> bool,
    ) -> Result<f32, String> {
        let site = self.get_site(site_id).ok_or("Site not owned")?;
        Ok(site.grid.equipment_resale(destroyed) + site.total_revenue * 0.2)
    }

    pub fn sell_site(&mut self, site_id: SiteId) -> Result<f32, String> {
        self.sell_site_with_condition(site_id, |_| false)
    }

    pub(crate) fn sell_site_with_condition(
        &mut self,
        site_id: SiteId,
        destroyed: impl Fn(Entity) -> bool,
    ) -> Result<f32, String> {
        if self.owned_sites.len() <= 1 {
            return Err("Cannot sell your last site".to_string());
        }
        let sell_value = self.site_value(site_id, destroyed)?;

        // Remove from owned sites
        let _site = self
            .owned_sites
            .remove(&site_id)
            .ok_or_else(|| "Site not owned".to_string())?;

        // If selling the viewed site, switch to another site
        if self.viewed_site_id == Some(site_id) {
            // Switch to the first remaining site
            if let Some((&first_id, _)) = self.owned_sites.iter().next() {
                self.viewed_site_id = Some(first_id);
            } else {
                self.viewed_site_id = None;
            }
        }

        Ok(sell_value)
    }
}
