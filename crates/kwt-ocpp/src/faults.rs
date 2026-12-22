//! How OCPP reports each fault kind and hardware reason. One row each; the
//! game facts live in `kwt_engine::faults::FaultSpec`.
use crate::v16::ChargePointErrorCode;
use kwt_server::{FaultCover, FaultFix, FaultPart, FaultType, HardwareReason};
use serde::Serialize;

/// ChargeX's shared error codes are sent with this vendor id.
pub const CHARGEX: &str = "https://chargex.inl.gov";

/// What puts a charger out of order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Fault(FaultType),
    Hardware(HardwareReason),
}

impl Cause {
    /// Sent as the 1.6 info text and the 2.0.1 techInfo.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Fault(fault) => fault.display_name(),
            Self::Hardware(reason) => reason.display_name(),
        }
    }
}

impl From<FaultType> for Cause {
    fn from(fault: FaultType) -> Self {
        Self::Fault(fault)
    }
}

impl From<HardwareReason> for Cause {
    fn from(reason: HardwareReason) -> Self {
        Self::Hardware(reason)
    }
}

/// How OCPP reports a fault.
#[derive(Debug, Clone, PartialEq)]
pub struct FaultCodes {
    /// OCPP 1.6 StatusNotification errorCode.
    pub error_code: ChargePointErrorCode,
    /// ChargeX code, sent as 1.6 vendorErrorCode with vendorId [`CHARGEX`].
    pub chargex: Option<&'static str>,
    /// OCPP 2.0.1 NotifyEvent component name.
    pub component: &'static str,
    /// OCPP 2.0.1 NotifyEvent variable name.
    pub variable: &'static str,
    /// False for a station-level component: the station has one card
    /// reader and one controller.
    pub evse: bool,
    /// OCPP 2.0.1 stoppedReason of a charge it ends. None if it never does.
    pub stopped_reason: Option<&'static str>,
}

/// The OCPP codes for a fault kind or a hardware reason.
pub fn codes(cause: impl Into<Cause>) -> FaultCodes {
    use ChargePointErrorCode::*;
    let fault = match cause.into() {
        Cause::Fault(fault) => fault,
        // Neither 1.6 nor ChargeX has a code for a failed power stage.
        Cause::Hardware(HardwareReason::PowerModulesOff) => {
            return FaultCodes {
                error_code: OtherError,
                chargex: None,
                component: "EVSE",
                variable: "Problem",
                evse: true,
                stopped_reason: Some("Other"),
            };
        }
    };
    let (error_code, chargex, component, variable, evse) = match fault {
        FaultType::CommunicationError => (EVCommunicationError, None, "Connector", "Problem", true),
        FaultType::StuckConnector => (
            ConnectorLockFailure,
            None,
            "ConnectorPlugRetentionLock",
            "Problem",
            true,
        ),
        FaultType::CableDamage => (OtherError, Some("CX001"), "Connector", "Problem", true),
        FaultType::PaymentError => (ReaderFailure, None, "TokenReader", "Problem", false),
        FaultType::GroundFault => (GroundFailure, Some("CX002"), "RCD", "Tripped", true),
        FaultType::FirmwareFault => (InternalError, None, "ChargingStation", "Problem", false),
        FaultType::CableTheft => (OtherError, Some("CX026"), "Connector", "Problem", true),
    };
    FaultCodes {
        error_code,
        chargex,
        component,
        variable,
        evse,
        stopped_reason: match fault {
            FaultType::GroundFault => Some("GroundFault"),
            // The car finishes, or the plug jams after the charge.
            FaultType::PaymentError | FaultType::StuckConnector => None,
            FaultType::CommunicationError
            | FaultType::CableDamage
            | FaultType::FirmwareFault
            | FaultType::CableTheft => Some("Other"),
        },
    }
}

/// The OCPP 2.0.1 techCode: the 1.6 error code, or the ChargeX code
/// where 1.6 only has `OtherError`.
pub fn tech_code(cause: impl Into<Cause>) -> &'static str {
    let codes = codes(cause);
    match codes.chargex {
        Some(code) if codes.error_code == ChargePointErrorCode::OtherError => code,
        _ => error_code_name(&codes.error_code),
    }
}

/// The wire name of a 1.6 error code.
fn error_code_name(code: &ChargePointErrorCode) -> &'static str {
    use ChargePointErrorCode::*;
    match code {
        ConnectorLockFailure => "ConnectorLockFailure",
        EVCommunicationError => "EVCommunicationError",
        GroundFailure => "GroundFailure",
        HighTemperature => "HighTemperature",
        InternalError => "InternalError",
        LocalListConflict => "LocalListConflict",
        NoError => "NoError",
        OtherError => "OtherError",
        OverCurrentFailure => "OverCurrentFailure",
        OverVoltage => "OverVoltage",
        PowerMeterFailure => "PowerMeterFailure",
        PowerSwitchFailure => "PowerSwitchFailure",
        ReaderFailure => "ReaderFailure",
        ResetFailure => "ResetFailure",
        UnderVoltage => "UnderVoltage",
        WeakSignal => "WeakSignal",
    }
}

/// How a host clears a fault.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultRecovery {
    /// Any restart: the player's restart or a soft OCPP Reset.
    Restart,
    /// Only a hard restart: an immediate OCPP Reset.
    HardRestart,
    /// A technician frees the plug on site. No parts.
    Release,
    /// A technician fits parts on site. It may need a return visit.
    Repair,
}

/// OCPP 1.6 StatusNotification fields.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "FaultOcpp16"))]
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ocpp16 {
    pub error_code: &'static str,
    pub vendor_id: Option<&'static str>,
    pub vendor_error_code: Option<&'static str>,
}

/// OCPP 2.0.1 NotifyEvent fields.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "schema", schemars(rename = "FaultOcpp201"))]
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ocpp201 {
    pub component: &'static str,
    /// False: the component belongs to the whole station.
    pub evse: bool,
    pub variable: &'static str,
    pub tech_code: &'static str,
}

/// One fault kind for a host: what it stops, how it clears and how OCPP
/// reports it. The OCPI EVSE is OUTOFORDER while `stops_charging` holds.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FaultEntry {
    pub kind: FaultType,
    /// Player wording, also the OCPP info text.
    pub name: &'static str,
    /// False: a car already charging can finish.
    pub stops_charging: bool,
    /// New cars may still start with an authorized app or RFID token.
    pub accepts_tokens: bool,
    pub needs_technician: bool,
    pub recovery: FaultRecovery,
    /// On-site work in game seconds. 0 for a restart.
    pub repair_seconds: f32,
    /// Parts before warranty. A lead's price depends on the charger.
    pub base_parts_cost: f32,
    pub part: Option<FaultPart>,
    pub warranty: FaultCover,
    pub ocpp16: Ocpp16,
    pub ocpp201: Ocpp201,
}

/// Every fault kind, in [`FaultType::ALL`] order.
pub fn catalog() -> Vec<FaultEntry> {
    FaultType::ALL.into_iter().map(entry).collect()
}

fn entry(fault: FaultType) -> FaultEntry {
    let spec = fault.spec();
    let codes = codes(fault);
    FaultEntry {
        kind: fault,
        name: spec.name,
        stops_charging: spec.stops_charging,
        accepts_tokens: spec.accepts_tokens,
        needs_technician: fault.requires_technician(),
        recovery: match spec.fix {
            FaultFix::Restart => FaultRecovery::Restart,
            FaultFix::HardRestart => FaultRecovery::HardRestart,
            FaultFix::Release { .. } => FaultRecovery::Release,
            FaultFix::Repair { .. } => FaultRecovery::Repair,
        },
        repair_seconds: fault.repair_duration_secs(),
        base_parts_cost: fault.repair_cost(),
        part: fault.part(),
        warranty: fault.warranty(),
        ocpp16: Ocpp16 {
            error_code: error_code_name(&codes.error_code),
            vendor_id: codes.chargex.map(|_| CHARGEX),
            vendor_error_code: codes.chargex,
        },
        ocpp201: Ocpp201 {
            component: codes.component,
            evse: codes.evse,
            variable: codes.variable,
            tech_code: tech_code(fault),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_code_names_match_the_wire() {
        for fault in FaultType::ALL {
            let code = codes(fault).error_code;
            assert_eq!(serde_json::json!(code), error_code_name(&code));
        }
    }

    #[test]
    fn catalog_reads_the_tables() {
        let catalog = catalog();
        assert_eq!(catalog.len(), FaultType::ALL.len());
        for (entry, fault) in catalog.iter().zip(FaultType::ALL) {
            assert_eq!(entry.kind, fault);
            assert_eq!(entry.name, fault.display_name());
            let restart = matches!(
                entry.recovery,
                FaultRecovery::Restart | FaultRecovery::HardRestart
            );
            assert_eq!(entry.needs_technician, !restart);
            assert_eq!(
                entry.part.is_some(),
                entry.recovery == FaultRecovery::Repair
            );
        }
        let theft = serde_json::to_value(&catalog[FaultType::CableTheft as usize]).unwrap();
        assert_eq!(theft["recovery"], "repair");
        assert_eq!(theft["part"], "stolen_lead");
        assert_eq!(theft["warranty"], "theft");
        assert_eq!(theft["ocpp16"]["error_code"], "OtherError");
        assert_eq!(theft["ocpp16"]["vendor_id"], CHARGEX);
        assert_eq!(theft["ocpp201"]["tech_code"], "CX026");
        let payment = serde_json::to_value(&catalog[FaultType::PaymentError as usize]).unwrap();
        assert_eq!(payment["recovery"], "restart");
        assert_eq!(payment["part"], serde_json::Value::Null);
        assert_eq!(payment["ocpp201"]["evse"], false);
    }
}
