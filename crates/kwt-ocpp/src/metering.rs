//! Match meter and status serialization to the negotiated protocol.
use super::*;

/// Periodic readings a station can store until it can send them.
const MAX_STORED_READINGS: usize = 120;

pub(super) fn register(wh: f64) -> i32 {
    wh.round() as i32
}

/// Measurand names in the readings. A central system picks among them
/// with `MeterValuesSampledData` in 1.6 or
/// `SampledDataCtrlr.TxUpdatedMeasurands` in 2.0.1.
pub mod measurand {
    pub const ENERGY_ACTIVE_IMPORT_REGISTER: &str = "Energy.Active.Import.Register";
    pub const POWER_ACTIVE_IMPORT: &str = "Power.Active.Import";
    pub const SOC: &str = "SoC";
    /// What the car draws, in A at the outlet's nominal voltage.
    pub const CURRENT_IMPORT: &str = "Current.Import";
    /// The outlet's nominal voltage in V.
    pub const VOLTAGE: &str = "Voltage";
    /// What an AC outlet offers the car right now, in A.
    pub const CURRENT_OFFERED: &str = "Current.Offered";
    /// What a DC outlet offers the car right now, in W.
    pub const POWER_OFFERED: &str = "Power.Offered";
    /// Every measurand a reading can carry, in that order. Selected by default.
    pub const ALL: [&str; 7] = [
        ENERGY_ACTIVE_IMPORT_REGISTER,
        POWER_ACTIVE_IMPORT,
        SOC,
        CURRENT_IMPORT,
        VOLTAGE,
        CURRENT_OFFERED,
        POWER_OFFERED,
    ];
}

fn measurement(version: Version, value: f64, measurand: &str, unit: &str, context: &str) -> Value {
    match version {
        Version::V16 => {
            json!({"value":format!("{value:.3}"),"context":context,"measurand":measurand,"unit":unit})
        }
        Version::V201 => {
            json!({"value":(value*1000.).round()/1000.,"context":context,"measurand":measurand,"unitOfMeasure":{"unit":unit}})
        }
    }
}

pub(super) fn sample(
    version: Version,
    at: &str,
    wh: f64,
    power_kw: Option<f32>,
    soc_percent: Option<u8>,
    context: &str,
) -> Value {
    let measurement =
        |value, measurand, unit| measurement(version, value, measurand, unit, context);
    let mut samples = vec![measurement(
        wh,
        measurand::ENERGY_ACTIVE_IMPORT_REGISTER,
        "Wh",
    )];
    if let Some(kw) = power_kw {
        samples.push(measurement(
            f64::from(kw) * 1000.,
            measurand::POWER_ACTIVE_IMPORT,
            "W",
        ));
    }
    if let Some(percent) = soc_percent {
        let mut charge = match version {
            Version::V16 => json!({"value":percent.to_string(),"unit":"Percent"}),
            Version::V201 => json!({"value":percent,"unitOfMeasure":{"unit":"Percent"}}),
        };
        charge["context"] = json!(context);
        charge["measurand"] = json!(measurand::SOC);
        charge["location"] = json!("EV");
        samples.push(charge);
    }
    json!({"timestamp":at,"sampledValue":samples})
}

/// The outlet's electrical state at a reading. Current follows from power
/// at the nominal voltage, the same rule that converts a limit in amps.
#[derive(Clone, Copy)]
struct Flow {
    kw: f32,
    offered_kw: f32,
    volts: f32,
    dc: bool,
}

/// Current and voltage, and the offer: in A on AC, in W on DC.
fn electrical(version: Version, flow: Flow, context: &str) -> Vec<Value> {
    let measurement =
        |value, measurand, unit| measurement(version, value, measurand, unit, context);
    let volts = f64::from(flow.volts);
    let watts = |kw: f32| f64::from(kw) * 1000.;
    let offer = if flow.dc {
        measurement(watts(flow.offered_kw), measurand::POWER_OFFERED, "W")
    } else {
        measurement(
            watts(flow.offered_kw) / volts,
            measurand::CURRENT_OFFERED,
            "A",
        )
    };
    vec![
        measurement(watts(flow.kw) / volts, measurand::CURRENT_IMPORT, "A"),
        measurement(volts, measurand::VOLTAGE, "V"),
        offer,
    ]
}

impl Call {
    fn is_reading(&self) -> bool {
        matches!(&self.frame, Frame::Call { action, payload, .. }
            if action == "MeterValues" || payload["triggerReason"] == "MeterValuePeriodic")
    }
}

impl Transaction {
    pub(super) fn event(&self, phase: &str, trigger: &str, seq: u32, at: &str) -> Value {
        json!({"eventType":phase,"timestamp":at,"triggerReason":trigger,"seqNo":seq,
            "evse":{"id":1,"connectorId":self.attempt.connector.number},"transactionInfo":{"transactionId":self.local_id}})
    }
}

impl Station {
    pub(super) fn state_change(&mut self, state: &str) {
        let at = self.time();
        let Some(n) = self.plug.as_ref().map(|p| p.attempt.number) else {
            return;
        };
        let Some(tx) = self.transactions.get_mut(&n).filter(|tx| tx.running()) else {
            return;
        };
        let mut value = tx.event("Updated", "ChargingStateChanged", tx.sequence, &at);
        tx.sequence += 1;
        value["transactionInfo"]["chargingState"] = json!(state);
        self.enqueue("TransactionEvent", value, Origin::Update(n));
    }

    /// Send the periodic readings due in this span of ticks. They follow the
    /// clock, because a session without power has no meter changes.
    pub(super) fn sample_periodic(&mut self, from: u64, through: u64) {
        let interval = u64::from(self.config.sample) * HZ;
        if interval == 0 {
            return;
        }
        if !self.link.queue.iter().any(Call::is_reading) {
            self.link.thinned = 0;
        }
        while let Some(tx) = self
            .plug
            .as_ref()
            .and_then(|p| self.transactions.get_mut(&p.attempt.number))
            .filter(|tx| tx.running())
        {
            let every = interval.saturating_mul(2u64.saturating_pow(self.link.thinned));
            let due = tx.last_sample.saturating_add(every).max(from);
            if due > through {
                return;
            }
            tx.last_sample = due;
            self.clock.tick = due;
            self.sample("Sample.Periodic", None);
            self.thin_readings();
        }
    }

    /// Once the memory is full, every other reading goes and the next ones
    /// come half as often until the rest are sent. They cover the whole
    /// outage evenly. Starts and ends are never dropped.
    fn thin_readings(&mut self) {
        let queue = &mut self.link.queue;
        if queue.iter().filter(|c| c.is_reading()).count() < MAX_STORED_READINGS {
            return;
        }
        let mut n = 0;
        queue.retain(|call| {
            n += usize::from(call.is_reading());
            !call.is_reading() || n % 2 == 0
        });
        self.link.thinned += 1;
    }

    pub(super) fn sample(&mut self, context: &str, lead: Option<u32>) {
        let at = self.time();
        let flow = Flow {
            kw: self.power_kw,
            offered_kw: self.offered_kw(),
            volts: self.voltage(),
            dc: self.equipment.charger_type() == ChargerType::DcFast,
        };
        let tx = self
            .plug
            .as_ref()
            .and_then(|p| self.transactions.get_mut(&p.attempt.number))
            .filter(|tx| {
                tx.running() && lead.is_none_or(|n| u32::from(tx.attempt.connector.number) == n)
            });
        // The car only reports its battery while it charges.
        let soc_percent = tx.as_ref().and_then(|_| self.plug.as_ref()?.soc_percent);
        let mut reading = sample(
            self.version,
            &at,
            self.meter_wh,
            Some(self.power_kw),
            soc_percent,
            context,
        );
        let values = reading["sampledValue"].as_array_mut().unwrap();
        if tx.is_some() {
            values.extend(electrical(self.version, flow, context));
        }
        let register = values[0].clone();
        values.retain(|v| self.config.measurands.iter().any(|m| v["measurand"] == **m));
        if values.is_empty() {
            // An accepted trigger still owes a reading, which needs a value.
            if context != "Trigger" {
                return;
            }
            values.push(register);
        }
        let origin = tx
            .as_ref()
            .map_or(Origin::Notify, |tx| Origin::Update(tx.attempt.number));
        if self.version == Version::V201 && context == "Sample.Periodic" {
            if let Some(tx) = tx {
                let mut data = tx.event("Updated", "MeterValuePeriodic", tx.sequence, &at);
                tx.sequence += 1;
                data["meterValue"] = json!([reading]);
                data["transactionInfo"]["chargingState"] = json!(if self.power_kw > 0. {
                    "Charging"
                } else {
                    "SuspendedEVSE"
                });
                self.enqueue("TransactionEvent", data, origin);
            }
            return;
        }
        let mut data = if self.version == Version::V16 {
            let lead = lead
                .or_else(|| tx.as_ref().map(|t| u32::from(t.attempt.connector.number)))
                .unwrap_or(0);
            let mut data = json!({"connectorId":lead});
            if let Some(n) = tx.and_then(|t| t.central_id) {
                data["transactionId"] = json!(n);
            }
            data
        } else {
            json!({"evseId":1})
        };
        data["meterValue"] = json!([reading]);
        self.enqueue("MeterValues", data, origin);
    }
    /// Connecting reports every lead as it stands, so nothing is kept for
    /// later while the station is offline.
    pub(super) fn statuses(&mut self, only: Option<u32>) {
        if !self.powered() || !self.online() || self.link.registration != Registration::Accepted {
            return;
        }
        for number in 1..=self.equipment.connectors.len() as u32 {
            if only.is_some_and(|n| n != number) {
                continue;
            }
            let other = self
                .plug
                .as_ref()
                .is_some_and(|p| u32::from(p.attempt.connector.number) != number);
            use ChargerStatus::*;
            let modern = self.version == Version::V201;
            let status = match self.status {
                Available => "Available",
                Reserved => "Reserved",
                Unavailable => "Unavailable",
                Faulted => "Faulted",
                _ if modern => "Occupied",
                _ if other => "Unavailable",
                Connected if self.plug.as_ref().is_some_and(|p| p.finished) => "Finishing",
                Connected => "Preparing",
                Charging => "Charging",
                Suspended => "SuspendedEVSE",
            };
            let payload = if modern {
                json!({"timestamp":self.time(),"connectorStatus":status,"evseId":1,"connectorId":number})
            } else {
                let cause = self.status_cause();
                let codes = cause.map(faults::codes);
                let error = match &codes {
                    Some(codes) => codes.error_code.clone(),
                    None if self.status == Faulted => v16::ChargePointErrorCode::OtherError,
                    None => v16::ChargePointErrorCode::NoError,
                };
                let mut payload = json!({"connectorId":number,"errorCode":error,"status":status,"timestamp":self.time()});
                if let Some(cause) = cause {
                    payload["info"] = json!(cause.display_name());
                }
                if let Some(code) = codes.and_then(|codes| codes.chargex) {
                    payload["vendorId"] = json!(faults::CHARGEX);
                    payload["vendorErrorCode"] = json!(code);
                }
                payload
            };
            self.notify("StatusNotification", payload);
        }
        if only.is_none() {
            self.alert();
        }
    }
    /// OCPP 1.6 names one reason per status. What stops the charger goes
    /// before a payment fault, which does not.
    fn status_cause(&self) -> Option<Cause> {
        let fault = self.fault.map(Cause::from);
        let hardware = self.hardware.map(Cause::from);
        if self.fault.is_some_and(|fault| fault.stops_charging()) {
            fault
        } else {
            hardware.or(fault)
        }
    }
    /// OCPP 2.0.1 sends a status without a reason, so a NotifyEvent tells
    /// the central system which fault it is, and again once it clears. Only
    /// the fault as it stands goes out: one that came and went without a
    /// connection is never reported. A hardware reason has its own event.
    pub(super) fn alert(&mut self) {
        if self.version != Version::V201
            || !self.powered()
            || !self.online()
            || self.link.registration != Registration::Accepted
        {
            return;
        }
        if self.alert.map(|a| a.fault) != self.fault {
            if let Some(alert) = self.alert.take() {
                self.notify_event(alert.fault, true);
            }
            if let Some(fault) = self.fault {
                let event_id = self.notify_event(fault, false);
                self.alert = Some(station::Alert { fault, event_id });
            }
        }
        if self.hardware_alert != self.hardware {
            if let Some(reason) = self.hardware_alert.take() {
                self.notify_event(reason, true);
            }
            if let Some(reason) = self.hardware {
                self.notify_event(reason, false);
                self.hardware_alert = Some(reason);
            }
        }
    }
    fn notify_event(&mut self, cause: impl Into<Cause>, cleared: bool) -> u32 {
        self.event_ids += 1;
        let event = v201::fault_event(cause, self.event_ids, cleared, self.time());
        self.notify("NotifyEvent", event);
        self.event_ids
    }
}
