//! An upgrade's price, ownership and unlock rules always come from the site.
//! These entries only add illustrations, short benefit labels and advice.
use super::*;
use UpgradeId::*;

pub(super) const ALL: [UpgradeId; 9] = [
    DemandBoost,
    Marketing,
    DynamicPricing,
    SmartLoadShedding,
    AdvancedPowerManagement,
    OemDetect,
    OemOptimize,
    CyberFirewall,
    AgenticSoc,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Status {
    Available,
    Unaffordable,
    Locked(UpgradeId),
    Owned,
    Active,
}
impl Status {
    pub(super) fn at(up: &SiteUpgrades, id: UpgradeId, cash: f32) -> Self {
        if up.is_purchased(id) {
            Self::Owned
        } else if id == DemandBoost && up.is_demand_boost_active() {
            Self::Active
        } else if !up.can_purchase_oem(id) {
            Self::Locked(match id {
                OemOptimize => OemDetect,
                AgenticSoc => CyberFirewall,
                _ => unreachable!("all gated upgrades must link to their prerequisite"),
            })
        } else if cash < SiteUpgrades::get_cost(id) {
            Self::Unaffordable
        } else {
            Self::Available
        }
    }
}

pub(super) struct Offer {
    pub id: UpgradeId,
    pub art: &'static str,
    pub summary: &'static str,
    pub detail: &'static str,
    pub tip: &'static str,
}

impl Offer {
    pub(super) fn for_id(id: UpgradeId) -> Self {
        let (art, summary, detail, tip) = match id {
            DemandBoost => (
                "blitz",
                "Double demand for 4 hours",
                "Double demand at this station for four game hours. Combine it with Marketing for a bigger rush.",
                "Run it when bays are free. Drivers are less patient during a blitz.",
            ),
            Marketing => (
                "marketing",
                "10% more demand every day",
                "Attract more drivers every day. The campaign stays with this station and has no recurring fee.",
                "Add Demand Blitz for a short rush on top of the permanent boost.",
            ),
            DynamicPricing => (
                "pricing",
                "Unlock 3 pricing modes",
                "Set different rates by time of day, add a margin to energy costs or charge more when demand rises.",
                "Your flat rate stays in place until you choose a new mode in Manage → Pricing.",
            ),
            SmartLoadShedding => (
                "load",
                "Slow charging to limit heat",
                "Automatically lower charging power above 75 °C to help protect the transformer. Power returns as it cools.",
                "A hacker can bypass this protection. Cyber Firewall helps block the attack.",
            ),
            AdvancedPowerManagement => (
                "power",
                "Set power and battery limits",
                "Adjust charging power and decide when a battery should store energy, reduce demand peaks or sell back to the grid.",
                "Set a limit in Manage → Pricing → Power. For battery controls, add storage in Build.",
            ),
            OemDetect => (
                "detect",
                "Find faults and try resets",
                "Detect faults without waiting for a driver to report them. The system tries a reset for eligible software faults.",
                "Check Manage → Operations for faults or add Optimize to dispatch technicians automatically.",
            ),
            OemOptimize => (
                "optimize",
                "Auto-dispatch and shorter repairs",
                "Send a technician when a fault needs hands-on work. Repairs take 25% less time and failed visits are retried.",
                "Travel, parts and labor still cost money. Check the repair queue in Manage → Operations.",
            ),
            CyberFirewall => (
                "firewall",
                "Block half of attempted hacks",
                "Protect prices and the transformer. Each attempted hack has a 50% chance of being blocked before it takes effect.",
                "Add Agentic SOC to end a successful attack automatically.",
            ),
            AgenticSoc => (
                "soc",
                "Block 98% of hacks",
                "Block 98% of attacks. If a hacker cuts prices or overloads a transformer, the system ends the attack after five game minutes.",
                "Protects against hackers. For cable theft, use physical security from Build.",
            ),
        };
        Self {
            id,
            art,
            summary,
            detail,
            tip,
        }
    }

    /// Two concrete outcomes. For traffic and security the figures include
    /// other live upgrades, so players can see what stacking actually buys.
    pub(super) fn facts(&self, site: &SiteState) -> [(&'static str, String); 2] {
        let up = &site.site_upgrades;
        let mut after = up.clone();
        if self.id == AgenticSoc && !after.has_cyber_firewall {
            after.purchase(CyberFirewall);
        }
        if self.id == OemOptimize && !after.is_purchased(OemDetect) {
            after.purchase(OemDetect);
        }
        if !after.is_purchased(self.id) {
            after.purchase(self.id);
        }
        let percent = |v: f32| format!("{:.0}%", v * 100.);
        let demand = |u: &SiteUpgrades| percent(u.demand_multiplier());
        let recovery = |tier: OemTier| format!("{:.1}×", tier.reliability_recovery_multiplier());
        match self.id {
            DemandBoost if up.is_demand_boost_active() => {
                let mut expired = up.clone();
                expired.tick_demand_boost(f32::MAX);
                [
                    ("Demand now", demand(up)),
                    ("After Blitz", demand(&expired)),
                ]
            }
            Marketing if up.has_marketing => [
                ("Campaign bonus", "+10%".to_owned()),
                ("Demand now", demand(up)),
            ],
            DemandBoost | Marketing => {
                [("Demand now", demand(up)), ("With upgrade", demand(&after))]
            }
            DynamicPricing => [
                (
                    "Current mode",
                    site.service_strategy.pricing.mode.display_name().to_owned(),
                ),
                ("With upgrade", "4 pricing modes".to_owned()),
            ],
            SmartLoadShedding => [
                ("Starts reducing power", "75 °C".to_owned()),
                ("At 90 °C", "25% power".to_owned()),
            ],
            AdvancedPowerManagement => [
                ("Power density", "50–200%".to_owned()),
                ("Battery controls", "5 modes".to_owned()),
            ],
            OemDetect => [
                (
                    "Fault detection",
                    format!("{:.0} sec", OemTier::Detect.detection_delay_secs().unwrap()),
                ),
                ("Reliability recovery", recovery(OemTier::Detect)),
            ],
            OemOptimize => [
                (
                    "Repair time",
                    format!("−{}", percent(1. - after.repair_time_multiplier())),
                ),
                ("Reliability recovery", recovery(OemTier::Optimize)),
            ],
            CyberFirewall if up.has_agentic_soc => [
                ("Firewall alone", "50%".to_owned()),
                ("With Agentic SOC", percent(1. - up.hack_success_chance())),
            ],
            CyberFirewall => [
                ("Block chance", percent(1. - after.hack_success_chance())),
                ("Next upgrade", AgenticSoc.display_name().to_owned()),
            ],
            AgenticSoc => [
                ("Block chance", percent(1. - after.hack_success_chance())),
                (
                    "Stop a breach",
                    format!("{:.0} min", AGENTIC_SOC_TERMINATE_SECS / 60.),
                ),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listing_matches_the_engine_through_the_full_purchase_chain() {
        let mut site = SiteUpgrades::default();
        let catalog = SiteUpgrades::upgrade_info();
        assert_eq!(ALL.len(), catalog.len());
        for item in catalog {
            assert_eq!(ALL.iter().filter(|&&id| id == item.id).count(), 1);
            assert_eq!(SiteUpgrades::get_cost(item.id), item.cost);
        }
        assert_eq!(
            Status::at(&site, OemOptimize, 0.),
            Status::Locked(OemDetect)
        );
        assert_eq!(
            Status::at(&site, AgenticSoc, 100_000.),
            Status::Locked(CyberFirewall)
        );
        for id in ALL {
            let cost = SiteUpgrades::get_cost(id);
            assert_eq!(Status::at(&site, id, cost - 0.5), Status::Unaffordable);
            assert_eq!(Status::at(&site, id, cost), Status::Available);
            site.purchase(id);
            assert_eq!(
                Status::at(&site, id, 0.),
                if id == DemandBoost {
                    Status::Active
                } else {
                    Status::Owned
                }
            );
        }
        assert_eq!(site.hack_success_chance(), 0.02);
        assert_eq!(site.demand_multiplier(), 2.2);
        site.tick_demand_boost(DEMAND_BOOST_DURATION_SECS);
        assert_eq!(Status::at(&site, DemandBoost, 500.), Status::Available);
        assert_eq!(site.demand_multiplier(), 1.1);
    }
}
