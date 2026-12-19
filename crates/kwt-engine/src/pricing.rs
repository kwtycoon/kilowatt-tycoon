use crate::metering::{SiteEnergyConfig, TouPeriod};

/// Customer-facing pricing mode — controls how the energy sell price is computed each tick.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum PricingMode {
    /// Single fixed price (the original behaviour).
    #[default]
    Flat,
    /// Two prices that auto-switch with the utility TOU schedule.
    TouLinked,
    /// Markup percentage over the current utility buy rate with floor/ceiling.
    CostPlus,
    /// Surge pricing based on charger utilization.
    DemandResponsive,
}

impl PricingMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            PricingMode::Flat => "Flat",
            PricingMode::TouLinked => "TOU-Linked",
            PricingMode::CostPlus => "Cost-Plus",
            PricingMode::DemandResponsive => "Surge",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            PricingMode::Flat => "Fixed price for all customers at all times.",
            PricingMode::TouLinked => {
                "Set separate off-peak and on-peak prices that follow the utility schedule."
            }
            PricingMode::CostPlus => {
                "Automatic markup over your utility buy rate with floor and ceiling."
            }
            PricingMode::DemandResponsive => {
                "Price rises when charger utilization exceeds a threshold."
            }
        }
    }

    pub fn next(&self) -> Self {
        match self {
            PricingMode::Flat => PricingMode::TouLinked,
            PricingMode::TouLinked => PricingMode::CostPlus,
            PricingMode::CostPlus => PricingMode::DemandResponsive,
            PricingMode::DemandResponsive => PricingMode::Flat,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            PricingMode::Flat => PricingMode::DemandResponsive,
            PricingMode::TouLinked => PricingMode::Flat,
            PricingMode::CostPlus => PricingMode::TouLinked,
            PricingMode::DemandResponsive => PricingMode::CostPlus,
        }
    }
}

// === Dynamic Pricing sub-structs ===

/// Flat pricing: a single fixed $/kWh.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FlatPricing {
    pub price_kwh: f32,
}

/// TOU-linked pricing: separate prices that switch with the utility schedule.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TouPricing {
    pub off_peak_price: f32,
    pub on_peak_price: f32,
}

/// Cost-plus pricing: automatic markup over the utility buy rate with floor/ceiling.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CostPlusPricing {
    /// Markup percentage over utility buy rate (e.g. 200.0 = 200%)
    pub markup_pct: f32,
    pub floor: f32,
    pub ceiling: f32,
}

/// Demand-responsive (surge) pricing based on charger utilization.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SurgePricing {
    pub base_price: f32,
    pub multiplier: f32,
    /// Utilization fraction (0.0-1.0) where surge begins
    pub threshold: f32,
}

/// All customer-facing sell-price configuration, grouped by mode.
///
/// Lives on `ServiceStrategy` as `.pricing`. Separated so future buy-side
/// TOU dynamics (grid import/export rates, event-driven tariffs) can live
/// on `SiteEnergyConfig` without polluting this struct.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DynamicPricingConfig {
    pub mode: PricingMode,
    pub flat: FlatPricing,
    pub tou: TouPricing,
    pub cost_plus: CostPlusPricing,
    pub surge: SurgePricing,
    /// When set, a hacker has overridden the customer-facing price.
    pub hacker_price_override: Option<f32>,
    /// Remaining game-seconds for the price override (0 = inactive).
    pub hacker_price_override_remaining_secs: f32,
}

impl Default for DynamicPricingConfig {
    fn default() -> Self {
        Self {
            mode: PricingMode::Flat,
            flat: FlatPricing { price_kwh: 0.45 },
            tou: TouPricing {
                off_peak_price: 0.30,
                on_peak_price: 0.55,
            },
            cost_plus: CostPlusPricing {
                markup_pct: 200.0,
                floor: 0.20,
                ceiling: 1.00,
            },
            surge: SurgePricing {
                base_price: 0.35,
                multiplier: 1.5,
                threshold: 0.75,
            },
            hacker_price_override: None,
            hacker_price_override_remaining_secs: 0.0,
        }
    }
}

impl DynamicPricingConfig {
    /// Validate and clamp all pricing parameters to their allowed ranges.
    pub fn clamp(&mut self) {
        self.flat.price_kwh = self.flat.price_kwh.clamp(0.10, 2.00);
        self.tou.off_peak_price = self.tou.off_peak_price.clamp(0.10, 2.00);
        self.tou.on_peak_price = self.tou.on_peak_price.clamp(0.10, 2.00);
        self.cost_plus.markup_pct = self.cost_plus.markup_pct.clamp(50.0, 2000.0);
        self.cost_plus.floor = self.cost_plus.floor.clamp(0.10, 1.00);
        self.cost_plus.ceiling = self.cost_plus.ceiling.clamp(0.30, 3.00);
        self.surge.base_price = self.surge.base_price.clamp(0.10, 1.50);
        self.surge.multiplier = self.surge.multiplier.clamp(1.0, 3.0);
        self.surge.threshold = self.surge.threshold.clamp(0.50, 0.90);
    }

    /// Compute the current customer-facing energy price based on the active pricing mode.
    /// If a hacker price override is active, returns the overridden price instead.
    pub fn effective_price(
        &self,
        game_time: f32,
        energy_config: &SiteEnergyConfig,
        charger_utilization: f32,
    ) -> f32 {
        self.price_at(energy_config, game_time, 1., charger_utilization)
    }

    pub fn price_at(
        &self,
        tariff: &SiteEnergyConfig,
        time: f32,
        multiplier: f32,
        utilization: f32,
    ) -> f32 {
        self.price_for_period(
            tariff.current_tou_period(time),
            tariff.current_rate(time) * multiplier,
            utilization,
        )
    }

    /// Average sale price when a step straddles the tariff boundary.
    pub fn interval_price(
        &self,
        tariff: &SiteEnergyConfig,
        end: f32,
        seconds: f32,
        multiplier: f32,
        utilization: f32,
    ) -> f32 {
        if seconds <= 0. {
            return self.price_at(tariff, end, multiplier, utilization);
        }
        let [(_, off), (_, on)] = tariff.tariff_parts(end, seconds);
        let price =
            |period| self.price_for_period(period, tariff.rate(period) * multiplier, utilization);
        if off <= 0. {
            return price(TouPeriod::OnPeak);
        }
        if on <= 0. {
            return price(TouPeriod::OffPeak);
        }
        (off * price(TouPeriod::OffPeak) + on * price(TouPeriod::OnPeak)) / seconds
    }

    fn price_for_period(
        &self,
        period: TouPeriod,
        utility_rate: f32,
        charger_utilization: f32,
    ) -> f32 {
        if let Some(override_price) = self.hacker_price_override {
            return override_price;
        }
        match self.mode {
            PricingMode::Flat => self.flat.price_kwh,
            PricingMode::TouLinked => match period {
                TouPeriod::OffPeak => self.tou.off_peak_price,
                TouPeriod::OnPeak => self.tou.on_peak_price,
            },
            PricingMode::CostPlus => {
                let markup = utility_rate * (1.0 + self.cost_plus.markup_pct / 100.0);
                markup.clamp(self.cost_plus.floor, self.cost_plus.ceiling)
            }
            PricingMode::DemandResponsive => {
                let util = charger_utilization.clamp(0.0, 1.0);
                if util <= self.surge.threshold {
                    self.surge.base_price
                } else {
                    let ramp =
                        (util - self.surge.threshold) / (1.0 - self.surge.threshold).max(0.01);
                    self.surge.base_price * (1.0 + ramp * (self.surge.multiplier - 1.0))
                }
            }
        }
    }
}
