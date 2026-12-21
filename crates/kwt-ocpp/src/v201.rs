//! OCPP 2.0.1 station messages.
use kwt_server::FaultType;
pub use rust_ocpp::v2_0_1::messages;
use serde_json::{Value, json};

/// Where the device model shows a fault, and its code. The codes match
/// OCPP 1.6 error codes, or ChargeX codes where 1.6 has none.
pub fn fault_variable(fault: FaultType) -> (&'static str, &'static str, &'static str) {
    match fault {
        FaultType::CommunicationError => ("Connector", "Problem", "EVCommunicationError"),
        FaultType::PaymentError => ("TokenReader", "Problem", "ReaderFailure"),
        FaultType::FirmwareFault => ("ChargingStation", "Problem", "InternalError"),
        FaultType::GroundFault => ("RCD", "Tripped", "GroundFailure"),
        FaultType::CableDamage => ("Connector", "Problem", "CX001"),
        FaultType::StuckConnector => (
            "ConnectorPlugRetentionLock",
            "Problem",
            "ConnectorLockFailure",
        ),
        FaultType::CableTheft => ("Connector", "Problem", "CX026"),
    }
}

/// A NotifyEvent for a fault that was raised, or has `cleared`.
pub fn fault_event(fault: FaultType, event_id: u32, cleared: bool, time: String) -> Value {
    let (name, variable, code) = fault_variable(fault);
    // The whole station has one card reader and one controller.
    let component = match name {
        "ChargingStation" | "TokenReader" => json!({"name": name}),
        _ => json!({"name": name, "evse": {"id": 1}}),
    };
    json!({
        "generatedAt": time,
        "seqNo": 0,
        "tbc": false,
        "eventData": [{
            "eventId": event_id,
            "timestamp": time,
            "trigger": "Alerting",
            "actualValue": if cleared { "false" } else { "true" },
            "techCode": code,
            "techInfo": fault.display_name(),
            "cleared": cleared,
            "eventNotificationType": "HardWiredNotification",
            "component": component,
            "variable": {"name": variable},
        }],
    })
}

crate::wire::messages! {
    Authorize Adapter authorize AuthorizeRequest AuthorizeResponse;
    BootNotification Adapter boot_notification BootNotificationRequest BootNotificationResponse;
    CancelReservation Central cancel_reservation CancelReservationRequest CancelReservationResponse;
    CertificateSigned Central certificate_signed CertificateSignedRequest CertificateSignedResponse;
    ChangeAvailability Central change_availability ChangeAvailabilityRequest ChangeAvailabilityResponse;
    ClearCache Central clear_cache ClearCacheRequest ClearCacheResponse;
    ClearChargingProfile Central clear_charging_profile ClearChargingProfileRequest ClearChargingProfileResponse;
    ClearDisplayMessage Central clear_display_message ClearDisplayMessageRequest ClearDisplayMessageResponse;
    ClearVariableMonitoring Central clear_variable_monitoring ClearVariableMonitoringRequest ClearVariableMonitoringResponse;
    ClearedChargingLimit Host cleared_charging_limit ClearedChargingLimitRequest ClearedChargingLimitResponse;
    CostUpdated Central cost_updated CostUpdatedRequest CostUpdatedResponse;
    CustomerInformation Central customer_information CustomerInformationRequest CustomerInformationResponse;
    DataTransfer Both datatransfer DataTransferRequest DataTransferResponse;
    DeleteCertificate Central delete_certificate DeleteCertificateRequest DeleteCertificateResponse;
    FirmwareStatusNotification Host firmware_status_notification FirmwareStatusNotificationRequest FirmwareStatusNotificationResponse;
    Get15118EVCertificate Host get_15118ev_certificate Get15118EVCertificateRequest Get15118EVCertificateResponse;
    GetBaseReport Central get_base_report GetBaseReportRequest GetBaseReportResponse;
    GetCertificateStatus Host get_certificate_status GetCertificateStatusRequest GetCertificateStatusResponse;
    GetChargingProfiles Central get_charging_profiles GetChargingProfilesRequest GetChargingProfilesResponse;
    GetCompositeSchedule Central get_composite_schedule GetCompositeScheduleRequest GetCompositeScheduleResponse;
    GetDisplayMessages Central get_display_message GetDisplayMessagesRequest GetDisplayMessagesResponse;
    GetInstalledCertificateIds Central get_installed_certificate_ids GetInstalledCertificateIdsRequest GetInstalledCertificateIdsResponse;
    GetLocalListVersion Central get_local_list_version GetLocalListVersionRequest GetLocalListVersionResponse;
    GetLog Central get_log GetLogRequest GetLogResponse;
    GetMonitoringReport Central get_monitoring_report GetMonitoringReportRequest GetMonitoringReportResponse;
    GetReport Central get_report GetReportRequest GetReportResponse;
    GetTransactionStatus Central get_transaction_status GetTransactionStatusRequest GetTransactionStatusResponse;
    GetVariables Central get_variables GetVariablesRequest GetVariablesResponse;
    Heartbeat Adapter heartbeat HeartbeatRequest HeartbeatResponse;
    InstallCertificate Central install_certificate InstallCertificateRequest InstallCertificateResponse;
    LogStatusNotification Host log_status_notification LogStatusNotificationRequest LogStatusNotificationResponse;
    MeterValues Adapter meter_values MeterValuesRequest MeterValuesResponse;
    NotifyChargingLimit Host notify_charging_limit NotifyChargingLimitRequest NotifyChargingLimitResponse;
    NotifyCustomerInformation Host notify_customer_information NotifyCustomerInformationRequest NotifyCustomerInformationResponse;
    NotifyDisplayMessages Host notify_display_messages NotifyDisplayMessagesRequest NotifyDisplayMessagesResponse;
    NotifyEVChargingNeeds Host notify_ev_charging_needs NotifyEVChargingNeedsRequest NotifyEVChargingNeedsResponse;
    NotifyEVChargingSchedule Host notify_ev_charging_schedule NotifyEVChargingScheduleRequest NotifyEVChargingScheduleResponse;
    NotifyEvent Host notify_event NotifyEventRequest NotifyEventResponse;
    NotifyMonitoringReport Host notify_monitoring_report NotifyMonitoringReportRequest NotifyMonitoringReportResponse;
    NotifyReport Host notify_report NotifyReportRequest NotifyReportResponse;
    PublishFirmware Central publish_firmware PublishFirmwareRequest PublishFirmwareResponse;
    PublishFirmwareStatusNotification Host publish_firmware_status_notification PublishFirmwareStatusNotificationRequest PublishFirmwareStatusNotificationResponse;
    ReportChargingProfiles Host report_charging_profiles ReportChargingProfilesRequest ReportChargingProfilesResponse;
    RequestStartTransaction Central request_start_transaction RequestStartTransactionRequest RequestStartTransactionResponse;
    RequestStopTransaction Central request_stop_transaction RequestStopTransactionRequest RequestStopTransactionResponse;
    ReservationStatusUpdate Host reservation_status_update ReservationStatusUpdateRequest ReservationStatusUpdateResponse;
    ReserveNow Central reserve_now ReserveNowRequest ReserveNowResponse;
    Reset Central reset ResetRequest ResetResponse;
    SecurityEventNotification Host security_event_notification SecurityEventNotificationRequest SecurityEventNotificationResponse;
    SendLocalList Central send_local_list SendLocalListRequest SendLocalListResponse;
    SetChargingProfile Central set_charging_profile SetChargingProfileRequest SetChargingProfileResponse;
    SetDisplayMessage Central set_display_message SetDisplayMessageRequest SetDisplayMessageResponse;
    SetMonitoringBase Central set_monitoring_base SetMonitoringBaseRequest SetMonitoringBaseResponse;
    SetMonitoringLevel Central set_monitoring_level SetMonitoringLevelRequest SetMonitoringLevelResponse;
    SetNetworkProfile Central set_network_profile SetNetworkProfileRequest SetNetworkProfileResponse;
    SetVariableMonitoring Central set_variable_monitoring SetVariableMonitoringRequest SetVariableMonitoringResponse;
    SetVariables Central set_variables SetVariablesRequest SetVariablesResponse;
    SignCertificate Host sign_certificate SignCertificateRequest SignCertificateResponse;
    StatusNotification Adapter status_notification StatusNotificationRequest StatusNotificationResponse;
    TransactionEvent Adapter transaction_event TransactionEventRequest TransactionEventResponse;
    TriggerMessage Central trigger_message TriggerMessageRequest TriggerMessageResponse;
    UnlockConnector Central unlock_connector UnlockConnectorRequest UnlockConnectorResponse;
    UnpublishFirmware Central unpublish_firmware UnpublishFirmwareRequest UnpublishFirmwareResponse;
    UpdateFirmware Central update_firmware UpdateFirmwareRequest UpdateFirmwareResponse;
}
