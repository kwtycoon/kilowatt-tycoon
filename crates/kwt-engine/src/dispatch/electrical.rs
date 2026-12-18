//! Phase assignment, breaker ratings and binding limits.
use serde::{Deserialize, Serialize};
pub const SQRT_3: f32 = 1.732_050_8;
const CONTINUOUS: f32 = 1.25;
pub const STANDARD_AMPS: &[u16] = &[
    15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80, 90, 100, 110, 125, 150, 175, 200, 225, 250, 300,
    350, 400, 450, 500, 600, 700, 800, 1000, 1200, 1600, 2000, 2500, 3000, 4000, 5000, 6000,
];

/// Electrical phase assignment
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Phase {
    #[default]
    A,
    B,
    C,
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

    pub fn merge(self, other: Self) -> Self {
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

pub fn standard(continuous_amps: f32) -> u16 {
    if continuous_amps <= 0. {
        return 0;
    }
    STANDARD_AMPS
        .iter()
        .copied()
        .find(|&amp| f32::from(amp) >= CONTINUOUS * continuous_amps)
        .unwrap_or(0)
}

/// Largest whole kVA that fits a single three-phase main in the catalogue.
/// Use this when sizing a new service. An invalid existing breaker must
/// still fail closed in `standard`.
pub fn max_three_phase_kva(volts: u16) -> f32 {
    let amps = f32::from(*STANDARD_AMPS.last().unwrap()) / CONTINUOUS;
    (amps * f32::from(volts) * SQRT_3 / 1000.).floor()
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
    pub fn phases(self, kva: f32) -> [f32; 3] {
        match self.phase {
            None => [kva / 3.; 3],
            Some(Phase::A) => [kva, 0., 0.],
            Some(Phase::B) => [0., kva, 0.],
            Some(Phase::C) => [0., 0., kva],
        }
    }
}

/// The most consequential constraint seen in the last dispatch interval.
/// Recomputed each tick, including for the Garage load bank.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum SupplyLimit {
    #[default]
    None,
    Cabinet,
    Row,
    Main,
    Phase,
    Grid,
    Transformer,
    Thermal,
    NoTransformer,
    Shutdown,
}

impl SupplyLimit {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Cabinet => "Cabinet limit",
            Self::Row => "Row limit",
            Self::Main => "Main limit",
            Self::Phase => "Phase limit",
            Self::Grid => "Grid limit",
            Self::Transformer => "Transformer limit",
            Self::Thermal => "Heat limit",
            Self::NoTransformer => "No transformer",
            Self::Shutdown => "Supply off",
        }
    }
}

#[cfg(test)]
#[test]
fn maximum_service_selects_the_largest_breaker_and_an_oversize_service_stays_off() {
    for volts in [380, 480] {
        let kva = max_three_phase_kva(volts);
        let breaker = |power: f32| standard(power / 3. * SQRT_3 * 1000. / f32::from(volts));
        assert_eq!(breaker(kva), *STANDARD_AMPS.last().unwrap());
        assert_eq!(breaker(kva + 1.), 0);
    }
}
