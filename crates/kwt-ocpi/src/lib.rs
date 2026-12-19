//! Transport-independent OCPI 2.3.0 CPO. A host routes and authenticates
//! messages, grants authority and supplies UTC for tick zero. The CPO
//! projects actual station events and requests changes via CommandSource.
mod billing;
mod commands;
mod identity;
mod profiles;
mod projection;
pub mod types;
mod wire;

use chrono::{DateTime, SecondsFormat, Utc};
use commands::{Authorization, Callback, Effect, Grant};
pub use identity::{evse_uid, session_id};
pub use kwt_server::adapter::{CommandRequest, CommandSource};
use kwt_server::{
    AttemptId, ChargerId, ChargerStatus, CommandOutcome, CommandStatus, Contact, EnergyRate, HZ,
    InstalledCharger, LocationId, MeterReading, Network, Operation, Reservation, SessionId,
    Transition,
    adapter::{Commands, Timeline},
};
use profiles::Schedule;
use projection::{Port, Record};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use types::*;
use wire::{Cached, Delivery, valid_url};
pub use wire::{
    CommandKind, ENDPOINTS, Method, Outbound, Query, Request, Response, ResponseBody, module,
    status,
};

pub const VERSION: &str = "2.3.0";
pub const CHECKPOINT_VERSION: u32 = 3;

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
    fn validate(&self) -> Result<(), String> {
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
    tariffs: BTreeMap<String, Tariff>,
    sessions: BTreeMap<String, Record>,
    cdrs: BTreeMap<String, Cdr>,
    tokens: BTreeMap<String, Value>,
    bindings: BTreeMap<String, String>,
    commands: Commands<Effect>,
    pending: BTreeMap<String, Callback>,
    profiles: BTreeMap<String, Schedule>,
    applied: BTreeMap<String, f32>,
    outbox: BTreeMap<u64, Delivery>,
    next: u64,
    recent: VecDeque<Cached>,
}

impl Cpo {
    pub fn new(
        network: &Network,
        mut config: Config,
        epoch: DateTime<Utc>,
    ) -> Result<Self, String> {
        config.base_url = config.base_url.trim_end_matches('/').into();
        config.validate()?;
        let mut cpo = Self {
            format: CHECKPOINT_VERSION,
            clock: Timeline::new(network, epoch)?,
            config,
            locations: BTreeMap::new(),
            ports: BTreeMap::new(),
            rate_ids: BTreeMap::new(),
            tariffs: BTreeMap::new(),
            sessions: BTreeMap::new(),
            cdrs: BTreeMap::new(),
            tokens: BTreeMap::new(),
            bindings: BTreeMap::new(),
            commands: Commands::default(),
            pending: BTreeMap::new(),
            profiles: BTreeMap::new(),
            applied: BTreeMap::new(),
            outbox: BTreeMap::new(),
            next: 0,
            recent: VecDeque::new(),
        };
        for station in network.locations() {
            let id = station.id;
            if cpo.config.publish && !cpo.config.addresses.contains_key(&id.0) {
                return Err("a published site requires an address".into());
            }
            let address = cpo.config.addresses.get(&id.0).cloned().unwrap_or_default();
            let location = Location {
                country_code: cpo.config.country_code.clone(),
                party_id: cpo.config.party_id.clone(),
                id: cpo.config.location_id(id),
                name: station.name.into(),
                publish: cpo.config.publish,
                address: address.address,
                city: address.city,
                postal_code: address.postal_code,
                country: address.country,
                coordinates: address.coordinates,
                time_zone: address.time_zone,
                evses: Vec::new(),
                last_updated: cpo.time(),
            };
            cpo.locations.insert(id.0, location);
            cpo.price(id, station.tariff.mode, station.price_per_kwh);
            for o in station.outlets {
                if o.contact.is_some() || o.constraints.contains_key("ocpi") {
                    return Err(
                        "existing contact or profile requires a matching CPO checkpoint".into(),
                    );
                }
                cpo.install(o.equipment(), o.status);
                let port = cpo
                    .ports
                    .get_mut(&cpo.config.evse_uid(o.charger_id))
                    .unwrap();
                port.reservation = o.reservation.clone();
                port.other_kw = o.limit;
            }
            cpo.send_location(id.0);
        }
        Ok(cpo)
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
    pub fn cursor(&self) -> u64 {
        self.clock.cursor
    }
    pub fn pending_commands(&self) -> impl Iterator<Item = u64> + '_ {
        self.commands.in_flight()
    }
    pub fn sync(&mut self, network: &Network) -> Result<(), String> {
        let batch = self.clock.read(network)?;
        self.clock.accept(&batch, network.tick)?;
        for record in &batch.events {
            self.clock.tick = record.tick;
            self.expire_commands();
            self.observe_event(&record.event);
        }
        self.clock.tick = network.tick;
        // Current pricing includes time-of-use and load-dependent tariffs.
        for station in network.locations() {
            self.price(station.id, station.tariff.mode, station.price_per_kwh);
            for outlet in station.outlets {
                if let Some(port) = self.ports.get_mut(&self.config.evse_uid(outlet.charger_id)) {
                    port.other_kw = outlet
                        .constraints
                        .iter()
                        .filter(|(k, _)| k.as_str() != "ocpi")
                        .map(|(_, v)| v.kw)
                        .reduce(f32::min);
                }
            }
        }
        self.expire_commands();
        self.advance_profiles();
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
        if network.equipment().count() != self.ports.len()
            || !self.locations.keys().eq(network.sites.keys())
            || self.locations.iter().any(|(&site, location)| {
                location.id != self.config.location_id(LocationId(site))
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
            {
                return Err("CPO charger state differs from simulation".into());
            }
            if o.charging {
                let record = o
                    .contact
                    .as_ref()
                    .and_then(|c| c.session)
                    .and_then(|key| self.sessions.get(&self.config.session_id(key)))
                    .ok_or("missing OCPI session")?;
                if record.value.status != SessionStatus::Active || record.meter.meter_wh != o.wh {
                    return Err("OCPI meter mismatch".into());
                }
            }
        }
        if self.cdrs.keys().any(|id| !self.sessions.contains_key(id)) {
            return Err("orphaned OCPI CDR".into());
        }
        for (id, record) in &self.sessions {
            if *id != self.config.session_id(record.key)
                || record.value.id != *id
                || record.meter.session != record.key
                || record.meter.energy_wh / 1000. != record.value.kwh
                || !record
                    .billing
                    .valid(&record.value, self.clock.tick, self.cdrs.get(id))
                || (record.value.status == SessionStatus::Completed) != self.cdrs.contains_key(id)
            {
                return Err("invalid saved session or CDR".into());
            }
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
