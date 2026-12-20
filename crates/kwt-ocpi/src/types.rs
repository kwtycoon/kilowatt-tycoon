//! OCPI 2.3.0 type definitions for CPO service and the game feed.
//!
//! Type structures are adapted from the `ocpi` crate (v0.3.5, MIT licensed)
//! and updated to match the OCPI 2.3.0 specification:
//!   - `CiString<N>` / `CsString<N>` replaced with plain `String`
//!   - Custom `DateTime` replaced with `String` (ISO 8601 / RFC 3339)
//!   - `Price` uses v2.3.0 `before_taxes` + optional `taxes[]`
//!   - `CdrToken` includes `country_code` and `party_id`
//!   - `Session` includes `connector_id`
//!
//! Reference: <https://ocpi.fyi/ocpi/2.3.0/spec/>

use serde::{Deserialize, Serialize};

// ─── Constants ───────────────────────────────────────

pub const CPO_COUNTRY_CODE: &str = "US";
pub const CPO_PARTY_ID: &str = "KWT";
pub const CURRENCY: &str = "USD";

pub const EMSP_COUNTRY_CODE: &str = "US";
pub const EMSP_PARTY_ID: &str = "EVC";
pub const EMSP_ISSUER: &str = "EVConnect";

// ─── Location / EVSE / Connector ─────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiLocation"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Location {
    pub country_code: String,
    pub party_id: String,
    pub id: String,
    pub publish: bool,
    pub time_zone: String,
    pub name: String,
    pub address: String,
    pub city: String,
    pub postal_code: String,
    pub country: String,
    pub coordinates: GeoLocation,
    pub evses: Vec<Evse>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiEvse"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evse {
    pub uid: String,
    pub evse_id: String,
    pub status: EvseStatus,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<Capability>,
    pub connectors: Vec<Connector>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCapability"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Capability {
    ChargingPreferencesCapable,
    ChargingProfileCapable,
    RemoteStartStopCapable,
    Reservable,
    RfidReader,
    UnlockCapable,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiConnector"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connector {
    pub id: String,
    pub standard: ConnectorType,
    pub format: ConnectorFormat,
    pub power_type: PowerType,
    pub max_voltage: i32,
    pub max_amperage: i32,
    pub max_electric_power: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tariff_ids: Vec<String>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeoLocation {
    pub latitude: String,
    pub longitude: String,
}

// ─── EVSE Status ─────────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiEvseStatus"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EvseStatus {
    Available,
    Blocked,
    Charging,
    Inoperative,
    #[serde(rename = "OUTOFORDER")]
    OutOfOrder,
    Reserved,
    Unknown,
    Planned,
    Removed,
}

// ─── EVSE Status Update (lightweight PATCH) ──────────

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvseStatusUpdate {
    pub location_id: String,
    pub evse_uid: String,
    pub evse_id: String,
    pub status: EvseStatus,
    pub last_updated: String,
}

// ─── Connector enums ─────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiConnectorType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectorType {
    /// SAE J1772 (US Level 2)
    #[serde(rename = "IEC_62196_T1")]
    Iec62196T1,
    /// CCS1 (US DC fast)
    #[serde(rename = "IEC_62196_T1_COMBO")]
    Iec62196T1Combo,
    #[serde(rename = "SAE_J3400")]
    SaeJ3400,
    Mcs,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiConnectorFormat"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectorFormat {
    Socket,
    Cable,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiPowerType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PowerType {
    #[serde(rename = "AC_1_PHASE")]
    Ac1Phase,
    #[serde(rename = "AC_3_PHASE")]
    Ac3Phase,
    Dc,
}

// ─── Session ─────────────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiSession"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub country_code: String,
    pub party_id: String,
    pub id: String,
    pub start_date_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date_time: Option<String>,
    pub kwh: f64,
    pub cdr_token: CdrToken,
    pub auth_method: AuthMethod,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorization_reference: Option<String>,
    pub location_id: String,
    pub evse_uid: String,
    pub connector_id: String,
    pub currency: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charging_periods: Vec<ChargingPeriod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost: Option<Price>,
    pub status: SessionStatus,
    pub last_updated: String,
}

/// Partial session update for PATCH semantics.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionPatch {
    pub kwh: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub charging_periods: Vec<ChargingPeriod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_cost: Option<Price>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiSessionStatus"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStatus {
    Active,
    Completed,
    Invalid,
    Pending,
    Reservation,
}

// ─── CDR (Charge Detail Record) ──────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCdr"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Cdr {
    pub country_code: String,
    pub party_id: String,
    pub id: String,
    pub start_date_time: String,
    pub end_date_time: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub cdr_token: CdrToken,
    pub auth_method: AuthMethod,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorization_reference: Option<String>,
    pub cdr_location: CdrLocation,
    pub currency: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tariffs: Vec<Tariff>,
    pub charging_periods: Vec<ChargingPeriod>,
    pub total_cost: Price,
    pub total_energy: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_energy_cost: Option<Price>,
    pub total_time: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_time_cost: Option<Price>,
    pub last_updated: String,
}

// ─── CdrLocation (frozen snapshot) ───────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCdrLocation"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CdrLocation {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub address: String,
    pub city: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub postal_code: Option<String>,
    pub country: String,
    pub coordinates: GeoLocation,
    pub evse_uid: String,
    pub evse_id: String,
    pub connector_id: String,
    pub connector_standard: ConnectorType,
    pub connector_format: ConnectorFormat,
    pub connector_power_type: PowerType,
}

// ─── CdrToken ────────────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCdrToken"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CdrToken {
    pub country_code: String,
    pub party_id: String,
    pub uid: String,
    #[serde(rename = "type")]
    pub token_type: TokenType,
    pub contract_id: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTokenType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TokenType {
    AdHocUser,
    AppUser,
    Emaid,
    Other,
    Rfid,
}

// ─── AuthMethod ──────────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiAuthMethod"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AuthMethod {
    AuthRequest,
    Command,
    Whitelist,
}

// ─── ChargingPeriod / CdrDimension ──────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiChargingPeriod"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChargingPeriod {
    pub start_date_time: String,
    pub dimensions: Vec<CdrDimension>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tariff_id: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCdrDimension"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CdrDimension {
    #[serde(rename = "type")]
    pub dimension_type: CdrDimensionType,
    pub volume: f64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCdrDimensionType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CdrDimensionType {
    Current,
    Energy,
    EnergyExport,
    EnergyImport,
    MaxCurrent,
    MinCurrent,
    MaxPower,
    MinPower,
    ParkingTime,
    Power,
    ReservationTime,
    StateOfCharge,
    Time,
}

// ─── Price (v2.3.0) ─────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiPrice"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Price {
    pub before_taxes: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taxes: Option<Vec<Tax>>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTax"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tax {
    pub name: String,
    pub amount: f64,
}

// ─── Tariff (v2.3.0) ─────────────────────────────────

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTariff"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tariff {
    pub country_code: String,
    pub party_id: String,
    pub id: String,
    pub currency: String,
    pub elements: Vec<TariffElement>,
    pub tax_included: TaxIncluded,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tariff_alt_text: Option<Vec<DisplayText>>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTariffElement"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TariffElement {
    pub price_components: Vec<PriceComponent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restrictions: Option<TariffRestrictions>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiPriceComponent"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PriceComponent {
    #[serde(rename = "type")]
    pub component_type: TariffDimensionType,
    pub price: f64,
    pub step_size: i32,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTariffDimensionType"))]
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TariffDimensionType {
    Energy,
    #[serde(rename = "FLAT")]
    FlatRate,
    ParkingTime,
    Time,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTariffRestrictions"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TariffRestrictions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiDisplayText"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DisplayText {
    pub language: String,
    pub text: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiProfileType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProfileType {
    Cheap,
    Fast,
    Green,
    Regular,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiChargingPreferences"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChargingPreferences {
    pub profile_type: ProfileType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub departure_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_need: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discharge_allowed: Option<bool>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(
    feature = "schema",
    schemars(rename = "OcpiChargingPreferencesResponse")
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ChargingPreferencesResponse {
    Accepted,
    DepartureRequired,
    EnergyNeedRequired,
    NotPossible,
    ProfileTypeNotSupported,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiChargingRateUnit"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChargingRateUnit {
    W,
    A,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiChargingProfilePeriod"))]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChargingProfilePeriod {
    pub start_period: u32,
    pub limit: f64,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiChargingProfile"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChargingProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<u32>,
    pub charging_rate_unit: ChargingRateUnit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_charging_rate: Option<f64>,
    pub charging_profile_period: Vec<ChargingProfilePeriod>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiActiveChargingProfile"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveChargingProfile {
    pub start_date_time: String,
    pub charging_profile: ChargingProfile,
}

/// The reader may only have a UID, a type and the identity of its routed
/// eMSP. Pin the contract as well when the host already knows it.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTokenIdentity"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TokenIdentity {
    pub country_code: String,
    pub party_id: String,
    pub uid: String,
    #[serde(rename = "type")]
    pub token_type: TokenType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_id: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiEnergyContract"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnergyContract {
    pub supplier_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_id: Option<String>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiToken"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Token {
    pub country_code: String,
    pub party_id: String,
    pub uid: String,
    #[serde(rename = "type")]
    pub token_type: TokenType,
    pub contract_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual_number: Option<String>,
    pub issuer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    pub valid: bool,
    pub whitelist: WhitelistType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_profile_type: Option<ProfileType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub energy_contract: Option<EnergyContract>,
    pub last_updated: String,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiWhitelistType"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WhitelistType {
    Always,
    Allowed,
    AllowedOffline,
    Never,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiStartSession"))]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartSessionCommand {
    pub response_url: String,
    pub token: Token,
    pub location_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evse_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorization_reference: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandResponse {
    pub result: CommandResponseType,
    pub timeout: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<Vec<DisplayText>>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCommandResponse"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandResponseType {
    NotSupported,
    Rejected,
    Accepted,
    UnknownSession,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandResult {
    pub result: CommandResultType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<Vec<DisplayText>>,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiCommandResult"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CommandResultType {
    Accepted,
    CanceledReservation,
    EvseOccupied,
    EvseInoperative,
    Failed,
    NotSupported,
    Rejected,
    Timeout,
    UnknownReservation,
}

// ─── Helpers ─────────────────────────────────────────

pub fn serialize_ocpi(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "OcpiTaxIncluded"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum TaxIncluded {
    Yes,
    No,
}

pub fn connector_type_for(standard: kwt_server::ConnectorStandard) -> ConnectorType {
    use kwt_server::ConnectorStandard::*;
    match standard {
        Ccs1 => ConnectorType::Iec62196T1Combo,
        J1772 => ConnectorType::Iec62196T1,
        Nacs => ConnectorType::SaeJ3400,
        Mcs => ConnectorType::Mcs,
    }
}

pub fn power_type_for(ct: kwt_server::ChargerType) -> PowerType {
    match ct {
        kwt_server::ChargerType::DcFast => PowerType::Dc,
        kwt_server::ChargerType::AcLevel2 => PowerType::Ac1Phase,
    }
}

pub fn max_voltage_for(ct: kwt_server::ChargerType) -> i32 {
    kwt_server::nominal_voltage(ct).into()
}

pub fn location_id(site: kwt_server::LocationId) -> String {
    format!("LOC-site-{}", site.0)
}

pub fn tariff_id(site: kwt_server::LocationId, mode: kwt_server::PricingMode) -> String {
    use kwt_server::PricingMode;
    let prefix = match mode {
        PricingMode::Flat => "KWT-FLAT",
        PricingMode::TouLinked => "KWT-TOU",
        PricingMode::CostPlus => "KWT-COSTPLUS",
        PricingMode::DemandResponsive => "KWT-SURGE",
    };
    format!("{prefix}-{}", site.0)
}
