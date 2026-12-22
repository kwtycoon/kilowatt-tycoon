//! A bounded, replayable log of physical transitions. Snapshot reads never
//! drive it. Sequence numbers order commands at the same completed tick and
//! simultaneous changes at different locations.
use super::*;
use std::collections::VecDeque;

pub const EVENT_HISTORY: usize = 4096;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargerStatus {
    #[default]
    Available,
    Reserved,
    Connected,
    Charging,
    Suspended,
    Unavailable,
    Faulted,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnergyRate {
    /// None denotes a contracted price independent of the site's retail mode.
    pub mode: Option<PricingMode>,
    pub price_per_kwh: f32,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MeterReading {
    pub session: SessionId,
    pub attempt: AttemptId,
    pub power_kw: f32,
    /// Price actually applied to this interval's energy. None on a
    /// standalone opening or closing sample without additional delivery.
    pub rate: Option<EnergyRate>,
    /// Where this interval began. Omitted when it lasted one tick.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<u64>,
    /// Physical register, cumulative for this installation.
    pub meter_wh: f64,
    /// Delivered in this session alone.
    pub energy_wh: f64,
    /// The car's battery, as it last told the charger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soc_percent: Option<u8>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transition {
    ChargerInstalled(InstalledCharger),
    ChargerRemoved {
        charger: ChargerId,
    },
    ChargerStatusChanged {
        charger: ChargerId,
        status: ChargerStatus,
    },
    VehicleConnected {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vehicle_id: Option<String>,
        attempt: AttemptId,
        visit: String,
    },
    VehicleDisconnected(Contact),
    AuthorizationRequested {
        attempt: AttemptId,
        visit: String,
    },
    AuthorizationDecided {
        attempt: AttemptId,
        allow: bool,
    },
    ChargingStarted {
        session: SessionId,
        attempt: AttemptId,
        visit: String,
        opening_wh: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        soc_percent: Option<u8>,
    },
    ChargingSuspended {
        session: SessionId,
    },
    ChargingResumed {
        session: SessionId,
    },
    ChargingStopped {
        reading: MeterReading,
        interrupted: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        remote: bool,
        revenue: Option<f32>,
    },
    MeterUpdated(MeterReading),
    FaultRaised {
        charger: ChargerId,
        fault: FaultType,
    },
    /// Reported to the operator after the site's detection delay.
    FaultDetected {
        charger: ChargerId,
        fault: FaultType,
    },
    FaultCleared {
        charger: ChargerId,
        fault: FaultType,
        /// A self-test can clear the fault before anyone is notified.
        reported: bool,
        automatic: bool,
    },
    /// A queued fault fell due but did not happen.
    FaultSkipped {
        charger: ChargerId,
        fault: FaultType,
        reason: FaultSkip,
    },
    /// What else keeps the charger faulted, or null once it works again.
    HardwareChanged {
        charger: ChargerId,
        hardware: Option<HardwareReason>,
    },
    LimitChanged {
        charger: ChargerId,
        kw: Option<f32>,
        until: Option<u64>,
    },
    ImportLimitChanged {
        source: ImportSource,
        kw: Option<f32>,
        until: Option<u64>,
    },
    AvailabilityChanged {
        charger: ChargerId,
        enabled: bool,
    },
    /// None denotes the site's main disconnect. Report handle positions
    /// even when another open switch already isolates the same equipment.
    BreakerChanged {
        charger: Option<ChargerId>,
        open: bool,
    },
    ChargerPowerChanged {
        charger: ChargerId,
        powered: bool,
        reset: Option<ResetMode>,
    },
    ChargerReset {
        charger: ChargerId,
    },
    /// The charger lost or regained its link to the management system.
    ChargerLinkChanged {
        charger: ChargerId,
        online: bool,
    },
    ReservationCreated {
        charger: ChargerId,
        reservation: Reservation,
    },
    ReservationEnded {
        charger: ChargerId,
        id: String,
        reason: ReservationEnd,
    },
    // Inline the output schema. Unlike a tariff input it always includes
    // hacker_price_override, even when the value is null.
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "DynamicPricingConfig::json_schema")
    )]
    TariffChanged(DynamicPricingConfig),
}

impl Transition {
    /// Site-wide changes have no individual equipment target.
    pub fn charger(&self) -> Option<ChargerId> {
        use Transition::*;
        Some(match self {
            ChargerInstalled(unit) => unit.id,
            ChargerRemoved { charger }
            | ChargerStatusChanged { charger, .. }
            | FaultRaised { charger, .. }
            | FaultDetected { charger, .. }
            | FaultCleared { charger, .. }
            | FaultSkipped { charger, .. }
            | HardwareChanged { charger, .. }
            | LimitChanged { charger, .. }
            | AvailabilityChanged { charger, .. }
            | ChargerPowerChanged { charger, .. }
            | ChargerReset { charger }
            | ChargerLinkChanged { charger, .. }
            | ReservationCreated { charger, .. }
            | ReservationEnded { charger, .. } => *charger,
            VehicleConnected { attempt, .. }
            | AuthorizationRequested { attempt, .. }
            | AuthorizationDecided { attempt, .. } => attempt.charger(),
            VehicleDisconnected(contact) => contact.attempt.charger(),
            ChargingStarted { session, .. }
            | ChargingSuspended { session }
            | ChargingResumed { session } => session.charger,
            ChargingStopped { reading, .. } | MeterUpdated(reading) => reading.session.charger,
            BreakerChanged { charger, .. } => return *charger,
            ImportLimitChanged { .. } | TariffChanged(_) => return None,
        })
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationEnd {
    Cancelled,
    Expired,
    Used,
}

/// Simulation time is tick / HZ seconds since network start. Local time
/// changes and closing a utility period never rewind it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetworkEvent {
    pub sequence: u64,
    pub tick: u64,
    pub location: LocationId,
    pub event: Transition,
}

/// Half-open on the left. Even a filtered, empty batch advances to
/// `through`. Independent consumers can read the same batch repeatedly.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventBatch {
    pub network_id: NetworkId,
    pub after: u64,
    pub through: u64,
    pub events: Vec<NetworkEvent>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorError {
    pub requested: u64,
    pub oldest_available: u64,
    pub current: u64,
}

impl std::fmt::Display for CursorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "event cursor {} outside retained range {}..={}",
            self.requested, self.oldest_available, self.current
        )
    }
}

impl std::error::Error for CursorError {}

#[derive(Default, Serialize, Deserialize, Clone)]
pub(super) struct Journal {
    pub(super) totals: business::Totals,
    cursor: u64,
    entries: VecDeque<NetworkEvent>,
}

impl Journal {
    pub(super) fn push(&mut self, tick: u64, location: LocationId, event: Transition) {
        if self.entries.len() == EVENT_HISTORY {
            self.entries.pop_front();
        }
        self.totals.record(tick, &event);
        self.cursor += 1;
        self.entries.push_back(NetworkEvent {
            sequence: self.cursor,
            tick,
            location,
            event,
        });
    }

    pub(super) fn validate(
        &self,
        tick: u64,
        sites: &std::collections::BTreeMap<u32, Station>,
    ) -> Result<(), String> {
        let mut last = self.cursor;
        let mut boundary = tick;
        if self.cursor > u64::MAX - EVENT_HISTORY as u64
            || self.entries.len() != self.cursor.min(EVENT_HISTORY as u64) as usize
        {
            return Err("invalid event cursor".into());
        }
        for entry in self.entries.iter().rev() {
            let site = sites
                .get(&entry.location.0)
                .ok_or("unknown event location")?;
            if entry.sequence != last
                || entry.tick > boundary
                || entry.event.charger().is_some_and(|id| {
                    id.location != entry.location
                        || id.serial == 0
                        || id.serial >= site.next_charger
                })
            {
                return Err("inconsistent event history".into());
            }
            last -= 1;
            boundary = entry.tick;
        }
        Ok(())
    }

    pub(super) fn collect(&mut self, station: &mut Station) {
        let tick = station.tick();
        let location = station.site().id;
        let mut queue = station.world_mut().resource_mut::<PendingEvents>();
        for event in queue.0.drain(..) {
            self.push(tick, location, event);
        }
    }
}

/// Local staging keeps the engine independent of the network journal. The
/// coordinator drains it after each command and each individual station step.
#[derive(Resource, Default)]
pub(super) struct PendingEvents(pub Vec<Transition>);

impl Network {
    pub fn event_cursor(&self) -> u64 {
        self.journal.cursor
    }

    /// Earliest subscriber cursor the journal can still replay.
    /// Check this before accepting input from a lagging connection.
    pub fn oldest_cursor(&self) -> u64 {
        self.event_cursor() - self.journal.entries.len() as u64
    }

    pub fn events_since(&self, after: u64) -> Result<EventBatch, CursorError> {
        self.events_for(after, |_| true)
    }

    pub fn events_for(
        &self,
        after: u64,
        include: impl Fn(u32) -> bool,
    ) -> Result<EventBatch, CursorError> {
        let through = self.event_cursor();
        let oldest_available = self.oldest_cursor();
        if after < oldest_available || after > through {
            return Err(CursorError {
                requested: after,
                oldest_available,
                current: through,
            });
        }
        let events = self
            .journal
            .entries
            .range((after - oldest_available) as usize..)
            .filter(|e| include(e.location.0))
            .cloned()
            .collect();
        Ok(EventBatch {
            network_id: self.id.clone(),
            after,
            through,
            events,
        })
    }
}
