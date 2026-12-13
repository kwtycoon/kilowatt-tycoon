//! Electrical compatibility of cabinets, leads and vehicle inlets.
mod wear;
use crate::driver::{VehiclePort, VehicleType};
use serde::{Deserialize, Serialize};
pub use wear::LeadWear;

/// Charger type enum
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ChargerType {
    #[default]
    DcFast,
    AcLevel2,
}

impl ChargerType {
    pub fn display_name(&self) -> &'static str {
        match self {
            ChargerType::DcFast => "DCFC",
            ChargerType::AcLevel2 => "L2",
        }
    }

    /// Power factor for this charger type.
    /// DC Fast Chargers typically have active power factor correction (PFC).
    /// The game meters AC at the vehicle inlet with unity power factor.
    pub fn power_factor(&self) -> f32 {
        match self {
            ChargerType::DcFast => 0.95, // Active PFC per spec
            ChargerType::AcLevel2 => 1.0,
        }
    }
}

/// Front view of a North American vehicle inlet. The matching plug face is
/// mirrored when turned towards the viewer. The DC head has clearance for
/// the two unused upper AC pins, with no metal terminals in those positions.
/// Use CS (the Type 1 connection switch) for the proximity circuit.
pub const CONTACTS: [&str; 7] = ["L2/N", "L1", "PE", "CP", "CS", "DC−", "DC+"];
pub const CONTACT_NAMES: [&str; 7] = [
    "Line 2 / neutral",
    "Line 1",
    "Protective earth",
    "Control pilot",
    "Connection switch",
    "DC negative",
    "DC positive",
];

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum ConnectorStandard {
    J1772,
    Ccs1,
    Nacs,
    Mcs,
}

impl ConnectorStandard {
    pub const ALL: [Self; 4] = [Self::J1772, Self::Ccs1, Self::Nacs, Self::Mcs];

    /// Illustrative continuous DC current through a cooled lead. Our NACS
    /// limit is the 250 kW that 400 V cars reach on that connector.
    pub const fn dc_amps(self) -> f32 {
        match self {
            Self::J1772 => 0.,
            Self::Ccs1 => 500.,
            Self::Nacs => 625.,
            Self::Mcs => 3000.,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::J1772 => "J1772",
            Self::Ccs1 => "CCS1",
            Self::Nacs => "NACS",
            Self::Mcs => "MCS",
        }
    }

    pub const fn positions(self) -> usize {
        match self {
            Self::J1772 | Self::Nacs => 5,
            Self::Ccs1 | Self::Mcs => 7,
        }
    }

    pub const fn terminals(self) -> std::ops::Range<usize> {
        match self {
            Self::Ccs1 => 2..7,
            _ => 0..self.positions(),
        }
    }

    pub const fn labels(self, dc: bool) -> [&'static str; 7] {
        match self {
            Self::Mcs => ["PHY1", "PHY2", "PE", "ID", "CE", "DC−", "DC+"],
            Self::Nacs if dc => ["DC+", "DC−", "PE", "CP", "PP", "", ""],
            Self::Nacs => ["L1", "L2/N", "PE", "CP", "PP", "", ""],
            Self::Ccs1 | Self::J1772 => CONTACTS,
        }
    }

    pub const fn descriptions(self, dc: bool) -> [&'static str; 7] {
        match self {
            Self::Mcs => [
                "Ethernet +",
                "Ethernet −",
                "Protective earth",
                "Insertion detection",
                "Charge enable",
                "DC negative",
                "DC positive",
            ],
            Self::Nacs => [
                if dc { "DC positive" } else { "Line 1" },
                if dc {
                    "DC negative"
                } else {
                    "Line 2 / neutral"
                },
                "Protective earth",
                "Control pilot",
                "Proximity pilot",
                "",
                "",
            ],
            Self::Ccs1 | Self::J1772 => CONTACT_NAMES,
        }
    }

    pub const fn power_pair(self) -> usize {
        match self {
            Self::J1772 | Self::Nacs => 0,
            Self::Ccs1 | Self::Mcs => 5,
        }
    }

    pub const fn supports(self, mode: ChargerType) -> bool {
        match self {
            Self::J1772 => matches!(mode, ChargerType::AcLevel2),
            Self::Ccs1 | Self::Mcs => matches!(mode, ChargerType::DcFast),
            Self::Nacs => true,
        }
    }

    pub fn fits(self, inlet: Self) -> bool {
        self == inlet || (self == Self::J1772 && inlet == Self::Ccs1)
    }
}

/// Leads A and B share one channel. B is absent on a single-lead dispenser.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct LeadSet {
    pub a: ConnectorStandard,
    pub b: Option<ConnectorStandard>,
}

impl LeadSet {
    pub const fn single(a: ConnectorStandard) -> Self {
        Self { a, b: None }
    }

    pub const fn dual(a: ConnectorStandard, b: ConnectorStandard) -> Self {
        Self { a, b: Some(b) }
    }

    pub fn count(self) -> usize {
        1 + usize::from(self.b.is_some())
    }

    pub fn standard(self, head: usize) -> ConnectorStandard {
        match head {
            0 => self.a,
            1 => self.b.expect("no second lead"),
            _ => panic!("invalid lead"),
        }
    }

    pub fn matching(self, port: VehiclePort, mode: ChargerType) -> Option<usize> {
        if !port.kind.is_compatible_with(mode) {
            return None;
        }
        (0..self.count()).find(|&head| {
            let lead = self.standard(head);
            lead.supports(mode) && lead.fits(port.inlet)
        })
    }

    pub fn mixed(self) -> bool {
        self.b.is_some_and(|b| b != self.a)
    }

    pub fn accepts(self, vehicle: VehicleType, mode: ChargerType) -> bool {
        vehicle.is_compatible_with(mode)
            && (0..self.count()).any(|i| {
                let standard = self.standard(i);
                standard.supports(mode) && vehicle.inlet_for(standard).is_some()
            })
    }

    pub fn factory(mode: ChargerType, kw: f32) -> Self {
        use ConnectorStandard::*;
        match mode {
            ChargerType::AcLevel2 => Self::single(J1772),
            ChargerType::DcFast if kw as u32 != 100 && kw > 20. => Self::dual(Ccs1, Ccs1),
            ChargerType::DcFast => Self::single(Ccs1),
        }
    }
}
