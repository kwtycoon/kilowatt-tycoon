//! Game clock resource for time management
//!
//! Time is measured in "game seconds" where 86400 game seconds = 1 day.
//! At Fast speed, 1 day takes 30 real seconds.

use bevy::prelude::*;
use chrono::{Days, NaiveDate};

const DAYS_PER_MONTH: u32 = 30;
const MONTHS_PER_YEAR: u32 = 12;
pub(crate) const LEDGER_EPOCH: NaiveDate =
    NaiveDate::from_ymd_opt(2026, 1, 1).expect("valid opening date");

/// Seconds in a game day (24 hours)
pub const DAY_LENGTH_SECONDS: f32 = 86400.0;

/// Speed multiplier options
/// Fast mode: 30 real seconds = 1 day (86400 game seconds)
/// Normal mode: 60 real seconds = 1 day
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum GameSpeed {
    Paused,
    Normal,
    #[default]
    Fast,
}

impl GameSpeed {
    pub fn multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal => 1440.0, // 86400 / 60 = 1440
            GameSpeed::Fast => 2880.0,   // 86400 / 30 = 2880
        }
    }

    /// Speed factor for dramatic real-time events (fire, thermal model, firetruck).
    /// At fast speed, fires progress 2x faster in wall-clock time so the
    /// player has less time to react — but the event is still human-perceivable.
    pub fn drama_multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal => 1.0,
            GameSpeed::Fast => 2.0,
        }
    }

    /// Speed factor for hacker attack timers (hacking countdown + effect duration).
    /// Tuned so hack effects last ~20 real seconds at Fast and ~40s at Normal —
    /// long enough to notice the locked-controls overlay and feel the economic hit.
    pub fn hack_multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal => 45.0,
            GameSpeed::Fast => 90.0,
        }
    }

    /// Visual animation multiplier - decoupled from simulation speed for readability.
    /// Returns a small multiplier so vehicles move at a comfortable viewing pace
    /// regardless of how fast the simulation clock is running.
    pub fn visual_multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal => 3.0,
            GameSpeed::Fast => 6.0,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            GameSpeed::Paused => "Paused",
            GameSpeed::Normal => "1x",
            GameSpeed::Fast => "2x",
        }
    }
}

/// Central game clock resource
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GameClock {
    /// In-game seconds elapsed within the current day (0 to 86400)
    pub game_time: f32,
    /// Total in-game seconds elapsed since game start. Monotonically increasing, never resets.
    /// Use this for timestamps that may span across day boundaries (e.g. fault occurred_at/resolved_at).
    pub total_game_time: f32,
    /// Real seconds elapsed this day (resets each day)
    pub real_time: f32,
    /// Total real seconds elapsed (paused-aware), never resets during gameplay.
    /// Used for visual timing like speech bubbles that should be independent of simulation speed.
    pub total_real_time: f32,
    /// Pause-aware water motion, including sessions outside the active view.
    pub lake: super::marina::Lake,
    /// Current speed setting
    pub speed: GameSpeed,
    /// Speed to restore when unpausing (set by `pause()` / `toggle_pause()`).
    previous_speed: GameSpeed,
    /// Current day number (1-indexed, resets at 31)
    pub day: u32,
    /// Current month number (1-indexed, resets at 13)
    pub month: u32,
    /// Current year number (1-indexed)
    pub year: u32,
    /// Whether the day timer has completed and we're winding down (letting cars finish and leave).
    /// While true, no new drivers or ambient traffic spawn. The simulation continues running so
    /// active charging sessions complete naturally and vehicles drive off the map.
    /// Transition to `DayEnd` happens once all drivers have exited.
    pub day_ending: bool,
    /// Real-time timestamp (`total_real_time`) when `day_ending` was set to true.
    /// Used to cap the wind-down duration so the game doesn't stall on slow hardware.
    pub day_ending_since: f32,
}

impl Default for GameClock {
    fn default() -> Self {
        Self {
            game_time: 0.0,
            total_game_time: 0.0,
            real_time: 0.0,
            total_real_time: 0.0,
            lake: default(),
            speed: GameSpeed::Normal,
            previous_speed: GameSpeed::Fast,
            day: 1,
            month: 1,
            year: 1,
            day_ending: false,
            day_ending_since: 0.0,
        }
    }
}

impl GameClock {
    pub fn is_paused(&self) -> bool {
        matches!(self.speed, GameSpeed::Paused)
    }

    pub fn pause(&mut self) {
        if !self.is_paused() {
            self.previous_speed = self.speed;
        }
        self.speed = GameSpeed::Paused;
    }

    pub fn resume(&mut self) {
        if self.is_paused() {
            self.speed = self.previous_speed;
        }
    }

    pub fn set_speed(&mut self, speed: GameSpeed) {
        if speed != GameSpeed::Paused {
            self.previous_speed = speed;
        }
        self.speed = speed;
    }

    pub fn toggle_pause(&mut self) {
        if self.is_paused() {
            self.speed = self.previous_speed;
        } else {
            self.previous_speed = self.speed;
            self.speed = GameSpeed::Paused;
        }
    }

    /// Check if the current day has ended (game_time >= 86400)
    pub fn is_day_complete(&self) -> bool {
        self.game_time >= DAY_LENGTH_SECONDS
    }

    /// Get the current hour of day (0-23)
    pub fn hour(&self) -> u32 {
        ((self.game_time / 3600.0) as u32) % 24
    }

    /// Get the current minute of the hour (0-59)
    pub fn minute(&self) -> u32 {
        ((self.game_time % 3600.0) / 60.0) as u32
    }

    /// Get formatted time of day as "HH:MM"
    pub fn time_of_day(&self) -> String {
        format!("{:02}:{:02}", self.hour(), self.minute())
    }

    /// Get formatted time of day in 12-hour format with AM/PM
    pub fn time_of_day_12h(&self) -> String {
        let hour = self.hour();
        let minute = self.minute();
        let (hour_12, am_pm) = if hour == 0 {
            (12, "AM")
        } else if hour < 12 {
            (hour, "AM")
        } else if hour == 12 {
            (12, "PM")
        } else {
            (hour - 12, "PM")
        };
        format!("{hour_12}:{minute:02} {am_pm}")
    }

    /// Get formatted display string "Day X - HH:MM"
    pub fn formatted_time(&self) -> String {
        format!("Day {} - {}", self.day, self.time_of_day())
    }

    /// Get formatted date string "Year X - Month Y - Day Z"
    pub fn formatted_date(&self) -> String {
        format!(
            "Year {} - Month {} - Day {}",
            self.year, self.month, self.day
        )
    }

    /// The simulation has twelve 30-day months. Use consecutive dates for
    /// ledger keys so even month 2 days 29 and 30 get separate balances.
    pub fn ledger_date(&self) -> NaiveDate {
        let elapsed_months = (self.year - 1) * MONTHS_PER_YEAR + self.month - 1;
        let elapsed_days = elapsed_months * DAYS_PER_MONTH + self.day - 1;
        LEDGER_EPOCH + Days::new(u64::from(elapsed_days))
    }

    /// Show the simulation date in the journal, not the storage key.
    pub fn ledger_date_label(date: NaiveDate) -> String {
        let day = (date - LEDGER_EPOCH)
            .num_days()
            .rem_euclid(i64::from(MONTHS_PER_YEAR * DAYS_PER_MONTH));
        let length = i64::from(DAYS_PER_MONTH);
        format!("{:02}/{:02}", day / length + 1, day % length + 1)
    }

    /// Advance time by delta (real seconds)
    pub fn tick(&mut self, delta: f32) {
        if !self.is_paused() {
            // During day-ending wind-down, freeze the game clock so the UI shows
            // 11:59 PM. Real time still advances so `visual_multiplier()` keeps
            // vehicles moving.
            if self.day_ending {
                self.real_time += delta;
                self.total_real_time += delta;
                return;
            }

            let speed_delta = delta * self.speed.multiplier();
            self.real_time += delta; // Track real time separately (resets each day)
            self.total_real_time += delta; // Track total real time (paused-aware, never resets)
            self.game_time += speed_delta;
            self.total_game_time += speed_delta; // Monotonic game time (never resets)
        }
    }

    /// Reset for a new day (called when transitioning from DayEnd to Playing)
    pub fn start_new_day(&mut self) {
        self.day += 1;

        // Check if month should advance (after day 30)
        if self.day > DAYS_PER_MONTH {
            self.day = 1;
            self.month += 1;

            // Check if year should advance (after month 12)
            if self.month > MONTHS_PER_YEAR {
                self.month = 1;
                self.year += 1;
            }
        }

        self.game_time = 0.0;
        self.real_time = 0.0;
        self.speed = GameSpeed::Fast;
        self.previous_speed = GameSpeed::Fast;
        self.day_ending = false;
        self.day_ending_since = 0.0;
    }

    /// Full reset (for new game)
    pub fn reset(&mut self) {
        self.game_time = 0.0;
        self.total_game_time = 0.0;
        self.real_time = 0.0;
        self.total_real_time = 0.0;
        self.lake = default();
        self.speed = GameSpeed::Fast;
        self.previous_speed = GameSpeed::Fast;
        self.day = 1;
        self.month = 1;
        self.year = 1;
        self.day_ending = false;
        self.day_ending_since = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn displayed_speed_matches_elapsed_time() {
        for (speed, seconds, label) in
            [(GameSpeed::Normal, 60., "1x"), (GameSpeed::Fast, 30., "2x")]
        {
            let mut clock = GameClock::default();
            clock.set_speed(speed);
            clock.tick(seconds);
            assert_eq!(clock.game_time, DAY_LENGTH_SECONDS);
            assert_eq!(speed.display_name(), label);
        }
    }

    #[test]
    fn ledger_days_stay_distinct_across_short_months_and_year_end() {
        let mut clock = GameClock::default();
        let mut game = crate::resources::GameState::default();
        assert_eq!(game.ledger.current_date, clock.ledger_date());
        for _ in 0..360 {
            let date = clock.ledger_date();
            assert_eq!(
                GameClock::ledger_date_label(date),
                format!("{:02}/{:02}", clock.month, clock.day)
            );
            game.ledger.current_date = date;
            game.add_charging_revenue(2.);
            assert_eq!(game.ledger.daily_totals(date).charging_revenue, 2.);
            clock.start_new_day();
            assert_eq!(date.succ_opt(), Some(clock.ledger_date()));
        }
        assert_eq!((clock.year, clock.month, clock.day), (2, 1, 1));
        assert_eq!(GameClock::ledger_date_label(clock.ledger_date()), "01/01");
        assert_eq!(
            game.ledger
                .daily_totals(clock.ledger_date())
                .charging_revenue,
            0.
        );
    }
}
