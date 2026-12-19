//! Campaign service history, resale policy and equipment types.
use crate::resources::CharacterKind;
use serde::Deserialize;

pub use kwt_engine::charger::*;
pub type Charger = kwt_engine::charger::Charger<CharacterKind>;

impl ServiceOperator for CharacterKind {
    // The first local Garage build stored a flag for Doc alone.
    fn read_service<'de, D: serde::Deserializer<'de>>(
        data: D,
    ) -> Result<Option<CharacterKind>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum History {
            Hero(CharacterKind),
            Doc(bool),
        }
        Ok(match Option::<History>::deserialize(data)? {
            Some(History::Hero(hero)) => Some(hero),
            Some(History::Doc(true)) => Some(CharacterKind::Raccoon),
            Some(History::Doc(false)) | None => None,
        })
    }
}

pub trait ChargerEconomy {
    fn anti_theft_cable_refund(&self) -> i32;
    fn warranty_premium(&self, tier: crate::resources::WarrantyTier) -> f32;
}

impl ChargerEconomy for Charger {
    /// Refund amount when selling the anti-theft cable upgrade (50% of purchase price).
    fn anti_theft_cable_refund(&self) -> i32 {
        crate::resources::GameState::build_refund(self.anti_theft_cable_price())
    }

    /// Monthly warranty premium for this charger at the given tier.
    fn warranty_premium(&self, tier: crate::resources::WarrantyTier) -> f32 {
        tier.charger_monthly_premium(self.charger_type, self.rated_power_kw)
    }
}
