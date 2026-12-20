//! Service strategy resource - the player's "recipe" for running their charging station

use bevy::math::ops;
use bevy::prelude::*;

use crate::components::charger::ChargerType;

use super::{AmenityType, MultiSiteManager, SiteGrid};

pub use kwt_engine::dispatch::SolarExportPolicy;

pub use kwt_engine::pricing::*;
pub use kwt_engine::technician::WarrantyTier;

// === ServiceStrategy ===

/// Service strategy - the player's control panel for balancing price, quality, and customer satisfaction
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ServiceStrategy {
    // === Pricing ===
    pub pricing: DynamicPricingConfig,
    /// Idle fee per minute after charging completes
    pub idle_fee_min: f32,
    /// Video ad space price per hour charged to advertisers
    /// Range: $0.50/hr to $10.00/hr
    /// Higher prices = lower probability of advertisers buying space
    pub ad_space_price_per_hour: f32,

    // === Quality (The "Lemons") ===
    /// Target power delivery multiplier (0.5 - 2.0)
    /// Higher = faster charging but more heat/stress on equipment
    pub target_power_density: f32,

    // === Reliability (The "Sugar") ===
    /// Maintenance investment per game hour
    /// Reduces charger failure rates and speeds up repairs
    pub maintenance_investment: f32,

    // === Comfort (The "Ice") ===
    /// Amenity counts in AmenityType::index order, including driver rest.
    /// Multiple amenities stack - patience multipliers compound multiplicatively,
    /// OPEX costs sum additively.
    pub amenity_counts: [u32; 4],

    // === Solar Export ===
    /// Controls when excess solar generation is sold back to the grid.
    pub solar_export_policy: SolarExportPolicy,

    // === Extended Warranty ===
    /// Coverage tier for charger parts costs on dispatch.
    pub warranty_tier: WarrantyTier,
}

impl Default for ServiceStrategy {
    fn default() -> Self {
        Self {
            pricing: DynamicPricingConfig::default(),
            idle_fee_min: 0.50,
            ad_space_price_per_hour: 2.0,
            target_power_density: 1.0,
            maintenance_investment: 10.0,
            amenity_counts: [0; 4],
            solar_export_policy: SolarExportPolicy::Never,
            warranty_tier: WarrantyTier::None,
        }
    }
}

impl ServiceStrategy {
    /// Get the patience depletion multiplier based on placed amenities.
    /// Each additional amenity multiplies the remaining patience loss rate.
    pub fn patience_multiplier(&self) -> f32 {
        let [wifi, lounge, restaurant, rest_lounge] = self.amenity_counts;
        ops::powf(0.85, wifi as f32)
            * ops::powf(0.70, lounge as f32)
            * ops::powf(0.50, restaurant as f32)
            * ops::powf(0.60, rest_lounge as f32)
    }

    /// Get the failure rate multiplier based on maintenance investment
    /// Higher maintenance = lower failure rates
    pub fn failure_rate_multiplier(&self) -> f32 {
        kwt_engine::faults::failure_rate_multiplier(self.maintenance_investment)
    }

    /// Probability that a technician repair attempt fails.
    /// Scales with maintenance investment: $0/hr = 30%, $10/hr = 20%, $30+/hr = 5%.
    pub fn repair_failure_chance(&self) -> f32 {
        kwt_engine::technician::repair_failure_chance(self.maintenance_investment)
    }

    /// Get hourly OPEX from maintenance investment
    pub fn hourly_maintenance_cost(&self) -> f32 {
        self.maintenance_investment
    }

    /// Get a display string describing placed amenities
    pub fn amenity_name(&self) -> String {
        let [wifi, lounge, restaurant, rest_lounge] = self.amenity_counts;
        let mut parts = Vec::new();
        if wifi > 0 {
            parts.push(format!("{wifi} × Wi-Fi & restrooms"));
        }
        if lounge > 0 {
            parts.push(format!("{lounge} × Lounge & snacks"));
        }
        if restaurant > 0 {
            parts.push(format!("{restaurant} × Restaurant"));
        }
        if rest_lounge > 0 {
            parts.push(format!("{rest_lounge} × Driver rest"));
        }
        if parts.is_empty() {
            "None".to_string()
        } else {
            parts.join(", ")
        }
    }

    /// Get the total amenity cost per hour (additive across all placed amenities)
    pub fn amenity_cost_per_hour(&self) -> f32 {
        let [wifi, lounge, restaurant, rest_lounge] = self.amenity_counts;
        wifi as f32 * 5.0
            + lounge as f32 * 15.0
            + restaurant as f32 * 35.0
            + rest_lounge as f32 * 10.0
    }

    /// Compute the hourly warranty cost for this site given its charger inventory.
    /// Converts each charger's monthly premium to an hourly rate (monthly / 720).
    pub fn hourly_warranty_cost_for_chargers(
        &self,
        charger_types: impl Iterator<Item = (ChargerType, f32)>,
    ) -> f32 {
        if self.warranty_tier == WarrantyTier::None {
            return 0.0;
        }
        let monthly: f32 = charger_types
            .map(|(ct, kw)| self.warranty_tier.charger_monthly_premium(ct, kw))
            .sum();
        monthly / 720.0
    }

    /// Validate and clamp strategy values
    pub fn clamp(&mut self) {
        self.pricing.clamp();
        self.idle_fee_min = self.idle_fee_min.clamp(0.0, 2.0);
        self.ad_space_price_per_hour = self.ad_space_price_per_hour.clamp(0.50, 10.0);
        self.target_power_density = self.target_power_density.clamp(0.5, 2.0);
        self.maintenance_investment = self.maintenance_investment.clamp(0.0, 50.0);
    }

    /// Calculate the probability of an advertiser buying ad space at the current price.
    /// $0.50/hr = 95% chance, $10.00/hr = 1% chance (linear interpolation)
    pub fn advertiser_interest_probability(&self) -> f32 {
        // Linear interpolation: y = y1 + (x - x1) * (y2 - y1) / (x2 - x1)
        // x1 = 0.5, y1 = 0.95 (95%)
        // x2 = 10.0, y2 = 0.01 (1%)
        let price = self.ad_space_price_per_hour.clamp(0.50, 10.0);
        let prob = 0.95 + (price - 0.50) * (0.01 - 0.95) / (10.0 - 0.50);
        prob.clamp(0.01, 0.95)
    }

    /// Advertising accrues only on a powered interval. Both game schedules
    /// flush the accumulated amount at the energy receipt.
    pub fn accrue_ads<O>(
        &self,
        charger: &mut kwt_engine::charger::Charger<O>,
        seconds: f32,
        kw: f32,
    ) -> f32 {
        if !charger.video_ad_enabled || kw <= 0. || seconds <= 0. {
            return 0.;
        }
        let earned = self.ad_space_price_per_hour / 3600. * seconds;
        charger.total_ad_revenue += earned;
        charger.pending_ad_revenue += earned;
        earned
    }

    /// Sync amenity counts from placed amenity buildings on the grid
    pub fn sync_from_grid(&mut self, grid: &SiteGrid) {
        self.amenity_counts = Self::count_amenities(&grid.amenities);
    }

    /// Count amenities by type from a list of placed amenities
    fn count_amenities(amenities: &[(i32, i32, AmenityType)]) -> [u32; 4] {
        let mut counts = [0u32; 4];
        for (_, _, amenity_type) in amenities {
            counts[amenity_type.index()] += 1;
        }
        counts
    }
}

/// Sync amenity counts from grid to the active site's per-site ServiceStrategy
pub fn sync_amenity_from_grid(mut multi_site: ResMut<MultiSiteManager>) {
    if !multi_site.is_changed() {
        return;
    }
    let Some(site) = multi_site.active_site_mut() else {
        return;
    };
    let counts = ServiceStrategy::count_amenities(&site.grid.amenities);
    site.service_strategy.amenity_counts = counts;
}

pub use kwt_engine::weather::{Weather, WeatherType};

/// The campaign adds news and a local clock to the engine's weather.
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentState {
    pub weather: Weather,
    /// Active news headline (if any)
    pub active_news: Option<String>,
    /// Demand multiplier from news events (1.0 = normal, >1.0 = increased demand)
    pub news_demand_multiplier: f32,
    /// Game time when weather last changed
    pub last_weather_change: f32,
    /// Game time when news last changed
    pub last_news_change: f32,
}

impl Default for EnvironmentState {
    fn default() -> Self {
        Self {
            weather: Weather::default(),
            active_news: None,
            news_demand_multiplier: 1.0,
            last_weather_change: 0.0,
            last_news_change: 0.0,
        }
    }
}

impl EnvironmentState {
    /// Get total demand multiplier (weather + news combined)
    pub fn total_demand_multiplier(&self) -> f32 {
        self.weather.current_weather.demand_multiplier() * self.news_demand_multiplier
    }

    /// Get the effective temperature for a specific site, accounting for its climate offset.
    /// Sites in hotter regions will show higher temperatures, colder regions lower.
    pub fn temperature_for_site(&self, archetype: crate::resources::SiteArchetype) -> f32 {
        self.weather.temperature_for(archetype.location())
    }

    /// Roll for random weather change
    pub fn roll_weather_change(&mut self, game_time: f32) {
        if game_time - self.last_weather_change < kwt_engine::weather::PERIOD_SECONDS as f32 {
            return;
        }
        self.weather.advance(&mut rand::rng());
        self.last_weather_change = game_time;
    }

    /// Roll for random news event
    pub fn roll_news_event(&mut self, game_time: f32) {
        // Change news every ~8 game hours (28800 seconds)
        if game_time - self.last_news_change < 28800.0 {
            return;
        }

        // Random chance of news event (30% chance)
        if rand::random::<f32>() < 0.3 {
            let events = [
                ("Local EV Rally Today!", 1.25),
                ("Gas Prices Soar!", 1.15),
                ("Highway Closed - Detours!", 0.7),
                ("EV Charger Fire Reported Across Town", 0.85),
                ("City Promotes Green Transportation", 1.1),
                ("Weekend Road Trip Season!", 1.3),
                ("Power Grid Alert Issued", 0.9),
            ];

            let idx = (rand::random::<f32>() * events.len() as f32) as usize % events.len();
            let (headline, multiplier) = &events[idx];
            self.active_news = Some(headline.to_string());
            self.news_demand_multiplier = *multiplier;
        } else {
            // Clear news
            self.active_news = None;
            self.news_demand_multiplier = 1.0;
        }

        self.last_news_change = game_time;
    }

    /// Reset environment timers for a new day
    pub fn reset_for_new_day(&mut self) {
        self.last_weather_change = 0.0;
        self.last_news_change = 0.0;
    }
}

/// A single increment or decrement in station management.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StrategyControl {
    EnergyPrice,
    IdleFee,
    VideoAdPrice,
    PowerDensity,
    Maintenance,
    SolarExportPolicy,
    PricingMode,
    TouOffPeakPrice,
    TouOnPeakPrice,
    CostPlusMarkup,
    CostPlusFloor,
    CostPlusCeiling,
    SurgeBasePrice,
    SurgeMultiplier,
    SurgeThreshold,
    WarrantyTier,
    BessMode,
    PeakShaveThreshold,
}

mod controls;
pub use controls::PowerOffer;

/// The same peak, share and cooldown gates apply to each station owner.
const MIN_DAILY_COST: f32 = 500.;
const MIN_SHARE: f32 = 0.15;
const COOLDOWN_SECONDS: f64 = 60.;
const MIN_INCREASE: f32 = 0.10;

#[derive(Default, Resource, serde::Serialize, serde::Deserialize)]
pub struct DemandWarnings {
    day: u32,
    last: std::collections::BTreeMap<super::SiteId, (f32, f64)>,
}

impl DemandWarnings {
    pub fn due(
        &mut self,
        day: u32,
        site: super::SiteId,
        cost: f32,
        revenue: f32,
        now: f64,
    ) -> bool {
        if day != self.day {
            self.day = day;
            self.last.clear();
        }
        // No denominator or fabricated revenue before the first sale.
        if cost < MIN_DAILY_COST || cost < revenue * MIN_SHARE || !cost.is_finite() {
            return false;
        }
        if let Some(&(previous, when)) = self.last.get(&site)
            && (now - when < COOLDOWN_SECONDS || cost < previous * (1. + MIN_INCREASE))
        {
            return false;
        }
        self.last.insert(site, (cost, now));
        true
    }
}
