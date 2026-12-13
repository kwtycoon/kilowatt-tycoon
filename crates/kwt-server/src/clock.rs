//! One UTC origin and fixed-step timeline for the whole network. The host
//! supplies wall time when pacing a live connection. Replay needs no clock.
use super::{Command, Config, DAY, HZ, Input, Network, NetworkId};
use chrono::{DateTime, TimeDelta, Timelike, Utc};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkClock {
    pub tick: u64,
    pub hz: u64,
    pub epoch: DateTime<Utc>,
    pub utc: DateTime<Utc>,
    pub elapsed_ms: u64,
    /// First UTC reporting day is 1, regardless of time of day at startup.
    pub utc_day: u64,
    /// Earliest wall-clock millisecond at which the next tick is due.
    pub next_tick_ms: i64,
}

pub(super) fn default_epoch(start: u32) -> DateTime<Utc> {
    kwt_engine::clock::LEDGER_EPOCH
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
        + TimeDelta::seconds(i64::from(start))
}

fn millis(tick: u64) -> u64 {
    (u128::from(tick) * 1000 / u128::from(HZ)).min(i64::MAX as u128) as u64
}

/// Derive protocol timestamps from the total number of completed ticks.
/// Rounding each frame separately would drift by 10 ms every second.
pub(super) fn at(epoch: DateTime<Utc>, tick: u64) -> DateTime<Utc> {
    epoch
        .checked_add_signed(TimeDelta::milliseconds(millis(tick) as i64))
        .unwrap_or(DateTime::<Utc>::MAX_UTC)
}

impl Config {
    /// Old configurations specified only two times of day. Preserve them
    /// and prefer an explicit signed offset when the date matters.
    pub fn offset_seconds(&self) -> i32 {
        self.utc_offset_seconds.unwrap_or_else(|| {
            let delta = self.start as i32 - self.utc_start as i32;
            match delta {
                50_401.. => delta - 86_400,
                ..-43_200 => delta + 86_400,
                _ => delta,
            }
        })
    }

    pub(super) fn set_epoch(&mut self, epoch: DateTime<Utc>) -> Result<(), String> {
        let utc = epoch.num_seconds_from_midnight();
        if self.utc_start != 0 && self.utc_start != utc {
            return Err(format!("site {}: inconsistent UTC anchor", self.site));
        }
        self.utc_start = utc;
        self.utc_offset_seconds.get_or_insert(0);
        Ok(())
    }

    /// New stations may omit the local start when an offset is supplied.
    /// Restored stations must already contain the correct local start.
    pub(super) fn initialize_clock(&mut self) -> Result<(), String> {
        if let Some(offset) = self.utc_offset_seconds
            && self.start == 0
        {
            self.start = (i64::from(self.utc_start) + i64::from(offset)).rem_euclid(86_400) as u32;
        }
        self.validate_clock()
    }

    pub(super) fn validate_clock(&self) -> Result<(), String> {
        if self.start >= 86_400
            || self.utc_start >= 86_400
            || !(-86_400..86_400).contains(&self.offset_seconds())
            || (self.utc_start as i32 + self.offset_seconds()).rem_euclid(86_400) as u32
                != self.start
        {
            return Err("inconsistent station clock".into());
        }
        Ok(())
    }
}

impl Network {
    /// Start at the beginning of the supplied UTC second. A first call to
    /// ticks_due with the same timestamp covers any fractional second.
    pub fn live(id: NetworkId, now_ms: i64, configs: Vec<Config>) -> Result<Self, String> {
        let epoch =
            DateTime::from_timestamp(now_ms.div_euclid(1000), 0).ok_or("invalid UTC epoch")?;
        Self::with_epoch(id, epoch, configs)
    }

    /// Apply a host timezone transition once, even if the host retries it.
    pub fn set_utc_offset(&mut self, site: u32, offset_seconds: i32) -> Result<(), String> {
        let station = self.sites.get(&site).ok_or("unknown site")?;
        let seconds = offset_seconds
            .checked_sub(station.config.offset_seconds())
            .ok_or("invalid UTC offset change")?;
        if seconds != 0 {
            self.apply(&Command::Site {
                site,
                input: Input::ZoneChange { seconds },
            })?;
        }
        Ok(())
    }

    pub fn epoch(&self) -> DateTime<Utc> {
        self.epoch
    }

    /// Ticks since midnight on the first UTC reporting date.
    pub fn utc_ticks(&self) -> u64 {
        u64::from(self.epoch.num_seconds_from_midnight()) * HZ + self.tick
    }

    pub fn clock(&self) -> NetworkClock {
        NetworkClock::at(self.epoch, self.tick)
    }

    /// Backlog only. A host may service adapters after every fixed step.
    /// Repeated timestamps, clock corrections and early wakes cannot rewind.
    pub fn ticks_due(&self, unix_ms: i64) -> u64 {
        let elapsed = unix_ms.saturating_sub(self.epoch.timestamp_millis()).max(0);
        let target = (elapsed as u128 * u128::from(HZ) / 1000) as u64;
        target.saturating_sub(self.tick)
    }
}

impl NetworkClock {
    pub fn at(epoch: DateTime<Utc>, tick: u64) -> Self {
        let next = ((u128::from(tick) + 1) * 1000).div_ceil(u128::from(HZ));
        Self {
            tick,
            hz: HZ,
            epoch,
            utc: at(epoch, tick),
            elapsed_ms: millis(tick),
            utc_day: (u64::from(epoch.num_seconds_from_midnight()) * HZ).saturating_add(tick) / DAY
                + 1,
            next_tick_ms: epoch
                .timestamp_millis()
                .saturating_add(next.min(i64::MAX as u128) as i64),
        }
    }

    /// Validate a received browser frame before using any time or deadline.
    pub fn is_valid_at(&self, tick: u64) -> bool {
        self.epoch.nanosecond() == 0 && *self == Self::at(self.epoch, tick)
    }

    pub fn local_seconds(&self, offset_seconds: i32) -> f64 {
        let start = (i64::from(self.epoch.num_seconds_from_midnight()) + i64::from(offset_seconds))
            .rem_euclid(86_400) as u32;
        kwt_engine::period::local_ticks(self.tick, start) as f64 / HZ as f64
    }
}
