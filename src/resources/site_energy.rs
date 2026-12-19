//! Site energy resources for power dispatch, utility billing, solar, and battery storage.

use bevy::prelude::*;
pub use kwt_engine::energy::{EnergyBalance, EnergyInterval, GridImport};
pub(super) use kwt_engine::metering::meter_default;
pub use kwt_engine::metering::{
    BessMode, BessState, DAYS_PER_BILLING_PERIOD, SiteEnergyConfig, SolarState, TouPeriod,
    UtilityMeter,
};

/// Last reading in each 20-second interval of this local utility day.
/// Both the in-game and connected owner record once when the bill advances.
/// Opening the chart or reconnecting never changes a stored reading.
#[derive(Default, Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PowerHistory(std::collections::VecDeque<(f32, f32)>);

impl PowerHistory {
    pub const SAMPLES: usize = 48;

    pub fn record(&mut self, at: f32, kw: f32) {
        if let Some(&(last, _)) = self.0.back() {
            if at < last {
                self.0.clear();
            } else if (at / 20.).floor() == (last / 20.).floor() {
                self.0.pop_back();
            }
        }
        self.0.push_back((at, kw));
        if self.0.len() > Self::SAMPLES {
            self.0.pop_front();
        }
    }

    pub fn readings(&self) -> &std::collections::VecDeque<(f32, f32)> {
        &self.0
    }

    pub fn valid(&self) -> bool {
        self.0.len() <= Self::SAMPLES
            && self
                .0
                .iter()
                .all(|(t, k)| (0.0..=86400.).contains(t) && k.is_finite() && *k >= 0.)
            && self
                .0
                .iter()
                .zip(self.0.iter().skip(1))
                .all(|(a, b)| a.0 < b.0)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Type of grid event that temporarily modifies import and export rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GridEventType {
    RecordDemand,
    GeneratorTrip,
    TransmissionConstraint,
    HeatEmergency,
    UnexpectedPlantOutage,
    RenewableShortfall,
    GridCongestion,
    /// Vietnam-style grid brownout: utility capacity temporarily reduced by 40%.
    Brownout,
}

impl GridEventType {
    pub const ALL: &[GridEventType] = &[
        GridEventType::RecordDemand,
        GridEventType::GeneratorTrip,
        GridEventType::TransmissionConstraint,
        GridEventType::HeatEmergency,
        GridEventType::UnexpectedPlantOutage,
        GridEventType::RenewableShortfall,
        GridEventType::GridCongestion,
        GridEventType::Brownout,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            GridEventType::RecordDemand => "Record Demand",
            GridEventType::GeneratorTrip => "Generator Trip",
            GridEventType::TransmissionConstraint => "Transmission Constraint",
            GridEventType::HeatEmergency => "Heat Emergency",
            GridEventType::UnexpectedPlantOutage => "Plant Outage",
            GridEventType::RenewableShortfall => "Renewable Shortfall",
            GridEventType::GridCongestion => "Grid Congestion",
            GridEventType::Brownout => "Brownout",
        }
    }

    pub fn headline(&self, weather: crate::resources::WeatherType) -> &'static str {
        use crate::resources::WeatherType;
        match self {
            GridEventType::RecordDemand => match weather {
                WeatherType::Heatwave | WeatherType::Sunny => {
                    "Everyone's cranking the AC - grid maxed out!"
                }
                WeatherType::Cold => "Heaters on full blast - grid maxed out!",
                _ => "Record energy demand - grid maxed out!",
            },
            GridEventType::GeneratorTrip => "Major generator tripped offline - prices spiking!",
            GridEventType::TransmissionConstraint => "Power lines jammed - local rates surging!",
            GridEventType::HeatEmergency => "Heat wave declared - grid operator calls emergency!",
            GridEventType::UnexpectedPlantOutage => "Power plant down - wholesale prices soaring!",
            GridEventType::RenewableShortfall => {
                "Wind died, clouds rolled in - renewables tanking!"
            }
            GridEventType::GridCongestion => "Grid bottleneck - congestion fees kicking in!",
            GridEventType::Brownout => "Grid brownout declared - utility slashing your capacity!",
        }
    }

    /// Relative weight for this event given the current weather.
    /// A weight of 0.0 means the event cannot occur in that weather.
    pub fn weather_weight(&self, weather: crate::resources::WeatherType) -> f32 {
        use crate::resources::WeatherType;
        match self {
            GridEventType::HeatEmergency => match weather {
                WeatherType::Heatwave => 3.0,
                WeatherType::Sunny => 1.0,
                WeatherType::Overcast => 0.5,
                WeatherType::Rainy | WeatherType::Cold => 0.0,
            },
            GridEventType::RecordDemand => match weather {
                WeatherType::Heatwave => 2.0,
                WeatherType::Sunny => 1.5,
                WeatherType::Overcast => 1.0,
                WeatherType::Rainy | WeatherType::Cold => 0.5,
            },
            GridEventType::RenewableShortfall => match weather {
                WeatherType::Rainy => 2.0,
                WeatherType::Overcast => 1.5,
                WeatherType::Cold => 1.0,
                WeatherType::Sunny | WeatherType::Heatwave => 0.5,
            },
            GridEventType::Brownout => match weather {
                WeatherType::Heatwave => 3.0,
                WeatherType::Sunny => 1.5,
                WeatherType::Overcast => 0.5,
                WeatherType::Rainy | WeatherType::Cold => 0.0,
            },
            GridEventType::GeneratorTrip
            | GridEventType::TransmissionConstraint
            | GridEventType::UnexpectedPlantOutage
            | GridEventType::GridCongestion => 1.0,
        }
    }

    pub fn import_multiplier(&self) -> f32 {
        match self {
            GridEventType::RecordDemand => 1.5,
            GridEventType::GeneratorTrip => 1.3,
            GridEventType::TransmissionConstraint => 1.4,
            GridEventType::HeatEmergency => 2.0,
            GridEventType::UnexpectedPlantOutage => 1.5,
            GridEventType::RenewableShortfall => 1.2,
            GridEventType::GridCongestion => 1.3,
            GridEventType::Brownout => 2.5,
        }
    }

    pub fn export_multiplier(&self) -> f32 {
        match self {
            GridEventType::RecordDemand => 3.0,
            GridEventType::GeneratorTrip => 4.0,
            GridEventType::TransmissionConstraint => 3.5,
            GridEventType::HeatEmergency => 5.0,
            GridEventType::UnexpectedPlantOutage => 6.0,
            GridEventType::RenewableShortfall => 2.5,
            GridEventType::GridCongestion => 2.0,
            GridEventType::Brownout => 8.0,
        }
    }

    /// Fraction of grid capacity removed during this event (0.0 = none).
    /// Only `Brownout` reduces capacity; all others just affect rates.
    pub fn capacity_reduction(&self) -> f32 {
        match self {
            GridEventType::Brownout => 0.40,
            _ => 0.0,
        }
    }
}

/// Per-site grid event state.
///
/// Tracks active grid events that apply temporary multipliers to both
/// import and export TOU rates for sites with `challenge_level >= 2`.
/// Level 1 sites never tick this and use plain TOU rates.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GridEventState {
    /// Active grid event (if any)
    pub active_event: Option<GridEventType>,
    /// Game time at which the active grid event expires
    pub event_end_time: f32,
    /// Game time of the last grid-event roll (to throttle rolls to ~1/hr)
    pub last_event_roll_time: f32,
    /// Export revenue accumulated during grid events today (reset at day boundary)
    pub event_revenue_today: f32,
    /// Revenue accumulated during the current grid event (reset when event ends)
    pub current_event_revenue: f32,
    /// Import surcharge cost accumulated during grid events today (reset at day boundary)
    pub event_import_surcharge_today: f32,
    /// Best (highest export multiplier) grid event seen today
    pub best_event_type: Option<GridEventType>,
    /// Export multiplier of the best grid event seen today
    pub best_event_export_multiplier: f32,
}

impl Default for GridEventState {
    fn default() -> Self {
        Self {
            active_event: None,
            event_end_time: 0.0,
            last_event_roll_time: 0.0,
            event_revenue_today: 0.0,
            current_event_revenue: 0.0,
            event_import_surcharge_today: 0.0,
            best_event_type: None,
            best_event_export_multiplier: 0.0,
        }
    }
}

impl GridEventState {
    /// Current import multiplier (1.0 when no event is active).
    pub fn current_import_multiplier(&self) -> f32 {
        self.active_event.map_or(1.0, |e| e.import_multiplier())
    }

    /// Current export multiplier (1.0 when no event is active).
    pub fn current_export_multiplier(&self) -> f32 {
        self.active_event.map_or(1.0, |e| e.export_multiplier())
    }

    /// Advance grid event state for this tick.
    ///
    /// `challenge_level`: site difficulty -- controls event probability
    /// `game_time`: current absolute game time (for event timing)
    /// `weather`: current weather, used to weight which events can occur
    /// `rng`: random number generator
    pub fn tick(
        &mut self,
        challenge_level: u8,
        game_time: f32,
        weather: crate::resources::WeatherType,
        rng: &mut impl rand::Rng,
    ) {
        if self.active_event.is_some() && game_time >= self.event_end_time {
            self.active_event = None;
        }

        let event_chance = match challenge_level {
            0..=1 => 0.0,
            2 => 0.05,
            3 => 0.12,
            4 => 0.18,
            _ => 0.25,
        };

        let hours_since_last_roll = (game_time - self.last_event_roll_time) / 3600.0;
        if self.active_event.is_none() && hours_since_last_roll >= 1.0 && event_chance > 0.0 {
            self.last_event_roll_time = game_time;

            let roll: f32 = rng.random();
            if roll < event_chance {
                let total_weight: f32 = GridEventType::ALL
                    .iter()
                    .map(|e| e.weather_weight(weather))
                    .sum();

                if total_weight > 0.0 {
                    let mut pick = rng.random::<f32>() * total_weight;
                    let mut chosen = GridEventType::ALL[0];
                    for &candidate in GridEventType::ALL {
                        let w = candidate.weather_weight(weather);
                        pick -= w;
                        if pick <= 0.0 {
                            chosen = candidate;
                            break;
                        }
                    }

                    let duration_hours: f32 = 2.0 + rng.random::<f32>() * 4.0;
                    let duration_seconds = duration_hours * 3600.0;

                    self.active_event = Some(chosen);
                    self.event_end_time = game_time + duration_seconds;
                    self.current_event_revenue = 0.0;
                }
            }
        }

        if let Some(event) = self.active_event
            && event.export_multiplier() > self.best_event_export_multiplier
        {
            self.best_event_export_multiplier = event.export_multiplier();
            self.best_event_type = Some(event);
        }
    }

    /// Reset daily tracking (call at day boundary)
    pub fn reset_daily(&mut self) {
        self.active_event = None;
        self.event_end_time = 0.0;
        self.last_event_roll_time = 0.0;
        self.event_revenue_today = 0.0;
        self.current_event_revenue = 0.0;
        self.event_import_surcharge_today = 0.0;
        self.best_event_type = None;
        self.best_event_export_multiplier = 0.0;
    }
}

/// Carbon credit market rates for renewable energy incentives
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CarbonCreditMarket {
    /// Current rate in dollars per 500 kWh (fluctuates 50-100)
    pub rate_per_500kwh: f32,
}

impl Default for CarbonCreditMarket {
    fn default() -> Self {
        Self {
            rate_per_500kwh: 75.0, // Start at $0.15/kWh
        }
    }
}

impl CarbonCreditMarket {
    /// Rate per kWh ($0.10-$0.20, centered at $0.15)
    pub fn rate_per_kwh(&self) -> f32 {
        self.rate_per_500kwh / 500.0
    }

    /// Randomize rate within bounds (call at start of each day)
    pub fn fluctuate(&mut self, rng: &mut impl rand::Rng) {
        // Random value between 50.0 and 100.0 ($0.10-$0.20 per kWh)
        self.rate_per_500kwh = rng.random_range(50.0..=100.0);
    }
}
