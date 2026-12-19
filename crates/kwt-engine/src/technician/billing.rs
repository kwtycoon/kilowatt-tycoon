//! The site accounts for each part and hour once. The host posts gross
//! expenses and warranty recoveries to its own ledger.
use super::TECHNICIAN_HOURLY_RATE;
use crate::charger::{Charger, ChargerType, FaultType};

pub trait LabourRate: Copy + Default + Send + Sync + 'static {
    fn multiplier(self) -> f32;
    fn hourly(self) -> f32 {
        TECHNICIAN_HOURLY_RATE * self.multiplier()
    }
}
impl LabourRate for () {
    fn multiplier(self) -> f32 {
        1.
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Expense {
    Parts,
    Labour,
    Theft,
}

pub trait RepairLedger {
    fn dispatched(&mut self);
    fn expense(&mut self, kind: Expense, gross: f32, recovery: f32);
}

pub fn parts_bill<O>(
    ledger: &mut impl RepairLedger,
    fault: FaultType,
    charger: &Charger<O>,
    warranty: WarrantyTier,
) -> f32 {
    if fault == FaultType::StuckConnector {
        return 0.;
    }
    let gross = fault.parts_price(charger);
    let net = gross * warranty.parts_cost_multiplier(fault);
    ledger.expense(
        if fault == FaultType::CableTheft {
            Expense::Theft
        } else {
            Expense::Parts
        },
        gross,
        gross - net,
    );
    net
}

pub fn field_parts<O>(
    ledger: &mut impl RepairLedger,
    charger: &mut Charger<O>,
    fault: FaultType,
    warranty: WarrantyTier,
) -> f32 {
    let net = parts_bill(ledger, fault, charger, warranty);
    charger.total_repair_opex += net;
    net
}

pub fn labour_bill(
    ledger: &mut impl RepairLedger,
    theft: bool,
    gross: f32,
    warranty: WarrantyTier,
) -> f32 {
    let net = gross * warranty.labor_cost_multiplier();
    ledger.expense(
        if theft {
            Expense::Theft
        } else {
            Expense::Labour
        },
        gross,
        gross - net,
    );
    net
}

pub fn repair_failure_chance(inv: f32) -> f32 {
    if inv <= 10.0 {
        // 30% at $0/hr, linearly to 20% at $10/hr
        0.30 - (inv / 10.0) * 0.10
    } else {
        // 20% at $10/hr, linearly to 5% at $30/hr, clamped
        (0.20 - ((inv - 10.0) / 20.0) * 0.15).max(0.05)
    }
}
/// Extended warranty tier — controls how much of the parts and labour cost is covered on dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum WarrantyTier {
    /// No coverage, no premium.
    #[default]
    None,
    /// Covers GroundFault and CableDamage parts at 100%. Does NOT cover CableTheft.
    Standard,
    /// Covers ALL fault parts at 100%, including CableTheft cable replacement.
    Comprehensive,
    /// Covers ALL fault parts at 100% plus 80% of labour costs.
    Premium,
}

impl WarrantyTier {
    pub fn display_name(&self) -> &'static str {
        match self {
            WarrantyTier::None => "None",
            WarrantyTier::Standard => "Standard",
            WarrantyTier::Comprehensive => "Full",
            WarrantyTier::Premium => "Premium",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            WarrantyTier::None => "No warranty coverage",
            WarrantyTier::Standard => "Damaged parts only. No theft. Price scales with # chargers.",
            WarrantyTier::Comprehensive => {
                "All parts including theft. Price is for all chargers at site. Price will scale with the number of chargers."
            }
            WarrantyTier::Premium => "All parts including theft. 80% of labor covered.",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            WarrantyTier::None => WarrantyTier::Standard,
            WarrantyTier::Standard => WarrantyTier::Comprehensive,
            WarrantyTier::Comprehensive => WarrantyTier::Premium,
            WarrantyTier::Premium => WarrantyTier::None,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            WarrantyTier::None => WarrantyTier::Premium,
            WarrantyTier::Standard => WarrantyTier::None,
            WarrantyTier::Comprehensive => WarrantyTier::Standard,
            WarrantyTier::Premium => WarrantyTier::Comprehensive,
        }
    }

    /// Multiplier applied to parts cost at dispatch. 0.0 = fully covered, 1.0 = no coverage.
    pub fn parts_cost_multiplier(&self, fault_type: FaultType) -> f32 {
        match self {
            WarrantyTier::None => 1.0,
            WarrantyTier::Standard => match fault_type {
                FaultType::GroundFault | FaultType::CableDamage => 0.0,
                _ => 1.0,
            },
            WarrantyTier::Comprehensive | WarrantyTier::Premium => match fault_type {
                FaultType::GroundFault | FaultType::CableDamage | FaultType::CableTheft => 0.0,
                _ => 1.0,
            },
        }
    }

    /// Multiplier applied to labour cost on repair completion. 0.2 = 80% covered, 1.0 = no coverage.
    pub fn labor_cost_multiplier(&self) -> f32 {
        match self {
            WarrantyTier::Premium => 0.2,
            _ => 1.0,
        }
    }

    /// Monthly premium for a single charger at this warranty tier.
    pub fn charger_monthly_premium(&self, charger_type: ChargerType, rated_power_kw: f32) -> f32 {
        match self {
            WarrantyTier::None => 0.0,
            WarrantyTier::Standard => match charger_type {
                ChargerType::AcLevel2 => 40.0,
                ChargerType::DcFast => {
                    if rated_power_kw <= 50.0 {
                        60.0
                    } else if rated_power_kw <= 100.0 {
                        75.0
                    } else if rated_power_kw <= 150.0 {
                        90.0
                    } else {
                        110.0
                    }
                }
            },
            WarrantyTier::Comprehensive => match charger_type {
                ChargerType::AcLevel2 => 65.0,
                ChargerType::DcFast => {
                    if rated_power_kw <= 50.0 {
                        175.0
                    } else if rated_power_kw <= 100.0 {
                        250.0
                    } else if rated_power_kw <= 150.0 {
                        325.0
                    } else {
                        500.0
                    }
                }
            },
            WarrantyTier::Premium => match charger_type {
                ChargerType::AcLevel2 => 130.0,
                ChargerType::DcFast => {
                    if rated_power_kw <= 50.0 {
                        350.0
                    } else if rated_power_kw <= 100.0 {
                        500.0
                    } else if rated_power_kw <= 150.0 {
                        650.0
                    } else {
                        1000.0
                    }
                }
            },
        }
    }
}
