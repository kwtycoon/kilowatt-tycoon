//! Match meter and status serialization to the negotiated protocol.
use super::*;

pub(super) fn register(wh: f64) -> i32 {
    wh.round() as i32
}

pub(super) fn sample(
    version: Version,
    at: &str,
    wh: f64,
    power_kw: Option<f32>,
    context: &str,
) -> Value {
    let measurement = |value: f64, measurand: &str, unit: &str| match version {
        Version::V16 => {
            json!({"value":format!("{value:.3}"),"context":context,"measurand":measurand,"unit":unit})
        }
        Version::V201 => {
            json!({"value":(value*1000.).round()/1000.,"context":context,"measurand":measurand,"unitOfMeasure":{"unit":unit}})
        }
    };
    let mut samples = vec![measurement(wh, "Energy.Active.Import.Register", "Wh")];
    if let Some(kw) = power_kw {
        samples.push(measurement(
            f64::from(kw) * 1000.,
            "Power.Active.Import",
            "W",
        ));
    }
    json!({"timestamp":at,"sampledValue":samples})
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
        let Some(tx) = self
            .transactions
            .get_mut(&n)
            .filter(|t| t.ending.is_none() && t.confirmed)
        else {
            return;
        };
        let mut value = tx.event("Updated", "ChargingStateChanged", tx.sequence, &at);
        tx.sequence += 1;
        value["transactionInfo"]["chargingState"] = json!(state);
        self.notify("TransactionEvent", value);
    }

    /// Send the periodic readings due in this span of ticks. They follow the
    /// clock, because a session without power has no meter changes.
    pub(super) fn sample_periodic(&mut self, from: u64, through: u64) {
        let every = u64::from(self.config.sample) * HZ;
        if every == 0 {
            return;
        }
        while let Some(tx) = self
            .plug
            .as_ref()
            .and_then(|p| self.transactions.get_mut(&p.attempt.number))
            .filter(|tx| tx.ending.is_none() && tx.confirmed)
        {
            let due = tx.last_sample.saturating_add(every).max(from);
            if due > through {
                return;
            }
            tx.last_sample = due;
            self.clock.tick = due;
            self.sample("Sample.Periodic", None);
        }
    }

    pub(super) fn sample(&mut self, context: &str, lead: Option<u32>) {
        let at = self.time();
        let reading = sample(
            self.version,
            &at,
            self.meter_wh,
            Some(self.power_kw),
            context,
        );
        let tx = self
            .plug
            .as_ref()
            .and_then(|p| self.transactions.get_mut(&p.attempt.number))
            .filter(|tx| {
                tx.ending.is_none()
                    && tx.confirmed
                    && lead.is_none_or(|n| u32::from(tx.attempt.connector.number) == n)
            });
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
                self.notify("TransactionEvent", data);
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
        self.notify("MeterValues", data);
    }
    pub(super) fn statuses(&mut self, only: Option<u32>) {
        if !self.powered() || self.link.registration != Registration::Accepted {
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
                let error =
                    self.fault
                        .map(v16::fault_to_ocpp_error)
                        .unwrap_or(if self.status == Faulted {
                            v16::ChargePointErrorCode::OtherError
                        } else {
                            v16::ChargePointErrorCode::NoError
                        });
                json!({"connectorId":number,"errorCode":error,"status":status,"timestamp":self.time()})
            };
            self.notify("StatusNotification", payload);
        }
    }
}
