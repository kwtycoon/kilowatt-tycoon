//! OCPP message queue and per-charger state tracking.
//!
//! `OcppMessageQueue` is a Bevy [`Resource`] that holds:
//! - Configuration (endpoint URL, enabled flag)
//! - Per-charger OCPP state (last sent status, active transaction, etc.)
//! - An outbound message buffer that the connection manager drains

use std::collections::{HashMap, VecDeque};

use bevy::prelude::*;
use chrono::{DateTime, Duration, Utc};

use super::types::{Action, ChargePointStatus, serialize_call, serialize_callresult};
use crate::protocol_session::SessionMeter;

/// Maximum log entries retained in memory.
const MAX_EVENT_LOG: usize = 2_000;

/// Meter readings one charger can store while it is offline.
const MAX_HELD_READINGS: usize = 120;

// ─────────────────────────────────────────────────────
//  OCPP event log entry (kwwhat-compatible CSV shape)
// ─────────────────────────────────────────────────────

/// A single OCPP log entry in the shape kwwhat expects:
/// `timestamp, charge_point_id, action, msg`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcppLogEntry {
    pub timestamp: String,
    #[serde(rename = "id")]
    pub charge_point_id: String,
    /// OCPP action name for Call messages; empty string for CallResult messages.
    pub action: String,
    pub msg: String,
}

/// Interval between MeterValues in game-seconds (60 = once per minute of sim-time).
pub const METER_VALUES_INTERVAL_GAME_SECS: f32 = 60.0;

/// Interval between Heartbeat messages in game-seconds (300 = every 5 minutes).
pub const HEARTBEAT_INTERVAL_GAME_SECS: u32 = 300;

// ─────────────────────────────────────────────────────
//  OcppMessageQueue (Resource)
// ─────────────────────────────────────────────────────

/// Central OCPP state + outbound message buffer.
#[derive(Resource)]
pub struct OcppMessageQueue {
    /// WebSocket endpoint base URL, e.g. `ws://relion.example.com/ocpp`.
    /// Each charger connects to `{endpoint_url}/{charger_id}`.
    pub endpoint_url: String,

    /// Master enable switch.
    pub enabled: bool,

    /// Simulated start time: game-time 0 maps to this wall-clock instant.
    /// Defaults to today at midnight UTC.
    pub sim_start: DateTime<Utc>,

    /// Outbound message buffer: `(charger_id, serialized_json)`.
    /// Stays empty without an endpoint.
    pub messages: VecDeque<(String, String)>,

    /// Per-charger OCPP tracking state, keyed by ECS `Entity`.
    pub charger_state: HashMap<Entity, OcppChargerState>,

    /// Monotonically increasing transaction ID counter.
    next_transaction_id: i32,

    /// Buffer of messages to write to disk (native only).
    /// Each entry is `(charger_id, serialized_json)`.
    pub disk_buffer: VecDeque<(String, String)>,

    /// Whether disk logging is enabled.
    pub disk_logging_enabled: bool,

    /// In-memory event log for analytics (kwwhat-compatible).
    /// Accumulates all OCPP messages (Call + CallResult) in CSV-ready format.
    pub event_log: Vec<OcppLogEntry>,

    /// Whether the in-memory event log is enabled.
    /// Defaults to `true` so the log always accumulates when the `ocpp` feature is compiled in.
    pub event_log_enabled: bool,

    /// Total number of entries drained from the front of `event_log` over its
    /// lifetime. Feed systems use this to convert their monotonic
    /// `last_pushed_index` back to a relative Vec index after trimming.
    pub total_drained: usize,
}

impl Default for OcppMessageQueue {
    fn default() -> Self {
        // Default sim_start: today at midnight UTC
        let now = Utc::now();
        let midnight = now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
            .unwrap_or(now);

        Self {
            endpoint_url: String::new(),
            enabled: false,
            sim_start: midnight,
            messages: VecDeque::new(),
            charger_state: HashMap::new(),
            next_transaction_id: 1,
            disk_buffer: VecDeque::new(),
            disk_logging_enabled: false,
            event_log: Vec::new(),
            event_log_enabled: true,
            total_drained: 0,
        }
    }
}

impl OcppMessageQueue {
    /// Returns `true` if any output sink is active (WebSocket, disk, or event log).
    /// Message generation systems should skip work when this returns `false`.
    pub fn is_active(&self) -> bool {
        self.enabled || self.disk_logging_enabled || self.event_log_enabled
    }

    /// Start over in a new game. Its chargers can have the same IDs as the
    /// last ones, so nothing about those may remain. Transaction numbers go
    /// on, because the endpoint and the files on disk stay the same.
    pub(super) fn restart(&mut self) {
        *self = Self {
            endpoint_url: std::mem::take(&mut self.endpoint_url),
            enabled: self.enabled,
            next_transaction_id: self.next_transaction_id,
            disk_logging_enabled: self.disk_logging_enabled,
            disk_buffer: std::mem::take(&mut self.disk_buffer),
            ..Self::default()
        };
    }

    /// Convert a `total_game_time` value to a `DateTime<Utc>` timestamp.
    pub fn game_time_to_utc(&self, total_game_time: f32) -> DateTime<Utc> {
        self.sim_start + Duration::seconds(total_game_time as i64)
    }

    /// Allocate the next transaction ID.
    pub fn next_transaction_id(&mut self) -> i32 {
        let id = self.next_transaction_id;
        self.next_transaction_id += 1;
        id
    }

    /// Whether there is a Central System to send to.
    pub(super) fn has_endpoint(&self) -> bool {
        self.enabled && !self.endpoint_url.is_empty()
    }

    /// Push a message onto the outbound queue.
    /// Also copies to the disk buffer when disk logging is enabled.
    pub fn push(&mut self, charger_id: String, json: String) {
        if self.disk_logging_enabled {
            self.disk_buffer
                .push_back((charger_id.clone(), json.clone()));
        }
        if self.has_endpoint() {
            self.messages.push_back((charger_id, json));
        }
    }

    /// The state of an installed charger.
    pub(super) fn charger(&self, charger_id: &str) -> Option<&OcppChargerState> {
        self.charger_state
            .values()
            .find(|s| s.charger_id == charger_id)
    }

    /// Drain all pending messages (used by the connection manager).
    pub fn drain_all(&mut self) -> Vec<(String, String)> {
        self.messages.drain(..).collect()
    }

    /// Drain all pending disk messages (used by the disk writer system).
    pub fn drain_disk_buffer(&mut self) -> Vec<(String, String)> {
        self.disk_buffer.drain(..).collect()
    }

    /// Record one action for both the analytics row and the OCPP frame.
    pub(super) fn call(
        &mut self,
        charger_id: String,
        timestamp: String,
        action: Action,
        id: &str,
        payload: &impl serde::Serialize,
    ) {
        self.push_with_log(
            charger_id,
            timestamp,
            action.as_str(),
            serialize_call(id, action.as_str(), payload),
        );
    }

    pub(super) fn result(
        &mut self,
        charger_id: String,
        timestamp: String,
        id: &str,
        payload: &impl serde::Serialize,
    ) {
        self.push_with_log(charger_id, timestamp, "", serialize_callresult(id, payload));
    }

    fn push_with_log(&mut self, charger_id: String, timestamp: String, action: &str, msg: String) {
        let message = OcppLogEntry {
            timestamp,
            charge_point_id: charger_id,
            action: action.to_string(),
            msg,
        };
        let offline = self
            .charger_state
            .values_mut()
            .find(|s| s.offline && s.charger_id == message.charge_point_id);
        match offline {
            Some(state) => state.hold(message),
            None => self.deliver(message),
        }
    }

    fn deliver(&mut self, message: OcppLogEntry) {
        self.push(message.charge_point_id.clone(), message.msg.clone());
        if self.event_log_enabled {
            self.event_log.push(message);
        }
    }

    /// Forget the oldest log entries. Once per frame, so the viewer gets to
    /// read them all when many chargers report an outage at the same time.
    pub(super) fn trim_log(&mut self) {
        let excess = self.event_log.len().saturating_sub(MAX_EVENT_LOG);
        self.event_log.drain(..excess);
        self.total_drained += excess;
    }

    /// Send what a charger stored while it was offline. The log dates a
    /// message when it arrives. The message still says when it happened.
    pub(super) fn send_stored(&mut self, stored: Vec<OcppLogEntry>, now: DateTime<Utc>) {
        for message in stored {
            self.deliver(OcppLogEntry {
                timestamp: now.to_rfc3339(),
                ..message
            });
        }
    }

    /// Get or create the per-charger state for an entity.
    pub fn get_or_create(&mut self, entity: Entity) -> &mut OcppChargerState {
        self.charger_state.entry(entity).or_default()
    }
}

// ─────────────────────────────────────────────────────
//  Per-charger OCPP state
// ─────────────────────────────────────────────────────

/// Tracks the OCPP-relevant state for a single charger entity.
#[derive(Debug, Clone)]
pub struct OcppChargerState {
    /// Last `StatusNotification` status we sent.
    pub last_status: Option<ChargePointStatus>,

    /// Active OCPP transaction ID (set by StartTransaction, cleared by StopTransaction).
    pub transaction_id: Option<i32>,
    pub connector_id: u32,
    pub(crate) profile: Option<(i64, i32)>,

    /// Energy register (Wh) at the start of the current or next transaction.
    pub meter_start_wh: i32,
    pub(crate) meter: SessionMeter,

    /// `total_game_time` of the last `MeterValues` message sent.
    pub last_meter_game_time: f32,

    /// Next heartbeat on this charger's simulated clock, while connected.
    pub next_heartbeat_second: Option<i64>,

    /// Whether we have sent a `BootNotification` for this charger.
    pub boot_sent: bool,

    /// No radio link, so no connection to the Central System either.
    pub offline: bool,

    /// Transaction messages stored while offline, oldest first.
    held: Vec<OcppLogEntry>,
    /// Readings taken in this outage, and how often the stored ones were
    /// thinned out. Each time, half as many of the next ones are kept, so
    /// that they cover the whole outage evenly.
    readings: u32,
    thinned: u32,

    /// Driver entity associated with the active transaction (for SoC lookups).
    pub active_driver: Option<Entity>,

    /// The `VID:<mac>` idTag for the active transaction (carried to StopTransaction).
    pub active_id_tag: Option<String>,

    /// The charger's string ID (cached for message generation).
    pub charger_id: String,
}

impl Default for OcppChargerState {
    fn default() -> Self {
        Self {
            last_status: None,
            transaction_id: None,
            connector_id: 1,
            profile: None,
            meter_start_wh: 0,
            meter: SessionMeter::default(),
            last_meter_game_time: 0.0,
            next_heartbeat_second: None,
            boot_sent: false,
            offline: false,
            held: Vec::new(),
            readings: 0,
            thinned: 0,
            active_driver: None,
            active_id_tag: None,
            charger_id: String::new(),
        }
    }
}

impl OcppChargerState {
    /// Registered, and connected to the Central System.
    pub(super) fn online(&self) -> bool {
        self.boot_sent && !self.offline
    }

    /// The link is back. Hands over what the charger stored, and has it
    /// report its current status afterwards.
    pub(super) fn reconnect(&mut self) -> Vec<OcppLogEntry> {
        self.last_status = None;
        self.readings = 0;
        self.thinned = 0;
        std::mem::take(&mut self.held)
    }

    /// Store a transaction message until the link returns. Anything else is
    /// only worth sending while it is current. Once the memory is full,
    /// every other meter reading goes, but never a start or stop.
    fn hold(&mut self, message: OcppLogEntry) {
        let kept = match message.action.as_str() {
            "StartTransaction" | "MeterValues" | "StopTransaction" => true,
            // The answer that assigns the transaction ID.
            "" => self
                .held
                .last()
                .is_some_and(|m| m.action == "StartTransaction"),
            _ => false,
        };
        if !kept {
            return;
        }
        let reading = |m: &OcppLogEntry| m.action == "MeterValues";
        if reading(&message) {
            self.readings += 1;
            if !self.readings.is_multiple_of(1 << self.thinned) {
                return;
            }
        }
        self.held.push(message);
        if self.held.iter().filter(|m| reading(m)).count() >= MAX_HELD_READINGS {
            let mut n = 0;
            self.held.retain(|m| {
                n += usize::from(reading(m));
                !reading(m) || n % 2 == 0
            });
            self.thinned += 1;
        }
    }
}
