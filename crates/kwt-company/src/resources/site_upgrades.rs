//! Site upgrades resource - purchasable efficiency improvements

use bevy::prelude::*;

/// Costs for each upgrade in dollars
pub mod upgrade_costs {
    pub const SMART_LOAD_SHEDDING: f32 = 8000.0;
    pub const ADVANCED_POWER_MANAGEMENT: f32 = 25000.0;
    pub const MARKETING_CAMPAIGN: f32 = 3000.0;
    pub const DYNAMIC_PRICING: f32 = 15000.0;
    // O&M platform tiers
    pub const OEM_DETECT: f32 = 5000.0;
    pub const OEM_OPTIMIZE: f32 = 20000.0;
    // Repeatable demand boost
    pub const DEMAND_BOOST: f32 = 500.0;
    // Infosec tiers
    pub const CYBER_FIREWALL: f32 = 12_000.0;
    pub const AGENTIC_SOC: f32 = 35_000.0;
}

/// Demand boost: 2x demand for 4 game hours
pub const DEMAND_BOOST_MULTIPLIER: f32 = 2.0;
pub const DEMAND_BOOST_DURATION_SECS: f32 = 14_400.0;
/// Time until the SOC ends an attack that bypassed protection.
pub const AGENTIC_SOC_TERMINATE_SECS: f32 = 300.0;

/// O&M platform tiers - determines fault detection, auto-remediation, and repair capabilities
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum OemTier {
    /// No O&M platform - faults detected only when a driver tries to use the charger
    #[default]
    None,
    /// Tier 1 "Detect" - immediate fault detection, auto-remediation of software faults
    Detect,
    /// Tier 2 "Optimize" - adds auto-dispatch, faster repairs, better reliability recovery
    Optimize,
}

impl OemTier {
    /// Fault detection delay in game seconds.
    /// Without O&M, faults are detected only when a driver tries to use the charger.
    /// With O&M, detection is near-instant.
    pub fn detection_delay_secs(&self) -> Option<f32> {
        match self {
            OemTier::None => None, // No automatic detection - waits for driver
            OemTier::Detect | OemTier::Optimize => Some(10.0), // Near-instant detection
        }
    }

    /// Repair time multiplier (lower = faster repairs due to better diagnostics/dispatch)
    pub fn repair_time_multiplier(&self) -> f32 {
        match self {
            OemTier::None | OemTier::Detect => 1.0,
            OemTier::Optimize => 0.75, // 25% faster
        }
    }

    /// How fast charger reliability recovers after faults are resolved
    pub fn reliability_recovery_multiplier(&self) -> f32 {
        match self {
            OemTier::None => 1.0,
            OemTier::Detect => 1.5,
            OemTier::Optimize => 2.0,
        }
    }

    /// Whether auto-remediation is available (auto-fix software faults without player action)
    pub fn has_auto_remediation(&self) -> bool {
        !matches!(self, OemTier::None)
    }

    /// Whether a technician is sent automatically on a fault. A second visit
    /// after a failed one always waits for the player.
    pub fn has_auto_dispatch(&self) -> bool {
        matches!(self, OemTier::Optimize)
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            OemTier::None => "No O&M Platform",
            OemTier::Detect => "O&M: Detect",
            OemTier::Optimize => "O&M: Optimize",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            OemTier::None => {
                "No monitoring platform — faults detected only when a driver tries to charge"
            }
            OemTier::Detect => {
                "Immediate fault detection, auto-remediation of software faults, 1.5x reliability recovery, OPEX controls"
            }
            OemTier::Optimize => {
                "Auto-dispatch technicians, 25% faster repairs, 2x reliability recovery"
            }
        }
    }

    /// Cost to upgrade TO this tier (incremental from previous tier)
    pub fn upgrade_cost(&self) -> f32 {
        match self {
            OemTier::None => 0.0,
            OemTier::Detect => SiteUpgrades::get_cost(UpgradeId::OemDetect),
            OemTier::Optimize => SiteUpgrades::get_cost(UpgradeId::OemOptimize),
        }
    }

    /// Next tier (if any)
    pub fn next_tier(&self) -> Option<OemTier> {
        match self {
            OemTier::None => Some(OemTier::Detect),
            OemTier::Detect => Some(OemTier::Optimize),
            OemTier::Optimize => None,
        }
    }

    /// Whether this tier is at least the given tier
    pub fn at_least(&self, other: OemTier) -> bool {
        self.tier_level() >= other.tier_level()
    }

    fn tier_level(&self) -> u8 {
        match self {
            OemTier::None => 0,
            OemTier::Detect => 1,
            OemTier::Optimize => 2,
        }
    }
}

/// Tracks purchased site upgrades
#[derive(Resource, Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SiteUpgrades {
    /// Smart Load Shedding - auto-throttles charger power when transformer overheats
    pub has_smart_load_shedding: bool,
    /// Advanced power management - unlocks power density and battery controls
    pub has_advanced_power_management: bool,
    /// Marketing campaign - +10% demand (temporary or permanent depending on design)
    pub has_marketing: bool,
    /// Dynamic pricing engine - unlocks TOU, cost-plus, and surge pricing modes
    pub has_dynamic_pricing: bool,
    /// O&M platform tier
    pub oem_tier: OemTier,
    /// Remaining game-seconds on the active demand boost (0 = inactive)
    pub demand_boost_remaining_secs: f32,
    /// Cyber Firewall — reduces hacker spawn chance and attack success
    pub has_cyber_firewall: bool,
    /// Agentic SOC — advanced AI-driven infosec (requires Firewall)
    pub has_agentic_soc: bool,
}

impl SiteUpgrades {
    /// Get the repair time multiplier (lower = faster repairs)
    /// Delegated to OEM tier
    pub fn repair_time_multiplier(&self) -> f32 {
        self.oem_tier.repair_time_multiplier()
    }

    /// Combined demand multiplier from marketing + active demand boost.
    pub fn demand_multiplier(&self) -> f32 {
        let marketing = if self.has_marketing { 1.1 } else { 1.0 };
        let boost = if self.is_demand_boost_active() {
            DEMAND_BOOST_MULTIPLIER
        } else {
            1.0
        };
        marketing * boost
    }

    /// Share the actual per-attempt probability with the upgrade comparison.
    /// The number of people who approach the site is independent of this roll.
    pub fn hack_success_chance(&self) -> f32 {
        if self.has_agentic_soc {
            0.02
        } else if self.has_cyber_firewall {
            0.50
        } else {
            1.0
        }
    }

    pub fn is_demand_boost_active(&self) -> bool {
        self.demand_boost_remaining_secs > 0.0
    }

    pub fn activate_demand_boost(&mut self) {
        self.demand_boost_remaining_secs = DEMAND_BOOST_DURATION_SECS;
    }

    pub fn tick_demand_boost(&mut self, delta_game_secs: f32) {
        if self.demand_boost_remaining_secs > 0.0 {
            self.demand_boost_remaining_secs =
                (self.demand_boost_remaining_secs - delta_game_secs).max(0.0);
        }
    }

    /// Human-readable time remaining for the demand boost (e.g. "3h 15m").
    pub fn demand_boost_time_remaining_display(&self) -> String {
        let total_secs = self.demand_boost_remaining_secs.ceil() as u32;
        let hours = total_secs / 3600;
        let minutes = (total_secs % 3600) / 60;
        if hours > 0 {
            format!("{hours}h {minutes:02}m")
        } else if minutes == 0 && total_secs > 0 {
            "<1m".to_owned()
        } else {
            format!("{minutes}m")
        }
    }

    /// Whether smart load shedding is active.
    /// When purchased, the site auto-throttles charger power delivery as the
    /// transformer temperature climbs, preventing runaway overload fires.
    pub fn has_smart_load_shedding(&self) -> bool {
        self.has_smart_load_shedding
    }

    /// Check if advanced power management is active (unlocks power density + battery controls)
    pub fn has_power_management(&self) -> bool {
        self.has_advanced_power_management
    }

    /// Check if dynamic pricing engine is active (unlocks TOU, cost-plus, surge modes)
    pub fn has_dynamic_pricing(&self) -> bool {
        self.has_dynamic_pricing
    }

    /// Whether any O&M tier is active
    pub fn has_om_software(&self) -> bool {
        self.oem_tier != OemTier::None
    }

    /// Calculate average charger uptime percentage based on upgrades
    pub fn estimated_uptime_percent(&self) -> f32 {
        let base_uptime: f32 = 85.0;
        let oem_bonus: f32 = match self.oem_tier {
            OemTier::None => 0.0,
            OemTier::Detect => 5.0,
            OemTier::Optimize => 10.0,
        };
        let shedding_bonus: f32 = if self.has_smart_load_shedding {
            3.0
        } else {
            0.0
        };
        (base_uptime + oem_bonus + shedding_bonus).min(99.0)
    }

    /// Classic sidebar order. Both views obtain the offer from the same ID.
    pub fn upgrade_info() -> Vec<UpgradeInfo> {
        use UpgradeId::*;
        [
            DemandBoost,
            Marketing,
            SmartLoadShedding,
            DynamicPricing,
            AdvancedPowerManagement,
            OemDetect,
            OemOptimize,
            CyberFirewall,
            AgenticSoc,
        ]
        .into_iter()
        .map(UpgradeId::info)
        .collect()
    }

    /// Check if an upgrade is purchased (DemandBoost is never "purchased" — it's repeatable).
    pub fn is_purchased(&self, id: UpgradeId) -> bool {
        match id {
            UpgradeId::SmartLoadShedding => self.has_smart_load_shedding,
            UpgradeId::AdvancedPowerManagement => self.has_advanced_power_management,
            UpgradeId::Marketing => self.has_marketing,
            UpgradeId::DynamicPricing => self.has_dynamic_pricing,
            UpgradeId::OemDetect => self.oem_tier.at_least(OemTier::Detect),
            UpgradeId::OemOptimize => self.oem_tier.at_least(OemTier::Optimize),
            UpgradeId::DemandBoost => false,
            UpgradeId::CyberFirewall => self.has_cyber_firewall,
            UpgradeId::AgenticSoc => self.has_agentic_soc,
        }
    }

    /// Apply and bill a real transaction only after rechecking the live site.
    /// A preview never authorizes a later click or includes a prerequisite in the price.
    pub fn try_purchase(
        &mut self,
        id: UpgradeId,
        game: &mut super::GameState,
    ) -> Result<f32, UpgradeStatus> {
        let status = UpgradeStatus::at(self, id, game.cash);
        if status != UpgradeStatus::Available {
            return Err(status);
        }
        let cost = Self::get_cost(id);
        self.apply(id);
        game.spend_upgrade(cost);
        Ok(cost)
    }

    /// Project the final benefits of a locked offer onto a copy. This does
    /// not grant the required upgrades to the current station or charge cash.
    pub fn preview(&self, id: UpgradeId) -> Self {
        let mut projected = match id.info().prerequisite {
            Some(required) if !self.is_purchased(required) => self.preview(required),
            _ => self.clone(),
        };
        if UpgradeStatus::at(&projected, id, Self::get_cost(id)) == UpgradeStatus::Available {
            projected.apply(id);
        }
        projected
    }

    fn apply(&mut self, id: UpgradeId) {
        match id {
            UpgradeId::SmartLoadShedding => self.has_smart_load_shedding = true,
            UpgradeId::AdvancedPowerManagement => self.has_advanced_power_management = true,
            UpgradeId::Marketing => self.has_marketing = true,
            UpgradeId::DynamicPricing => self.has_dynamic_pricing = true,
            UpgradeId::OemDetect => self.oem_tier = OemTier::Detect,
            UpgradeId::OemOptimize => self.oem_tier = OemTier::Optimize,
            UpgradeId::DemandBoost => self.activate_demand_boost(),
            UpgradeId::CyberFirewall => self.has_cyber_firewall = true,
            UpgradeId::AgenticSoc => self.has_agentic_soc = true,
        }
    }

    pub fn get_cost(id: UpgradeId) -> f32 {
        id.info().cost
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpgradeStatus {
    Available,
    Unaffordable,
    Locked(UpgradeId),
    Owned,
    Active,
}

impl UpgradeStatus {
    pub fn at(up: &SiteUpgrades, id: UpgradeId, cash: f32) -> Self {
        let offer = id.info();
        if up.is_purchased(id) {
            Self::Owned
        } else if id == UpgradeId::DemandBoost && up.is_demand_boost_active() {
            Self::Active
        } else if let Some(required) = offer.prerequisite
            && !up.is_purchased(required)
        {
            Self::Locked(required)
        } else if cash >= offer.cost {
            Self::Available
        } else {
            Self::Unaffordable
        }
    }
}

/// Upgrade identifier
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum UpgradeId {
    SmartLoadShedding,
    AdvancedPowerManagement,
    Marketing,
    DynamicPricing,
    OemDetect,
    OemOptimize,
    /// Repeatable temporary demand boost
    DemandBoost,
    /// Tier 1 infosec — firewall reduces hacker spawn/success
    CyberFirewall,
    /// Tier 2 infosec — agentic SOC auto-blocks attacks (requires Firewall)
    AgenticSoc,
}

impl UpgradeId {
    /// A hosted station has no hacker incidents to protect against.
    pub fn available_in_connected_play(self) -> bool {
        !matches!(self, Self::CyberFirewall | Self::AgenticSoc)
    }

    pub fn display_name(&self) -> &'static str {
        self.info().name
    }

    pub fn info(self) -> UpgradeInfo {
        use UpgradeId::*;
        let (name, description, cost, prerequisite) = match self {
            DemandBoost => (
                "Demand Blitz",
                "2x customer demand for 4 hours",
                upgrade_costs::DEMAND_BOOST,
                None,
            ),
            Marketing => (
                "Marketing Campaign",
                "+10% customer demand",
                upgrade_costs::MARKETING_CAMPAIGN,
                None,
            ),
            SmartLoadShedding => (
                "Smart Load Shedding",
                "Auto-throttles chargers when transformer overheats",
                upgrade_costs::SMART_LOAD_SHEDDING,
                None,
            ),
            DynamicPricing => (
                "Dynamic Pricing Engine",
                "Unlocks TOU, cost-plus, and surge pricing modes",
                upgrade_costs::DYNAMIC_PRICING,
                None,
            ),
            AdvancedPowerManagement => (
                "Advanced Power Management",
                "Unlocks power density + battery controls",
                upgrade_costs::ADVANCED_POWER_MANAGEMENT,
                None,
            ),
            OemDetect => (
                "O&M: Detect",
                "Detect faults in 10 seconds and try software resets",
                upgrade_costs::OEM_DETECT,
                None,
            ),
            OemOptimize => (
                "O&M: Optimize",
                "Auto-dispatch technicians and cut repair time by 25%",
                upgrade_costs::OEM_OPTIMIZE,
                Some(OemDetect),
            ),
            CyberFirewall => (
                "Cyber Firewall",
                "Blocks 50% of remote hacks. Cable cuts need security",
                upgrade_costs::CYBER_FIREWALL,
                None,
            ),
            AgenticSoc => (
                "Agentic SOC",
                "Blocks 98% of remote hacks and ends breaches after 5 minutes",
                upgrade_costs::AGENTIC_SOC,
                Some(CyberFirewall),
            ),
        };
        UpgradeInfo {
            id: self,
            name,
            description,
            cost,
            prerequisite,
        }
    }
}

/// Info about an upgrade for UI display
#[derive(Debug, Clone)]
pub struct UpgradeInfo {
    pub id: UpgradeId,
    pub name: &'static str,
    pub description: &'static str,
    pub cost: f32,
    pub prerequisite: Option<UpgradeId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::GameState;

    #[test]
    fn every_upgrade_rechecks_the_live_balance_and_station() {
        let mut listed = std::collections::HashSet::new();
        for offer in SiteUpgrades::upgrade_info() {
            if let Some(required) = offer.prerequisite {
                assert!(
                    listed.contains(&required),
                    "any prerequisite must appear before {:?}",
                    offer.id
                );
            }
            assert!(listed.insert(offer.id));
        }
        for offer in SiteUpgrades::upgrade_info() {
            let id = offer.id;
            let mut site = SiteUpgrades::default();
            let mut game = GameState::default();
            let original_entries = game.ledger.transaction_count();
            let preview = site.preview(id);
            if let Some(required) = offer.prerequisite {
                assert!(!site.is_purchased(required));
                assert!(preview.is_purchased(required));
                assert_eq!(
                    site.try_purchase(id, &mut game),
                    Err(UpgradeStatus::Locked(required))
                );
                assert_eq!(game.ledger.transaction_count(), original_entries);
                site.try_purchase(required, &mut game).unwrap();
            }
            assert!(!site.is_purchased(id));
            assert!(!site.is_demand_boost_active());
            game.reset_with_cash(offer.cost - 1.);
            let entries = game.ledger.transaction_count();
            assert_eq!(
                site.try_purchase(id, &mut game),
                Err(UpgradeStatus::Unaffordable)
            );
            assert_eq!(game.ledger.transaction_count(), entries);
            game.add_charging_revenue(1.);
            let entries = game.ledger.transaction_count();
            assert_eq!(site.try_purchase(id, &mut game), Ok(offer.cost));
            assert_eq!(game.cash, 0.);
            let outcome = if id == UpgradeId::DemandBoost {
                UpgradeStatus::Active
            } else {
                UpgradeStatus::Owned
            };
            assert_eq!(UpgradeStatus::at(&preview, id, 0.), outcome);
            assert_eq!(site.try_purchase(id, &mut game), Err(outcome));
            assert_eq!(game.ledger.transaction_count(), entries + 1);
            game.ledger.verify_cash(game.cash).unwrap();
        }
    }
}
