//! Technician resource for field repairs

use super::CharacterKind;

pub use kwt_engine::technician::{
    BASE_TRAVEL_TIME, QueuedDispatch, ServiceContact, TECHNICIAN_HOURLY_RATE, TechStatus,
    TechnicianApproach, TechnicianGender, TechnicianMode, TechnicianState,
};

/// The technician's rate card. A booking freezes one rate before coverage
/// is applied. Parts are billed separately and never inherit a multiplier.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub enum TechnicianRate {
    #[default]
    Standard,
    Watching(CharacterKind),
    PriorWork(CharacterKind),
}

impl TechnicianRate {
    pub fn quote(
        charger: &crate::components::Charger,
        operator: Option<CharacterKind>,
        at_charger: bool,
    ) -> Self {
        Self::for_service(charger.last_hero_service, operator, at_charger)
    }

    pub fn for_service(
        prior: Option<CharacterKind>,
        operator: Option<CharacterKind>,
        at_charger: bool,
    ) -> Self {
        if let Some(hero) = prior {
            Self::PriorWork(hero)
        } else if let Some(hero) = operator.filter(|_| at_charger) {
            Self::Watching(hero)
        } else {
            Self::Standard
        }
    }

    pub fn multiplier(self) -> f32 {
        match self {
            Self::Standard => 1.,
            Self::Watching(_) => 1.5,
            Self::PriorWork(_) => 2.,
        }
    }

    pub fn hourly(self) -> f32 {
        TECHNICIAN_HOURLY_RATE * self.multiplier()
    }

    pub fn hero(self) -> Option<CharacterKind> {
        match self {
            Self::Standard => None,
            Self::Watching(hero) | Self::PriorWork(hero) => Some(hero),
        }
    }

    pub fn reason(self) -> Option<String> {
        match self {
            Self::Standard => None,
            Self::Watching(hero) => Some(format!("{} is watching", hero.call_sign())),
            Self::PriorWork(hero) => Some(format!("{} worked here", hero.call_sign())),
        }
    }
}

impl kwt_engine::technician::LabourRate for TechnicianRate {
    fn multiplier(self) -> f32 {
        self.multiplier()
    }
}

// Preserve rates already agreed in saves from the Doc-only preview.
impl<'de> serde::Deserialize<'de> for TechnicianRate {
    fn deserialize<D: serde::Deserializer<'de>>(data: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        enum Saved {
            Standard,
            Watching(CharacterKind),
            PriorWork(CharacterKind),
            DocWatching,
            AfterDoc,
        }
        Ok(match Saved::deserialize(data)? {
            Saved::Standard => Self::Standard,
            Saved::Watching(hero) => Self::Watching(hero),
            Saved::PriorWork(hero) => Self::PriorWork(hero),
            Saved::DocWatching => Self::Watching(CharacterKind::Raccoon),
            Saved::AfterDoc => Self::PriorWork(CharacterKind::Raccoon),
        })
    }
}

/// Location labels depend on the campaign's site directory.
pub trait TechnicianLocation {
    fn current_location_name(&self, multi_site: &crate::resources::MultiSiteManager) -> String;
}

impl TechnicianLocation for TechnicianState {
    /// Get current location display name
    fn current_location_name(&self, multi_site: &crate::resources::MultiSiteManager) -> String {
        match self.status() {
            TechStatus::Idle => {
                if let Some(site_id) = self.current_site_id {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("At {}", site.name)
                    } else {
                        "Available".to_string()
                    }
                } else {
                    "Available (No Site)".to_string()
                }
            }
            TechStatus::EnRoute => {
                if let Some(site_id) = self.destination_site_id() {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("Traveling to {}", site.name)
                    } else {
                        "Traveling".to_string()
                    }
                } else {
                    "Traveling".to_string()
                }
            }
            TechStatus::WaitingAtSite => {
                if let Some(site_id) = self.destination_site_id() {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("Waiting at {} to continue", site.name)
                    } else {
                        "Waiting for visible site".to_string()
                    }
                } else {
                    "Waiting for visible site".to_string()
                }
            }
            TechStatus::WalkingOnSite => {
                if let Some(site_id) = self.destination_site_id() {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("At {} (walking)", site.name)
                    } else {
                        "Walking to charger".to_string()
                    }
                } else {
                    "Walking to charger".to_string()
                }
            }
            TechStatus::Repairing => {
                if let Some(site_id) = self.destination_site_id() {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("Repairing at {}", site.name)
                    } else {
                        "Repairing".to_string()
                    }
                } else {
                    "Repairing".to_string()
                }
            }
            TechStatus::LeavingSite => {
                if let Some(site_id) = self.leaving_site_id().or(self.current_site_id) {
                    if let Some(site) = multi_site.get_site(site_id) {
                        format!("Leaving {}", site.name)
                    } else {
                        "Leaving site".to_string()
                    }
                } else {
                    "Leaving site".to_string()
                }
            }
        }
    }
}

/// Calculate travel time between two sites based on their archetypes
/// Returns travel time in game seconds
pub fn calculate_travel_time(
    from: crate::resources::SiteArchetype,
    to: crate::resources::SiteArchetype,
) -> f32 {
    // Base times in minutes (convert to seconds)
    const BASE_TRAVEL: f32 = 10.0 * 60.0; // 10 min within same area
    const MEDIUM_TRAVEL: f32 = 20.0 * 60.0; // 20 min cross-district
    const LONG_TRAVEL: f32 = 35.0 * 60.0; // 35 min across town

    // Same archetype = quick (5 min) - sites in same area
    if from == to {
        return 5.0 * 60.0;
    }

    use crate::resources::SiteArchetype;

    match (from, to) {
        // Commercial cluster (short distances)
        (SiteArchetype::ParkingLot, SiteArchetype::GasStation)
        | (SiteArchetype::GasStation, SiteArchetype::ParkingLot) => BASE_TRAVEL,

        // Fleet sites are far from everything
        (SiteArchetype::FleetDepot, _) | (_, SiteArchetype::FleetDepot) => LONG_TRAVEL,

        // Default: medium travel
        _ => MEDIUM_TRAVEL,
    }
}
