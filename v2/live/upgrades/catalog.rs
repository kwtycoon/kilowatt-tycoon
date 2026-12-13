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

pub(super) use kilowatt_tycoon::resources::UpgradeStatus as Status;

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
                "Double demand at this station",
                "Double demand at this station for four game hours. Combine it with Marketing for a bigger rush.",
                "Start when bays are free. Add amenities to help drivers wait through a rush.",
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
                "Reduce power above 75 °C",
                "Automatically lower charging power above 75 °C to help protect the transformer. Power returns as it cools.",
                "A hacker can bypass this protection. Cyber Firewall helps block the attack.",
            ),
            AdvancedPowerManagement => (
                "power",
                "Adjust power and battery modes",
                "Adjust charging power and decide when a battery should store energy, reduce demand peaks or sell back to the grid.",
                "Set limits in Manage → Power controls. Add storage in Build → Power to use battery modes.",
            ),
            OemDetect => (
                "detect",
                "Find faults and try resets",
                "Detect faults without waiting for a driver to report them. The system tries a reset for eligible software faults.",
                "Check Manage → Operations for faults or add Optimize to dispatch technicians automatically.",
            ),
            OemOptimize => (
                "optimize",
                "Auto-dispatch · 25% less repair time",
                "Send a technician when a fault needs hands-on work. Repairs take 25% less time. You approve any second visit.",
                "Travel, parts and labor still cost money. Check the repair queue in Manage → Operations.",
            ),
            CyberFirewall => (
                "firewall",
                "Block half of remote hacks",
                "Protect prices and the transformer. Each attempted hack has a 50% chance of being blocked before it takes effect.",
                "Add Agentic SOC to end a successful attack automatically. Cable cuts need security on site.",
            ),
            AgenticSoc => (
                "soc",
                "Block 98% of remote hacks",
                "Block 98% of attacks. If a hacker cuts prices or overloads a transformer, the system ends the attack after five game minutes.",
                "Protects against hackers. For cable theft, use Build → Security & RF.",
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
        let after = up.preview(self.id);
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
        let mut game = GameState::default();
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
            let before = game.cash;
            assert_eq!(site.try_purchase(id, &mut game), Ok(cost));
            assert_eq!(game.cash, before - cost);
            assert!(site.try_purchase(id, &mut game).is_err());
            assert_eq!(game.cash, before - cost);
            game.ledger.verify_cash(game.cash).unwrap();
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
