//! Automatic equipment schedule for the game's charging lineup. Ratings are
//! fictional AC nameplates (see spec/BREAKER_PANELS.md). An installer supplies
//! the secondary sections and matching gear with each cabinet. An outlet, a
//! damaged lead and a change of operating policy never resize a circuit.
use super::{Board, Circuit};
use crate::{
    components::{Charger, ChargerType, Phase},
    resources::{SiteArchetype, SiteState, TileContent},
};

const SQRT_3: f32 = 1.732_050_8;
const CONTINUOUS: f32 = 1.25;
pub const STANDARD_AMPS: &[u16] = &[
    15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80, 90, 100, 110, 125, 150, 175, 200, 225, 250, 300,
    350, 400, 450, 500, 600, 700, 800, 1000, 1200, 1600, 2000, 2500, 3000, 4000, 5000, 6000,
];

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poles {
    PhaseNeutral,
    Two,
    Three,
}

impl Poles {
    pub fn label(self) -> &'static str {
        match self {
            Self::PhaseNeutral => "1P+N",
            Self::Two => "2P",
            Self::Three => "3P",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zone {
    #[default]
    Land,
    Shore,
    Pier,
    ShoreAndPier,
}

impl Zone {
    pub fn label(self) -> &'static str {
        match self {
            Self::Land => "",
            Self::Shore => "Shore GF",
            Self::Pier => "Pier GF",
            Self::ShoreAndPier => "Shore + pier GF",
        }
    }

    fn merge(self, other: Self) -> Self {
        if self == Self::Land {
            other
        } else if other == Self::Land || self == other {
            self
        } else {
            Self::ShoreAndPier
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breaker {
    pub volts: u16,
    pub poles: Poles,
    /// Zero denotes a service outside the equipment catalogue. Fail closed.
    pub amps: u16,
    pub zone: Zone,
}

fn standard(continuous_amps: f32) -> u16 {
    if continuous_amps <= 0. {
        return 0;
    }
    STANDARD_AMPS
        .iter()
        .copied()
        .find(|&amp| f32::from(amp) >= CONTINUOUS * continuous_amps)
        .unwrap_or(0)
}

impl Breaker {
    pub fn label(self) -> String {
        let mut text = format!("{} A · {} V {}", self.amps, self.volts, self.poles.label());
        if self.zone != Zone::Land {
            text.push_str(" · ");
            text.push_str(self.zone.label());
        }
        text
    }
}

/// Each AC bank has a single-phase secondary per supply phase. Imported DC
/// cabinets use a common 480 V three-phase secondary at every property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    pub breaker: Breaker,
    pub input_amps: u16,
    pub phase: Option<Phase>,
}

impl Branch {
    pub fn input_kva(self) -> f32 {
        let single = f32::from(self.input_amps) * f32::from(self.breaker.volts) / 1000.;
        if self.phase.is_some() {
            single
        } else {
            single * SQRT_3
        }
    }

    /// Per-phase apparent power upstream of the ideal secondary sections.
    pub(crate) fn phases(self, kva: f32) -> [f32; 3] {
        match self.phase {
            None => [kva / 3.; 3],
            Some(Phase::A) => [kva, 0., 0.],
            Some(Phase::B) => [0., kva, 0.],
            Some(Phase::C) => [0., 0., kva],
        }
    }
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
        let volts = if site.archetype == SiteArchetype::ScooterHub {
            380
        } else {
            480
        };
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
