//! Stable appearance for the whole visit, from the windscreen to the plug.
//! The walk clip, shoe patches and finger bind pose belong to the same body.
use super::{HackerVariant, RobberVariant, Role, TechnicianGender};
use kilowatt_tycoon::resources::SiteArchetype;

macro_rules! people {
    ($($id:ident => $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(super) enum Model { $($id),+ }
        pub(super) const FILES: [&str; [$($file),+].len()] = [$($file),+];
        impl Model {
            pub(super) fn gait(self) -> &'static [u8] {
                match self {
                    $(Self::$id => include_bytes!(concat!("../../art/people/", $file, ".gait"))),+
                }
            }
        }
    };
}

people! {
    Motorist => "man-in-t-shirt",
    Sweater => "woman-in-sweater",
    Executive => "business-woman",
    Teacher => "teacher",
    Foreman => "construction-worker",
    Technician => "female-mechanic",
    Hiker => "hiker",
    Student => "hoodie-teen",
    Runner => "female-athlete",
    Retiree => "elderly-woman",
    Angler => "fisherman",
    Guitarist => "guitarist",
    Pilot => "female-pilot",
    Mechanic => "mechanic",
    Skater => "teen-girl",
    Explorer => "jungle-explorer",
    Commuter => "businessman",
    Nurse => "nurse",
    Shopper => "woman",
    Firefighter => "firefighter",
}

use Model::*;

// Preserve the first eight looks for saved scenes and director fixtures.
// The guitar and backpack need space behind the shoulders, so their owners
// stay on the sidewalks. Riders keep the same body on and off the saddle.
pub(super) const DRIVERS: u8 = 21;
pub(super) const GUITAR: u8 = DRIVERS;
pub(super) const SKATER: u8 = DRIVERS + 1;
pub(super) const FIRE: u8 = SKATER + 1;
pub(super) const BIKE: u8 = FIRE + 1;
pub(super) const KITS: u8 = 6;
pub(in crate::live) const FOREMAN: u8 = BIKE + KITS;
pub(in crate::live) const FITTER: u8 = FOREMAN + 1;
const LOOKS: [(Model, usize); (FITTER + 1) as usize] = [
    (Motorist, 0),
    (Sweater, 0),
    (Executive, 0),
    (Teacher, 0),
    (Sweater, 1),
    (Motorist, 1),
    (Executive, 1),
    (Teacher, 1),
    (Runner, 0),
    (Retiree, 0),
    (Angler, 0),
    (Pilot, 0),
    (Mechanic, 0),
    (Explorer, 0),
    (Runner, 1),
    (Retiree, 1),
    (Angler, 1),
    (Mechanic, 1),
    (Commuter, 0),
    (Nurse, 0),
    (Shopper, 0),
    (Guitarist, 0),
    (Skater, 0),
    (Firefighter, 0),
    (Motorist, 2),
    (Pilot, 1),
    (Motorist, 3),
    (Pilot, 2),
    (Skater, 2),
    (Mechanic, 2),
    (Foreman, 0),
    (Technician, 0),
];

impl Role {
    pub(super) fn costume(self) -> (Model, usize) {
        match self {
            Self::Customer(i) | Self::Cabin(i) | Self::Rider(_, i) => LOOKS[i as usize],
            Self::Technician(TechnicianGender::Male) => (Foreman, 0),
            Self::Technician(TechnicianGender::Female) => (Technician, 0),
            Self::Robber(RobberVariant::Black) => (Hiker, 0),
            Self::Robber(RobberVariant::Pink) => (Explorer, 1),
            Self::Hacker(HackerVariant::Green) => (Student, 0),
            Self::Hacker(HackerVariant::Purple) => (Skater, 1),
        }
    }

    pub(super) fn look(self) -> Option<u8> {
        match self {
            Self::Customer(i) | Self::Cabin(i) | Self::Rider(_, i) => Some(i),
            _ => None,
        }
    }

    pub(super) fn one_handed(self) -> bool {
        matches!(self, Self::Customer(5 | 6 | 8 | 13 | 18))
    }

    pub(super) fn phone(self) -> bool {
        matches!(
            self,
            Self::Customer(0 | 2 | 5 | 6 | 8 | 11 | 13 | 14 | 17 | 18 | 20 | FIRE)
        )
    }
}

pub(super) fn rider(seed: u8, active: impl Iterator<Item = Role>) -> u8 {
    let mut faces = [0; FILES.len()];
    let mut suits = [0; LOOKS.len()];
    for other in active {
        if let Role::Rider(_, i) = other {
            faces[other.costume().0 as usize] += 1;
            suits[i as usize] += 1;
        }
    }
    let count = KITS;
    (0..count)
        .map(|i| BIKE + (seed % count + i) % count)
        .min_by_key(|&i| (suits[i as usize], faces[LOOKS[i as usize].0 as usize]))
        .unwrap()
}

/// Pick once per arrival. Spread the faces before reusing an
/// outfit. A boat skipper needs flat soles and a clear back for the rail.
/// Crew on site. Keep these two workwear outfits out of the general
/// driver rotation, whose indices are also used for saved passenger looks.
pub(super) fn quarry(seed: u8, active: impl Iterator<Item = Role>) -> u8 {
    let mut count = [0; LOOKS.len()];
    let mut faces = [0; FILES.len()];
    for role in active {
        if let Role::Customer(i) | Role::Cabin(i) = role {
            count[i as usize] += 1;
            faces[LOOKS[i as usize].0 as usize] += 1;
        }
    }
    [FOREMAN, FITTER, 12, 17, 5, 0, 4, 1]
        .into_iter()
        .enumerate()
        .min_by_key(|&(k, i)| {
            (
                faces[LOOKS[i as usize].0 as usize],
                count[i as usize],
                k / 4,
                (k + seed as usize) % 4,
            )
        })
        .unwrap()
        .1
}

pub(super) fn customer(
    seed: u8,
    active: impl Iterator<Item = Role>,
    boat: bool,
    site: Option<SiteArchetype>,
) -> u8 {
    let mut faces = [0usize; FILES.len()];
    let mut looks = [0usize; LOOKS.len()];
    for role in active {
        if let Role::Customer(i) | Role::Cabin(i) = role {
            looks[i as usize] += 1;
        }
        faces[role.costume().0 as usize] += 1;
    }
    // A small local preference leaves room for visiting drivers. A larger
    // group always gets a new face before a second local in another coat.
    let local = match (boat, site) {
        (true, _) => Some(Angler),
        (_, Some(SiteArchetype::Frostpeak)) => Some(Sweater),
        (_, Some(SiteArchetype::FleetDepot)) => Some(Mechanic),
        _ => None,
    };
    (0..DRIVERS)
        .map(|n| (seed % DRIVERS + n) % DRIVERS)
        .filter(|&i| {
            let m = LOOKS[i as usize].0;
            if matches!(site, Some(SiteArchetype::Frostpeak)) {
                // Use long sleeves and outdoor gear at the trailhead.
                return matches!(m, Sweater | Angler | Mechanic | Pilot | Retiree);
            }
            (!boat || !matches!(m, Executive | Teacher | Mechanic | Commuter | Nurse))
                && (m != Angler || boat || matches!(site, Some(SiteArchetype::Marina)))
        })
        .min_by_key(|&i| {
            let m = LOOKS[i as usize].0;
            (
                faces[m as usize],
                looks[i as usize],
                seed.is_multiple_of(3) && local.is_some_and(|p| p != m),
            )
        })
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riders_spread_four_builds_before_repeating_and_use_every_kit() {
        let mut active = Vec::new();
        for _ in 0..KITS {
            let i = rider(255, active.iter().copied());
            let next = Role::Rider(super::super::VehicleType::Scooter, i);
            if active.len() < 4 {
                assert!(
                    active
                        .iter()
                        .all(|r: &Role| r.costume().0 != next.costume().0)
                );
            }
            assert!(!active.contains(&next));
            active.push(next);
        }
    }

    #[test]
    fn arrivals_use_different_bodies_then_clothes_and_stay_in_range() {
        for (boat, site, bodies, outfits, first) in [
            (false, SiteArchetype::Marina, 13, 21, Motorist),
            (false, SiteArchetype::FleetDepot, 12, 19, Mechanic),
            (true, SiteArchetype::Marina, 8, 13, Angler),
        ] {
            let mut active = Vec::new();
            for seed in (0..=u8::MAX).step_by(3) {
                let i = customer(seed, active.iter().copied(), boat, Some(site));
                let role = Role::Customer(i);
                let model = role.costume().0;
                assert!(i < DRIVERS);
                if active.is_empty() {
                    assert_eq!(model, first);
                }
                if active.len() < bodies {
                    assert!(!active.iter().any(|r| r.costume().0 == model));
                }
                if active.len() < outfits {
                    assert!(!active.contains(&Role::Cabin(i)));
                }
                assert!(
                    !boat || !matches!(model, Executive | Teacher | Mechanic | Commuter | Nurse)
                );
                active.push(Role::Cabin(i));
            }
        }
    }
}
