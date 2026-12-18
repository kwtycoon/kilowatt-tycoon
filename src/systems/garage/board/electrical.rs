//! Automatic equipment schedule for the game's charging lineup. Ratings are
//! fictional AC nameplates (see spec/BREAKER_PANELS.md). An installer supplies
//! the secondary sections and matching gear with each cabinet. An outlet, a
//! damaged lead and a change of operating policy never resize a circuit.
use super::{Board, Circuit};
use crate::{
    components::{Charger, ChargerType, Phase},
    resources::{SiteArchetype, SiteState, TileContent},
};

pub use kwt_engine::dispatch::{Branch, Breaker, Poles, STANDARD_AMPS, Zone};
use kwt_engine::dispatch::{SQRT_3, standard};

pub(crate) type Position = (usize, Option<(i32, i32)>);

/// Use numerical order (chg_2 before chg_10) for both physical isolation
/// and energy management. Keep legacy units without pads after the board.
pub(crate) fn position(name: &str, pad: Option<(i32, i32)>) -> Position {
    let number = name
        .strip_prefix("chg_")
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    (if pad.is_some() { number } else { usize::MAX }, pad)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CabinetSupply {
    pub model: ChargerType,
    pub kw: f32,
    pub pad: Option<(i32, i32)>,
}

impl From<&Charger> for CabinetSupply {
    fn from(c: &Charger) -> Self {
        Self {
            model: c.charger_type,
            kw: c.rated_power_kw,
            pad: c.grid_position,
        }
    }
}

impl CabinetSupply {
    fn branch(self, site: &SiteState, ac: &mut usize) -> Branch {
        let zone = if site.archetype == SiteArchetype::Marina {
            match self
                .pad
                .and_then(|(x, y)| site.grid.get_tile(x, y))
                .and_then(|p| p.linked_parking_bay)
                .map(|(x, y)| site.grid.get_content(x, y))
            {
                Some(TileContent::BoatSlip) => Zone::Pier,
                _ => Zone::Shore,
            }
        } else {
            Zone::Land
        };
        if self.model == ChargerType::AcLevel2 {
            let phase = [Phase::A, Phase::B, Phase::C][*ac % 3];
            *ac += 1;
            let (volts, poles, amps) = if site.archetype == SiteArchetype::ScooterHub {
                (220, Poles::PhaseNeutral, 63)
            } else {
                (240, Poles::Two, 60)
            };
            return Branch {
                breaker: Breaker {
                    volts,
                    poles,
                    amps,
                    zone,
                },
                input_amps: 48,
                phase: Some(phase),
            };
        }
        let input_amps = match self.kw {
            kw if kw <= 50. => 72,
            kw if kw <= 100. => 138,
            kw if kw <= 150. => 207,
            kw if kw <= 350. => 462,
            kw if kw <= 1000. => 1320,
            _ => 0,
        };
        Branch {
            breaker: Breaker {
                volts: 480,
                poles: Poles::Three,
                amps: standard(input_amps.into()),
                zone,
            },
            input_amps,
            phase: None,
        }
    }
}

/// A common upstream disconnect can isolate both types of secondary.
#[derive(Clone, Copy, Debug)]
pub struct Feeder {
    pub breaker: Breaker,
    /// A large outgoing frame can require a larger section than the incomer.
    pub bus_amps: u16,
    pub phase_kva: f32,
}

impl Feeder {
    fn new(volts: u16, phase_kva: f32, outgoing: u16, zone: Zone) -> Self {
        let amps = if phase_kva.is_finite() && phase_kva > 0. {
            standard(phase_kva * SQRT_3 * 1000. / f32::from(volts))
        } else {
            0
        };
        Self {
            breaker: Breaker {
                volts,
                poles: Poles::Three,
                amps,
                zone,
            },
            bus_amps: amps.max(outgoing),
            phase_kva: if amps == 0 { 0. } else { phase_kva },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Electrical {
    pub main: Feeder,
    pub rows: Vec<Feeder>,
    pub branches: Vec<Branch>,
}

impl Electrical {
    fn voltage(archetype: SiteArchetype) -> u16 {
        if archetype == SiteArchetype::ScooterHub {
            380
        } else {
            480
        }
    }

    pub fn max_service_kva(archetype: SiteArchetype) -> f32 {
        kwt_engine::dispatch::max_three_phase_kva(Self::voltage(archetype))
    }

    /// The main is fixed by the map contract. Rows can use up to the entire
    /// managed supply while other rows are idle. Sum inputs, never handles.
    pub(crate) fn new(
        site: &SiteState,
        board: Board,
        cabinets: impl IntoIterator<Item = CabinetSupply>,
    ) -> Self {
        let mut ac = 0;
        let branches: Vec<_> = cabinets
            .into_iter()
            .map(|c| c.branch(site, &mut ac))
            .collect();
        debug_assert_eq!(branches.len(), board.count);
        let volts = Self::voltage(site.archetype);
        let per_leg = site.grid_capacity_kva / 3.;
        let mut outgoing = 0;
        let mut area = Zone::Land;
        let mut rows = Vec::with_capacity(board.row_switches());
        for group in branches.chunks(board.columns()) {
            let mut zone = Zone::Land;
            let mut largest = 0;
            let mut legs = [0.; 3];
            for b in group {
                zone = zone.merge(b.breaker.zone);
                largest = largest.max(b.breaker.amps);
                for (leg, demand) in legs.iter_mut().zip(b.phases(b.input_kva())) {
                    *leg += demand;
                }
            }
            area = area.merge(zone);
            if board.rows() > 1 {
                let demand = legs.into_iter().fold(0., f32::max).min(per_leg);
                let row = Feeder::new(volts, demand, largest, zone);
                outgoing = outgoing.max(row.bus_amps);
                rows.push(row);
            } else {
                outgoing = outgoing.max(largest);
            }
        }
        Self {
            main: Feeder::new(volts, per_leg, outgoing, area),
            rows,
            branches,
        }
    }

    pub fn breaker(&self, board: Board, c: Circuit) -> Breaker {
        match c {
            Circuit::Main => self.main.breaker,
            Circuit::Row(r) => self.rows[r].breaker,
            _ => self.branches[board.index(c)].breaker,
        }
    }
}

#[cfg(test)]
mod tests;
