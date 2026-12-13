//! Game clock resource for time management
//!
//! Time is measured in "game seconds" where 86400 game seconds = 1 day.
//! At Fast speed, 1 day takes 30 real seconds.

use bevy::prelude::*;
use chrono::{Datelike, Days, NaiveDate};

const DAYS_PER_MONTH: u32 = 30;
const MONTHS_PER_YEAR: u32 = 12;
pub const LEDGER_EPOCH: NaiveDate =
    NaiveDate::from_ymd_opt(2026, 1, 1).expect("valid opening date");

/// Seconds in a game day (24 hours)
pub const DAY_LENGTH_SECONDS: f32 = 86400.0;

/// Speed multiplier options
/// Fast mode: 30 real seconds = 1 day (86400 game seconds)
/// Normal mode: 60 real seconds = 1 day
/// Service: on-site work runs at one game second per active second.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum GameSpeed {
    Paused,
    Normal,
    #[default]
    Fast,
    Service,
    /// One second per second with all gameplay controls available.
    RealTime,
}

impl GameSpeed {
    pub fn multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal => 1440.0, // 86400 / 60 = 1440
            GameSpeed::Fast => 2880.0,   // 86400 / 30 = 2880
            GameSpeed::Service | GameSpeed::RealTime => 1.0,
        }
    }

    /// Speed factor for dramatic real-time events (fire, thermal model, firetruck).
    /// At fast speed, fires progress 2x faster in wall-clock time so the
    /// player has less time to react — but the event is still human-perceivable.
    pub fn drama_multiplier(&self) -> f32 {
        match self {
            GameSpeed::Paused => 0.0,
            GameSpeed::Normal | GameSpeed::Service | GameSpeed::RealTime => 1.0,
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
            GameSpeed::Service | GameSpeed::RealTime => 1.0,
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
            GameSpeed::Service | GameSpeed::RealTime => 1.0,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            GameSpeed::Paused => "Paused",
            GameSpeed::Normal => "1x",
            GameSpeed::Fast => "2x",
            GameSpeed::Service | GameSpeed::RealTime => "Real time",
        }
    }
}

/// The public clock and existing save format use f32. A service frame is
/// smaller than one representable step in total_game_time after a few days.
/// Keep the remainder across frames, including pauses during an open job.
#[derive(Debug, Clone, Default)]
struct ServiceCarry {
    day: f64,
    total: f64,
    real_day: f64,
    real_total: f64,
}

use crate::metering::accumulate_tick;

/// Central game clock resource
#[derive(Resource, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GameClock<L = ()> {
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
    pub lake: L,
    /// Current speed setting
    pub speed: GameSpeed,
    /// Speed to restore when unpausing (set by `pause()` / `toggle_pause()`).
    previous_speed: GameSpeed,
    #[serde(skip)]
    service_carry: ServiceCarry,
    /// Solo months contain 30 days. A continuous service counts reporting
    /// days from its opening instant and supplies the calendar date.
    pub day: u32,
    #[serde(skip)]
    reporting_date: Option<NaiveDate>,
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
    /// Portion of the frame reaching midnight that still belongs to the
    /// open station. Zero on every subsequent wind-down frame.
    #[serde(skip)]
    closing_seconds: f32,
}

impl<L: Default> Default for GameClock<L> {
    fn default() -> Self {
        Self {
            game_time: 0.0,
            total_game_time: 0.0,
            real_time: 0.0,
            total_real_time: 0.0,
            lake: default(),
            speed: GameSpeed::Normal,
            previous_speed: GameSpeed::Fast,
            service_carry: default(),
            day: 1,
            reporting_date: None,
            month: 1,
            year: 1,
            day_ending: false,
            day_ending_since: 0.0,
            closing_seconds: 0.,
        }
    }
}

impl<L: Default> GameClock<L> {
    /// Opening-day rules run once per campaign, even when the day of
    /// the month returns to one.
    pub fn campaign_day(&self) -> u32 {
        (self.year.saturating_sub(1) * MONTHS_PER_YEAR + self.month.saturating_sub(1))
            * DAYS_PER_MONTH
            + self.day
    }

    /// Preserve the player's speed across a job started from a paused view.
    pub fn running_speed(&self) -> GameSpeed {
        if self.is_paused() {
            self.previous_speed
        } else {
            self.speed
        }
    }

    pub fn in_service(&self) -> bool {
        self.running_speed() == GameSpeed::Service
    }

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

    /// A continuous service supplies both values at each committed boundary.
    /// Keep this projection out of saves. Its owner persists the time origin.
    pub fn set_reporting_day(&mut self, day: u32, date: NaiveDate) {
        self.day = day;
        self.month = date.month();
        self.year = date.year().try_into().unwrap_or_default();
        self.reporting_date = Some(date);
    }

    pub fn formatted_date(&self) -> String {
        if let Some(date) = self.reporting_date {
            return date.to_string();
        }
        format!(
            "Year {} - Month {} - Day {}",
            self.year, self.month, self.day
        )
    }

    /// The simulation has twelve 30-day months. Use consecutive dates for
    /// ledger keys so even month 2 days 29 and 30 get separate balances.
    pub fn ledger_date(&self) -> NaiveDate {
        if let Some(date) = self.reporting_date {
            return date;
        }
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
        if self.reporting_date.is_some() {
            return;
        }
        self.closing_seconds = 0.;
        if self.is_paused() {
            return;
        }
        let remaining = (DAY_LENGTH_SECONDS - self.game_time).max(0.);
        if matches!(self.speed, GameSpeed::Service | GameSpeed::RealTime) {
            let carry = &mut self.service_carry;
            accumulate_tick(&mut self.real_time, &mut carry.real_day, delta);
            accumulate_tick(&mut self.total_real_time, &mut carry.real_total, delta);
            // Overtime counts towards the repair. The shop display holds
            // at 23:59 and the closed shift no longer sells power.
            accumulate_tick(&mut self.total_game_time, &mut carry.total, delta);
            if !self.day_ending {
                let left = (f64::from(remaining) - carry.day).max(0.) as f32;
                accumulate_tick(&mut self.game_time, &mut carry.day, delta);
                if self.game_time >= DAY_LENGTH_SECONDS {
                    self.closing_seconds = left.min(delta);
                }
            }
            return;
        }
        self.real_time += delta;
        self.total_real_time += delta;
        if !self.day_ending {
            let speed_delta = (delta * self.speed.multiplier()).min(remaining);
            self.game_time += speed_delta;
            self.total_game_time += speed_delta;
            if self.game_time >= DAY_LENGTH_SECONDS {
                self.closing_seconds = speed_delta;
            }
        }
    }

    /// Arrival and pathing stop at closing. Existing energy transfers still
    /// get the elapsed time up to midnight, independent of the HUD clock.
    pub fn energy_seconds(&self, dt: f32) -> f32 {
        if self.day_ending {
            self.closing_seconds
        } else {
            dt * self.speed.multiplier()
        }
    }

    pub fn energy_end(&self) -> f32 {
        if self.day_ending {
            DAY_LENGTH_SECONDS
        } else {
            self.game_time
        }
    }

    pub fn energy_closed(&self) -> bool {
        self.day_ending && self.closing_seconds <= 0.
    }

    /// Finish the last billable interval once. During wind-down the clock
    /// shows the last minute of the day while service work can continue.
    pub fn advance_shift(&mut self, seconds: f32) -> bool {
        self.tick(seconds);
        if !self.is_day_complete() || self.day_ending {
            return false;
        }
        self.day_ending = true;
        self.day_ending_since = self.total_real_time;
        self.game_time = DAY_LENGTH_SECONDS - 60.;
        true
    }

    /// Reset for a new day (called when transitioning from DayEnd to Playing)
    pub fn start_new_day(&mut self) {
        if self.reporting_date.is_some() {
            return;
        }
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
        self.service_carry = default();
        self.speed = GameSpeed::Fast;
        self.previous_speed = GameSpeed::Fast;
        self.day_ending = false;
        self.day_ending_since = 0.0;
        self.closing_seconds = 0.;
    }

    /// Full reset (for new game)
    pub fn reset(&mut self) {
        self.game_time = 0.0;
        self.total_game_time = 0.0;
        self.real_time = 0.0;
        self.total_real_time = 0.0;
        self.service_carry = default();
        self.lake = default();
        self.speed = GameSpeed::Fast;
        self.previous_speed = GameSpeed::Fast;
        self.day = 1;
        self.reporting_date = None;
        self.month = 1;
        self.year = 1;
        self.day_ending = false;
        self.day_ending_since = 0.0;
        self.closing_seconds = 0.;
    }
}

/// Distance budget during campaign closing. A moving vehicle, boarding
/// passenger or active rescue prevents the five-second stall timeout.
#[derive(Default)]
pub struct WindDown {
    last_movement: f32,
    travel: f32,
    previous_elapsed: f32,
}

impl WindDown {
    pub fn timed_out<L>(&mut self, clock: &GameClock<L>, progress: bool, emergency: bool) -> bool {
        let elapsed = clock.total_real_time - clock.day_ending_since;
        if progress {
            self.last_movement = elapsed;
        }
        self.travel += (elapsed - self.previous_elapsed).max(0.) * clock.speed.drama_multiplier();
        self.previous_elapsed = elapsed;
        self.travel >= 30. || (!emergency && elapsed - self.last_movement >= 5.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    type GameClock = super::GameClock<()>;
    #[test]
    fn closing_interval_is_clipped_once_even_when_a_frame_crosses_midnight() {
        for speed in [
            GameSpeed::Normal,
            GameSpeed::Fast,
            GameSpeed::Service,
            GameSpeed::RealTime,
        ] {
            let mut clock = GameClock::default();
            clock.set_speed(speed);
            clock.game_time = DAY_LENGTH_SECONDS - 0.125;
            clock.tick(0.25);
            assert!(clock.is_day_complete());
            clock.day_ending = true;
            assert_eq!(clock.energy_seconds(0.25), 0.125);
            clock.tick(0.25);
            assert!(clock.energy_closed());
            assert_eq!(clock.energy_seconds(0.25), 0.);
        }
    }

    #[test]
    fn displayed_speed_matches_elapsed_time() {
        for (speed, seconds, label) in [
            (GameSpeed::Normal, 60., "1x"),
            (GameSpeed::Fast, 30., "2x"),
            (GameSpeed::Service, DAY_LENGTH_SECONDS, "Real time"),
            (GameSpeed::RealTime, DAY_LENGTH_SECONDS, "Real time"),
        ] {
            let mut clock = GameClock::default();
            clock.set_speed(speed);
            clock.tick(seconds);
            assert_eq!(clock.game_time, DAY_LENGTH_SECONDS);
            assert_eq!(speed.display_name(), label);
        }
    }

    #[test]
    fn real_seconds_are_consistent_across_frame_rates_and_pauses() {
        for speed in [GameSpeed::Service, GameSpeed::RealTime] {
            assert_eq!(speed.drama_multiplier(), 1.);
            assert_eq!(speed.visual_multiplier(), 1.);
            assert_eq!(speed.hack_multiplier(), 1.);
            for fps in [30, 60, 120] {
                let mut clock = GameClock {
                    game_time: 83_000.,
                    total_game_time: 8_000_000.,
                    real_time: 102.,
                    total_real_time: 80_000.,
                    ..default()
                };
                clock.set_speed(GameSpeed::Fast);
                clock.pause();
                let prior = clock.running_speed();
                clock.set_speed(speed);
                for i in 0..45 * fps {
                    if i == 41 {
                        clock.pause();
                        assert_eq!(clock.in_service(), speed == GameSpeed::Service);
                        clock.tick(600.);
                        clock.resume();
                    }
                    clock.tick(1. / fps as f32);
                }
                assert_eq!(clock.game_time, 83_045.);
                assert_eq!(clock.total_game_time, 8_000_045.);
                assert_eq!(clock.real_time, 147.);
                assert_eq!(clock.total_real_time, 80_045.);
                clock.set_speed(prior);
                clock.pause();
                assert!(!clock.in_service());
                clock.resume();
                assert_eq!(clock.speed, GameSpeed::Fast);
            }
        }
    }

    #[test]
    fn real_time_survives_a_repair_without_changing_the_campaign_clock() {
        let mut clock = GameClock::default();
        assert_eq!(clock.speed, GameSpeed::Normal);
        clock.set_speed(GameSpeed::RealTime);
        assert!(!clock.in_service());
        clock.tick(5.);
        let prior = clock.running_speed();
        clock.set_speed(GameSpeed::Service);
        assert!(clock.in_service());
        clock.tick(2.);
        clock.set_speed(prior);
        clock.toggle_pause();
        clock.tick(10.);
        clock.toggle_pause();
        assert!(!clock.in_service());
        clock.tick(3.);
        assert_eq!(clock.game_time, 10.);
        clock.set_speed(GameSpeed::Normal);
        clock.tick(1.);
        assert_eq!(clock.game_time, 1450.);
        clock.set_speed(GameSpeed::Fast);
        clock.tick(1.);
        assert_eq!(clock.game_time, 4330.);
    }
}
