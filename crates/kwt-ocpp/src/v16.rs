//! Payloads shared with the game feed.
use serde::Serialize;

// ─── Re-exports: OCPP 1.6 message payloads ──────────────────────

pub use rust_ocpp::v1_6::messages::boot_notification::{
    BootNotificationRequest, BootNotificationResponse,
};
pub use rust_ocpp::v1_6::messages::heart_beat::{HeartbeatRequest, HeartbeatResponse};
pub use rust_ocpp::v1_6::messages::meter_values::MeterValuesRequest;
pub use rust_ocpp::v1_6::messages::remote_start_transaction::{
    RemoteStartTransactionRequest, RemoteStartTransactionResponse,
};
pub use rust_ocpp::v1_6::messages::reset::{ResetRequest, ResetResponse};
pub use rust_ocpp::v1_6::messages::set_charging_profile::{
    SetChargingProfileRequest, SetChargingProfileResponse,
};
pub use rust_ocpp::v1_6::messages::start_transaction::{
    StartTransactionRequest, StartTransactionResponse,
};
pub use rust_ocpp::v1_6::messages::status_notification::StatusNotificationRequest;
pub use rust_ocpp::v1_6::messages::stop_transaction::StopTransactionRequest;

// ─── Re-exports: OCPP 1.6 enums & shared types ──────────────────

pub use rust_ocpp::v1_6::types::{
    AuthorizationStatus, ChargePointErrorCode, ChargePointStatus, ChargingProfile,
    ChargingProfileKindType, ChargingProfilePurposeType, ChargingProfileStatus,
    ChargingRateUnitType, ChargingSchedule, ChargingSchedulePeriod, IdTagInfo, Location, Measurand,
    MeterValue, ReadingContext, Reason, RegistrationStatus, RemoteStartStopStatus,
    ResetRequestStatus, ResetResponseStatus, SampledValue, UnitOfMeasure, ValueFormat,
};

// ─── OCPP 1.6J Call envelope ─────────────────────────────────────

use crate::message_type::{CALL, CALL_RESULT};

/// Serialize an OCPP 1.6J Call: `[2, "uniqueId", "Action", {payload}]`
pub fn serialize_call(unique_id: &str, action: &str, payload: &impl Serialize) -> String {
    let payload_value = serde_json::to_value(payload).unwrap_or_default();
    serde_json::to_string(&(CALL, unique_id, action, payload_value)).unwrap_or_default()
}

/// Serialize an OCPP 1.6J CallResult: `[3, "uniqueId", {payload}]`
pub fn serialize_callresult(unique_id: &str, payload: &impl Serialize) -> String {
    let payload_value = serde_json::to_value(payload).unwrap_or_default();
    serde_json::to_string(&(CALL_RESULT, unique_id, payload_value)).unwrap_or_default()
}

/// Map equipment faults to their OCPP 1.6 error codes. Faults without a
/// code of their own are `OtherError` with a ChargeX code.
pub fn fault_to_ocpp_error(fault: kwt_server::FaultType) -> ChargePointErrorCode {
    use kwt_server::FaultType;
    match fault {
        FaultType::CommunicationError => ChargePointErrorCode::EVCommunicationError,
        FaultType::PaymentError => ChargePointErrorCode::ReaderFailure,
        FaultType::FirmwareFault => ChargePointErrorCode::InternalError,
        FaultType::GroundFault => ChargePointErrorCode::GroundFailure,
        FaultType::StuckConnector => ChargePointErrorCode::ConnectorLockFailure,
        FaultType::CableDamage | FaultType::CableTheft => ChargePointErrorCode::OtherError,
    }
}

/// ChargeX's shared error codes, for the faults that have one.
pub const CHARGEX: &str = "https://chargex.inl.gov";
pub fn chargex_code(fault: kwt_server::FaultType) -> Option<&'static str> {
    use kwt_server::FaultType;
    match fault {
        FaultType::CableDamage => Some("CX001"),
        FaultType::GroundFault => Some("CX002"),
        FaultType::CableTheft => Some("CX026"),
        _ => None,
    }
}

pub use rust_ocpp::v1_6::messages;

crate::wire::messages! {
    Authorize Adapter authorize AuthorizeRequest AuthorizeResponse;
    BootNotification Adapter boot_notification BootNotificationRequest BootNotificationResponse;
    CancelReservation Central cancel_reservation CancelReservationRequest CancelReservationResponse;
    ChangeAvailability Central change_availability ChangeAvailabilityRequest ChangeAvailabilityResponse;
    ChangeConfiguration Central change_configuration ChangeConfigurationRequest ChangeConfigurationResponse;
    ClearCache Central clear_cache ClearCacheRequest ClearCacheResponse;
    ClearChargingProfile Central clear_charging_profile ClearChargingProfileRequest ClearChargingProfileResponse;
    DataTransfer Both data_transfer DataTransferRequest DataTransferResponse;
    DiagnosticsStatusNotification Host diagnostics_status_notification DiagnosticsStatusNotificationRequest DiagnosticsStatusNotificationResponse;
    FirmwareStatusNotification Host firmware_status_notification FirmwareStatusNotificationRequest FirmwareStatusNotificationResponse;
    GetCompositeSchedule Central get_composite_schedule GetCompositeScheduleRequest GetCompositeScheduleResponse;
    GetConfiguration Central get_configuration GetConfigurationRequest GetConfigurationResponse;
    GetDiagnostics Central get_diagnostics GetDiagnosticsRequest GetDiagnosticsResponse;
    GetLocalListVersion Central get_local_list_version GetLocalListVersionRequest GetLocalListVersionResponse;
    Heartbeat Adapter heart_beat HeartbeatRequest HeartbeatResponse;
    MeterValues Adapter meter_values MeterValuesRequest MeterValuesResponse;
    RemoteStartTransaction Central remote_start_transaction RemoteStartTransactionRequest RemoteStartTransactionResponse;
    RemoteStopTransaction Central remote_stop_transaction RemoteStopTransactionRequest RemoteStopTransactionResponse;
    ReserveNow Central reserve_now ReserveNowRequest ReserveNowResponse;
    Reset Central reset ResetRequest ResetResponse;
    SendLocalList Central send_local_list SendLocalListRequest SendLocalListResponse;
    SetChargingProfile Central set_charging_profile SetChargingProfileRequest SetChargingProfileResponse;
    StartTransaction Adapter start_transaction StartTransactionRequest StartTransactionResponse;
    StatusNotification Adapter status_notification StatusNotificationRequest StatusNotificationResponse;
    StopTransaction Adapter stop_transaction StopTransactionRequest StopTransactionResponse;
    TriggerMessage Central trigger_message TriggerMessageRequest TriggerMessageResponse;
    UnlockConnector Central unlock_connector UnlockConnectorRequest UnlockConnectorResponse;
    UpdateFirmware Central update_firmware UpdateFirmwareRequest UpdateFirmwareResponse;
}
