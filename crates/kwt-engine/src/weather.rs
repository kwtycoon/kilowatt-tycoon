//! Weather and its physical effects. A campaign can supply its own random
//! stream or authored forecast. Continuous stations use an independent,
//! deterministic stream so reconnects and unrelated events cannot reroll it.
use crate::site::CampaignLocation;
use rand::Rng;
use serde::{Deserialize, Serialize};

pub const PERIOD_SECONDS: u32 = 8 * 3600;

impl CampaignLocation {
    /// Difference from the forecast's base temperature, in degrees Fahrenheit.
    pub const fn temperature_offset_f(self) -> f32 {
        match self {
            Self::FirstStreetStation => 5.,
            Self::QuickChargeExpress => -35.,
            Self::CentralFleetPlaza | Self::ScooterAlley => 15.,
            Self::CanalStreet => -12.,
            Self::FrostpeakResort => -57.,
            Self::DirtworksDepot => 11.,
            Self::BreakwaterMarina => -5.,
        }
    }

    /// Transformer thermal models start from the local climate baseline.
    pub fn ambient_temp_c(self) -> f32 {
        25. + self.temperature_offset_f() * 5. / 9.
    }
}

/// Weather type enumeration
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WeatherType {
    #[default]
    Sunny,
    Overcast,
    Rainy,
    Heatwave,
    Cold,
}

impl WeatherType {
    /// Sample the base temperature before applying a site's climate offset.
    fn sample_temperature(self, rng: &mut impl Rng) -> f32 {
        let low = match self {
            Self::Sunny => 75.,
            Self::Overcast => 65.,
            Self::Rainy => 60.,
            Self::Heatwave => 95.,
            Self::Cold => 35.,
        };
        low + rng.random::<f32>() * 10.
    }

    /// Combine the weather effect with the local cold charging penalty.
    pub fn charging_multiplier(self, temperature_f: f32) -> f32 {
        self.charger_health_multiplier() * cold_charging_multiplier(temperature_f)
    }

    /// Get display name for weather type
    pub fn display_name(&self) -> &'static str {
        match self {
            WeatherType::Sunny => "☀ Sunny",
            WeatherType::Overcast => "☁ Overcast",
            WeatherType::Rainy => "🌧 Rainy",
            WeatherType::Heatwave => "🔥 Heatwave",
            WeatherType::Cold => "❄ Cold",
        }
    }

    /// Get emoji icon for weather
    pub fn icon(&self) -> &'static str {
        match self {
            WeatherType::Sunny => "☀",
            WeatherType::Overcast => "☁",
            WeatherType::Rainy => "🌧",
            WeatherType::Heatwave => "🔥",
            WeatherType::Cold => "❄",
        }
    }

    /// Get solar generation multiplier for this weather
    pub fn solar_multiplier(&self) -> f32 {
        match self {
            WeatherType::Sunny => 1.0,
            WeatherType::Overcast => 0.6,
            WeatherType::Rainy => 0.3,
            WeatherType::Heatwave => 1.2, // Hot but very sunny
            WeatherType::Cold => 0.9,     // Clear but winter sun
        }
    }

    /// Get patience depletion multiplier for this weather
    pub fn patience_multiplier(&self) -> f32 {
        match self {
            WeatherType::Sunny => 1.0,
            WeatherType::Overcast => 1.0,
            WeatherType::Rainy => 0.9,    // Drivers more patient in rain
            WeatherType::Heatwave => 1.5, // Very impatient in heat
            WeatherType::Cold => 1.2,     // Somewhat impatient in cold
        }
    }

    /// Get charger health derating multiplier
    pub fn charger_health_multiplier(&self) -> f32 {
        match self {
            WeatherType::Sunny => 1.0,
            WeatherType::Overcast => 1.0,
            WeatherType::Rainy => 0.98,    // Slight moisture risk
            WeatherType::Heatwave => 0.85, // Significant heat stress
            WeatherType::Cold => 0.95,     // Cold affects efficiency
        }
    }

    /// Get demand multiplier (arrival rate modifier)
    pub fn demand_multiplier(&self) -> f32 {
        match self {
            WeatherType::Sunny => 1.0,
            WeatherType::Overcast => 1.0,
            WeatherType::Rainy => 0.8,    // Fewer trips
            WeatherType::Heatwave => 0.9, // Some avoid travel
            WeatherType::Cold => 0.85,    // Reduced travel
        }
    }
}

/// The base temperature is shared with the forecast. A site's climate
/// offset is applied once when computing its local temperature.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub current_weather: WeatherType,
    pub temperature_f: f32,
    pub forecast: [WeatherType; 2],
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            current_weather: WeatherType::Sunny,
            temperature_f: 75.,
            forecast: [WeatherType::Sunny, WeatherType::Overcast],
        }
    }
}

impl Weather {
    pub fn temperature_for(self, location: CampaignLocation) -> f32 {
        self.temperature_f + location.temperature_offset_f()
    }

    pub fn advance(&mut self, rng: &mut impl Rng) {
        self.current_weather = self.forecast[0];
        self.forecast[0] = self.forecast[1];
        self.forecast[1] = match rng.random::<f32>() {
            x if x < 0.35 => WeatherType::Sunny,
            x if x < 0.55 => WeatherType::Overcast,
            x if x < 0.70 => WeatherType::Rainy,
            x if x < 0.85 => WeatherType::Cold,
            _ => WeatherType::Heatwave,
        };
        self.temperature_f = self.current_weather.sample_temperature(rng);
    }
}

/// Charging falls linearly from full speed at freezing to half at −4 °F.
fn cold_charging_multiplier(temperature_f: f32) -> f32 {
    let ratio = ((temperature_f + 4.) / 36.).clamp(0., 1.);
    0.5 + ratio * 0.5
}

/// Keep the original local start for scheduling. A timezone adjustment
/// moves the solar clock without skipping or replaying a weather period.
#[cfg(feature = "northstar")]
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct WeatherClock {
    seed: u64,
    start: u32,
}

#[cfg(feature = "northstar")]
impl WeatherClock {
    pub fn new(seed: u64, site: crate::site::SiteId, start: u32) -> (Self, Weather) {
        let clock = Self {
            seed: seed ^ u64::from(site.0).rotate_left(32),
            start,
        };
        let mut weather = Weather::default();
        for period in 1..=start / PERIOD_SECONDS {
            clock.roll(&mut weather, u64::from(period));
        }
        (clock, weather)
    }

    fn roll(self, weather: &mut Weather, period: u64) {
        use rand::SeedableRng;
        let mut rng = rand_chacha::ChaCha12Rng::seed_from_u64(self.seed ^ period.rotate_left(17));
        weather.advance(&mut rng);
    }

    pub fn advance(self, weather: &mut Weather, tick: u64) {
        let elapsed = tick + u64::from(self.start) * crate::period::HZ;
        let interval = u64::from(PERIOD_SECONDS) * crate::period::HZ;
        if elapsed.is_multiple_of(interval) {
            self.roll(weather, elapsed / interval);
        }
    }
}

#[cfg(all(test, feature = "northstar"))]
mod tests {
    use super::*;
    use crate::{period::HZ, site::SiteId};

    #[test]
    fn local_cold_and_weather_apply_once_to_the_same_charge_request() {
        let weather = Weather {
            current_weather: WeatherType::Rainy,
            temperature_f: 65.,
            ..Weather::default()
        };
        let north = weather.temperature_for(CampaignLocation::QuickChargeExpress);
        let south = weather.temperature_for(CampaignLocation::FirstStreetStation);
        assert_eq!((north, south), (30., 70.));
        let charge = |temp| weather.current_weather.charging_multiplier(temp);
        assert_eq!(charge(south), 0.98);
        assert!((charge(north) - 0.98 * (0.5 + 0.5 * 34. / 36.)).abs() < 1e-6);
        assert_eq!(weather.temperature_f, 65.);
    }

    #[test]
    fn the_next_weather_period_honours_the_forecast_after_a_restart() {
        let (clock, mut weather) = WeatherClock::new(42, SiteId(1), 16 * 3600 - 1);
        assert_eq!(weather.current_weather, WeatherType::Sunny);
        let forecast = weather.forecast;
        assert_eq!(forecast[0], WeatherType::Overcast);
        clock.advance(&mut weather, HZ - 1);
        assert_eq!(weather.current_weather, WeatherType::Sunny);
        let saved = serde_json::to_string(&(clock, weather)).unwrap();
        let (resumed, mut restored): (WeatherClock, Weather) =
            serde_json::from_str(&saved).unwrap();
        for period in 0..50 {
            let tick = HZ * (1 + period * u64::from(PERIOD_SECONDS));
            let expected = weather.forecast;
            clock.advance(&mut weather, tick);
            resumed.advance(&mut restored, tick);
            assert_eq!(weather, restored);
            assert_eq!(weather.current_weather, expected[0]);
            assert_eq!(weather.forecast[0], expected[1]);
            if period == 0 {
                assert_eq!(weather, WeatherClock::new(42, SiteId(1), 16 * 3600).1);
            }
        }
    }
}
