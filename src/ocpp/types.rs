//! The solo feed uses the station adapter's payloads and wire format.
use crate::components::charger::ChargerState;
pub use kwt_ocpp::v16::*;

/// Generate a short unique ID for OCPP message correlation.
pub fn new_unique_id() -> String {
    use rand::Rng;
    let mut rng = rand::rng();
    format!("{:08x}-{:04x}", rng.random::<u32>(), rng.random::<u16>())
}

// ─── Game → OCPP conversions ─────────────────────────────────────

/// Map the game's [`ChargerState`] to an OCPP 1.6 [`ChargePointStatus`].
pub fn charger_state_to_ocpp_status(state: ChargerState) -> ChargePointStatus {
    match state {
        ChargerState::Available => ChargePointStatus::Available,
        ChargerState::Charging => ChargePointStatus::Charging,
        ChargerState::Warning => ChargePointStatus::Faulted,
        ChargerState::Offline => ChargePointStatus::Faulted,
        ChargerState::Disabled => ChargePointStatus::Unavailable,
    }
}
