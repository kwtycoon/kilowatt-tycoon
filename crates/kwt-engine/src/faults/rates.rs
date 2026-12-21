//! Model-specific game balance. The solo clock advances a day in a minute.
//! Connected play uses separate annual targets for short and long incidents.
use crate::charger::{Charger, ChargerType, ConnectorStandard, FaultType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultPace {
    Quiet,
    Solo,
    Connected,
}

pub struct FaultRates {
    /// Incidents per accelerated game day, before tier, age and upkeep.
    pub per_day: f32,
    pub software_per_year: f32,
    pub hardware_per_year: f32,
    /// Solo percentages. Connected uses the same relative weights within
    /// each group. The remainder is the power module share.
    payment: u32,
    firmware: u32,
    cable: u32,
}

const fn rates(
    per_day: f32,
    software_per_year: f32,
    hardware_per_year: f32,
    payment: u32,
    firmware: u32,
    cable: u32,
) -> FaultRates {
    FaultRates {
        per_day,
        software_per_year,
        hardware_per_year,
        payment,
        firmware,
        cable,
    }
}

static LEVEL_2: FaultRates = rates(0.05, 5., 0.6, 30, 45, 20);
static DC_50: FaultRates = rates(0.10, 7., 0.85, 25, 40, 15);
static DC_100: FaultRates = rates(0.10, 8., 1., 25, 40, 15);
static DC_150: FaultRates = rates(0.12, 10., 1.1, 25, 40, 15);
static DC_350: FaultRates = rates(0.14, 12., 1.4, 20, 35, 18);
static MEGAWATT: FaultRates = rates(0.21, 18., 1.8, 10, 30, 30);

impl FaultRates {
    pub fn daily_rate(&self, pace: FaultPace) -> f32 {
        match pace {
            FaultPace::Quiet => 0.,
            FaultPace::Solo => self.per_day,
            FaultPace::Connected => (self.software_per_year + self.hardware_per_year) / 365.,
        }
    }

    /// None selects a drawer. Its failure reduces available power without
    /// raising a cabinet-wide fault or interrupting a healthy second path.
    pub fn pick(&self, pace: FaultPace, roll: f64) -> Option<FaultType> {
        let software = f64::from(self.payment + self.firmware);
        let share = match pace {
            FaultPace::Connected => {
                f64::from(self.software_per_year)
                    / (f64::from(self.software_per_year) + f64::from(self.hardware_per_year))
            }
            _ => software / 100.,
        };
        if roll < share {
            return Some(if roll * software < share * f64::from(self.payment) {
                FaultType::PaymentError
            } else {
                FaultType::FirmwareFault
            });
        }
        let hardware = (roll - share) / (1. - share) * (100. - software);
        if hardware < 5. {
            Some(FaultType::GroundFault)
        } else if hardware < f64::from(5 + self.cable)
            || software + f64::from(5 + self.cable) == 100.
        {
            Some(FaultType::CableDamage)
        } else {
            None
        }
    }
}

impl<O> Charger<O> {
    pub fn fault_rates(&self) -> &'static FaultRates {
        match self.charger_type {
            ChargerType::AcLevel2 => &LEVEL_2,
            ChargerType::DcFast if self.lead_set().a == ConnectorStandard::Mcs => &MEGAWATT,
            ChargerType::DcFast => match self.rated_power_kw {
                kw if kw <= 50. => &DC_50,
                kw if kw <= 100. => &DC_100,
                kw if kw <= 150. => &DC_150,
                _ => &DC_350,
            },
        }
    }

    pub fn fault_probability_at(&self, pace: FaultPace, hours: f32) -> f64 {
        const WEEK_HOURS: f32 = 168.;
        let age = 1.5 - 0.5 * bevy::math::ops::exp(-(self.operating_hours as f32) / WEEK_HOURS);
        let daily = self.fault_rates().daily_rate(pace) * self.tier.fault_multiplier();
        f64::from(daily * age) * f64::from(hours.max(0.)) / 24.
    }
}
