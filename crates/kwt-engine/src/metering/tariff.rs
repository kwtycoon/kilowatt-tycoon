//! Utility tariff boundaries and the daily solar curve.
use bevy::{math::ops, prelude::*};
/// Time-of-use period enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TouPeriod {
    #[default]
    OffPeak,
    OnPeak,
}

impl TouPeriod {
    pub fn display_name(&self) -> &'static str {
        match self {
            TouPeriod::OffPeak => "Off-Peak",
            TouPeriod::OnPeak => "On-Peak",
        }
    }
}

/// Site energy configuration - tariff rates and day cycle settings
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SiteEnergyConfig {
    /// Length of a simulated day in game seconds (for solar curve)
    pub day_length_game_seconds: f32,
    /// Demand averaging window in game seconds (900 = 15 minutes)
    pub demand_window_seconds: f32,
    /// Off-peak energy rate ($/kWh)
    pub off_peak_rate: f32,
    /// On-peak energy rate ($/kWh)
    pub on_peak_rate: f32,
    /// Demand charge rate ($/kW of 15-min peak)
    pub demand_rate_per_kw: f32,
    /// Start of on-peak period as fraction of day (0.0-1.0)
    pub on_peak_start: f32,
    /// End of on-peak period as fraction of day (0.0-1.0)
    pub on_peak_end: f32,
    /// Off-peak solar export buyback rate ($/kWh) -- wholesale price
    pub off_peak_export_rate: f32,
    /// On-peak solar export buyback rate ($/kWh) -- higher demand period
    pub on_peak_export_rate: f32,
}

impl Default for SiteEnergyConfig {
    fn default() -> Self {
        Self {
            day_length_game_seconds: 86400.0, // 24 hours = 86400 game seconds
            demand_window_seconds: 900.0,     // 15 minutes
            off_peak_rate: 0.12,
            on_peak_rate: 0.28,
            demand_rate_per_kw: 15.0,
            on_peak_start: 0.375, // 9am in a 24h day
            on_peak_end: 0.875,   // 9pm in a 24h day
            off_peak_export_rate: 0.04,
            on_peak_export_rate: 0.08,
        }
    }
}

impl SiteEnergyConfig {
    /// Vietnam-style two-component tariff for ScooterHub.
    /// Punitive capacity charge and 30-minute demand window force aggressive DLM.
    pub fn scooter_hub() -> Self {
        Self {
            demand_window_seconds: 1800.0, // 30-minute integration window (Vietnam model)
            demand_rate_per_kw: 25.0,      // punitive capacity charge
            on_peak_rate: 0.35,            // higher on-peak rate
            ..Self::default()
        }
    }

    /// Get the current TOU period based on game time
    pub fn current_tou_period(&self, game_time: f32) -> TouPeriod {
        let day_fraction =
            (game_time % self.day_length_game_seconds) / self.day_length_game_seconds;
        let peak = if self.on_peak_start > self.on_peak_end {
            day_fraction >= self.on_peak_start || day_fraction < self.on_peak_end
        } else {
            day_fraction >= self.on_peak_start && day_fraction < self.on_peak_end
        };
        if peak {
            TouPeriod::OnPeak
        } else {
            TouPeriod::OffPeak
        }
    }

    /// Get the current energy rate based on TOU period
    pub fn current_rate(&self, game_time: f32) -> f32 {
        self.rate(self.current_tou_period(game_time))
    }

    pub(crate) fn rate(&self, period: TouPeriod) -> f32 {
        match period {
            TouPeriod::OffPeak => self.off_peak_rate,
            TouPeriod::OnPeak => self.on_peak_rate,
        }
    }

    /// Get the current solar export buyback rate based on TOU period
    pub fn current_export_rate(&self, game_time: f32) -> f32 {
        match self.current_tou_period(game_time) {
            TouPeriod::OffPeak => self.off_peak_export_rate,
            TouPeriod::OnPeak => self.on_peak_export_rate,
        }
    }

    /// Get solar generation factor (0.0-1.0) based on time of day
    /// Uses a bell curve peaking at "noon" (day_fraction = 0.5)
    pub fn solar_generation_factor(&self, game_time: f32) -> f32 {
        let day_fraction =
            (game_time % self.day_length_game_seconds) / self.day_length_game_seconds;

        // Solar only generates during daylight (roughly 6am-6pm, or 0.25-0.75 of day)
        let sunrise = 0.25;
        let sunset = 0.75;

        if day_fraction < sunrise || day_fraction > sunset {
            return 0.0;
        }

        // Normalize to 0-1 within daylight hours
        let daylight_fraction = (day_fraction - sunrise) / (sunset - sunrise);

        // Bell curve: sin^2 for smooth rise/fall
        let angle = daylight_fraction * std::f32::consts::PI;
        let s = ops::sin(angle);
        s * s
    }
}

impl SiteEnergyConfig {
    /// Split the average metered energy when one Fast frame straddles
    /// a tariff change. No time slicing of the equipment state is needed.
    pub(crate) fn tariff_parts(&self, end: f32, seconds: f32) -> [(TouPeriod, f32); 2] {
        let start = end - seconds;
        let overlap = |a: f32, b: f32| {
            (end.min(b * self.day_length_game_seconds)
                - start.max(a * self.day_length_game_seconds))
            .clamp(0., seconds)
        };
        let on = match (self.current_tou_period(start), self.current_tou_period(end)) {
            (TouPeriod::OnPeak, TouPeriod::OnPeak) => seconds,
            _ if self.on_peak_end < self.on_peak_start => {
                seconds - overlap(self.on_peak_end, self.on_peak_start)
            }
            _ => overlap(self.on_peak_start, self.on_peak_end),
        };
        [(TouPeriod::OffPeak, seconds - on), (TouPeriod::OnPeak, on)]
    }

    pub fn hours_to_transition(&self, time: f32) -> f32 {
        let day = self.day_length_game_seconds;
        if self.on_peak_start == self.on_peak_end {
            return day / 3600.;
        }
        let edge = match self.current_tou_period(time) {
            TouPeriod::OffPeak => self.on_peak_start,
            TouPeriod::OnPeak => self.on_peak_end,
        } * day;
        (edge - time).rem_euclid(day) / 3600.
    }
}
