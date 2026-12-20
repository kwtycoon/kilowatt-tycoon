//! The drawer, shortcut handlers and company all consult the same setting.
//! A client can preview the result. The owner recomputes it at commit time.
use super::{PricingMode, ServiceStrategy, SolarExportPolicy, StrategyControl, WarrantyTier};
use crate::resources::{
    SiteState,
    site_energy::{BessMode, BessState},
};

// The order is part of the game command contract. A drag names one
// absolute detent, independent of the frame rate or the previous value.
const MODES: [PricingMode; 4] = [
    PricingMode::Flat,
    PricingMode::TouLinked,
    PricingMode::CostPlus,
    PricingMode::DemandResponsive,
];
const SOLAR: [SolarExportPolicy; 3] = [
    SolarExportPolicy::Never,
    SolarExportPolicy::ExcessOnly,
    SolarExportPolicy::MaxExport,
];
const WARRANTY: [WarrantyTier; 4] = [
    WarrantyTier::None,
    WarrantyTier::Standard,
    WarrantyTier::Comprehensive,
    WarrantyTier::Premium,
];
const STORAGE: [BessMode; 5] = [
    BessMode::PeakShaving,
    BessMode::TouArbitrage,
    BessMode::GridExport,
    BessMode::Backup,
    BessMode::Manual,
];

#[derive(Clone, Copy)]
struct Scale {
    current: f32,
    min: f32,
    max: f32,
    step: f32,
}

impl Scale {
    fn range(current: f32, min: f32, max: f32, step: f32) -> Self {
        Self {
            current,
            min,
            max,
            step,
        }
    }

    fn choices<T: PartialEq>(current: T, values: &[T]) -> Self {
        let index = values
            .iter()
            .position(|v| *v == current)
            .expect("complete setting choices");
        Self::range(index as f32, 0., (values.len() - 1) as f32, 0.)
    }

    fn steps(self) -> u8 {
        if self.step == 0. {
            self.max as u8
        } else {
            ((self.max - self.min) / self.step).round() as u8
        }
    }

    fn value(self, index: u8) -> f32 {
        if self.step == 0. {
            return f32::from(index);
        }
        ((self.min + f32::from(index) * self.step) * 100.).round() / 100.
    }

    fn next(self, decrease: bool) -> Result<f32, &'static str> {
        if self.step == 0. {
            return Ok((self.current + if decrease { -1. } else { 1. }).rem_euclid(self.max + 1.));
        }
        let delta = if decrease { -self.step } else { self.step };
        // Price bounds must meet exactly even after many 0.05 and 0.10 steps.
        let next = ((self.current + delta).clamp(self.min, self.max) * 100.).round() / 100.;
        if next == self.current {
            return Err(if decrease {
                "Already at minimum"
            } else {
                "Already at maximum"
            });
        }
        Ok(next)
    }
}

impl StrategyControl {
    pub fn label(self) -> &'static str {
        match self {
            Self::EnergyPrice => "Price per kWh",
            Self::IdleFee => "Idle fee",
            Self::VideoAdPrice => "Video ad rate",
            Self::PowerDensity => "Charging power",
            Self::Maintenance => "Maintenance",
            Self::SolarExportPolicy => "Solar export",
            Self::PricingMode => "Pricing mode",
            Self::TouOffPeakPrice => "Off-peak rate",
            Self::TouOnPeakPrice => "On-peak rate",
            Self::CostPlusMarkup => "Markup",
            Self::CostPlusFloor => "Minimum price",
            Self::CostPlusCeiling => "Maximum price",
            Self::SurgeBasePrice => "Base price",
            Self::SurgeMultiplier => "Surge multiplier",
            Self::SurgeThreshold => "Surge threshold",
            Self::WarrantyTier => "Warranty",
            Self::BessMode => "Battery mode",
            Self::PeakShaveThreshold => "Peak threshold",
        }
    }

    fn scale(self, site: &SiteState) -> Scale {
        let s = &site.service_strategy;
        let p = &s.pricing;
        let b = &site.bess_state;
        match self {
            Self::EnergyPrice => Scale::range(p.flat.price_kwh, 0.10, 2., 0.05),
            Self::IdleFee => Scale::range(s.idle_fee_min, 0., 2., 0.05),
            Self::VideoAdPrice => Scale::range(s.ad_space_price_per_hour, 0.5, 10., 0.5),
            Self::PowerDensity => Scale::range(s.target_power_density, 0.5, 2., 0.05),
            Self::Maintenance => Scale::range(s.maintenance_investment, 0., 50., 5.),
            Self::TouOffPeakPrice => Scale::range(p.tou.off_peak_price, 0.10, 2., 0.05),
            Self::TouOnPeakPrice => Scale::range(p.tou.on_peak_price, 0.10, 2., 0.05),
            Self::CostPlusMarkup => Scale::range(p.cost_plus.markup_pct, 50., 2000., 25.),
            Self::CostPlusFloor => Scale::range(p.cost_plus.floor, 0.10, 1., 0.05),
            Self::CostPlusCeiling => Scale::range(p.cost_plus.ceiling, 0.30, 3., 0.10),
            Self::SurgeBasePrice => Scale::range(p.surge.base_price, 0.10, 1.50, 0.05),
            Self::SurgeMultiplier => Scale::range(p.surge.multiplier, 1., 3., 0.10),
            Self::SurgeThreshold => Scale::range(p.surge.threshold, 0.50, 0.90, 0.05),
            Self::PeakShaveThreshold => Scale::range(b.peak_shave_threshold, 0.40, 0.90, 0.05),
            Self::SolarExportPolicy => Scale::choices(s.solar_export_policy, &SOLAR),
            Self::PricingMode => Scale::choices(p.mode, &MODES),
            Self::WarrantyTier => Scale::choices(s.warranty_tier, &WARRANTY),
            Self::BessMode => Scale::choices(b.mode, &STORAGE),
        }
    }

    pub const PRICING_MODES: [PricingMode; 4] = MODES;

    /// Snap to an allowed position, including the other Cost-Plus bound.
    pub fn slider_step(self, site: &SiteState, fraction: f32) -> u8 {
        let scale = self.scale(site);
        let mut index = (fraction.clamp(0., 1.) * f32::from(scale.steps())).round() as u8;
        let bounds = &site.service_strategy.pricing.cost_plus;
        match self {
            Self::CostPlusFloor => {
                while index > 0 && scale.value(index) > bounds.ceiling {
                    index -= 1;
                }
            }
            Self::CostPlusCeiling => {
                while index < scale.steps() && scale.value(index) < bounds.floor {
                    index += 1;
                }
            }
            _ => {}
        }
        index
    }

    pub fn step_percent(self, site: &SiteState, step: u8) -> f32 {
        100. * f32::from(step) / f32::from(self.scale(site).steps())
    }

    pub fn fill_percent(self, site: &SiteState) -> f32 {
        let s = self.scale(site);
        ((s.current - s.min) * 100. / (s.max - s.min)).clamp(0., 100.)
    }

    pub fn is_tariff(self) -> bool {
        matches!(
            self,
            Self::PricingMode
                | Self::EnergyPrice
                | Self::TouOffPeakPrice
                | Self::TouOnPeakPrice
                | Self::CostPlusMarkup
                | Self::CostPlusFloor
                | Self::CostPlusCeiling
                | Self::SurgeBasePrice
                | Self::SurgeMultiplier
                | Self::SurgeThreshold
        )
    }

    pub fn visible(self, site: &SiteState) -> bool {
        let dynamic = site.site_upgrades.has_dynamic_pricing();
        let mode = site.service_strategy.pricing.mode;
        match self {
            Self::PricingMode => dynamic,
            Self::EnergyPrice => mode == PricingMode::Flat,
            Self::TouOffPeakPrice | Self::TouOnPeakPrice => {
                dynamic && mode == PricingMode::TouLinked
            }
            Self::CostPlusMarkup | Self::CostPlusFloor | Self::CostPlusCeiling => {
                dynamic && mode == PricingMode::CostPlus
            }
            Self::SurgeBasePrice | Self::SurgeMultiplier | Self::SurgeThreshold => {
                dynamic && mode == PricingMode::DemandResponsive
            }
            Self::PeakShaveThreshold => site.bess_state.mode == BessMode::PeakShaving,
            _ => true,
        }
    }

    /// Check the current station and mode even if the request came from a
    /// previously visible row or an external host rather than the drawer.
    pub fn check(self, site: &SiteState, decrease: bool) -> Result<(), &'static str> {
        self.proposed(site, decrease).map(|_| ())
    }

    fn proposed(self, site: &SiteState, decrease: bool) -> Result<f32, &'static str> {
        self.allowed(site)?;
        self.validate(site, self.scale(site).next(decrease)?)
    }

    pub fn allowed(self, site: &SiteState) -> Result<(), &'static str> {
        let p = &site.service_strategy.pricing;
        match self {
            Self::PowerDensity
            | Self::BessMode
            | Self::PeakShaveThreshold
            | Self::SolarExportPolicy => {
                if !site.site_upgrades.has_power_management() {
                    return Err("Requires Advanced Power Management");
                }
                if site.hacker_overload_remaining_secs > 0. {
                    return Err("Power override in progress");
                }
            }
            Self::Maintenance | Self::WarrantyTier => {}
            _ if p.hacker_price_override.is_some() => return Err("Price override in progress"),
            _ => {}
        }
        if !self.visible(site) {
            return Err("Setting unavailable in this mode");
        }
        Ok(())
    }

    fn validate(self, site: &SiteState, next: f32) -> Result<f32, &'static str> {
        let p = &site.service_strategy.pricing;
        match self {
            Self::CostPlusFloor if next > p.cost_plus.ceiling => {
                Err("Minimum price exceeds maximum")
            }
            Self::CostPlusCeiling if next < p.cost_plus.floor => Err("Maximum price below minimum"),
            _ => Ok(next),
        }
    }

    pub fn adjust(self, site: &mut SiteState, decrease: bool) -> Result<(), &'static str> {
        let next = self.proposed(site, decrease)?;
        self.write(&mut site.service_strategy, &mut site.bess_state, next);
        Ok(())
    }

    fn checked_step(self, site: &SiteState, step: u8) -> Result<f32, &'static str> {
        self.allowed(site)?;
        let scale = self.scale(site);
        if step > scale.steps() {
            return Err("Setting out of range");
        }
        self.validate(site, scale.value(step))
    }

    pub fn set_step(self, site: &mut SiteState, step: u8) -> Result<(), &'static str> {
        let value = self.checked_step(site, step)?;
        self.write(&mut site.service_strategy, &mut site.bess_state, value);
        Ok(())
    }

    /// Project the candidate into scratch settings only, never into the viewed site.
    pub fn preview_step(
        self,
        site: &SiteState,
        step: u8,
    ) -> Result<(ServiceStrategy, BessState), &'static str> {
        let value = self.checked_step(site, step)?;
        let mut strategy = site.service_strategy.clone();
        let mut storage = site.bess_state.clone();
        self.write(&mut strategy, &mut storage, value);
        Ok((strategy, storage))
    }

    fn write(self, s: &mut ServiceStrategy, b: &mut BessState, next: f32) {
        let p = &mut s.pricing;
        match self {
            Self::EnergyPrice => p.flat.price_kwh = next,
            Self::IdleFee => s.idle_fee_min = next,
            Self::VideoAdPrice => s.ad_space_price_per_hour = next,
            Self::PowerDensity => s.target_power_density = next,
            Self::Maintenance => s.maintenance_investment = next,
            Self::TouOffPeakPrice => p.tou.off_peak_price = next,
            Self::TouOnPeakPrice => p.tou.on_peak_price = next,
            Self::CostPlusMarkup => p.cost_plus.markup_pct = next,
            Self::CostPlusFloor => p.cost_plus.floor = next,
            Self::CostPlusCeiling => p.cost_plus.ceiling = next,
            Self::SurgeBasePrice => p.surge.base_price = next,
            Self::SurgeMultiplier => p.surge.multiplier = next,
            Self::SurgeThreshold => p.surge.threshold = next,
            Self::PeakShaveThreshold => b.peak_shave_threshold = next,
            Self::PricingMode => p.mode = MODES[next as usize],
            Self::SolarExportPolicy => s.solar_export_policy = SOLAR[next as usize],
            Self::WarrantyTier => s.warranty_tier = WARRANTY[next as usize],
            Self::BessMode => b.mode = STORAGE[next as usize],
        }
    }
}

/// A recommendation applies an explicit policy atomically. The company
/// resolves the value from the actual alert, never a client-supplied rate.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum PowerOffer {
    Reduce(f32),
    Export(crate::resources::GridEventType),
}

impl PowerOffer {
    pub const OVERLOAD: f32 = 0.5;
    pub const LIMITED: f32 = 0.8;

    pub fn confirmation(self) -> String {
        match self {
            Self::Reduce(kw) => format!("Charging power set to {:.0}%", kw * 100.),
            Self::Export(_) => "Grid export enabled".into(),
        }
    }

    pub fn apply(self, site: &mut SiteState) -> Result<(), &'static str> {
        if !site.site_upgrades.has_power_management() {
            return Err("Requires Advanced Power Management");
        }
        if site.hacker_overload_remaining_secs > 0. {
            return Err("Power override in progress");
        }
        match self {
            Self::Reduce(target) => {
                if !(0.5..=1.).contains(&target)
                    || site.service_strategy.target_power_density <= target
                {
                    return Err("Charging power is already limited");
                }
                site.service_strategy.target_power_density = target;
            }
            Self::Export(event) => {
                if site.grid_events.active_event != Some(event) {
                    return Err("Grid event ended");
                }
                if site.service_strategy.solar_export_policy == SolarExportPolicy::MaxExport
                    && site.bess_state.mode == BessMode::GridExport
                {
                    return Err("Grid export already enabled");
                }
                site.service_strategy.solar_export_policy = SolarExportPolicy::MaxExport;
                site.bess_state.mode = BessMode::GridExport;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{SiteArchetype, SiteId};

    fn lot() -> SiteState {
        SiteState::new(
            SiteId(1),
            SiteArchetype::ParkingLot,
            "Test".into(),
            500.,
            1.,
            1,
            (16, 13),
        )
    }

    #[test]
    fn every_visible_setting_uses_the_same_limits_for_display_and_execution() {
        use StrategyControl::*;
        for control in [
            PricingMode,
            EnergyPrice,
            IdleFee,
            VideoAdPrice,
            PowerDensity,
            Maintenance,
            TouOffPeakPrice,
            TouOnPeakPrice,
            CostPlusMarkup,
            CostPlusFloor,
            CostPlusCeiling,
            SurgeBasePrice,
            SurgeMultiplier,
            SurgeThreshold,
            PeakShaveThreshold,
            BessMode,
            SolarExportPolicy,
            WarrantyTier,
        ] {
            let mut site = lot();
            site.site_upgrades.has_dynamic_pricing = true;
            site.site_upgrades.has_advanced_power_management = true;
            site.bess_state.mode = super::BessMode::PeakShaving;
            let p = &mut site.service_strategy.pricing;
            p.mode = match control {
                TouOffPeakPrice | TouOnPeakPrice => super::PricingMode::TouLinked,
                CostPlusMarkup | CostPlusFloor | CostPlusCeiling => super::PricingMode::CostPlus,
                SurgeBasePrice | SurgeMultiplier | SurgeThreshold => {
                    super::PricingMode::DemandResponsive
                }
                _ => super::PricingMode::Flat,
            };
            p.cost_plus.floor = 0.1;
            p.cost_plus.ceiling = 3.;
            let scale = control.scale(&site);
            assert!(control.visible(&site), "{control:?}");
            assert!(!control.label().is_empty());
            assert!(control.set_step(&mut site, scale.steps() + 1).is_err());
            for step in 0..=scale.steps() {
                let fraction = f32::from(step) / f32::from(scale.steps());
                assert_eq!(control.slider_step(&site, fraction), step, "{control:?}");
                let before = control.scale(&site).current;
                let (strategy, storage) = control.preview_step(&site, step).unwrap();
                assert_eq!(control.scale(&site).current, before);
                control.set_step(&mut site, step).unwrap();
                assert_eq!(control.scale(&site).current, scale.value(step));
                assert!((control.fill_percent(&site) - fraction * 100.).abs() < 0.001);
                site.service_strategy = strategy;
                site.bess_state = storage;
                assert_eq!(control.scale(&site).current, scale.value(step));
            }
            control.write(
                &mut site.service_strategy,
                &mut site.bess_state,
                scale.current,
            );
            if scale.step == 0. {
                for decrease in [false, true] {
                    let mut seen = std::collections::BTreeSet::new();
                    for _ in 0..=(scale.max as usize) {
                        assert!(seen.insert(control.scale(&site).current as u8));
                        assert_eq!(control.check(&site, decrease), Ok(()));
                        control.adjust(&mut site, decrease).unwrap();
                    }
                    assert_eq!(control.scale(&site).current, scale.current);
                }
                continue;
            }
            for (decrease, limit, fill) in [(true, scale.min, 0.), (false, scale.max, 100.)] {
                for _ in 0..100 {
                    let before = control.scale(&site).current;
                    let offered = control.check(&site, decrease);
                    assert_eq!(offered, control.adjust(&mut site, decrease), "{control:?}");
                    let after = control.scale(&site).current;
                    if offered.is_err() {
                        assert_eq!(before, after);
                        break;
                    }
                    assert!((after - before).abs() <= scale.step + 0.0001);
                    assert_eq!(after < before, decrease);
                }
                assert_eq!(control.scale(&site).current, limit, "{control:?}");
                assert!((control.fill_percent(&site) - fill).abs() < 0.001);
                assert!(control.check(&site, decrease).is_err());
            }
        }
    }

    #[test]
    fn stale_rows_and_overrides_cannot_change_a_setting() {
        use StrategyControl::*;
        let mut site = lot();
        for c in [
            PowerDensity,
            PeakShaveThreshold,
            BessMode,
            SolarExportPolicy,
            PricingMode,
            TouOnPeakPrice,
        ] {
            assert!(c.adjust(&mut site, false).is_err());
        }
        site.site_upgrades.has_dynamic_pricing = true;
        site.site_upgrades.has_advanced_power_management = true;
        site.bess_state.mode = super::BessMode::GridExport;
        assert!(!PeakShaveThreshold.visible(&site));
        assert!(PeakShaveThreshold.adjust(&mut site, false).is_err());
        site.hacker_overload_remaining_secs = 10.;
        assert!(PowerDensity.adjust(&mut site, true).is_err());
        assert!(PowerOffer::Reduce(0.5).apply(&mut site).is_err());
        site.service_strategy.pricing.hacker_price_override = Some(1.);
        for c in [EnergyPrice, PricingMode, IdleFee, VideoAdPrice] {
            assert!(c.adjust(&mut site, false).is_err());
        }
        // The override has no bearing on the independent costs panel.
        assert!(WarrantyTier.adjust(&mut site, false).is_ok());
        assert!(Maintenance.adjust(&mut site, false).is_ok());
    }
}
