//! Transport-independent OCPI 2.3.0 CPO. A host routes and authenticates
//! messages, grants authority and supplies UTC for tick zero. The CPO
//! projects actual station events and requests changes via CommandSource.
mod billing;
mod commands;
mod identity;
mod preferences;
mod profiles;
mod projection;
mod reservations;
mod starts;
mod tokens;
pub mod types;
mod wire;

use chrono::{DateTime, SecondsFormat, Utc};
use commands::{Authorization, Callback, Effect, Grant};
pub use identity::{evse_uid, session_id};
use indexmap::IndexMap;
pub use kwt_server::adapter::{CommandRequest, CommandSource};
use kwt_server::{
    AttemptId, ChargerId, ChargerStatus, CommandOutcome, CommandStatus, Contact, EnergyRate,
    EventBatch, HZ, InstalledCharger, LocationId, MeterReading, Network, Operation,
    PowerConstraint, Reservation, SessionId, Transition,
    adapter::{Commands, Timeline},
};
use preferences::Goal;
use profiles::Schedule;
use projection::{Port, Record};
use reservations::Booking;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use types::*;
use wire::{Cached, Delivery, valid_url};
pub use wire::{
    CommandKind, ENDPOINTS, Method, Outbound, Query, Request, Response, ResponseBody, module,
    status,
};

pub const VERSION: &str = "2.3.0";
pub const CHECKPOINT_VERSION: u32 = 5;

/// Hosts can give each site its own advertised geography. The default is
/// explicitly a private simulation fixture with no real-world address.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Address {
    pub address: String,
    pub city: String,
    pub postal_code: String,
    pub country: String,
    pub coordinates: GeoLocation,
    pub time_zone: String,
}
impl Default for Address {
    fn default() -> Self {
        Self {
            address: "Simulation".into(),
            city: "Test site".into(),
            postal_code: "00000".into(),
            country: "USA".into(),
            coordinates: GeoLocation {
                latitude: "0.000000".into(),
                longitude: "0.000000".into(),
            },
            time_zone: "Etc/UTC".into(),
        }
    }
}

/// An authenticated eMSP may see and operate on its own customers' sessions.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiParty"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    pub country_code: String,
    pub party_id: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiConfig"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub country_code: String,
    pub party_id: String,
    /// Set once per network before sharing a CPO with another network.
    /// Omit only when the party has an exclusive identifier space.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network_code: Option<String>,
    /// Omit for a private simulator that needs the entire local ledger.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emsp: Option<Party>,
    pub name: String,
    pub currency: String,
    pub base_url: String,
    pub addresses: BTreeMap<u32, Address>,
    pub publish: bool,
    pub push: bool,
    pub push_every_seconds: u64,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            country_code: CPO_COUNTRY_CODE.into(),
            party_id: CPO_PARTY_ID.into(),
            network_code: None,
            emsp: None,
            name: "Kilowatt Tycoon".into(),
            currency: CURRENCY.into(),
            base_url: "https://example.invalid/ocpi".into(),
            addresses: BTreeMap::new(),
            publish: false,
            push: true,
            push_every_seconds: 30,
        }
    }
}
impl Config {
    fn permits(&self, country: &str, party: &str) -> bool {
        self.emsp.as_ref().is_none_or(|p| {
            p.country_code.eq_ignore_ascii_case(country) && p.party_id.eq_ignore_ascii_case(party)
        })
    }

    fn visible(&self, record: &Record) -> bool {
        let token = &record.value.cdr_token;
        self.emsp.is_none() || record.roaming && self.permits(&token.country_code, &token.party_id)
    }

    fn validate(&self) -> Result<(), String> {
        if self
            .emsp
            .as_ref()
            .is_some_and(|p| !tokens::valid_owner(&p.country_code, &p.party_id))
        {
            return Err("invalid eMSP identity".into());
        }
        if self.network_code.as_ref().is_some_and(|code| {
            code.len() != 3
                || !code
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        }) {
            return Err(
                "OCPI network_code must contain exactly three uppercase ASCII letters or digits"
                    .into(),
            );
        }
        if self.country_code.len() != 2
            || !self.country_code.bytes().all(|b| b.is_ascii_uppercase())
            || self.party_id.len() != 3
            || !self.party_id.bytes().all(|b| b.is_ascii_alphanumeric())
            || self.currency.len() != 3
            || !self.currency.bytes().all(|b| b.is_ascii_uppercase())
            || self.name.is_empty()
            || self.name.len() > 100
            || !valid_url(&self.base_url)
            || self.base_url.contains(['@', '?', '#'])
            || self.base_url.len() > 225
            || !(1..=86400).contains(&self.push_every_seconds)
        {
            return Err("invalid party, currency, base URL or publish cadence".into());
        }
        for addr in self.addresses.values() {
            if addr.country.len() != 3
                || addr.time_zone.trim().is_empty()
                || addr.city.trim().is_empty()
                || addr.address.trim().is_empty()
                || !addr
                    .coordinates
                    .latitude
                    .parse::<f64>()
                    .is_ok_and(|n| (-90.0..=90.).contains(&n))
                || !addr
                    .coordinates
                    .longitude
                    .parse::<f64>()
                    .is_ok_and(|n| (-180.0..=180.).contains(&n))
            {
                return Err("invalid location address".into());
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Cpo {
    format: u32,
    config: Config,
    clock: Timeline,
    locations: BTreeMap<u32, Location>,
    ports: BTreeMap<String, Port>,
    rate_ids: BTreeMap<u32, String>,
    // Keep creation order stable as an eMSP walks successive pages.
    tariffs: IndexMap<String, Tariff>,
    sessions: IndexMap<String, Record>,
    cdrs: IndexMap<String, Cdr>,
    tokens: BTreeMap<String, Value>,
    offline_denied: BTreeSet<String>,
    bindings: BTreeMap<String, tokens::Binding>,
    supervised: BTreeSet<u32>,
    starts: BTreeMap<String, starts::WaitingStart>,
    next_booking: u64,
    bookings: BTreeMap<String, Booking>,
    commands: Commands<Effect>,
    pending: BTreeMap<String, Callback>,
    profiles: BTreeMap<String, Schedule>,
    outbox: BTreeMap<u64, Delivery>,
    next: u64,
    recent: VecDeque<Cached>,
}

/// One property at the moment of an [`observe`](Cpo::observe) call. `visits`
/// holds the energy and power each driver asked for.
#[derive(Debug, Clone, Copy)]
pub struct Site<'a> {
    pub location: kwt_server::Location<'a>,
    pub supervised: bool,
    pub visits: &'a BTreeMap<String, kwt_server::Visit>,
}

fn sites(network: &Network) -> Vec<Site<'_>> {
    network
        .locations()
        .map(|location| {
            let station = &network.sites[&location.id.0];
            Site {
                location,
                supervised: station.config.supervised,
                visits: &station.observations().active,
            }
        })
        .collect()
}

impl Cpo {
    pub fn new(network: &Network, config: Config, epoch: DateTime<Utc>) -> Result<Self, String> {
        Self::open(Timeline::new(network, epoch)?, config, &sites(network))
    }

    /// The same CPO for a host without a [`Network`]. The sites have to be as
    /// they were at the timeline's cursor.
    pub fn open(clock: Timeline, mut config: Config, sites: &[Site]) -> Result<Self, String> {
        config.base_url = config.base_url.trim_end_matches('/').into();
        config.validate()?;
        let mut cpo = Self {
            format: CHECKPOINT_VERSION,
            clock,
            config,
            locations: BTreeMap::new(),
            ports: BTreeMap::new(),
            rate_ids: BTreeMap::new(),
            tariffs: IndexMap::new(),
            sessions: IndexMap::new(),
            cdrs: IndexMap::new(),
            tokens: BTreeMap::new(),
            offline_denied: BTreeSet::new(),
            bindings: BTreeMap::new(),
            supervised: BTreeSet::new(),
            starts: BTreeMap::new(),
            next_booking: 1,
            bookings: BTreeMap::new(),
            commands: Commands::default(),
            pending: BTreeMap::new(),
            profiles: BTreeMap::new(),
            outbox: BTreeMap::new(),
            next: 0,
            recent: VecDeque::new(),
        };
        for site in sites {
            cpo.open_location(site)?;
            for o in site.location.outlets {
                if o.contact.is_some() {
                    return Err(
                        "existing contact or profile requires a matching CPO checkpoint".into(),
                    );
                }
                cpo.install(o.equipment(), o.status);
                cpo.set_link(o.charger_id, !o.offline);
                let port = cpo
                    .ports
                    .get_mut(&cpo.config.evse_uid(o.charger_id))
                    .unwrap();
                port.powered = o.controller_powered();
                port.reservation = o.reservation.clone();
                port.observe_limits(o);
            }
            cpo.send_location(site.location.id.0);
        }
        Ok(cpo)
    }
    /// A new property has no EVSEs yet. Each one arrives as an installation.
    fn open_location(&mut self, site: &Site) -> Result<(), String> {
        let station = &site.location;
        let id = station.id;
        if self.config.publish && !self.config.addresses.contains_key(&id.0) {
            return Err("a published site requires an address".into());
        }
        let address = self.config.addresses.get(&id.0).cloned();
        let address = address.unwrap_or_default();
        let location = Location {
            country_code: self.config.country_code.clone(),
            party_id: self.config.party_id.clone(),
            id: self.config.location_id(id),
            name: station.name.into(),
            publish: self.config.publish,
            address: address.address,
            city: address.city,
            postal_code: address.postal_code,
            country: address.country,
            coordinates: address.coordinates,
            time_zone: address.time_zone,
            evses: Vec::new(),
            last_updated: self.time(),
        };
        self.locations.insert(id.0, location);
        if site.supervised {
            self.supervised.insert(id.0);
        }
        self.price(id, station.tariff.mode, station.price_per_kwh);
        Ok(())
    }
    fn time(&self) -> String {
        self.clock
            .now()
            .to_rfc3339_opts(SecondsFormat::Millis, true)
    }
    pub fn network_id(&self) -> &kwt_server::NetworkId {
        &self.clock.network_id
    }
    pub fn config(&self) -> &Config {
        &self.config
    }
    fn peer_record(&self, id: &str) -> Option<&Record> {
        self.sessions
            .get(&id.to_ascii_uppercase())
            .filter(|r| self.config.visible(r))
    }
    pub fn cursor(&self) -> u64 {
        self.clock.cursor
    }
    pub fn pending_commands(&self) -> impl Iterator<Item = u64> + '_ {
        self.commands.in_flight()
    }
    pub fn sync(&mut self, network: &Network) -> Result<(), String> {
        let batch = self.clock.read(network)?;
        self.observe(&batch, network.tick, &sites(network))
    }
    /// Only full, contiguous batches are accepted. The last one can come
    /// twice. `sites` is the state at
    /// `tick`, after every event in the batch.
    pub fn observe(&mut self, batch: &EventBatch, tick: u64, sites: &[Site]) -> Result<(), String> {
        let from = self.clock.tick;
        if !self.clock.accept(batch, tick)? {
            return Ok(());
        }
        self.clock.tick = batch.events.first().map_or(tick, |e| e.tick).max(from);
        for site in sites {
            if !self.locations.contains_key(&site.location.id.0) {
                self.open_location(site)?;
                self.send_location(site.location.id.0);
            }
        }
        for record in &batch.events {
            self.clock.tick = record.tick;
            self.expire_commands();
            self.observe_event(&record.event);
        }
        self.clock.tick = tick;
        for site in sites {
            let station = &site.location;
            // Current pricing includes time-of-use and load-dependent tariffs.
            self.price(station.id, station.tariff.mode, station.price_per_kwh);
            for outlet in station.outlets {
                if let Some(port) = self.ports.get_mut(&self.config.evse_uid(outlet.charger_id)) {
                    port.observe_limits(outlet);
                    let contact = outlet.contact.as_ref();
                    let driver = contact.and_then(|c| site.visits.get(&c.visit));
                    port.driver_kwh = driver.map(|d| d.target_kwh);
                    port.driver_kw = driver.and_then(|d| d.max_charge_kw);
                }
            }
        }
        self.expire_commands();
        self.advance_profiles();
        self.advance_preferences();
        Ok(())
    }
    fn check(&self, network: &Network) -> Result<(), String> {
        self.clock.check(network)?;
        self.config.validate()?;
        if self.format != CHECKPOINT_VERSION {
            return Err(format!(
                "incompatible OCPI checkpoint version {} (expected {CHECKPOINT_VERSION})",
                self.format
            ));
        }
        self.check_tokens()?;
        self.check_starts()?;
        if self.next_booking == 0
            || network.equipment().count() != self.ports.len()
            || !self.locations.keys().eq(network.sites.keys())
            || self.locations.iter().any(|(&site, location)| {
                self.supervised.contains(&site) != network.sites[&site].config.supervised
                    || location.id != self.config.location_id(LocationId(site))
                    || location.country_code != self.config.country_code
                    || location.party_id != self.config.party_id
            })
        {
            return Err("incompatible OCPI checkpoint".into());
        }
        for (uid, p) in &self.ports {
            let o = network.outlet(p.equipment.id).ok_or("missing charger")?;
            if uid != &self.config.evse_uid(o.charger_id)
                || p.equipment != o.equipment()
                || p.status != o.status
                || p.reservation != o.reservation
                || p.contact != o.contact
                || p.awaiting != o.awaiting_admission
                || p.offline != o.offline
                || p.powered != o.controller_powered()
            {
                return Err("CPO charger state differs from simulation".into());
            }
            if o.charging != p.session_id.is_some()
                || !o.charging && (p.preference.is_some() || p.watch.is_some())
            {
                return Err("OCPI contact differs from simulation".into());
            }
            if let Some(id) = &p.session_id {
                let record = self.sessions.get(id).ok_or("missing OCPI session")?;
                let charge = record.charge.as_ref().ok_or("missing OCPI charge")?;
                if record.value.status != SessionStatus::Active
                    || charge.meter.meter_wh != o.wh
                    || Some(charge.key) != o.contact.as_ref().and_then(|c| c.session)
                {
                    return Err("OCPI meter mismatch".into());
                }
            }
        }
        if self.cdrs.keys().any(|id| !self.sessions.contains_key(id)) {
            return Err("orphaned OCPI CDR".into());
        }
        for (uid, b) in &self.bookings {
            let port = self.ports.get(uid).ok_or("missing reservation EVSE")?;
            let session = self
                .session(&self.config.reservation_id(b.serial))
                .ok_or("missing reservation session")?;
            if session.status != SessionStatus::Reservation
                || session.evse_uid != *uid
                || b.uid != *uid
                || b.started > self.clock.tick
                || port
                    .contact
                    .as_ref()
                    .is_some_and(|c| c.connected_tick < b.started)
                || b.authorized > self.clock.tick
                || port.reservation.as_ref() != Some(&b.hold)
                    && !port
                        .contact
                        .as_ref()
                        .is_some_and(|c| c.visit == b.hold.visit && c.session.is_none())
            {
                return Err("reservation differs from simulation".into());
            }
        }
        for (id, record) in &self.sessions {
            let session = &record.value;
            if session.id != *id
                || record.roaming && !self.config.visible(record)
                || record.reservation.is_some() && !record.roaming
                || record.reservation.is_some_and(|n| {
                    n == 0 || n >= self.next_booking || self.config.reservation_id(n) != *id
                })
            {
                return Err("invalid saved OCPI identity".into());
            }
            let Some(charge) = &record.charge else {
                let held = self
                    .bookings
                    .get(&session.evse_uid)
                    .is_some_and(|b| Some(b.serial) == record.reservation);
                if record.reservation.is_none()
                    || session.kwh != 0.
                    || self.cdrs.contains_key(id)
                    || !matches!(
                        session.status,
                        SessionStatus::Reservation | SessionStatus::Completed
                    )
                    || held != (session.status == SessionStatus::Reservation)
                    || held == session.end_date_time.is_some()
                {
                    return Err("invalid saved reservation".into());
                }
                continue;
            };
            if record.reservation.is_none() && *id != self.config.session_id(charge.key)
                || charge.meter.session != charge.key
                || charge.meter.energy_wh / 1000. != session.kwh
                || !charge
                    .billing
                    .valid(session, charge.started, &self.clock, self.cdrs.get(id))
                || !matches!(
                    session.status,
                    SessionStatus::Active | SessionStatus::Completed
                )
                || (session.status == SessionStatus::Completed) != self.cdrs.contains_key(id)
                || session.status == SessionStatus::Active
                    && !self
                        .ports
                        .get(&session.evse_uid)
                        .is_some_and(|p| p.session_id.as_ref() == Some(id))
            {
                return Err("invalid saved session or CDR".into());
            }
        }
        let active = |id: &str| {
            self.peer_record(id)
                .is_some_and(|s| s.value.status == SessionStatus::Active)
        };
        if self
            .profiles
            .iter()
            .any(|(id, schedule)| !active(id) || !schedule.valid())
            || self.commands.contexts().any(|effect| match effect {
                Effect::Preference { session, .. } => !active(session),
                Effect::Profile { session, next, .. } => {
                    !active(session) || next.as_ref().is_some_and(|s| !s.valid())
                }
                _ => false,
            })
        {
            return Err("invalid OCPI session controls".into());
        }
        Ok(())
    }
    pub fn checkpoint(&self, network: &Network) -> Result<String, String> {
        self.check(network)?;
        serde_json::to_string(self).map_err(|e| e.to_string())
    }
    pub fn restore(network: &Network, saved: &str) -> Result<Self, String> {
        let cpo: Self = serde_json::from_str(saved).map_err(|e| format!("OCPI checkpoint: {e}"))?;
        cpo.check(network)?;
        Ok(cpo)
    }
}
