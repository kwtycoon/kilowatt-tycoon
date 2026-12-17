//! OCPP 1.6J message generation systems.
//!
//! These Bevy systems observe charger state, game events, and session
//! lifecycle to produce protocol-compliant OCPP messages that are pushed
//! into the [`OcppMessageQueue`].
//!
//! All message types and enums come from the canonical `rust-ocpp` crate
//! on crates.io. Wire-format serialization uses the thin `serialize_call`
//! helper in `types.rs`.

use bevy::prelude::*;
use rust_decimal::Decimal;

use crate::components::charger::{Charger, ChargerState, ChargerType, FaultType, RemoteAction};
use crate::components::driver::Driver;
use crate::components::hacker::HackerAttackType;
use crate::components::site::BelongsToSite;
use crate::events::{HackerAttackEvent, HackerDetectedEvent, RemoteActionResultEvent};
use crate::protocol_session::{charging_at, network_charger_id, visit_is_live};
use crate::resources::GameClock;

use super::ports_registry::{PortEntry, PortsRegistry};

use super::queue::{
    HEARTBEAT_INTERVAL_GAME_SECS, METER_VALUES_INTERVAL_GAME_SECS, OcppMessageQueue,
};
use super::types::*;

// ─────────────────────────────────────────────────────
//  1. BootNotification system
// ─────────────────────────────────────────────────────

/// Send `BootNotification` (+ synthetic CallResult) and an initial
/// `StatusNotification` for every charger that hasn't been booted yet.
/// Also registers the charger in the [`PortsRegistry`] for analytics.
pub fn ocpp_boot_system(
    chargers: Query<(Entity, &Charger, Option<&BelongsToSite>)>,
    mut removed: RemovedComponents<Charger>,
    mut queue: ResMut<OcppMessageQueue>,
    mut ports: ResMut<PortsRegistry>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    for entity in removed.read() {
        if let Some(state) = queue.charger_state.remove(&entity) {
            for port in ports
                .entries
                .iter_mut()
                .filter(|p| p.charge_point_id == state.charger_id && p.decommissioned_ts.is_none())
            {
                port.decommissioned_ts = Some(
                    queue
                        .game_time_to_utc(game_clock.total_game_time)
                        .to_rfc3339(),
                );
            }
        }
    }

    for (entity, charger, site_tag) in chargers.iter() {
        let state = queue.get_or_create(entity);
        if state.boot_sent {
            continue;
        }

        let first_boot = state.charger_id.is_empty();
        let charger_id = network_charger_id(charger, site_tag);
        state.charger_id.clone_from(&charger_id);
        state.boot_sent = true;
        state.profile = None;
        state.next_heartbeat_second = None;

        let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
        let ts_iso = timestamp.to_rfc3339();

        // A remote reboot repeats BootNotification on the same physical port.
        if first_boot {
            let location_id = format!("site-{}", site_tag.map_or(0, |s| s.site_id.0));
            for head in 0..charger.lead_count() {
                let connector_type = charger.lead_set().standard(head).name();
                ports.entries.push(PortEntry {
                    charge_point_id: charger_id.clone(),
                    location_id: location_id.clone(),
                    port_id: "1".to_string(),
                    connector_id: (head + 1).to_string(),
                    connector_type: connector_type.to_string(),
                    commissioned_ts: Some(ts_iso.clone()),
                    decommissioned_ts: None,
                    max_power_kw: charger.rated_power_kw,
                });
            }
        }

        // Determine model from charger type
        let model = match charger.charger_type {
            ChargerType::DcFast
                if charger.lead_set().a == crate::components::ConnectorStandard::Mcs =>
            {
                "MCS-1000kW".into()
            }
            ChargerType::DcFast => format!("DCFC-{}kW", charger.rated_power_kw),
            ChargerType::AcLevel2 => format!("AC-L2-{}kW", charger.rated_power_kw),
        };

        // BootNotification Call
        let uid = new_unique_id();
        let boot = BootNotificationRequest {
            charge_point_model: model,
            charge_point_vendor: "KilowattTycoon".to_string(),
            charge_point_serial_number: Some(charger_id.clone()),
            firmware_version: Some("1.0.0".to_string()),
            ..Default::default()
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_iso.clone(),
            "BootNotification",
            serialize_call(&uid, "BootNotification", &boot),
        );

        // BootNotification CallResult (synthetic)
        let boot_resp = BootNotificationResponse {
            status: RegistrationStatus::Accepted,
            current_time: timestamp,
            interval: HEARTBEAT_INTERVAL_GAME_SECS,
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_iso.clone(),
            "",
            serialize_callresult(&uid, &boot_resp),
        );

        // Initial StatusNotification
        let ocpp_status = charger_state_to_ocpp_status(charger.state());
        push_charger_status(
            &mut queue,
            &charger_id,
            timestamp,
            ocpp_status.clone(),
            charger,
        );

        // Update tracked status
        let state = queue.get_or_create(entity);
        state.last_status = Some(ocpp_status);
    }
}

// ─────────────────────────────────────────────────────
//  2. StatusNotification system (state change detection)
// ─────────────────────────────────────────────────────

/// Report the same diagnostic fields at boot, on a status change and at closing.
fn push_charger_status(
    queue: &mut OcppMessageQueue,
    charger_id: &str,
    timestamp: chrono::DateTime<chrono::Utc>,
    status: ChargePointStatus,
    charger: &Charger,
) {
    let fault = charger.current_fault;
    // kwwhat joins (vendorId, vendorErrorCode) as a taxonomy and code.
    // Where ChargeX has no matching code, let it resolve the OCPP errorCode
    // instead. Keep the simulator's description in info in either case.
    let chargex = match fault {
        Some(FaultType::CableDamage) => Some("CX001"),
        Some(FaultType::GroundFault) => Some("CX002"),
        Some(FaultType::CableTheft) => Some("CX026"),
        _ => None,
    };
    push_status_notif(
        queue,
        (charger.last_head() + 1) as u32,
        charger_id,
        &timestamp.to_rfc3339(),
        timestamp,
        status,
        fault
            .map(fault_to_ocpp_error)
            .unwrap_or(ChargePointErrorCode::NoError),
        fault.map(|f| f.display_name().to_string()),
        chargex.map(|_| "https://chargex.inl.gov".to_string()),
        chargex.map(String::from),
    );
}

fn push_status_notif(
    queue: &mut OcppMessageQueue,
    connector_id: u32,
    charger_id: &str,
    ts_iso: &str,
    timestamp: chrono::DateTime<chrono::Utc>,
    status: ChargePointStatus,
    error_code: ChargePointErrorCode,
    info: Option<String>,
    vendor_id: Option<String>,
    vendor_error_code: Option<String>,
) {
    let notif = StatusNotificationRequest {
        connector_id,
        error_code,
        status,
        timestamp: Some(timestamp),
        info,
        vendor_id,
        vendor_error_code,
    };
    queue.push_with_log(
        charger_id.to_string(),
        ts_iso.to_string(),
        "StatusNotification",
        serialize_call(&new_unique_id(), "StatusNotification", &notif),
    );
}

/// Compare each charger's current state with the last sent status.
/// If it changed, emit a `StatusNotification`.
///
/// Session lifecycle transitions (Preparing/Finishing) are handled by the
/// transaction systems: `ocpp_start_transaction_system` owns
/// Preparing → StartTx → Charging and `ocpp_stop_transaction_system` owns
/// StopTx → Finishing → Available. This system only emits non-transaction
/// state changes (Faulted, Unavailable, reboots, etc.).
pub fn ocpp_status_system(
    chargers: Query<(Entity, &Charger)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    for (entity, charger) in chargers.iter() {
        let ocpp_status = charger_state_to_ocpp_status(charger.state());

        let charger_id = {
            let state = queue.get_or_create(entity);
            if !state.boot_sent {
                continue;
            }

            if state.last_status.as_ref() == Some(&ocpp_status) {
                continue;
            }

            state.last_status = Some(ocpp_status.clone());
            state.charger_id.clone()
        };

        let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
        push_charger_status(&mut queue, &charger_id, timestamp, ocpp_status, charger);
    }
}

// ─────────────────────────────────────────────────────
//  3. StartTransaction system
// ─────────────────────────────────────────────────────

/// Detect when a charger transitions to `is_charging` and emit `StartTransaction`.
/// We detect this by checking chargers that are charging but don't have an active
/// OCPP transaction yet.
///
/// For roaming sessions (driver.is_roaming), a `RemoteStartTransaction` request/
/// response pair is emitted before the normal Preparing -> StartTransaction ->
/// Charging sequence, matching real CSMS-initiated session starts.
pub fn ocpp_start_transaction_system(
    sites: Option<Res<crate::resources::MultiSiteManager>>,
    chargers: Query<(Entity, &Charger, Option<&BelongsToSite>)>,
    drivers: Query<(Entity, &Driver)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    for (entity, charger, owner) in chargers.iter() {
        if !visit_is_live(sites.as_deref(), owner) {
            continue;
        }
        let paid = queue.get_or_create(entity).meter.pending(charger);
        if paid.is_none()
            && (!charger.is_charging || charger.isolated || charger.connectors.interrupted)
        {
            continue;
        }

        // Check if we already have a transaction for this charger
        let needs_start = {
            let state = queue.get_or_create(entity);
            if !state.boot_sent {
                continue;
            }
            state.transaction_id.is_none()
        };

        if !needs_start {
            continue;
        }

        // Find the driver assigned to this charger
        let driver_info = drivers
            .iter()
            .find(|(_, d)| charging_at(d, entity))
            .map(|(de, d)| (de, d.evcc_id.clone(), d.is_roaming));

        let (driver_entity, id_tag, is_roaming) = if let Some(r) = paid {
            (None, format!("VID:{}", r.evcc_id), r.roaming)
        } else {
            match driver_info {
                Some((de, evcc, roaming)) => (Some(de), format!("VID:{evcc}"), roaming),
                None => (None, "VID:000000000000".to_string(), false),
            }
        };

        // The register includes energy dispensed before an interrupted
        // transaction, even if the game didn't book a payment for it.
        let meter_start_wh = queue.get_or_create(entity).meter_start_wh.max(
            (paid.map_or(charger.total_energy_delivered_kwh, |r| r.opening_kwh) * 1000.0).round()
                as i32,
        );
        let transaction_id = queue.next_transaction_id();
        let connector_id = (paid.map_or_else(|| charger.last_head(), |r| r.head) + 1) as u32;
        let opened = paid
            .map(|r| r.opened_at)
            .or(charger.opened_at)
            .unwrap_or(game_clock.total_game_time);
        let timestamp = queue.game_time_to_utc(opened);
        let charger_id = queue.get_or_create(entity).charger_id.clone();

        // For roaming sessions, emit RemoteStartTransaction (CSMS → CP) first
        if is_roaming {
            let ts_remote = (timestamp - chrono::Duration::seconds(3)).to_rfc3339();
            let remote_uid = new_unique_id();

            let remote_start = RemoteStartTransactionRequest {
                connector_id: Some(connector_id),
                id_tag: id_tag.clone(),
                charging_profile: None,
            };
            queue.push_with_log(
                charger_id.clone(),
                ts_remote.clone(),
                "RemoteStartTransaction",
                serialize_call(&remote_uid, "RemoteStartTransaction", &remote_start),
            );

            let remote_resp = RemoteStartTransactionResponse {
                status: RemoteStartStopStatus::Accepted,
            };
            queue.push_with_log(
                charger_id.clone(),
                ts_remote,
                "",
                serialize_callresult(&remote_uid, &remote_resp),
            );
        }

        // Emit the full OCPP 1.6 connector lifecycle with proper timestamp offsets.
        // kwwhat does not rely on this sequence and accounts for charger being offline
        // but still a right thing to do: Preparing → StartTransaction → Charging
        let ts_prep = (timestamp - chrono::Duration::seconds(2)).to_rfc3339();
        let ts_tx = timestamp.to_rfc3339();
        let ts_charging = timestamp.to_rfc3339();

        // 1. StatusNotification(Preparing) -- marks the start of a charge attempt
        let preparing = StatusNotificationRequest {
            connector_id,
            error_code: ChargePointErrorCode::NoError,
            status: ChargePointStatus::Preparing,
            timestamp: Some(timestamp - chrono::Duration::seconds(2)),
            info: None,
            vendor_id: None,
            vendor_error_code: None,
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_prep,
            "StatusNotification",
            serialize_call(&new_unique_id(), "StatusNotification", &preparing),
        );

        // 2. StartTransaction Call
        let uid = new_unique_id();
        let start_tx = StartTransactionRequest {
            connector_id,
            id_tag: id_tag.clone(),
            meter_start: meter_start_wh,
            timestamp,
            reservation_id: None,
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_tx.clone(),
            "StartTransaction",
            serialize_call(&uid, "StartTransaction", &start_tx),
        );

        // 3. StartTransaction CallResult (synthetic -- provides transactionId)
        let start_resp = StartTransactionResponse {
            transaction_id,
            id_tag_info: IdTagInfo {
                status: AuthorizationStatus::Accepted,
                ..Default::default()
            },
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_tx,
            "",
            serialize_callresult(&uid, &start_resp),
        );

        // 4. StatusNotification(Charging) -- suppresses duplicate from status_system
        let charging = StatusNotificationRequest {
            connector_id,
            error_code: ChargePointErrorCode::NoError,
            status: ChargePointStatus::Charging,
            timestamp: Some(timestamp),
            info: None,
            vendor_id: None,
            vendor_error_code: None,
        };
        queue.push_with_log(
            charger_id,
            ts_charging,
            "StatusNotification",
            serialize_call(&new_unique_id(), "StatusNotification", &charging),
        );

        // Record transaction state + update last_status to Charging so
        // ocpp_status_system doesn't emit a duplicate Charging notification.
        let state = queue.get_or_create(entity);
        state.transaction_id = Some(transaction_id);
        state.connector_id = connector_id;
        state.meter_start_wh = meter_start_wh;
        state.meter.open(charger);
        state.active_driver = driver_entity;
        state.active_id_tag = Some(id_tag.clone());
        state.last_meter_game_time = opened;
        state.last_status = Some(ChargePointStatus::Charging);

        info!(
            "OCPP StartTransaction: charger={}, txn={}, driver={}{}",
            state.charger_id,
            transaction_id,
            id_tag,
            if is_roaming { " [roaming]" } else { "" }
        );
    }
}

// ─────────────────────────────────────────────────────
//  4. StopTransaction system
// ─────────────────────────────────────────────────────

/// Detect when a charger stops charging and emit `StopTransaction`.
/// Triggered when a charger has an active OCPP transaction but is no longer charging.
pub fn ocpp_stop_transaction_system(
    chargers: Query<(Entity, &Charger)>,
    drivers: Query<&Driver>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    // Collect entities that need StopTransaction to avoid borrow conflicts.
    // Track whether the stop is fault-induced so we can emit the right status lifecycle.
    let to_stop: Vec<(
        Entity,
        String,
        i32,
        i32,
        Option<Reason>,
        Option<String>,
        bool,
    )> = chargers
        .iter()
        .filter_map(|(entity, charger)| {
            let state = queue.charger_state.get(&entity)?;
            let txn_id = state.transaction_id?;

            if charger.is_charging && state.meter.pending(charger).is_none() {
                return None;
            }

            let driver = state
                .active_driver
                .and_then(|id| drivers.get(id).ok())
                .filter(|d| d.assigned_charger == Some(entity));
            let (kwh, _) = state.meter.finish(charger, driver);
            let meter_stop_wh = state
                .meter_start_wh
                .saturating_add((kwh * 1000.0).round() as i32);
            let is_fault = charger.current_fault.is_some();
            let reason = if is_fault || state.meter.pending(charger).is_some_and(|r| r.interrupted)
            {
                Some(Reason::PowerLoss)
            } else {
                Some(Reason::Local)
            };

            Some((
                entity,
                state.charger_id.clone(),
                txn_id,
                meter_stop_wh,
                reason,
                state.active_id_tag.clone(),
                is_fault,
            ))
        })
        .collect();

    for (entity, charger_id, txn_id, meter_stop_wh, reason, id_tag, is_fault) in to_stop {
        let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
        let ts_stop = timestamp.to_rfc3339();
        let ts_finishing = (timestamp + chrono::Duration::seconds(1)).to_rfc3339();
        let ts_available = (timestamp + chrono::Duration::seconds(2)).to_rfc3339();

        // Final meter reading
        let final_meter = MeterValue {
            timestamp,
            sampled_value: vec![SampledValue {
                value: meter_stop_wh.to_string(),
                context: Some(ReadingContext::TransactionEnd),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::EnergyActiveImportRegister),
                phase: None,
                location: Some(Location::Outlet),
                unit: Some(UnitOfMeasure::Wh),
            }],
        };

        // 1. StopTransaction
        let stop_tx = StopTransactionRequest {
            id_tag,
            meter_stop: meter_stop_wh,
            timestamp,
            transaction_id: txn_id,
            reason,
            transaction_data: Some(vec![final_meter]),
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_stop,
            "StopTransaction",
            serialize_call(&new_unique_id(), "StopTransaction", &stop_tx),
        );

        // 2. Finishing + Available (normal completion only).
        // Fault-induced stops skip this — ocpp_status_system will emit
        // the Faulted StatusNotification instead.
        let final_status = if is_fault {
            None
        } else {
            let connector_id = queue.get_or_create(entity).connector_id;
            push_status_notif(
                &mut queue,
                connector_id,
                &charger_id,
                &ts_finishing,
                timestamp + chrono::Duration::seconds(1),
                ChargePointStatus::Finishing,
                ChargePointErrorCode::NoError,
                None,
                None,
                None,
            );
            push_status_notif(
                &mut queue,
                connector_id,
                &charger_id,
                &ts_available,
                timestamp + chrono::Duration::seconds(2),
                ChargePointStatus::Available,
                ChargePointErrorCode::NoError,
                None,
                None,
                None,
            );
            Some(ChargePointStatus::Available)
        };

        // Clear transaction state and update last_status
        if let Some(state) = queue.charger_state.get_mut(&entity) {
            info!(
                "OCPP StopTransaction: charger={}, txn={}",
                charger_id, txn_id
            );
            if let Ok((_, charger)) = chargers.get(entity) {
                state.meter.close(charger);
            }
            state.transaction_id = None;
            state.meter_start_wh = meter_stop_wh;
            state.active_driver = None;
            state.active_id_tag = None;
            if let Some(status) = final_status {
                state.last_status = Some(status);
            }
        }
    }
}

// ─────────────────────────────────────────────────────
//  5. MeterValues system (periodic sampling)
// ─────────────────────────────────────────────────────

/// Compute outlet voltage (V) for a charger given the vehicle's SOC.
/// DC uses an illustrative 300–400 V pack, or 700–900 V on MCS.
/// L2 AC: fixed 240 V nominal.
fn outlet_voltage(charger_type: ChargerType, soc_pct: Option<f32>, mcs: bool) -> f32 {
    match charger_type {
        ChargerType::DcFast => {
            let soc_frac = soc_pct.unwrap_or(50.0) / 100.0;
            if mcs {
                700. + 200. * soc_frac
            } else {
                300.0 + soc_frac * 100.0
            }
        }
        ChargerType::AcLevel2 => 240.0,
    }
}

/// Periodically emit `MeterValues` for all actively charging connectors.
/// Samples: energy (Wh), power (W), SoC (%), voltage (V), current (A).
pub fn ocpp_meter_values_system(
    sites: Option<Res<crate::resources::MultiSiteManager>>,
    chargers: Query<(Entity, &Charger, Option<&BelongsToSite>)>,
    drivers: Query<&Driver>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() || game_clock.is_paused() {
        return;
    }

    let now = game_clock.total_game_time;

    // Collect what we need to avoid borrow conflicts
    let to_send: Vec<(
        Entity,
        String,
        i32,
        f32,
        f32,
        Option<f32>,
        ChargerType,
        bool,
    )> = chargers
        .iter()
        .filter_map(|(entity, charger, owner)| {
            if !charger.is_charging || !visit_is_live(sites.as_deref(), owner) {
                return None;
            }

            let state = queue.charger_state.get(&entity)?;
            let txn_id = state.transaction_id?;

            if now - state.last_meter_game_time + METER_VALUES_INTERVAL_GAME_SECS * f32::EPSILON
                < METER_VALUES_INTERVAL_GAME_SECS
            {
                return None;
            }

            let active_driver = state.active_driver.and_then(|de| drivers.get(de).ok());

            let soc = active_driver.map(|d| d.battery().soc * 100.0);

            let session_energy_wh = active_driver
                .map(|d| d.charge_received_kwh * 1000.0)
                .unwrap_or(0.0);
            let energy_wh = state.meter_start_wh as f32 + session_energy_wh;
            let power_w = charger.current_power_kw * 1000.0;

            Some((
                entity,
                state.charger_id.clone(),
                txn_id,
                energy_wh,
                power_w,
                soc,
                charger.charger_type,
                charger.lead_set().a == crate::components::ConnectorStandard::Mcs,
            ))
        })
        .collect();

    for (entity, charger_id, txn_id, energy_wh, power_w, soc, charger_type, mcs) in to_send {
        let timestamp = queue.game_time_to_utc(now);
        let ts_iso = timestamp.to_rfc3339();

        let voltage_v = outlet_voltage(charger_type, soc, mcs);
        let current_a = if voltage_v > 0.0 {
            power_w / voltage_v
        } else {
            0.0
        };

        let mut sampled = vec![
            SampledValue {
                value: format!("{:.0}", energy_wh),
                context: Some(ReadingContext::SamplePeriodic),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::EnergyActiveImportRegister),
                phase: None,
                location: Some(Location::Outlet),
                unit: Some(UnitOfMeasure::Wh),
            },
            SampledValue {
                value: format!("{:.0}", power_w),
                context: Some(ReadingContext::SamplePeriodic),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::PowerActiveImport),
                phase: None,
                location: Some(Location::Outlet),
                unit: Some(UnitOfMeasure::W),
            },
            SampledValue {
                value: format!("{:.1}", voltage_v),
                context: Some(ReadingContext::SamplePeriodic),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::Voltage),
                phase: None,
                location: Some(Location::Outlet),
                unit: Some(UnitOfMeasure::V),
            },
            SampledValue {
                value: format!("{:.1}", current_a),
                context: Some(ReadingContext::SamplePeriodic),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::CurrentImport),
                phase: None,
                location: Some(Location::Outlet),
                unit: Some(UnitOfMeasure::A),
            },
        ];

        if let Some(soc_val) = soc {
            sampled.push(SampledValue {
                value: format!("{:.0}", soc_val),
                context: Some(ReadingContext::SamplePeriodic),
                format: Some(ValueFormat::Raw),
                measurand: Some(Measurand::SoC),
                phase: None,
                location: None,
                unit: Some(UnitOfMeasure::Percent),
            });
        }

        let meter = MeterValuesRequest {
            connector_id: queue.get_or_create(entity).connector_id,
            transaction_id: Some(txn_id),
            meter_value: vec![MeterValue {
                timestamp,
                sampled_value: sampled,
            }],
        };
        queue.push_with_log(
            charger_id,
            ts_iso,
            "MeterValues",
            serialize_call(&new_unique_id(), "MeterValues", &meter),
        );

        if let Some(state) = queue.charger_state.get_mut(&entity) {
            state.last_meter_game_time = now;
            state.meter.last_kwh = (energy_wh - state.meter_start_wh as f32) / 1000.0;
        }
    }
}

// ─────────────────────────────────────────────────────
//  6. Heartbeat system
// ─────────────────────────────────────────────────────

/// Use the interval advertised at boot. A fast frame can cross multiple
/// five-minute marks. Rounding each one up to the next frame makes an
/// otherwise healthy station appear offline in the reliability report.
pub fn ocpp_heartbeat_system(
    chargers: Query<(Entity, &Charger)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    let now = game_clock.total_game_time as i64;
    let interval = i64::from(HEARTBEAT_INTERVAL_GAME_SECS);
    for (entity, charger) in chargers.iter() {
        let state = queue.get_or_create(entity);
        if !state.boot_sent
            || matches!(
                charger.state(),
                ChargerState::Offline | ChargerState::Disabled
            )
        {
            // On recovery start a new interval, never fill in an outage.
            state.next_heartbeat_second = None;
            continue;
        }

        let mut due = *state.next_heartbeat_second.get_or_insert(now + interval);
        if due > now {
            continue;
        }
        let charger_id = state.charger_id.clone();
        while due <= now {
            let timestamp = queue.sim_start + chrono::Duration::seconds(due);
            push_heartbeat(&mut queue, &charger_id, timestamp);
            due += interval;
        }
        queue.get_or_create(entity).next_heartbeat_second = Some(due);
    }
}

fn push_heartbeat(
    queue: &mut OcppMessageQueue,
    charger_id: &str,
    timestamp: chrono::DateTime<chrono::Utc>,
) {
    let uid = new_unique_id();
    let ts_iso = timestamp.to_rfc3339();
    queue.push_with_log(
        charger_id.to_string(),
        ts_iso.clone(),
        "Heartbeat",
        serialize_call(&uid, "Heartbeat", &HeartbeatRequest {}),
    );
    let response = HeartbeatResponse {
        current_time: timestamp,
    };
    queue.push_with_log(
        charger_id.to_string(),
        ts_iso,
        "",
        serialize_callresult(&uid, &response),
    );
}

// ─────────────────────────────────────────────────────
//  7. Reset system (reboot → re-boot sequence)
// ─────────────────────────────────────────────────────

/// When a successful `SoftReboot` or `HardReboot` action fires, emit a
/// `Reset.req` + `Reset.conf` and clear `boot_sent` so the boot system
/// replays the full BootNotification sequence on the next frame.
pub fn ocpp_reset_system(
    mut action_events: MessageReader<RemoteActionResultEvent>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    for event in action_events.read() {
        if !event.success {
            continue;
        }

        let reset_type = match event.action {
            RemoteAction::SoftReboot => ResetRequestStatus::Soft,
            RemoteAction::HardReboot => ResetRequestStatus::Hard,
            _ => continue,
        };

        let Some(state) = queue.charger_state.get(&event.charger_entity) else {
            continue;
        };
        let charger_id = state.charger_id.clone();
        if charger_id.is_empty() {
            continue;
        }

        let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
        let ts_iso = timestamp.to_rfc3339();

        // Reset Call (CSMS → CP direction)
        let uid = new_unique_id();
        let reset_req = ResetRequest { kind: reset_type };
        queue.push_with_log(
            charger_id.clone(),
            ts_iso.clone(),
            "Reset",
            serialize_call(&uid, "Reset", &reset_req),
        );

        // Reset CallResult (CP → CSMS)
        let reset_resp = ResetResponse {
            status: ResetResponseStatus::Accepted,
        };
        queue.push_with_log(
            charger_id,
            ts_iso,
            "",
            serialize_callresult(&uid, &reset_resp),
        );

        // Clear boot state so ocpp_boot_system replays the full sequence
        let state = queue.get_or_create(event.charger_entity);
        state.boot_sent = false;
        state.last_status = None;
    }
}

// ─────────────────────────────────────────────────────
//  8. Day-end cleanup system
// ─────────────────────────────────────────────────────

/// Mark the reporting boundary with a final status and heartbeat. A fault
/// can span multiple days. kwwhat ends open outages at the last log timestamp.
pub fn ocpp_day_end_system(
    chargers: Query<(Entity, &Charger)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
) {
    if !queue.is_active() {
        return;
    }

    // Closing-time StopTransaction emits Finishing at T+1 and Available at T+2.
    let boundary =
        queue.game_time_to_utc(game_clock.total_game_time) + chrono::Duration::seconds(3);
    for (entity, charger) in chargers.iter() {
        let state = queue.get_or_create(entity);
        if !state.boot_sent {
            continue;
        }

        let charger_id = state.charger_id.clone();
        let status = charger_state_to_ocpp_status(charger.state());
        state.last_status = Some(status.clone());
        state.next_heartbeat_second = None;
        push_charger_status(&mut queue, &charger_id, boundary, status, charger);
        push_heartbeat(&mut queue, &charger_id, boundary);
    }
}

// ─────────────────────────────────────────────────────
//  9. SetChargingProfile system (cabinet output ceiling)
// ─────────────────────────────────────────────────────

/// Advertise the maximum available to one cabinet on its own path.
/// The BESS peak-shave target is not a per-charger output limit.
pub fn ocpp_charging_profile_system(
    chargers: Query<(Entity, &Charger, &BelongsToSite)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
    multi_site: Res<crate::resources::MultiSiteManager>,
) {
    if !queue.is_active() {
        return;
    }
    let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
    let ts_iso = timestamp.to_rfc3339();
    for (entity, c, owner) in &chargers {
        if multi_site.viewed_site_id != Some(owner.site_id) {
            continue;
        }
        let Some(limit) = c.profile_kw else {
            continue;
        };
        let limit_watts = (limit * 1000.).floor() as i64;
        let phases = if c.charger_type == ChargerType::AcLevel2 {
            1
        } else {
            3
        };
        let state = queue.get_or_create(entity);
        if !state.boot_sent || state.profile == Some((limit_watts, phases)) {
            continue;
        }
        state.profile = Some((limit_watts, phases));
        let charger_id = state.charger_id.clone();

        let uid = new_unique_id();
        let profile = SetChargingProfileRequest {
            connector_id: 0,
            cs_charging_profiles: ChargingProfile {
                charging_profile_id: 1,
                transaction_id: None,
                stack_level: 0,
                charging_profile_purpose: ChargingProfilePurposeType::ChargePointMaxProfile,
                charging_profile_kind: ChargingProfileKindType::Absolute,
                recurrency_kind: None,
                valid_from: Some(timestamp),
                valid_to: None,
                charging_schedule: ChargingSchedule {
                    duration: None,
                    start_schedule: Some(timestamp),
                    charging_rate_unit: ChargingRateUnitType::W,
                    charging_schedule_period: vec![ChargingSchedulePeriod {
                        start_period: 0,
                        limit: Decimal::from(limit_watts),
                        number_phases: Some(phases),
                    }],
                    min_charging_rate: None,
                },
            },
        };
        queue.push_with_log(
            charger_id.clone(),
            ts_iso.clone(),
            "SetChargingProfile",
            serialize_call(&uid, "SetChargingProfile", &profile),
        );

        let resp = SetChargingProfileResponse {
            status: ChargingProfileStatus::Accepted,
        };
        queue.push_with_log(
            charger_id,
            ts_iso.clone(),
            "",
            serialize_callresult(&uid, &resp),
        );
    }
}

// ─────────────────────────────────────────────────────
//  10. Hacker security event system
// ─────────────────────────────────────────────────────

/// Emits explicit OCPP StatusNotification messages for hacker attacks and mitigations.
pub fn ocpp_hacker_event_system(
    chargers: Query<(Entity, &Charger)>,
    mut queue: ResMut<OcppMessageQueue>,
    game_clock: Res<GameClock>,
    mut attack_events: MessageReader<HackerAttackEvent>,
    mut detected_events: MessageReader<HackerDetectedEvent>,
) {
    if !queue.is_active() {
        attack_events.read().for_each(|_| {});
        detected_events.read().for_each(|_| {});
        return;
    }

    let timestamp = queue.game_time_to_utc(game_clock.total_game_time);
    let ts_iso = timestamp.to_rfc3339();

    for event in attack_events.read() {
        let (info_text, vendor_code) = match event.attack_type {
            // Physical damage travels through the affected charger's
            // normal fault messages, never a site-wide cyber alert.
            HackerAttackType::CableCut => continue,
            HackerAttackType::TransformerOverload => {
                ("CyberAttack: TransformerOverload", "CYBER_OVERLOAD")
            }
            HackerAttackType::PriceSlash => ("CyberAttack: PriceManipulation", "CYBER_PRICE_SLASH"),
        };

        for (entity, _charger) in chargers.iter() {
            let charger_id = {
                let state = queue.get_or_create(entity);
                if !state.boot_sent {
                    continue;
                }
                state.charger_id.clone()
            };

            let connector_id = queue.get_or_create(entity).connector_id;
            push_status_notif(
                &mut queue,
                connector_id,
                &charger_id,
                &ts_iso,
                timestamp,
                ChargePointStatus::Faulted,
                ChargePointErrorCode::OtherError,
                Some(info_text.to_string()),
                Some("KilowattTycoon".to_string()),
                Some(vendor_code.to_string()),
            );
        }
    }

    for event in detected_events.read() {
        if !event.auto_blocked {
            continue;
        }

        let info_text = match event.attack_type {
            // Physical damage travels through the affected charger's
            // normal fault messages, never a site-wide cyber alert.
            HackerAttackType::CableCut => continue,
            HackerAttackType::TransformerOverload => {
                "CyberAttack: TransformerOverload mitigated by Agentic SOC"
            }
            HackerAttackType::PriceSlash => {
                "CyberAttack: PriceManipulation mitigated by Agentic SOC"
            }
        };

        for (entity, _charger) in chargers.iter() {
            let charger_id = {
                let state = queue.get_or_create(entity);
                if !state.boot_sent {
                    continue;
                }
                state.charger_id.clone()
            };

            let connector_id = queue.get_or_create(entity).connector_id;
            push_status_notif(
                &mut queue,
                connector_id,
                &charger_id,
                &ts_iso,
                timestamp,
                ChargePointStatus::Available,
                ChargePointErrorCode::NoError,
                Some(info_text.to_string()),
                Some("KilowattTycoon".to_string()),
                Some("CYBER_MITIGATED".to_string()),
            );
        }
    }
}
