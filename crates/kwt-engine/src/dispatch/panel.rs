//! Automatic equipment schedule for the game's charging lineup. Ratings are
//! fictional AC nameplates (see spec/BREAKER_PANELS.md). An installer supplies
//! the secondary sections and matching gear with each cabinet. An outlet, a
//! damaged lead and a change of operating policy never resize a circuit.
use super::{Board, Branch, Breaker, Circuit, Phase, Poles, SQRT_3, Zone, standard};
use crate::{
    charger::{Charger, ChargerType},
    grid::{SiteGrid, TileContent},
    power::Transformer,
    site::SiteId,
};

/// Physical service installed at the property, independent of the campaign map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ServiceKind {
    #[default]
    Standard,
    Marina,
    ScooterHub,
}
#[derive(Clone, Copy)]
pub struct Service<'a> {
    pub grid: &'a SiteGrid,
    pub kind: ServiceKind,
    pub grid_capacity_kva: f32,
}

pub type Position = (usize, Option<(i32, i32)>);

/// Use numerical order (chg_2 before chg_10) for both physical isolation
/// and energy management. Keep legacy units without pads after the board.
pub fn position(name: &str, pad: Option<(i32, i32)>) -> Position {
    let number = name
        .strip_prefix("chg_")
        .and_then(|s| s.parse().ok())
        .unwrap_or_default();
    (if pad.is_some() { number } else { usize::MAX }, pad)
}

#[derive(Clone, Copy, Debug)]
pub struct CabinetSupply {
    pub model: ChargerType,
    pub kw: f32,
    pub pad: Option<(i32, i32)>,
}

impl<O> From<&Charger<O>> for CabinetSupply {
    fn from(c: &Charger<O>) -> Self {
        Self {
            model: c.charger_type,
            kw: c.rated_power_kw,
            pad: c.grid_position,
        }
    }
}

impl CabinetSupply {
    fn dc_input_amps(self) -> u16 {
        match self.kw {
            kw if kw <= 50. => 72,
            kw if kw <= 100. => 138,
            kw if kw <= 150. => 207,
            kw if kw <= 350. => 462,
            kw if kw <= 1000. => 1320,
            _ => 0,
        }
    }

    fn branch(self, site: Service, ac: &mut usize) -> Branch {
        let zone = if site.kind == ServiceKind::Marina {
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
            let (volts, poles, amps) = if site.kind == ServiceKind::ScooterHub {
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
        let input_amps = self.dc_input_amps();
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
    fn voltage(archetype: ServiceKind) -> u16 {
        if archetype == ServiceKind::ScooterHub {
            380
        } else {
            480
        }
    }

    pub fn max_service_kva(archetype: impl Into<ServiceKind>) -> f32 {
        super::max_three_phase_kva(Self::voltage(archetype.into()))
    }

    /// The main is fixed by the map contract. Rows can use up to the entire
    /// managed supply while other rows are idle. Sum inputs, never handles.
    pub fn new<'a>(
        site: impl Into<Service<'a>>,
        board: Board,
        cabinets: impl IntoIterator<Item = CabinetSupply>,
    ) -> Self {
        let site = site.into();
        let mut ac = 0;
        let branches: Vec<_> = cabinets
            .into_iter()
            .map(|c| c.branch(site, &mut ac))
            .collect();
        debug_assert_eq!(branches.len(), board.count);
        let volts = Self::voltage(site.kind);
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
            main: site.main(outgoing, area),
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

/// Available electrical paths, even when no vehicles are drawing power.
/// The charging disconnects are downstream of the property lighting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SiteSupply {
    #[default]
    Off,
    AcOnly,
    AcAndDc,
}

impl SiteSupply {
    pub fn energized(self) -> bool {
        self != Self::Off
    }

    pub fn feeds<O>(self, charger: &Charger<O>) -> bool {
        self.energized()
            && !charger.isolated
            && (charger.charger_type == ChargerType::AcLevel2
                || (self == Self::AcAndDc && CabinetSupply::from(charger).dc_input_amps() > 0))
    }
}

impl Service<'_> {
    fn main(&self, outgoing: u16, zone: Zone) -> Feeder {
        Feeder::new(
            Electrical::voltage(self.kind),
            self.grid_capacity_kva / 3.,
            outgoing,
            zone,
        )
    }

    /// A protective trip disconnects the whole property, including direct AC.
    /// A site built without a DC bank can still operate on direct AC.
    pub fn supply<'a>(
        &self,
        site: SiteId,
        banks: impl IntoIterator<Item = &'a Transformer>,
    ) -> SiteSupply {
        if self.grid.transformer_outage()
            || self.main(0, Zone::Land).phase_kva <= 0.
            || banks
                .into_iter()
                .any(|t| t.site_id == site && (t.on_fire || t.destroyed))
        {
            return SiteSupply::Off;
        }
        let dc = self.grid.total_transformer_capacity();
        if dc.is_finite() && dc > 0. {
            SiteSupply::AcAndDc
        } else {
            SiteSupply::AcOnly
        }
    }

    /// Combined supply for planning. Direct AC uses its own secondary and
    /// never consumes DC transformer capacity. Dispatch checks each path.
    pub fn effective_capacity_kva(&self) -> f32 {
        if self.grid.transformer_outage() {
            return 0.;
        }
        let bays = self.grid.get_charger_bays();
        let ac = bays.iter().filter(|(_, _, c)| !c.is_dcfc()).count();
        if ac == bays.len() && (ac > 0 || !self.grid.has_transformer()) {
            return self.grid_capacity_kva;
        }
        let ac_kva = if self.kind == ServiceKind::ScooterHub {
            10.56
        } else {
            11.5
        };
        (self.grid.total_transformer_capacity() + ac as f32 * ac_kva).min(self.grid_capacity_kva)
    }

    /// Event and scenario penalties apply to utility supply. Local generation
    /// can offset them without exceeding the main breaker rating.
    pub fn dispatch_limit_kva(&self, event: f32, scenario: f32) -> f32 {
        self.grid_capacity_kva * (1. - (event + scenario).min(0.9))
    }
}
