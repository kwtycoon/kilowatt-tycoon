//! Identities are scoped to a host-provisioned network. No Entity, pad,
//! batch index, protocol transaction number or display name is an ID.
use super::*;
pub use kwt_engine::site::SiteId as LocationId;

/// The host supplies a distinct namespace per persistent network. The
/// deterministic local default keeps single-network tools reproducible.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct NetworkId(String);

impl NetworkId {
    pub fn new(value: impl Into<String>) -> Result<Self, &'static str> {
        let value = value.into();
        if value.trim().is_empty() || value.len() > 128 || value.chars().any(char::is_control) {
            return Err("invalid network id");
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for NetworkId {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl Default for NetworkId {
    fn default() -> Self {
        Self("local".into())
    }
}

/// Serials increase on installation, even for the same model at the same pad.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargerId {
    pub location: LocationId,
    pub serial: u64,
}

impl Default for ChargerId {
    fn default() -> Self {
        Self {
            location: LocationId(0),
            serial: 0,
        }
    }
}

/// The current equipment has one independently metered EVSE per cabinet.
/// Multiple fitted heads share it. Numbers are one-based within the parent.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvseId {
    pub charger: ChargerId,
    pub number: u8,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorId {
    pub evse: EvseId,
    pub number: u8,
}

/// A fitting can be refused or abandoned without ever opening a session.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptId {
    pub connector: ConnectorId,
    pub number: u64,
}

impl AttemptId {
    pub fn charger(self) -> ChargerId {
        self.connector.evse.charger
    }
}

/// Issued when the engine actually opens a session, retained through
/// suspension and closing, independent of an adapter's transaction ID.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionId {
    pub charger: ChargerId,
    pub serial: u64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    /// Tick at which the connector was seated, including across restarts.
    pub connected_tick: u64,
    /// Driver visit key, local to this location.
    pub visit: String,
    pub attempt: AttemptId,
    pub session: Option<SessionId>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstalledCharger {
    pub id: ChargerId,
    pub pad: (i32, i32),
    pub rating_kw: f32,
    pub evse: EvseId,
    pub connectors: Vec<(ConnectorId, ConnectorStandard)>,
}

/// A charger with a fault now: a fault kind, a hardware reason or both.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveFault {
    pub charger: ChargerId,
    /// Null when only a hardware reason keeps the charger faulted.
    pub fault: Option<FaultType>,
    pub hardware: Option<HardwareReason>,
    /// Advances with each new fault kind on this charger.
    pub revision: u64,
    /// The operator has been alerted. Before that it may clear by itself.
    pub reported: bool,
    /// The open repair request to dispatch a technician to, if any.
    pub incident: Option<u64>,
    /// A restart is under way.
    pub restarting: bool,
}

impl InstalledCharger {
    /// The L2 and L2 NACS models share a rating. NACS alone does not
    /// identify the current type because DC installations also use it.
    pub fn charger_type(&self) -> ChargerType {
        if self.rating_kw == kwt_engine::grid::ChargerPadType::L2.power_kw() {
            ChargerType::AcLevel2
        } else {
            ChargerType::DcFast
        }
    }

    /// The model name a charger gives its operator, such as `DCFC-150kW`.
    pub fn model(&self) -> String {
        let mcs = ConnectorStandard::Mcs;
        let family = match self.charger_type() {
            _ if self.connectors.iter().any(|(_, s)| *s == mcs) => "MCS",
            ChargerType::DcFast => "DCFC",
            ChargerType::AcLevel2 => "AC-L2",
        };
        format!("{family}-{}kW", self.rating_kw)
    }

    /// Nominal delivery voltage for converting current limits. Shared
    /// with the game's equipment inventory, independent of grid service.
    pub fn nominal_voltage(&self) -> u16 {
        if self
            .connectors
            .iter()
            .any(|(_, standard)| *standard == ConnectorStandard::Mcs)
        {
            1000
        } else {
            nominal_voltage(self.charger_type())
        }
    }
}

pub fn nominal_voltage(kind: ChargerType) -> u16 {
    match kind {
        ChargerType::AcLevel2 => 240,
        ChargerType::DcFast => 500,
    }
}

impl Outlet {
    pub fn evse_id(&self) -> EvseId {
        EvseId {
            charger: self.charger_id,
            number: 1,
        }
    }

    /// Translate the zero-based physical lead index used by the simulator.
    pub fn connector_id(&self, lead: usize) -> Option<ConnectorId> {
        self.leads.get(lead)?;
        Some(ConnectorId {
            evse: self.evse_id(),
            number: u8::try_from(lead + 1).ok()?,
        })
    }

    pub fn equipment(&self) -> InstalledCharger {
        InstalledCharger {
            id: self.charger_id,
            pad: self.pad,
            rating_kw: self.rating,
            evse: self.evse_id(),
            connectors: self
                .leads
                .iter()
                .enumerate()
                .map(|(i, &standard)| (self.connector_id(i).unwrap(), standard))
                .collect(),
        }
    }
}

/// A borrowed location and its live equipment for non-graphical consumers.
/// The slice order may change on a refit. Retain the IDs, not indices.
#[derive(Debug, Clone, Copy)]
pub struct Location<'a> {
    pub id: LocationId,
    pub name: &'a str,
    pub installation: u64,
    pub tariff: &'a DynamicPricingConfig,
    pub price_per_kwh: f32,
    pub outlets: &'a [Outlet],
}

impl Station {
    /// Current advertised retail price. Settlement still uses the actual
    /// interval price, including any tariff boundary during delivery.
    pub fn price_per_kwh(&self) -> f32 {
        let site = self.site();
        let now = self
            .world()
            .resource::<kwt_engine::clock::GameClock>()
            .game_time;
        let utilization = kwt_engine::dispatch::charger_utilization(
            (0..site.pads.len()).filter_map(|i| self.world().get::<Charger>(self.entity(i).ok()?)),
        );
        site.pricing.effective_price(now, &site.tariff, utilization)
    }
}

impl Network {
    pub fn locations(&self) -> impl Iterator<Item = Location<'_>> {
        self.sites.values().map(|station| {
            let site = station.site();
            Location {
                id: site.id,
                name: &site.name,
                installation: site.installation,
                tariff: &site.pricing,
                price_per_kwh: station.price_per_kwh(),
                outlets: &station.observations().outlets,
            }
        })
    }

    pub fn id(&self) -> &NetworkId {
        &self.id
    }

    /// Resolve a durable identity against the current installation only.
    pub fn outlet(&self, id: ChargerId) -> Option<&Outlet> {
        self.sites
            .get(&id.location.0)?
            .observations()
            .outlets
            .iter()
            .find(|outlet| outlet.charger_id == id)
    }

    pub fn equipment(&self) -> impl Iterator<Item = InstalledCharger> + '_ {
        self.sites
            .values()
            .flat_map(|station| station.observations().outlets.iter().map(Outlet::equipment))
    }

    /// Every charger with a fault now, without advancing.
    pub fn faults(&self) -> impl Iterator<Item = ActiveFault> + '_ {
        self.sites.values().flat_map(|station| {
            let outlets = &station.observations().outlets;
            let faulted = |o: &Outlet| o.active_fault.is_some() || o.hardware.is_some();
            outlets
                .iter()
                .enumerate()
                .filter(move |(_, o)| faulted(o))
                .map(|(i, o)| ActiveFault {
                    charger: o.charger_id,
                    fault: o.active_fault,
                    hardware: o.hardware,
                    revision: o.fault_revision,
                    reported: o.fault_reported,
                    incident: station.incident(i),
                    restarting: o.restart.is_some(),
                })
        })
    }
}
